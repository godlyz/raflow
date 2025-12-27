//! AudioCore SDK - 音频采集与处理模块
//!
//! 负责音频采集、降噪、VAD 检测、重采样
//!
//! # 处理流程
//! ```text
//! 麦克风 → cpal 采集 → RingBuffer → 降噪(48kHz) → VAD检测 → 重采样(16kHz) → 输出
//! ```
//!
//! # 主要组件
//! - `AudioCapture` - 音频采集（cpal）
//! - `AudioProcessor` - 降噪处理（nnnoiseless）
//! - `VoiceDetector` - VAD 检测
//! - `AudioResampler` - 自适应重采样（rubato）

mod capture;
mod processor;
mod vad;
mod resampler;
mod buffer;

#[cfg(test)]
mod tests;

pub use capture::AudioCapture;
pub use processor::AudioProcessor;
pub use vad::{VoiceDetector, VadState};
pub use resampler::{AudioResampler, ResampleQuality};
pub use buffer::RingBuffer;

use tokio::sync::mpsc;
use thiserror::Error;
use std::sync::Arc;
use std::thread;

/// 音频核心错误类型
#[derive(Error, Debug)]
pub enum AudioError {
    #[error("设备错误: {0}")]
    DeviceError(String),
    
    #[error("采集错误: {0}")]
    CaptureError(String),
    
    #[error("处理错误: {0}")]
    ProcessingError(String),
    
    #[error("VAD 错误: {0}")]
    VadError(String),
    
    #[error("重采样错误: {0}")]
    ResampleError(String),
}

/// 音频设备信息
#[derive(Debug, Clone, serde::Serialize)]
pub struct AudioDevice {
    /// 设备唯一标识
    pub id: String,
    /// 设备名称
    pub name: String,
    /// 支持的采样率
    pub sample_rates: Vec<u32>,
    /// 支持的通道数
    pub channels: Vec<u16>,
    /// 是否为默认设备
    pub is_default: bool,
}

/// AudioCore SDK 配置
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AudioCoreConfig {
    /// 指定输入设备 ID，None 为默认设备
    pub input_device: Option<String>,
    /// 目标采样率（默认 16000）
    pub target_sample_rate: u32,
    /// 启用降噪（默认 true）
    pub enable_denoise: bool,
    /// 启用 VAD（默认 true）
    pub enable_vad: bool,
    /// VAD 触发阈值（0.0 - 1.0，默认 0.5）
    pub vad_threshold: f32,
    /// 静音结束时长（毫秒，默认 2000）
    pub silence_duration_ms: u64,
    /// 缓冲区大小（块数，默认 200）
    pub buffer_capacity: usize,
}

impl Default for AudioCoreConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            target_sample_rate: 16000,
            enable_denoise: true,
            enable_vad: true,
            vad_threshold: 0.5,
            silence_duration_ms: 2000,
            buffer_capacity: 200,
        }
    }
}

/// 音频事件
#[derive(Debug, Clone)]
pub enum AudioEvent {
    /// VAD 检测到语音开始
    VoiceStart,
    /// VAD 检测到静音超时
    VoiceEnd,
    /// PCM 16kHz i16 音频数据
    AudioData(Vec<i16>),
    /// 音量等级（0.0 - 1.0）
    Level(f32),
    /// 错误事件
    Error(String),
}

/// 音频核心 SDK
pub struct AudioCore {
    config: AudioCoreConfig,
    event_tx: mpsc::Sender<AudioEvent>,
    capture: Option<AudioCapture>,
    buffer: Arc<RingBuffer>,
    consumer_handle: Option<thread::JoinHandle<()>>,
    stop_flag: Arc<std::sync::atomic::AtomicBool>,
    is_running: bool,
}

impl AudioCore {
    /// 创建新的 AudioCore 实例
    pub fn new(
        config: AudioCoreConfig,
        event_tx: mpsc::Sender<AudioEvent>,
    ) -> Result<Self, AudioError> {
        let buffer = Arc::new(RingBuffer::new(config.buffer_capacity, 2048));
        
        Ok(Self {
            config,
            event_tx,
            capture: None,
            buffer,
            consumer_handle: None,
            stop_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            is_running: false,
        })
    }

    /// 启动音频处理管道
    pub fn start(&mut self) -> Result<(), AudioError> {
        if self.is_running {
            return Ok(());
        }

        log::info!("AudioCore starting with config: {:?}", self.config);

        // 重置停止标志
        self.stop_flag.store(false, std::sync::atomic::Ordering::SeqCst);

        // 创建并启动采集器
        let mut capture = AudioCapture::new(self.config.clone())?;
        let sample_rate = capture.start(self.buffer.clone())?;

        log::info!("Capture started at {} Hz", sample_rate);

        // 启动消费者线程
        let buffer = self.buffer.clone();
        let event_tx = self.event_tx.clone();
        let config = self.config.clone();
        let stop_flag = self.stop_flag.clone();

        let handle = thread::spawn(move || {
            Self::consumer_loop(buffer, event_tx, config, sample_rate, stop_flag);
        });

        self.capture = Some(capture);
        self.consumer_handle = Some(handle);
        self.is_running = true;

        log::info!("AudioCore started successfully");
        Ok(())
    }

    /// 消费者循环：从缓冲区读取数据 → 降噪 → VAD → 重采样 → 发送事件
    fn consumer_loop(
        buffer: Arc<RingBuffer>,
        event_tx: mpsc::Sender<AudioEvent>,
        config: AudioCoreConfig,
        input_sample_rate: u32,
        stop_flag: Arc<std::sync::atomic::AtomicBool>,
    ) {
        log::info!("Consumer loop started");

        // 初始化处理组件
        let mut processor = AudioProcessor::new();
        processor.set_enabled(config.enable_denoise);

        let mut vad = VoiceDetector::new(config.vad_threshold, config.silence_duration_ms)
            .expect("Failed to create VAD");

        // 需要先重采样到 48kHz（RNNoise 要求），再到 16kHz
        let need_resample_to_48k = input_sample_rate != 48000;
        let mut resampler_to_48k = if need_resample_to_48k {
            AudioResampler::new(input_sample_rate, 48000, 1024, ResampleQuality::Medium).ok()
        } else {
            None
        };

        let mut resampler_to_16k = AudioResampler::new(48000, config.target_sample_rate, 480, ResampleQuality::Medium)
            .expect("Failed to create resampler");

        let mut prev_vad_state = VadState::Silent;
        let mut accumulated_48k = Vec::new();
        let mut frame_count: u64 = 0;

        // 主循环
        while !stop_flag.load(std::sync::atomic::Ordering::SeqCst) {
            // 从缓冲区弹出数据
            if let Some(raw_data) = buffer.pop() {
                frame_count += 1;
                
                // 计算音量
                let level = AudioProcessor::calculate_level(&raw_data);
                
                // 每 100 帧打印一次日志
                if frame_count % 100 == 0 {
                    log::info!("Frame {}: level={:.4}, buffer_len={}", frame_count, level, buffer.len());
                }
                
                let _ = event_tx.blocking_send(AudioEvent::Level(level));

                // 重采样到 48kHz（如果需要）
                let data_48k = if let Some(ref mut resampler) = resampler_to_48k {
                    match resampler.process(&raw_data) {
                        Ok(data) => data,
                        Err(e) => {
                            log::error!("Resample to 48k error: {}", e);
                            continue;
                        }
                    }
                } else {
                    raw_data
                };

                accumulated_48k.extend(data_48k);

                // 处理完整的帧（480 samples @ 48kHz = 10ms）
                while accumulated_48k.len() >= 480 {
                    let frame: Vec<f32> = accumulated_48k.drain(..480).collect();

                    // 降噪处理
                    let (denoised, vad_probs) = match processor.process(&frame) {
                        Ok(result) => result,
                        Err(e) => {
                            log::error!("Denoise error: {}", e);
                            continue;
                        }
                    };

                    // VAD 检测
                    if config.enable_vad && !vad_probs.is_empty() {
                        let avg_vad = vad_probs.iter().sum::<f32>() / vad_probs.len() as f32;
                        let energy = AudioProcessor::calculate_rms(&denoised);
                        let vad_state = vad.process(avg_vad, energy);

                        // 调试日志
                        if frame_count % 100 == 0 {
                            log::info!("VAD: prob={:.2}, energy={:.4}, state={:?}", avg_vad, energy, vad_state);
                        }

                        // 检测状态变化
                        if vad_state != prev_vad_state {
                            log::info!("VAD state change: {:?} -> {:?}", prev_vad_state, vad_state);
                            match vad_state {
                                VadState::Speaking => {
                                    let _ = event_tx.blocking_send(AudioEvent::VoiceStart);
                                }
                                VadState::Silent => {
                                    let _ = event_tx.blocking_send(AudioEvent::VoiceEnd);
                                }
                            }
                            prev_vad_state = vad_state;
                        }
                    }

                    // 重采样到 16kHz
                    let data_16k = match resampler_to_16k.process(&denoised) {
                        Ok(data) => data,
                        Err(e) => {
                            log::error!("Resample to 16k error: {}", e);
                            continue;
                        }
                    };

                    if !data_16k.is_empty() {
                        // 量化并发送
                        let i16_data = AudioResampler::quantize_to_i16(&data_16k);
                        let _ = event_tx.blocking_send(AudioEvent::AudioData(i16_data));
                    }
                }

                // 回收缓冲区
                // buffer.recycle(raw_data); // 数据已被 drain
            } else {
                // 缓冲区为空，短暂休眠
                thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        log::info!("Consumer loop stopped");
    }

    /// 停止音频处理管道
    pub fn stop(&mut self) -> Result<(), AudioError> {
        if !self.is_running {
            return Ok(());
        }

        log::info!("AudioCore stopping...");

        // 设置停止标志
        self.stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);

        // 停止采集
        if let Some(ref mut capture) = self.capture {
            capture.stop()?;
        }

        // 等待消费者线程结束
        if let Some(handle) = self.consumer_handle.take() {
            let _ = handle.join();
        }

        // 清空缓冲区
        self.buffer.clear();

        self.capture = None;
        self.is_running = false;

        log::info!("AudioCore stopped");
        Ok(())
    }

    /// 列出可用的音频输入设备
    pub fn list_devices() -> Result<Vec<AudioDevice>, AudioError> {
        AudioCapture::list_devices()
    }

    /// 获取当前配置
    pub fn config(&self) -> &AudioCoreConfig {
        &self.config
    }

    /// 检查是否正在运行
    pub fn is_running(&self) -> bool {
        self.is_running
    }
}

impl Drop for AudioCore {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
