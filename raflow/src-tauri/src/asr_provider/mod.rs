//! ASRProvider SDK - 转写引擎模块
//!
//! 统一转写接口，支持多后端切换
//!
//! # 主要组件
//! - `TranscriptionProvider` - 转写提供者 Trait
//! - `ElevenLabsProvider` - 云端 ElevenLabs 实现
//! - `WhisperProvider` - 本地 Whisper 实现
//! - `ASREngine` - 引擎路由器
//! - `ModelManager` - 模型下载管理器

mod elevenlabs;
mod whisper;
mod engine;
mod models;

pub use elevenlabs::ElevenLabsProvider;
pub use whisper::WhisperProvider;
pub use engine::ASREngine;
pub use models::{ModelManager, WhisperModel, ModelError};

use async_trait::async_trait;
use tokio::sync::mpsc;
use thiserror::Error;

/// ASR 错误类型
#[derive(Error, Debug)]
pub enum ASRError {
    #[error("连接错误: {0}")]
    ConnectionError(String),
    
    #[error("认证错误: {0}")]
    AuthError(String),
    
    #[error("模型错误: {0}")]
    ModelError(String),
    
    #[error("转写错误: {0}")]
    TranscriptionError(String),
    
    #[error("引擎错误: {0}")]
    EngineError(String),
}

/// 转写事件
#[derive(Debug, Clone)]
pub enum TranscriptionEvent {
    /// 实时转写（部分结果）
    Partial {
        text: String,
        timestamp_ms: u64,
    },
    /// 最终转写（确认结果）
    Final {
        text: String,
        confidence: f32,
    },
    /// 会话开始
    SessionStarted {
        session_id: String,
    },
    /// 会话结束
    SessionEnded,
    /// 错误事件
    Error {
        message: String,
    },
}

/// 引擎类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EngineType {
    /// ElevenLabs 云端引擎
    ElevenLabs,
    /// Whisper 本地引擎
    Whisper,
}

/// 引擎状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineStatus {
    /// 空闲
    Idle,
    /// 连接中
    Connecting,
    /// 已连接
    Connected,
    /// 转写中
    Transcribing,
    /// 错误
    Error,
}

/// ASRProvider 配置
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ASRConfig {
    /// ElevenLabs API Key
    pub elevenlabs_api_key: Option<String>,
    /// ElevenLabs 模型 ID
    pub elevenlabs_model_id: String,
    /// Whisper 模型路径
    pub whisper_model_path: Option<String>,
    /// Whisper 模型大小
    pub whisper_model_size: WhisperModelSize,
    /// 首选引擎
    pub preferred_engine: EngineType,
    /// 启用自动切换
    pub auto_switch: bool,
    /// 转写语言
    pub language: String,
}

/// Whisper 模型大小
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WhisperModelSize {
    Tiny,
    Base,
    Small,
    Medium,
    Large,
}

impl Default for ASRConfig {
    fn default() -> Self {
        Self {
            elevenlabs_api_key: None,
            elevenlabs_model_id: "scribe_v1".to_string(),
            whisper_model_path: None,
            whisper_model_size: WhisperModelSize::Base,
            preferred_engine: EngineType::ElevenLabs,
            auto_switch: true,
            language: "zh".to_string(),
        }
    }
}

/// 转写提供者 Trait（策略模式）
#[async_trait]
pub trait TranscriptionProvider: Send + Sync {
    /// 获取引擎类型
    fn engine_type(&self) -> EngineType;
    
    /// 获取当前状态
    fn status(&self) -> EngineStatus;
    
    /// 检查是否可用
    fn is_available(&self) -> bool;
    
    /// 初始化/连接
    async fn start(&mut self) -> Result<(), ASRError>;
    
    /// 推送音频数据（PCM 16kHz i16）
    async fn push_audio(&mut self, data: &[i16]) -> Result<(), ASRError>;
    
    /// 结束当前会话
    async fn end_session(&mut self) -> Result<(), ASRError>;
    
    /// 停止并释放资源
    async fn stop(&mut self) -> Result<(), ASRError>;
}
