//! ElevenLabs 云端转写提供者
//!
//! 基于 WebSocket 的实时流式转写

use super::{ASRError, EngineType, EngineStatus, TranscriptionEvent, TranscriptionProvider};
use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_tungstenite::{
    connect_async, 
    tungstenite::{Message, protocol::CloseFrame, protocol::frame::coding::CloseCode},
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::Mutex;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

const ELEVENLABS_WS_URL: &str = "wss://api.elevenlabs.io/v1/speech-to-text/websocket";

/// WebSocket 连接状态
struct WsConnection {
    writer: futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>
        >,
        Message
    >,
    is_connected: bool,
}

/// ElevenLabs 转写提供者
pub struct ElevenLabsProvider {
    api_key: String,
    model_id: String,
    language: String,
    status: EngineStatus,
    event_tx: mpsc::Sender<TranscriptionEvent>,
    connection: Option<Arc<Mutex<WsConnection>>>,
    reader_handle: Option<tokio::task::JoinHandle<()>>,
}

impl ElevenLabsProvider {
    /// 创建新的 ElevenLabs 提供者
    pub fn new(
        api_key: String,
        model_id: String,
        language: String,
        event_tx: mpsc::Sender<TranscriptionEvent>,
    ) -> Self {
        Self {
            api_key,
            model_id,
            language,
            status: EngineStatus::Idle,
            event_tx,
            connection: None,
            reader_handle: None,
        }
    }

    /// 构建 WebSocket URL
    fn build_ws_url(&self) -> String {
        format!(
            "{}?model_id={}&language={}",
            ELEVENLABS_WS_URL,
            self.model_id,
            self.language
        )
    }

    /// 解析转写响应
    fn parse_response(text: &str) -> Option<TranscriptionEvent> {
        // ElevenLabs 返回 JSON 格式
        // {"type": "transcript", "text": "...", "is_final": true/false}
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        
        let msg_type = json.get("type")?.as_str()?;
        
        match msg_type {
            "transcript" => {
                let text = json.get("text")?.as_str()?.to_string();
                let is_final = json.get("is_final").and_then(|v| v.as_bool()).unwrap_or(false);
                
                if is_final {
                    Some(TranscriptionEvent::Final {
                        text,
                        confidence: json.get("confidence").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    })
                } else {
                    Some(TranscriptionEvent::Partial {
                        text,
                        timestamp_ms: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as u64,
                    })
                }
            }
            "session_started" => {
                Some(TranscriptionEvent::SessionStarted {
                    session_id: json.get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                })
            }
            "error" => {
                Some(TranscriptionEvent::Error {
                    message: json.get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Unknown error")
                        .to_string(),
                })
            }
            _ => None,
        }
    }
}

#[async_trait]
impl TranscriptionProvider for ElevenLabsProvider {
    fn engine_type(&self) -> EngineType {
        EngineType::ElevenLabs
    }

    fn status(&self) -> EngineStatus {
        self.status
    }

    fn is_available(&self) -> bool {
        !self.api_key.is_empty()
    }

    async fn start(&mut self) -> Result<(), ASRError> {
        if self.api_key.is_empty() {
            return Err(ASRError::AuthError("API Key 为空".to_string()));
        }

        self.status = EngineStatus::Connecting;
        log::info!("ElevenLabsProvider connecting...");

        // 构建请求
        let url = self.build_ws_url();
        let request = http::Request::builder()
            .uri(&url)
            .header("xi-api-key", &self.api_key)
            .header("Content-Type", "application/json")
            .body(())
            .map_err(|e| ASRError::ConnectionError(e.to_string()))?;

        // 连接 WebSocket
        let (ws_stream, _response) = connect_async(request)
            .await
            .map_err(|e| {
                self.status = EngineStatus::Error;
                ASRError::ConnectionError(format!("WebSocket 连接失败: {}", e))
            })?;

        let (writer, mut reader) = ws_stream.split();

        // 创建连接对象
        let connection = Arc::new(Mutex::new(WsConnection {
            writer,
            is_connected: true,
        }));
        self.connection = Some(connection.clone());

        // 启动读取任务
        let event_tx = self.event_tx.clone();
        let conn_for_reader = connection.clone();
        
        self.reader_handle = Some(tokio::spawn(async move {
            while let Some(msg) = reader.next().await {
                match msg {
                    Ok(Message::Text(text)) => {
                        if let Some(event) = Self::parse_response(&text) {
                            if event_tx.send(event).await.is_err() {
                                log::warn!("Event channel closed");
                                break;
                            }
                        }
                    }
                    Ok(Message::Close(_)) => {
                        log::info!("WebSocket closed by server");
                        conn_for_reader.lock().await.is_connected = false;
                        break;
                    }
                    Err(e) => {
                        log::error!("WebSocket read error: {}", e);
                        let _ = event_tx.send(TranscriptionEvent::Error {
                            message: e.to_string(),
                        }).await;
                        break;
                    }
                    _ => {}
                }
            }
            log::debug!("Reader task ended");
        }));

        self.status = EngineStatus::Connected;
        log::info!("ElevenLabsProvider connected");

        // 发送会话开始事件
        let _ = self.event_tx.send(TranscriptionEvent::SessionStarted {
            session_id: "elevenlabs".to_string(),
        }).await;

        Ok(())
    }

    async fn push_audio(&mut self, data: &[i16]) -> Result<(), ASRError> {
        let connection = self.connection.as_ref()
            .ok_or_else(|| ASRError::EngineError("未连接".to_string()))?;

        let mut conn = connection.lock().await;
        if !conn.is_connected {
            return Err(ASRError::EngineError("连接已断开".to_string()));
        }

        self.status = EngineStatus::Transcribing;

        // 转换为字节并 Base64 编码
        let bytes: Vec<u8> = data.iter()
            .flat_map(|&sample| sample.to_le_bytes())
            .collect();
        let encoded = BASE64.encode(&bytes);

        // 构建消息
        let msg = serde_json::json!({
            "type": "audio",
            "audio": encoded,
            "sample_rate": 16000,
            "encoding": "pcm_s16le"
        });

        // 发送
        conn.writer.send(Message::Text(msg.to_string()))
            .await
            .map_err(|e| ASRError::TranscriptionError(format!("发送失败: {}", e)))?;

        Ok(())
    }

    async fn end_session(&mut self) -> Result<(), ASRError> {
        if let Some(ref connection) = self.connection {
            let mut conn = connection.lock().await;
            if conn.is_connected {
                // 发送结束信号
                let msg = serde_json::json!({
                    "type": "end_of_audio"
                });
                let _ = conn.writer.send(Message::Text(msg.to_string())).await;
            }
        }
        self.status = EngineStatus::Connected;
        Ok(())
    }

    async fn stop(&mut self) -> Result<(), ASRError> {
        // 关闭 WebSocket
        if let Some(ref connection) = self.connection {
            let mut conn = connection.lock().await;
            if conn.is_connected {
                let _ = conn.writer.send(Message::Close(Some(CloseFrame {
                    code: CloseCode::Normal,
                    reason: "Client closing".into(),
                }))).await;
                conn.is_connected = false;
            }
        }

        // 取消读取任务
        if let Some(handle) = self.reader_handle.take() {
            handle.abort();
        }

        self.connection = None;
        self.status = EngineStatus::Idle;
        log::info!("ElevenLabsProvider stopped");
        Ok(())
    }
}

impl Drop for ElevenLabsProvider {
    fn drop(&mut self) {
        if let Some(handle) = self.reader_handle.take() {
            handle.abort();
        }
    }
}
