//! VAD 检测模块
//!
//! 语音活动检测，支持多种后端：
//! - RNNoise：使用 nnnoiseless 自带 VAD（默认）
//! - Energy：基于能量的简单检测
//! - Silero：ONNX 模型（需要单独启用）

use super::AudioError;
use std::time::Instant;

/// VAD 状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadState {
    /// 静音
    Silent,
    /// 说话中
    Speaking,
}

/// VAD 后端类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadBackend {
    /// 基于 nnnoiseless VAD 概率（推荐）
    RNNoise,
    /// 简单能量检测
    Energy,
    /// 混合模式：RNNoise + 能量
    Hybrid,
}

impl Default for VadBackend {
    fn default() -> Self {
        VadBackend::RNNoise
    }
}

/// 语音活动检测器
pub struct VoiceDetector {
    backend: VadBackend,
    threshold: f32,
    energy_threshold: f32,
    state: VadState,
    silence_start: Option<Instant>,
    silence_timeout_ms: u64,
    
    // 状态平滑
    speech_frames: u32,
    silence_frames: u32,
    min_speech_frames: u32,
    min_silence_frames: u32,
    
    // 统计信息
    total_frames: u64,
    speech_ratio: f32,
}

impl VoiceDetector {
    /// 创建新的 VAD 检测器
    pub fn new(threshold: f32, silence_timeout_ms: u64) -> Result<Self, AudioError> {
        Ok(Self {
            backend: VadBackend::RNNoise,
            threshold: threshold.clamp(0.1, 0.9),
            energy_threshold: 0.01,
            state: VadState::Silent,
            silence_start: None,
            silence_timeout_ms,
            speech_frames: 0,
            silence_frames: 0,
            min_speech_frames: 3,
            min_silence_frames: 10,
            total_frames: 0,
            speech_ratio: 0.0,
        })
    }

    /// 创建混合模式 VAD
    pub fn with_hybrid(threshold: f32, energy_threshold: f32, silence_timeout_ms: u64) -> Result<Self, AudioError> {
        let mut vad = Self::new(threshold, silence_timeout_ms)?;
        vad.backend = VadBackend::Hybrid;
        vad.energy_threshold = energy_threshold;
        Ok(vad)
    }

    /// 处理音频帧，返回 VAD 状态
    pub fn process(&mut self, vad_prob: f32, energy: f32) -> VadState {
        self.total_frames += 1;
        
        let is_speech = match self.backend {
            VadBackend::RNNoise => {
                vad_prob >= self.threshold
            }
            VadBackend::Energy => {
                energy >= self.energy_threshold
            }
            VadBackend::Hybrid => {
                // 混合：RNNoise 概率高 OR (概率中等 AND 能量高)
                vad_prob >= self.threshold || 
                (vad_prob >= self.threshold * 0.7 && energy >= self.energy_threshold)
            }
        };

        // 更新帧计数
        if is_speech {
            self.speech_frames += 1;
            self.silence_frames = 0;
        } else {
            self.silence_frames += 1;
            self.speech_frames = 0;
        }

        // 更新语音比例统计
        if is_speech {
            self.speech_ratio = self.speech_ratio * 0.99 + 0.01;
        } else {
            self.speech_ratio = self.speech_ratio * 0.99;
        }

        // 状态转换逻辑
        match self.state {
            VadState::Silent => {
                if self.speech_frames >= self.min_speech_frames {
                    self.state = VadState::Speaking;
                    self.silence_start = None;
                    log::debug!("VAD: Silent -> Speaking (prob={:.2}, energy={:.4})", vad_prob, energy);
                }
            }
            VadState::Speaking => {
                if self.silence_frames >= self.min_silence_frames {
                    if self.silence_start.is_none() {
                        self.silence_start = Some(Instant::now());
                    }

                    if let Some(start) = self.silence_start {
                        if start.elapsed().as_millis() as u64 >= self.silence_timeout_ms {
                            self.state = VadState::Silent;
                            self.silence_start = None;
                            log::debug!("VAD: Speaking -> Silent (timeout {}ms)", self.silence_timeout_ms);
                        }
                    }
                } else {
                    self.silence_start = None;
                }
            }
        }

        self.state
    }

    /// 获取当前状态
    pub fn state(&self) -> VadState {
        self.state
    }

    /// 检查是否正在说话
    pub fn is_speaking(&self) -> bool {
        self.state == VadState::Speaking
    }

    /// 重置状态
    pub fn reset(&mut self) {
        self.state = VadState::Silent;
        self.silence_start = None;
        self.speech_frames = 0;
        self.silence_frames = 0;
    }

    /// 设置阈值
    pub fn set_threshold(&mut self, threshold: f32) {
        self.threshold = threshold.clamp(0.1, 0.9);
    }

    /// 设置能量阈值
    pub fn set_energy_threshold(&mut self, threshold: f32) {
        self.energy_threshold = threshold.clamp(0.001, 0.1);
    }

    /// 设置静音超时
    pub fn set_silence_timeout(&mut self, timeout_ms: u64) {
        self.silence_timeout_ms = timeout_ms;
    }

    /// 获取静音持续时间
    pub fn silence_duration_ms(&self) -> u64 {
        self.silence_start
            .map(|start| start.elapsed().as_millis() as u64)
            .unwrap_or(0)
    }

    /// 获取当前后端类型
    pub fn backend(&self) -> VadBackend {
        self.backend
    }

    /// 获取语音比例
    pub fn speech_ratio(&self) -> f32 {
        self.speech_ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_transition() {
        let mut vad = VoiceDetector::new(0.5, 2000).unwrap();
        assert_eq!(vad.state(), VadState::Silent);

        // 模拟连续说话
        for _ in 0..5 {
            vad.process(0.8, 0.1);
        }
        assert_eq!(vad.state(), VadState::Speaking);

        // 模拟静音
        for _ in 0..15 {
            vad.process(0.1, 0.001);
        }
        // 还在等待超时
        assert_eq!(vad.state(), VadState::Speaking);
    }

    #[test]
    fn test_hybrid_mode() {
        let mut vad = VoiceDetector::with_hybrid(0.5, 0.01, 2000).unwrap();
        
        // 高概率触发
        assert_eq!(vad.process(0.8, 0.001), VadState::Silent); // 第1帧
        assert_eq!(vad.process(0.8, 0.001), VadState::Silent); // 第2帧
        assert_eq!(vad.process(0.8, 0.001), VadState::Speaking); // 第3帧触发
    }
}
