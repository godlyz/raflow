//! ASR 引擎路由器
//!
//! 管理多引擎切换和自动降级

use super::{ASRError, ASRConfig, EngineType, EngineStatus, TranscriptionEvent, TranscriptionProvider};
use super::{ElevenLabsProvider, WhisperProvider};
use tokio::sync::mpsc;
use std::time::{Duration, Instant};

/// 网络状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkStatus {
    Online,
    Offline,
    Unknown,
}

/// ASR 引擎（路由器）
pub struct ASREngine {
    config: ASRConfig,
    primary: Option<Box<dyn TranscriptionProvider>>,
    fallback: Option<Box<dyn TranscriptionProvider>>,
    current_engine: EngineType,
    event_tx: mpsc::Sender<TranscriptionEvent>,
    network_status: NetworkStatus,
    last_success: Option<Instant>,
    consecutive_failures: u32,
}

impl ASREngine {
    /// 创建新的 ASR 引擎
    pub fn new(config: ASRConfig, event_tx: mpsc::Sender<TranscriptionEvent>) -> Self {
        let current_engine = config.preferred_engine;
        Self {
            config,
            primary: None,
            fallback: None,
            current_engine,
            event_tx,
            network_status: NetworkStatus::Unknown,
            last_success: None,
            consecutive_failures: 0,
        }
    }

    /// 初始化引擎
    pub async fn init(&mut self) -> Result<(), ASRError> {
        // 初始化主引擎（ElevenLabs）
        if let Some(ref api_key) = self.config.elevenlabs_api_key {
            if !api_key.is_empty() {
                let provider = ElevenLabsProvider::new(
                    api_key.clone(),
                    self.config.elevenlabs_model_id.clone(),
                    self.config.language.clone(),
                    self.event_tx.clone(),
                );
                self.primary = Some(Box::new(provider));
                log::info!("ElevenLabs provider initialized");
            }
        }

        // 初始化备用引擎（Whisper）
        let model_path = self.config.whisper_model_path.as_ref().map(|p| p.clone().into());
        let provider = WhisperProvider::new(
            model_path,
            self.config.whisper_model_size,
            self.config.language.clone(),
            self.event_tx.clone(),
        );
        self.fallback = Some(Box::new(provider));
        log::info!("Whisper provider initialized");

        Ok(())
    }

    /// 启动当前引擎
    pub async fn start(&mut self) -> Result<(), ASRError> {
        // 优先启动首选引擎
        let engine = self.get_current_engine_mut();
        
        match engine {
            Ok(e) => {
                if let Err(err) = e.start().await {
                    log::warn!("Failed to start {:?}: {}", self.current_engine, err);
                    
                    // 尝试切换到备用引擎
                    if self.config.auto_switch {
                        return self.switch_to_fallback().await;
                    }
                    return Err(err);
                }
                self.network_status = NetworkStatus::Online;
                Ok(())
            }
            Err(e) => {
                // 当前引擎不可用，尝试备用
                if self.config.auto_switch {
                    self.switch_to_fallback().await
                } else {
                    Err(e)
                }
            }
        }
    }

    /// 推送音频数据
    pub async fn push_audio(&mut self, data: &[i16]) -> Result<(), ASRError> {
        let result = {
            let engine = self.get_current_engine_mut()?;
            engine.push_audio(data).await
        };

        match &result {
            Ok(_) => {
                self.last_success = Some(Instant::now());
                self.consecutive_failures = 0;
            }
            Err(e) => {
                self.consecutive_failures += 1;
                log::warn!(
                    "Push audio failed (attempt {}): {}",
                    self.consecutive_failures,
                    e
                );

                // 连续失败超过阈值，尝试切换
                if self.consecutive_failures >= 3 && self.config.auto_switch {
                    log::info!("Too many failures, switching engine...");
                    if self.switch_to_fallback().await.is_ok() {
                        // 重试
                        let engine = self.get_current_engine_mut()?;
                        return engine.push_audio(data).await;
                    }
                }
            }
        }

        result
    }

    /// 结束当前会话
    pub async fn end_session(&mut self) -> Result<(), ASRError> {
        if let Ok(engine) = self.get_current_engine_mut() {
            engine.end_session().await?;
        }
        Ok(())
    }

    /// 停止引擎
    pub async fn stop(&mut self) -> Result<(), ASRError> {
        if let Some(ref mut primary) = self.primary {
            let _ = primary.stop().await;
        }
        if let Some(ref mut fallback) = self.fallback {
            let _ = fallback.stop().await;
        }
        self.consecutive_failures = 0;
        Ok(())
    }

    /// 切换到备用引擎
    pub async fn switch_to_fallback(&mut self) -> Result<(), ASRError> {
        let new_engine = match self.current_engine {
            EngineType::ElevenLabs => EngineType::Whisper,
            EngineType::Whisper => EngineType::ElevenLabs,
        };

        // 检查新引擎是否可用
        let engine_available = match new_engine {
            EngineType::ElevenLabs => self.primary.as_ref().map_or(false, |e| e.is_available()),
            EngineType::Whisper => self.fallback.as_ref().map_or(false, |_| true), // Whisper 总是可用（即使模型不存在也可以尝试）
        };

        if !engine_available {
            return Err(ASRError::EngineError(format!(
                "{:?} 引擎不可用",
                new_engine
            )));
        }

        // 停止当前引擎
        if let Ok(engine) = self.get_current_engine_mut() {
            let _ = engine.stop().await;
        }

        // 切换
        self.current_engine = new_engine;
        log::info!("Switching to {:?} engine", self.current_engine);

        // 启动新引擎
        let engine = self.get_current_engine_mut()?;
        engine.start().await?;

        // 更新网络状态
        if self.current_engine == EngineType::Whisper {
            self.network_status = NetworkStatus::Offline;
        }

        log::info!("Switched to {:?} engine successfully", self.current_engine);
        Ok(())
    }

    /// 尝试恢复到首选引擎
    pub async fn try_recover_primary(&mut self) -> Result<bool, ASRError> {
        if self.current_engine == self.config.preferred_engine {
            return Ok(false); // 已经是首选引擎
        }

        // 检查是否可以切回
        let can_recover = match self.config.preferred_engine {
            EngineType::ElevenLabs => {
                self.primary.as_ref().map_or(false, |e| e.is_available())
            }
            EngineType::Whisper => true,
        };

        if !can_recover {
            return Ok(false);
        }

        // 尝试切换
        self.switch_to_fallback().await?;
        Ok(true)
    }

    /// 获取当前引擎类型
    pub fn current_engine(&self) -> EngineType {
        self.current_engine
    }

    /// 获取网络状态
    pub fn network_status(&self) -> NetworkStatus {
        self.network_status
    }

    /// 获取当前引擎状态
    pub fn status(&self) -> EngineStatus {
        match self.current_engine {
            EngineType::ElevenLabs => {
                self.primary.as_ref().map_or(EngineStatus::Idle, |e| e.status())
            }
            EngineType::Whisper => {
                self.fallback.as_ref().map_or(EngineStatus::Idle, |e| e.status())
            }
        }
    }

    /// 获取当前引擎的可变引用
    fn get_current_engine_mut(&mut self) -> Result<&mut Box<dyn TranscriptionProvider>, ASRError> {
        match self.current_engine {
            EngineType::ElevenLabs => {
                self.primary.as_mut().ok_or_else(|| {
                    ASRError::EngineError("ElevenLabs 引擎未初始化".to_string())
                })
            }
            EngineType::Whisper => {
                self.fallback.as_mut().ok_or_else(|| {
                    ASRError::EngineError("Whisper 引擎未初始化".to_string())
                })
            }
        }
    }
}
