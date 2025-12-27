//! Tauri Commands - 前后端桥接
//!
//! 提供给前端调用的 Tauri 命令

use crate::audio_core::{AudioCore, AudioCoreConfig, AudioDevice, AudioEvent};
use crate::asr_provider::{ModelManager, WhisperModel};
use crate::state::{AppConfig, AppState};
use crate::super_injector::PermissionStatus;

use tauri::{State, AppHandle, Emitter};
use tokio::sync::mpsc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use whisper_rs::{WhisperContext, WhisperContextParameters, FullParams, SamplingStrategy};

// 全局录音状态
static IS_RECORDING: AtomicBool = AtomicBool::new(false);

// 全局音量
static CURRENT_LEVEL: AtomicU32 = AtomicU32::new(0);

// 事件处理线程句柄（使用 std::sync::Mutex 因为不需要 Send + Sync for AudioCore）
static EVENT_THREAD: std::sync::Mutex<Option<JoinHandle<()>>> = std::sync::Mutex::new(None);

// 转写线程句柄
static TRANSCRIBE_THREAD: std::sync::Mutex<Option<JoinHandle<()>>> = std::sync::Mutex::new(None);

// 转写请求通道（发送音频快照到转写线程）
static TRANSCRIBE_TX: std::sync::Mutex<Option<std::sync::mpsc::Sender<Vec<i16>>>> = std::sync::Mutex::new(None);

// 全局转写结果（用于轮询获取）
static TRANSCRIPT_RESULT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static PARTIAL_RESULT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

// 已注入的字符数（用于替换模式：先删除旧内容再输入新内容）
static INJECTED_CHAR_COUNT: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

/// 开始录音
#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    _state: State<'_, AppState>,
    _config: Option<AppConfig>,
) -> Result<(), String> {
    log::info!("start_recording called");
    start_audio_capture(app)
}

/// 停止录音
#[tauri::command]
pub async fn stop_recording(_state: State<'_, AppState>) -> Result<(), String> {
    log::info!("stop_recording called");
    stop_audio_capture()
}

/// 切换录音状态
#[tauri::command]
pub async fn toggle_recording(
    app: AppHandle,
    _state: State<'_, AppState>,
    _config: Option<AppConfig>,
) -> Result<(), String> {
    let was_recording = IS_RECORDING.load(Ordering::SeqCst);
    log::info!("toggle_recording: was_recording = {}", was_recording);
    
    if was_recording {
        stop_audio_capture()
    } else {
        start_audio_capture(app)
    }
}

/// 公开的内部启动录音函数（供快捷键调用）
pub fn start_recording_internal(app: AppHandle) {
    if let Err(e) = start_audio_capture(app) {
        log::error!("start_recording_internal failed: {}", e);
    }
}

/// 公开的内部停止录音函数（供快捷键调用）
pub fn stop_recording_internal() {
    if let Err(e) = stop_audio_capture() {
        log::error!("stop_recording_internal failed: {}", e);
    }
}

/// 检查是否正在录音
pub fn is_recording() -> bool {
    IS_RECORDING.load(Ordering::SeqCst)
}

/// 启动音频采集和实时转写
fn start_audio_capture(app: AppHandle) -> Result<(), String> {
    if IS_RECORDING.load(Ordering::SeqCst) {
        log::warn!("Already recording, ignoring start request");
        return Ok(());
    }
    
    IS_RECORDING.store(true, Ordering::SeqCst);
    
    // 清除上一次录音的结果
    {
        let mut result = TRANSCRIPT_RESULT.lock().unwrap();
        *result = None;
    }
    {
        let mut result = PARTIAL_RESULT.lock().unwrap();
        *result = None;
    }
    log::info!("Previous results cleared");
    
    // 创建转写请求通道（音频线程 -> 转写线程）
    let (transcribe_tx, transcribe_rx) = std::sync::mpsc::channel::<Vec<i16>>();
    {
        let mut guard = TRANSCRIBE_TX.lock().unwrap();
        *guard = Some(transcribe_tx);
    }
    
    // 启动独立的转写线程
    let transcribe_handle = std::thread::spawn(move || {
        run_transcribe_thread(transcribe_rx);
    });
    {
        let mut guard = TRANSCRIBE_THREAD.lock().unwrap();
        *guard = Some(transcribe_handle);
    }
    log::info!("Transcription thread started");
    
    // 创建事件通道
    let (event_tx, event_rx) = mpsc::channel::<AudioEvent>(500);
    
    // 在独立线程中运行音频采集（因为 AudioCore 不是 Send+Sync）
    let app_clone = app.clone();
    let handle = std::thread::spawn(move || {
        run_audio_capture_thread(app_clone, event_tx, event_rx);
    });
    
    // 保存线程句柄
    {
        let mut guard = EVENT_THREAD.lock().unwrap();
        *guard = Some(handle);
    }
    
    log::info!("Audio capture started");
    Ok(())
}

/// 音频采集线程
fn run_audio_capture_thread(
    app: AppHandle,
    event_tx: mpsc::Sender<AudioEvent>,
    mut event_rx: mpsc::Receiver<AudioEvent>,
) {
    log::info!("Audio capture thread started");
    
    // 创建 AudioCore
    let config = AudioCoreConfig::default();
    let mut audio_core = match AudioCore::new(config, event_tx) {
        Ok(ac) => ac,
        Err(e) => {
            log::error!("Failed to create AudioCore: {}", e);
            IS_RECORDING.store(false, Ordering::SeqCst);
            return;
        }
    };
    
    // 启动采集
    if let Err(e) = audio_core.start() {
        log::error!("Failed to start AudioCore: {}", e);
        IS_RECORDING.store(false, Ordering::SeqCst);
        return;
    }
    
    // 注：Whisper 模型现在由独立的转写线程加载
    
    // 音频缓冲区
    let mut audio_buffer: Vec<i16> = Vec::new();
    let mut last_transcribe_time = std::time::Instant::now();
    let transcribe_interval = std::time::Duration::from_millis(800); // 更频繁的实时更新
    
    // 事件处理循环
    loop {
        if !IS_RECORDING.load(Ordering::SeqCst) {
            log::info!("IS_RECORDING is false, stopping capture");
            break;
        }
        
        // 使用 blocking_recv 但带超时
        match event_rx.blocking_recv() {
            Some(event) => {
                if !IS_RECORDING.load(Ordering::SeqCst) {
                    break;
                }
                
                match event {
                    AudioEvent::Level(level) => {
                        update_audio_level(level);
                        let _ = app.emit("audio_level", level);
                    }
                    AudioEvent::VoiceStart => {
                        log::info!("Voice started");
                        audio_buffer.clear();
                    }
                    AudioEvent::VoiceEnd => {
                        log::info!("Voice ended - sending to transcribe thread");
                        // 发送当前 buffer 到转写线程
                        if audio_buffer.len() > 8000 {
                            if let Ok(guard) = TRANSCRIBE_TX.lock() {
                                if let Some(ref tx) = *guard {
                                    let snapshot = audio_buffer.clone();
                                    let _ = tx.send(snapshot);
                                }
                            }
                        }
                        audio_buffer.clear();
                    }
                    AudioEvent::AudioData(data) => {
                        // 日志：每收到 32000 个样本（2秒）打印一次
                        if audio_buffer.len() % 32000 < data.len() {
                            log::info!("AudioData received: {} samples, buffer now: {}", data.len(), audio_buffer.len());
                        }
                        audio_buffer.extend(data);
                        
                        // 定时发送音频快照到转写线程（非阻塞）
                        if last_transcribe_time.elapsed() >= transcribe_interval {
                            if audio_buffer.len() > 16000 {
                                // 非阻塞发送音频快照
                                if let Ok(guard) = TRANSCRIBE_TX.lock() {
                                    if let Some(ref tx) = *guard {
                                        let snapshot = audio_buffer.clone();
                                        if tx.send(snapshot).is_ok() {
                                            log::debug!("Audio snapshot sent to transcribe thread");
                                        }
                                    }
                                }
                            }
                            last_transcribe_time = std::time::Instant::now();
                        }
                    }
                    AudioEvent::Error(msg) => {
                        log::error!("Audio error: {}", msg);
                    }
                }
            }
            None => {
                log::info!("Event channel closed");
                break;
            }
        }
    }
    
    // 发送最终音频快照到转写线程
    if audio_buffer.len() > 8000 {
        // 检查能量：如果太低说明是静音，不发送
        let energy: f32 = audio_buffer.iter()
            .map(|&s| (s as f32).abs())
            .sum::<f32>() / audio_buffer.len() as f32;
        
        if energy >= 50.0 {
            log::info!("Sending final audio snapshot (energy={:.1})", energy);
            if let Ok(guard) = TRANSCRIBE_TX.lock() {
                if let Some(ref tx) = *guard {
                    let _ = tx.send(audio_buffer.clone());
                }
            }
        } else {
            log::info!("Skipping final audio: energy={:.1} too low", energy);
        }
    }
    
    // 关闭转写通道，通知转写线程结束
    {
        let mut guard = TRANSCRIBE_TX.lock().unwrap();
        *guard = None;
    }
    
    // 停止 AudioCore
    if let Err(e) = audio_core.stop() {
        log::error!("Failed to stop AudioCore: {}", e);
    }
    
    log::info!("Audio capture thread ended");
}

/// 独立的转写线程
/// 接收音频快照并异步执行转写，不阻塞音频采集
fn run_transcribe_thread(rx: std::sync::mpsc::Receiver<Vec<i16>>) {
    log::info!("Transcribe thread started");
    
    // 加载 Whisper 模型
    let model_manager = ModelManager::new();
    let model_path = model_manager.model_path(WhisperModel::Small);
    
    let whisper_ctx = if model_path.exists() {
        match WhisperContext::new_with_params(
            model_path.to_str().unwrap(),
            WhisperContextParameters::default(),
        ) {
            Ok(ctx) => {
                log::info!("[Transcribe Thread] Whisper model loaded");
                Some(ctx)
            }
            Err(e) => {
                log::error!("[Transcribe Thread] Failed to load Whisper: {}", e);
                None
            }
        }
    } else {
        log::warn!("[Transcribe Thread] Model not found");
        None
    };
    
    // 持续接收并处理音频快照（基于通道，而非录音状态）
    // 使用阻塞接收，直到通道关闭
    loop {
        // 尝试接收，使用较长超时
        match rx.recv_timeout(std::time::Duration::from_millis(500)) {
            Ok(mut audio_data) => {
                // 丢弃旧快照，只保留最新的
                let mut discarded = 0;
                while let Ok(newer) = rx.try_recv() {
                    audio_data = newer;
                    discarded += 1;
                }
                if discarded > 0 {
                    log::debug!("[Transcribe Thread] Discarded {} older snapshots", discarded);
                }
                
                // 判断这是部分结果还是最终结果
                let is_final = !IS_RECORDING.load(Ordering::SeqCst);
                
                if let Some(ref ctx) = whisper_ctx {
                    let text = transcribe_sync(ctx, &audio_data);
                    if !text.is_empty() {
                        if is_final {
                            log::info!("[Transcribe Thread] Final: {}", text);
                            let mut result = TRANSCRIPT_RESULT.lock().unwrap();
                            *result = Some(text);
                        } else {
                            log::info!("[Transcribe Thread] Partial: {}", text);
                            let mut result = PARTIAL_RESULT.lock().unwrap();
                            *result = Some(text);
                        }
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // 超时：如果录音已停止且通道为空，则退出
                if !IS_RECORDING.load(Ordering::SeqCst) {
                    log::info!("[Transcribe Thread] Recording stopped, exiting");
                    break;
                }
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                log::info!("[Transcribe Thread] Channel disconnected");
                break;
            }
        }
    }
    
    log::info!("Transcribe thread ended");
}

/// 同步执行 Whisper 转写
fn transcribe_sync(ctx: &WhisperContext, audio_data: &[i16]) -> String {
    // 检测静音：如果音频能量太低就跳过（防止幻听）
    let energy: f32 = audio_data.iter()
        .map(|&s| (s as f32).abs())
        .sum::<f32>() / audio_data.len() as f32;
    
    // 能量阈值：原始 i16 数据的平均绝对值
    // 静音/噪音约 0~30，说话时约 100~500+
    // 提高阈值以减少幻听
    if energy < 50.0 {
        log::debug!("Audio too quiet (energy={:.1}), skipping", energy);
        return String::new();
    }
    
    log::info!("Transcribing: {} samples, energy={:.1}", audio_data.len(), energy);
    
    let samples: Vec<f32> = audio_data.iter()
        .map(|&s| s as f32 / 32768.0)
        .collect();
    
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("zh"));
    // 使用初始提示词强制简体中文输出
    params.set_initial_prompt("以下是普通话的句子。");
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    
    // 防幻听设置
    params.set_suppress_blank(true);  // 抑制空白
    params.set_suppress_non_speech_tokens(true);  // 抑制非语音 token
    
    let mut state = match ctx.create_state() {
        Ok(s) => s,
        Err(e) => {
            log::error!("Failed to create Whisper state: {}", e);
            return String::new();
        }
    };
    
    if let Err(e) = state.full(params, &samples) {
        log::error!("Whisper inference failed: {}", e);
        return String::new();
    }
    
    let num_segments = state.full_n_segments().unwrap_or(0);
    let mut result = String::new();
    
    for i in 0..num_segments {
        if let Ok(text) = state.full_get_segment_text(i) {
            result.push_str(&text);
        }
    }
    
    // 如果结果为空或只有空白字符，跳过
    if result.is_empty() {
        return String::new();
    }
    
    // 过滤 Whisper 常见幻听关键词（只过滤明显的幻听短语，不过滤常用词）
    let hallucination_keywords = [
        // 常见结束幻听（视频字幕常见）
        "謝謝觀看", "谢谢观看", "感謝收看", "感谢收看",
        "謝謝收看", "谢谢收看", "謝謝大家收看", "谢谢大家收看",
        "感謝您的觀看", "感谢您的观看",
        // 字幕相关（明显是字幕组添加的）
        "字幕by", "字幕制作", "字幕提供", "字幕組", "字幕组",
        // 视频互动提示（明显是幻听）
        "請訂閱", "请订阅", "記得訂閱", "记得订阅",
        "點讚訂閱", "点赞订阅", "一鍵三連", "一键三连",
        // 日语幻听
        "ありがとうございました", "ご視聴ありがとう",
    ];
    
    for keyword in hallucination_keywords {
        if result.contains(keyword) {
            log::warn!("Detected hallucination keyword '{}', filtering result", keyword);
            // 移除包含幻听关键词的部分
            if let Some(pos) = result.find(keyword) {
                result.truncate(pos);
            }
        }
    }
    
    // 再次检查是否为空
    let result = result.trim().to_string();
    if result.is_empty() {
        return String::new();
    }
    
    log::info!("Transcription result: {}", result);
    result
}

/// 注入文本到光标位置（前端调用）
#[tauri::command]
pub async fn inject_text(text: String) -> Result<(), String> {
    log::info!("inject_text called with: {}", text);
    
    if text.is_empty() {
        return Ok(());
    }
    
    // 使用 osascript 方式注入（在独立进程中运行，避免主线程问题）
    inject_text_via_osascript(&text)
}

/// 替换模式注入：先删除之前输出的内容，再输入新内容
#[tauri::command]
pub async fn inject_text_replace(text: String, is_final: bool) -> Result<(), String> {
    log::info!("inject_text_replace called: text_len={}, is_final={}", text.chars().count(), is_final);
    
    if text.is_empty() {
        return Ok(());
    }
    
    // 获取之前输出的字符数
    let prev_count = {
        let guard = INJECTED_CHAR_COUNT.lock().unwrap();
        *guard
    };
    
    // 如果之前有输出，先删除
    if prev_count > 0 {
        delete_chars_via_osascript(prev_count)?;
    }
    
    // 输入新文本
    inject_text_via_osascript(&text)?;
    
    // 更新已输出字符数
    {
        let mut guard = INJECTED_CHAR_COUNT.lock().unwrap();
        if is_final {
            // 最终结果后重置
            *guard = 0;
        } else {
            *guard = text.chars().count();
        }
    }
    
    Ok(())
}

/// 重置注入状态（开始新录音时调用）
#[tauri::command]
pub fn reset_injection_state() {
    log::info!("Resetting injection state");
    let mut guard = INJECTED_CHAR_COUNT.lock().unwrap();
    *guard = 0;
}

/// 使用 osascript 删除指定数量的字符（通过退格键）
fn delete_chars_via_osascript(count: usize) -> Result<(), String> {
    use std::process::Command;
    
    log::info!("Deleting {} chars via osascript", count);
    
    // 每次最多删除 50 个字符，防止脚本太长
    let mut remaining = count;
    while remaining > 0 {
        let batch = remaining.min(50);
        let script = format!(
            r#"tell application "System Events" to key code 51 using {{}} {}"#,
            (0..batch).map(|_| "& key code 51").collect::<Vec<_>>().join(" ")
        );
        // 简化：直接发送多次退格
        let script = format!(
            r#"tell application "System Events"
    repeat {} times
        key code 51
    end repeat
end tell"#,
            batch
        );
        
        let result = Command::new("osascript")
            .args(["-e", &script])
            .output();
        
        match result {
            Ok(output) => {
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    log::error!("osascript delete failed: {}", stderr);
                    return Err(format!("osascript delete failed: {}", stderr));
                }
            }
            Err(e) => {
                log::error!("Failed to run osascript for delete: {}", e);
                return Err(format!("Failed to run osascript: {}", e));
            }
        }
        
        remaining -= batch;
    }
    
    // 等待删除完成
    std::thread::sleep(std::time::Duration::from_millis(50));
    
    Ok(())
}

/// 使用 osascript 注入文本到光标位置（macOS）
/// 这种方式在独立进程中运行，不会有线程问题
fn inject_text_via_osascript(text: &str) -> Result<(), String> {
    use arboard::Clipboard;
    use std::process::Command;
    
    log::info!("Injecting text via osascript: {}", text);
    
    // 1. 保存原剪贴板内容
    let original_content = Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok());
    
    // 2. 设置要注入的文本到剪贴板
    let mut clipboard = Clipboard::new()
        .map_err(|e| format!("Failed to access clipboard: {}", e))?;
    
    clipboard.set_text(text)
        .map_err(|e| format!("Failed to set clipboard: {}", e))?;
    
    // 3. 使用 osascript 模拟 Cmd+V 粘贴
    // 等待剪贴板更新
    std::thread::sleep(std::time::Duration::from_millis(100));
    
    let result = Command::new("osascript")
        .args([
            "-e",
            r#"tell application "System Events" to keystroke "v" using command down"#,
        ])
        .output();
    
    match result {
        Ok(output) => {
            if output.status.success() {
                log::info!("Text injected successfully via osascript");
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                log::error!("osascript failed: {}", stderr);
                return Err(format!("osascript failed: {}", stderr));
            }
        }
        Err(e) => {
            log::error!("Failed to run osascript: {}", e);
            return Err(format!("Failed to run osascript: {}", e));
        }
    }
    
    // 4. 恢复原剪贴板内容（延迟后在后台执行）
    if let Some(original) = original_content {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Ok(mut cb) = Clipboard::new() {
                let _ = cb.set_text(&original);
                log::info!("Original clipboard restored");
            }
        });
    }
    
    Ok(())
}

/// 停止音频采集
fn stop_audio_capture() -> Result<(), String> {
    log::info!("Stopping audio capture...");
    
    IS_RECORDING.store(false, Ordering::SeqCst);
    
    // 等待线程结束
    let handle = {
        let mut guard = EVENT_THREAD.lock().unwrap();
        guard.take()
    };
    
    if let Some(h) = handle {
        // 给线程一点时间停止
        std::thread::sleep(std::time::Duration::from_millis(100));
        // 不阻塞等待，让线程自己结束
        let _ = h.join();
    }
    
    log::info!("Audio capture stopped");
    Ok(())
}

/// 更新音量
pub fn update_audio_level(level: f32) {
    CURRENT_LEVEL.store(level.to_bits(), Ordering::SeqCst);
}

/// 获取当前配置
#[tauri::command]
pub async fn get_config() -> Result<AppConfig, String> {
    Ok(AppConfig::default())
}

/// 保存配置
#[tauri::command]
pub async fn save_config(_config: AppConfig) -> Result<(), String> {
    Ok(())
}

/// 测试事件发送
#[tauri::command]
pub async fn test_event(app: AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    
    log::info!("test_event called");
    
    // 尝试方式1：发送到所有窗口
    match app.emit_to(
        tauri::EventTarget::any(),
        "transcript_update", 
        serde_json::json!({
            "text": "这是一个测试消息",
            "is_final": true,
        })
    ) {
        Ok(_) => {
            log::info!("Test event emitted successfully to all");
            Ok(())
        }
        Err(e) => {
            log::error!("Test event failed: {:?}", e);
            Err(format!("Event failed: {:?}", e))
        }
    }
}

/// 获取转写结果（轮询方式）
#[tauri::command]
pub async fn get_transcript() -> Result<Option<String>, String> {
    let result = {
        let mut guard = TRANSCRIPT_RESULT.lock().unwrap();
        guard.take() // 取出并清空
    };
    Ok(result)
}

/// 获取部分转写结果（轮询方式）
#[tauri::command]
pub async fn get_partial_transcript() -> Result<Option<String>, String> {
    let result = {
        let mut guard = PARTIAL_RESULT.lock().unwrap();
        guard.take() // 取出并清空
    };
    Ok(result)
}

/// 获取录音状态
#[tauri::command]
pub async fn get_recording_state(_state: State<'_, AppState>) -> Result<String, String> {
    let is_recording = IS_RECORDING.load(Ordering::SeqCst);
    let state_str = if is_recording { "recording" } else { "idle" };
    Ok(state_str.to_string())
}

/// 获取当前音量
#[tauri::command]
pub async fn get_audio_level() -> Result<f32, String> {
    let bits = CURRENT_LEVEL.load(Ordering::SeqCst);
    Ok(f32::from_bits(bits))
}

/// 列出音频设备
#[tauri::command]
pub async fn list_audio_devices() -> Result<Vec<AudioDevice>, String> {
    AudioCore::list_devices().map_err(|e| e.to_string())
}

/// 检查权限状态
#[tauri::command]
pub async fn check_permissions() -> Result<PermissionCheckResult, String> {
    let status = crate::super_injector::SuperInjector::check_permissions();
    Ok(PermissionCheckResult {
        accessibility: match status {
            PermissionStatus::Granted => "Granted".to_string(),
            PermissionStatus::Denied => "Denied".to_string(),
            PermissionStatus::Unknown => "Unknown".to_string(),
        },
    })
}

/// 打开辅助功能设置
#[tauri::command]
pub async fn open_accessibility_settings() -> Result<(), String> {
    crate::super_injector::SuperInjector::open_permission_settings()
        .map_err(|e| e.to_string())
}

/// 切换 ASR 引擎
#[tauri::command]
pub async fn switch_asr_engine() -> Result<(), String> {
    log::info!("switch_asr_engine called");
    Ok(())
}

/// 权限检查结果
#[derive(serde::Serialize)]
pub struct PermissionCheckResult {
    pub accessibility: String,
}

/// 模型信息
#[derive(serde::Serialize)]
pub struct ModelInfo {
    pub name: String,
    pub display_name: String,
    pub size_mb: u32,
    pub downloaded: bool,
}

/// 获取模型存储路径
#[tauri::command]
pub async fn get_models_path() -> Result<String, String> {
    let model_manager = ModelManager::new();
    Ok(model_manager.models_dir().to_string_lossy().to_string())
}

/// 列出所有模型及状态
#[tauri::command]
pub async fn list_models() -> Result<Vec<ModelInfo>, String> {
    let model_manager = ModelManager::new();
    
    let models = vec![
        (WhisperModel::Tiny, "Tiny", 75),
        (WhisperModel::Base, "Base", 142),
        (WhisperModel::Small, "Small", 466),
        (WhisperModel::Medium, "Medium", 1500),
    ];
    
    let mut result = Vec::new();
    for (model, display_name, size_mb) in models {
        let path = model_manager.model_path(model.clone());
        result.push(ModelInfo {
            name: format!("{:?}", model).to_lowercase(),
            display_name: display_name.to_string(),
            size_mb,
            downloaded: path.exists(),
        });
    }
    
    Ok(result)
}

/// 下载模型（使用 curl 命令同步下载）
#[tauri::command]
pub async fn download_model(app: AppHandle, model_name: String) -> Result<(), String> {
    log::info!("Downloading model: {}", model_name);
    
    let model = match model_name.as_str() {
        "tiny" => WhisperModel::Tiny,
        "base" => WhisperModel::Base,
        "small" => WhisperModel::Small,
        "medium" => WhisperModel::Medium,
        _ => return Err(format!("Unknown model: {}", model_name)),
    };
    
    let model_manager = ModelManager::new();
    let model_path = model_manager.model_path(model.clone());
    let url = model.url();
    
    // 确保目录存在
    if let Some(parent) = model_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    
    // 在后台线程下载
    let model_name_clone = model_name.clone();
    std::thread::spawn(move || {
        // 发送开始事件
        let _ = app.emit("download_progress", serde_json::json!({
            "model": model_name_clone,
            "status": "downloading",
            "progress": 0,
        }));
        
        // 使用 curl 下载（同步）
        let output = std::process::Command::new("curl")
            .args(["-L", "-o", model_path.to_str().unwrap(), &url])
            .output();
        
        match output {
            Ok(result) if result.status.success() => {
                log::info!("Model {} downloaded successfully", model_name_clone);
                let _ = app.emit("download_progress", serde_json::json!({
                    "model": model_name_clone,
                    "status": "completed",
                    "progress": 100,
                }));
            }
            Ok(result) => {
                log::error!("Download failed: {:?}", String::from_utf8_lossy(&result.stderr));
                let _ = app.emit("download_progress", serde_json::json!({
                    "model": model_name_clone,
                    "status": "error",
                    "error": String::from_utf8_lossy(&result.stderr).to_string(),
                }));
            }
            Err(e) => {
                log::error!("Failed to run curl: {:?}", e);
                let _ = app.emit("download_progress", serde_json::json!({
                    "model": model_name_clone,
                    "status": "error",
                    "error": format!("{:?}", e),
                }));
            }
        }
    });
    
    Ok(())
}
