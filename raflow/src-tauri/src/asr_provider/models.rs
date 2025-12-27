//! 模型管理模块
//!
//! 管理 Whisper 模型的下载、缓存和加载

use std::path::PathBuf;
use tokio::io::AsyncWriteExt;
use futures_util::StreamExt;

/// 模型下载错误
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("网络错误: {0}")]
    NetworkError(String),
    #[error("IO 错误: {0}")]
    IoError(#[from] std::io::Error),
    #[error("模型不存在: {0}")]
    ModelNotFound(String),
}

/// Whisper 模型大小
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhisperModel {
    Tiny,
    Base,
    Small,
    Medium,
    Large,
}

impl WhisperModel {
    /// 获取模型文件名
    pub fn filename(&self) -> &'static str {
        match self {
            WhisperModel::Tiny => "ggml-tiny.bin",
            WhisperModel::Base => "ggml-base.bin",
            WhisperModel::Small => "ggml-small.bin",
            WhisperModel::Medium => "ggml-medium.bin",
            WhisperModel::Large => "ggml-large-v3.bin",
        }
    }

    /// 获取下载 URL
    pub fn url(&self) -> &'static str {
        match self {
            WhisperModel::Tiny => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
            WhisperModel::Base => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
            WhisperModel::Small => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
            WhisperModel::Medium => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin",
            WhisperModel::Large => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
        }
    }

    /// 获取预估大小 (MB)
    pub fn size_mb(&self) -> u32 {
        match self {
            WhisperModel::Tiny => 75,
            WhisperModel::Base => 142,
            WhisperModel::Small => 466,
            WhisperModel::Medium => 1500,
            WhisperModel::Large => 2900,
        }
    }
}

/// 模型管理器
pub struct ModelManager {
    models_dir: PathBuf,
}

impl ModelManager {
    /// 创建模型管理器
    pub fn new() -> Self {
        // 使用应用数据目录
        let models_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("raflow")
            .join("models");
        
        Self { models_dir }
    }

    /// 使用自定义目录创建
    pub fn with_dir(models_dir: PathBuf) -> Self {
        Self { models_dir }
    }

    /// 获取模型目录
    pub fn models_dir(&self) -> &PathBuf {
        &self.models_dir
    }

    /// 获取模型路径
    pub fn model_path(&self, model: WhisperModel) -> PathBuf {
        self.models_dir.join(model.filename())
    }

    /// 检查模型是否存在
    pub fn model_exists(&self, model: WhisperModel) -> bool {
        self.model_path(model).exists()
    }

    /// 获取已下载的模型列表
    pub fn list_models(&self) -> Vec<WhisperModel> {
        let mut models = Vec::new();
        for model in [
            WhisperModel::Tiny,
            WhisperModel::Base,
            WhisperModel::Small,
            WhisperModel::Medium,
            WhisperModel::Large,
        ] {
            if self.model_exists(model) {
                models.push(model);
            }
        }
        models
    }

    /// 下载模型（带进度回调）
    pub async fn download_model<F>(
        &self,
        model: WhisperModel,
        on_progress: F,
    ) -> Result<PathBuf, ModelError>
    where
        F: Fn(u64, u64) + Send + 'static,
    {
        // 确保目录存在
        tokio::fs::create_dir_all(&self.models_dir).await?;

        let model_path = self.model_path(model);
        let url = model.url();

        log::info!("Downloading model from: {}", url);

        // 创建 HTTP 客户端
        let client = reqwest::Client::new();
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|e| ModelError::NetworkError(e.to_string()))?;

        let total_size = response.content_length().unwrap_or(0);
        let mut downloaded: u64 = 0;

        // 创建临时文件
        let temp_path = model_path.with_extension("tmp");
        let mut file = tokio::fs::File::create(&temp_path).await?;

        // 流式下载
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| ModelError::NetworkError(e.to_string()))?;
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            on_progress(downloaded, total_size);
        }

        file.flush().await?;
        drop(file);

        // 重命名为最终文件
        tokio::fs::rename(&temp_path, &model_path).await?;

        log::info!("Model downloaded: {:?}", model_path);
        Ok(model_path)
    }

    /// 删除模型
    pub async fn delete_model(&self, model: WhisperModel) -> Result<(), ModelError> {
        let path = self.model_path(model);
        if path.exists() {
            tokio::fs::remove_file(&path).await?;
            log::info!("Model deleted: {:?}", path);
        }
        Ok(())
    }
}

impl Default for ModelManager {
    fn default() -> Self {
        Self::new()
    }
}
