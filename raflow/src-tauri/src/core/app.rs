//! RAFlow v3.0 - 核心控制器
//!
//! 协调音频、转写、注入模块的核心控制逻辑

use crate::audio_core::{AudioCore, AudioCoreConfig, AudioEvent};
use crate::asr_provider::{ASREngine, ASRConfig, TranscriptionEvent};
use crate::super_injector::{SuperInjector, InjectorConfig};
use crate::state::{AppConfig, RecordingState};

use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

/// 核心控制器
pub struct AppController {
    app: AppHandle,
    config: AppConfig,
    audio_core: Option<AudioCore>,
    asr_engine: Option<ASREngine>,
    injector: Option<SuperInjector>,
    is_running: bool,
}

impl AppController {
    /// 创建新的控制器
    pub fn new(app: AppHandle, config: AppConfig) -> Self {
        Self {
            app,
            config,
            audio_core: None,
            asr_engine: None,
            injector: None,
            is_running: false,
        }
    }

    /// 启动录音流程
    pub async fn start(&mut self) -> Result<(), String> {
        if self.is_running {
            return Ok(());
        }

        log::info!("AppController starting...");

        // 1. 创建事件通道
        let (audio_event_tx, mut audio_event_rx) = mpsc::channel::<AudioEvent>(100);
        let (transcription_event_tx, mut transcription_event_rx) = mpsc::channel::<TranscriptionEvent>(100);

        // 2. 初始化 AudioCore
        let mut audio_core = AudioCore::new(
            self.config.audio.clone(),
            audio_event_tx,
        ).map_err(|e| e.to_string())?;
        audio_core.start().map_err(|e| e.to_string())?;
        self.audio_core = Some(audio_core);

        // 3. 初始化 ASR Engine
        let mut asr_engine = ASREngine::new(
            self.config.asr.clone(),
            transcription_event_tx,
        );
        asr_engine.init().await.map_err(|e| e.to_string())?;
        asr_engine.start().await.map_err(|e| e.to_string())?;
        self.asr_engine = Some(asr_engine);

        // 4. 初始化 Injector
        let injector = SuperInjector::new(
            self.config.injector.clone(),
        ).map_err(|e| e.to_string())?;
        self.injector = Some(injector);

        self.is_running = true;

        // 5. 启动事件处理任务
        let app = self.app.clone();
        tokio::spawn(async move {
            Self::handle_events(app, audio_event_rx, transcription_event_rx).await;
        });

        log::info!("AppController started successfully");
        Ok(())
    }

    /// 停止录音流程
    pub async fn stop(&mut self) -> Result<(), String> {
        if !self.is_running {
            return Ok(());
        }

        log::info!("AppController stopping...");

        // 停止 AudioCore
        if let Some(ref mut audio_core) = self.audio_core {
            audio_core.stop().map_err(|e| e.to_string())?;
        }

        // 停止 ASR Engine
        if let Some(ref mut asr_engine) = self.asr_engine {
            asr_engine.stop().await.map_err(|e| e.to_string())?;
        }

        self.is_running = false;
        log::info!("AppController stopped");
        Ok(())
    }

    /// 处理事件
    async fn handle_events(
        app: AppHandle,
        mut audio_rx: mpsc::Receiver<AudioEvent>,
        mut transcription_rx: mpsc::Receiver<TranscriptionEvent>,
    ) {
        loop {
            tokio::select! {
                Some(audio_event) = audio_rx.recv() => {
                    match audio_event {
                        AudioEvent::Level(level) => {
                            // 发送音量到前端
                            let _ = app.emit("audio_level", level);
                        }
                        AudioEvent::VoiceStart => {
                            log::debug!("Voice started");
                        }
                        AudioEvent::VoiceEnd => {
                            log::debug!("Voice ended");
                        }
                        AudioEvent::AudioData(_data) => {
                            // TODO: 转发到 ASR Engine
                        }
                        AudioEvent::Error(msg) => {
                            log::error!("Audio error: {}", msg);
                        }
                    }
                }
                Some(transcription_event) = transcription_rx.recv() => {
                    match transcription_event {
                        TranscriptionEvent::Partial { text, .. } => {
                            let _ = app.emit("transcript_update", serde_json::json!({
                                "text": text,
                                "is_final": false,
                            }));
                        }
                        TranscriptionEvent::Final { text, confidence } => {
                            let _ = app.emit("transcript_update", serde_json::json!({
                                "text": text,
                                "is_final": true,
                                "confidence": confidence,
                            }));
                            // TODO: 触发注入
                        }
                        TranscriptionEvent::Error { message } => {
                            log::error!("Transcription error: {}", message);
                        }
                        _ => {}
                    }
                }
                else => break,
            }
        }
    }

    /// 检查是否正在运行
    pub fn is_running(&self) -> bool {
        self.is_running
    }
}
