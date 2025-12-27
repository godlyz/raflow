//! Whisper 本地转写提供者
//!
//! 使用 whisper-rs 进行本地 ASR

use super::{ASRError, EngineType, EngineStatus, TranscriptionEvent, TranscriptionProvider, WhisperModelSize};
use async_trait::async_trait;
use tokio::sync::mpsc;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use whisper_rs::{WhisperContext, WhisperContextParameters, FullParams, SamplingStrategy};

/// 音频缓冲区
struct AudioBuffer {
    samples: Vec<f32>,
    sample_rate: u32,
}

impl AudioBuffer {
    fn new() -> Self {
        Self {
            samples: Vec::with_capacity(16000 * 30),
            sample_rate: 16000,
        }
    }

    fn push(&mut self, data: &[i16]) {
        let floats: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
        self.samples.extend(floats);
    }

    fn clear(&mut self) {
        self.samples.clear();
    }

    fn duration_secs(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate as f32
    }

    fn take(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.samples)
    }
}

/// Whisper 转写提供者
pub struct WhisperProvider {
    model_path: Option<PathBuf>,
    model_size: WhisperModelSize,
    language: String,
    status: EngineStatus,
    event_tx: mpsc::Sender<TranscriptionEvent>,
    buffer: Arc<Mutex<AudioBuffer>>,
    min_duration_secs: f32,
    ctx: Option<Arc<WhisperContext>>,
}

impl WhisperProvider {
    /// 创建新的 Whisper 提供者
    pub fn new(
        model_path: Option<PathBuf>,
        model_size: WhisperModelSize,
        language: String,
        event_tx: mpsc::Sender<TranscriptionEvent>,
    ) -> Self {
        Self {
            model_path,
            model_size,
            language,
            status: EngineStatus::Idle,
            event_tx,
            buffer: Arc::new(Mutex::new(AudioBuffer::new())),
            min_duration_secs: 1.0,
            ctx: None,
        }
    }

    /// 获取模型文件名
    pub fn model_filename(size: WhisperModelSize) -> &'static str {
        match size {
            WhisperModelSize::Tiny => "ggml-tiny.bin",
            WhisperModelSize::Base => "ggml-base.bin",
            WhisperModelSize::Small => "ggml-small.bin",
            WhisperModelSize::Medium => "ggml-medium.bin",
            WhisperModelSize::Large => "ggml-large-v3.bin",
        }
    }

    /// 获取模型下载 URL
    pub fn model_url(size: WhisperModelSize) -> &'static str {
        match size {
            WhisperModelSize::Tiny => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
            WhisperModelSize::Base => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
            WhisperModelSize::Small => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
            WhisperModelSize::Medium => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin",
            WhisperModelSize::Large => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
        }
    }

    /// 获取模型大小（MB）
    pub fn model_size_mb(size: WhisperModelSize) -> u32 {
        match size {
            WhisperModelSize::Tiny => 75,
            WhisperModelSize::Base => 142,
            WhisperModelSize::Small => 466,
            WhisperModelSize::Medium => 1500,
            WhisperModelSize::Large => 2900,
        }
    }

    /// 检查模型是否存在
    pub fn model_exists(&self) -> bool {
        self.model_path.as_ref().map_or(false, |p| p.exists())
    }

    /// 执行推理
    async fn run_inference(&self, samples: Vec<f32>) -> Result<String, ASRError> {
        let ctx = self.ctx.as_ref()
            .ok_or_else(|| ASRError::ModelError("模型未加载".to_string()))?;
        let ctx = Arc::clone(ctx);
        let language = self.language.clone();

        // 在阻塞任务中运行推理（whisper-rs 是同步的）
        let result = tokio::task::spawn_blocking(move || {
            // 创建推理参数
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_language(Some(&language));
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            params.set_suppress_blank(true);
            params.set_single_segment(true);

            // 创建状态并运行推理
            let mut state = ctx.create_state()
                .map_err(|e| ASRError::TranscriptionError(format!("创建状态失败: {}", e)))?;

            state.full(params, &samples)
                .map_err(|e| ASRError::TranscriptionError(format!("推理失败: {}", e)))?;

            // 获取结果
            let num_segments = state.full_n_segments()
                .map_err(|e| ASRError::TranscriptionError(format!("获取段数失败: {}", e)))?;

            let mut text = String::new();
            for i in 0..num_segments {
                if let Ok(segment) = state.full_get_segment_text(i) {
                    text.push_str(&segment);
                }
            }

            Ok::<String, ASRError>(text.trim().to_string())
        })
        .await
        .map_err(|e| ASRError::TranscriptionError(format!("任务执行失败: {}", e)))??;

        Ok(result)
    }
}

#[async_trait]
impl TranscriptionProvider for WhisperProvider {
    fn engine_type(&self) -> EngineType {
        EngineType::Whisper
    }

    fn status(&self) -> EngineStatus {
        self.status
    }

    fn is_available(&self) -> bool {
        self.model_exists()
    }

    async fn start(&mut self) -> Result<(), ASRError> {
        if !self.model_exists() {
            log::warn!("Whisper 模型不存在: {:?}", self.model_path);
            return Err(ASRError::ModelError(format!(
                "模型文件不存在。请下载模型到: {:?}\n下载地址: {}",
                self.model_path,
                Self::model_url(self.model_size)
            )));
        }

        self.status = EngineStatus::Connecting;
        log::info!("WhisperProvider 加载模型: {:?}", self.model_size);

        let model_path = self.model_path.clone().unwrap();
        
        // 在阻塞任务中加载模型
        let ctx = tokio::task::spawn_blocking(move || {
            WhisperContext::new_with_params(
                model_path.to_str().unwrap(),
                WhisperContextParameters::default(),
            )
        })
        .await
        .map_err(|e| ASRError::ModelError(format!("任务失败: {}", e)))?
        .map_err(|e| ASRError::ModelError(format!("加载模型失败: {}", e)))?;

        self.ctx = Some(Arc::new(ctx));
        self.buffer.lock().await.clear();

        self.status = EngineStatus::Connected;
        log::info!("WhisperProvider 就绪 (模型: {:?})", self.model_size);

        let _ = self.event_tx.send(TranscriptionEvent::SessionStarted {
            session_id: format!("whisper-{:?}", self.model_size),
        }).await;

        Ok(())
    }

    async fn push_audio(&mut self, data: &[i16]) -> Result<(), ASRError> {
        if self.status != EngineStatus::Connected && self.status != EngineStatus::Transcribing {
            return Err(ASRError::EngineError("引擎未就绪".to_string()));
        }
        
        self.status = EngineStatus::Transcribing;

        // 累积音频
        let mut buffer = self.buffer.lock().await;
        buffer.push(data);

        // 检查是否达到最小推理时长
        if buffer.duration_secs() >= self.min_duration_secs {
            let samples = buffer.take();
            drop(buffer);

            // 执行推理
            match self.run_inference(samples).await {
                Ok(text) => {
                    if !text.is_empty() {
                        let _ = self.event_tx.send(TranscriptionEvent::Partial {
                            text,
                            timestamp_ms: std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64,
                        }).await;
                    }
                }
                Err(e) => {
                    log::warn!("Whisper 推理失败: {}", e);
                }
            }
        }

        Ok(())
    }

    async fn end_session(&mut self) -> Result<(), ASRError> {
        // 处理剩余音频
        let samples = {
            let mut buffer = self.buffer.lock().await;
            buffer.take()
        };

        if !samples.is_empty() && samples.len() >= 16000 / 4 { // 至少 0.25 秒
            match self.run_inference(samples).await {
                Ok(text) => {
                    if !text.is_empty() {
                        let _ = self.event_tx.send(TranscriptionEvent::Final {
                            text,
                            confidence: 1.0,
                        }).await;
                    }
                }
                Err(e) => {
                    log::warn!("Whisper 最终推理失败: {}", e);
                }
            }
        }

        let _ = self.event_tx.send(TranscriptionEvent::SessionEnded).await;
        self.status = EngineStatus::Connected;
        Ok(())
    }

    async fn stop(&mut self) -> Result<(), ASRError> {
        self.buffer.lock().await.clear();
        self.ctx = None;
        self.status = EngineStatus::Idle;
        log::info!("WhisperProvider 已停止");
        Ok(())
    }
}
