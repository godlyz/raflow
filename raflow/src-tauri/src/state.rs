//! RAFlow v3.0 - 全局状态管理
//!
//! 使用 Channel 模式实现无锁并发状态管理

use crate::audio_core::{AudioEvent, AudioCoreConfig};
use crate::asr_provider::{TranscriptionEvent, ASRConfig};
use crate::super_injector::InjectorConfig;

use tokio::sync::{mpsc, oneshot, watch};
use std::sync::Arc;

/// 录音状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingState {
    /// 空闲
    Idle,
    /// 正在录音
    Recording,
    /// 处理中（转写/注入）
    Processing,
}

/// 应用配置
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 音频核心配置
    pub audio: AudioCoreConfig,
    /// ASR 配置
    pub asr: ASRConfig,
    /// 注入器配置
    pub injector: InjectorConfig,
    /// 全局热键
    pub hotkey: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            audio: AudioCoreConfig::default(),
            asr: ASRConfig::default(),
            injector: InjectorConfig::default(),
            hotkey: "CmdOrCtrl+Shift+\\".to_string(),
        }
    }
}

/// 控制命令
pub enum ControlCommand {
    /// 开始录音
    Start {
        config: AppConfig,
        response: oneshot::Sender<Result<(), String>>,
    },
    /// 停止录音
    Stop {
        response: oneshot::Sender<Result<(), String>>,
    },
    /// 切换录音状态
    Toggle {
        config: AppConfig,
        response: oneshot::Sender<Result<(), String>>,
    },
}

/// 应用全局状态
pub struct AppState {
    /// 控制命令发送端
    pub control_tx: mpsc::Sender<ControlCommand>,
    /// 状态广播接收端
    pub state_rx: watch::Receiver<RecordingState>,
    /// 音频事件接收端
    pub audio_event_rx: Option<mpsc::Receiver<AudioEvent>>,
    /// 转写事件接收端
    pub transcription_event_rx: Option<mpsc::Receiver<TranscriptionEvent>>,
}

impl AppState {
    /// 创建新的 AppState
    pub fn new() -> (Self, AppStateHandle) {
        let (control_tx, control_rx) = mpsc::channel::<ControlCommand>(32);
        let (state_tx, state_rx) = watch::channel(RecordingState::Idle);

        let state = Self {
            control_tx: control_tx.clone(),
            state_rx,
            audio_event_rx: None,
            transcription_event_rx: None,
        };

        let handle = AppStateHandle {
            control_rx,
            state_tx,
        };

        (state, handle)
    }

    /// 开始录音
    pub async fn start_recording(&self, config: AppConfig) -> Result<(), String> {
        let (response_tx, response_rx) = oneshot::channel();
        
        self.control_tx
            .send(ControlCommand::Start {
                config,
                response: response_tx,
            })
            .await
            .map_err(|e| e.to_string())?;

        response_rx.await.map_err(|e| e.to_string())?
    }

    /// 停止录音
    pub async fn stop_recording(&self) -> Result<(), String> {
        let (response_tx, response_rx) = oneshot::channel();
        
        self.control_tx
            .send(ControlCommand::Stop {
                response: response_tx,
            })
            .await
            .map_err(|e| e.to_string())?;

        response_rx.await.map_err(|e| e.to_string())?
    }

    /// 切换录音状态
    pub async fn toggle_recording(&self, config: AppConfig) -> Result<(), String> {
        let (response_tx, response_rx) = oneshot::channel();
        
        self.control_tx
            .send(ControlCommand::Toggle {
                config,
                response: response_tx,
            })
            .await
            .map_err(|e| e.to_string())?;

        response_rx.await.map_err(|e| e.to_string())?
    }

    /// 获取当前状态
    pub fn get_state(&self) -> RecordingState {
        *self.state_rx.borrow()
    }
}

/// 状态处理句柄（用于控制任务）
pub struct AppStateHandle {
    pub control_rx: mpsc::Receiver<ControlCommand>,
    pub state_tx: watch::Sender<RecordingState>,
}
