//! 音频处理模块
//!
//! 使用 nnnoiseless 进行实时降噪

use super::AudioError;
use nnnoiseless::DenoiseState;

/// 音频处理器（降噪）
pub struct AudioProcessor {
    denoiser: Box<DenoiseState<'static>>,
    enabled: bool,
    // nnnoiseless 要求 48kHz，每帧 480 samples (10ms)
    frame_size: usize,
    input_buffer: Vec<f32>,
    vad_history: Vec<f32>,
}

impl AudioProcessor {
    /// 创建新的音频处理器
    /// 注意：nnnoiseless 严格要求 48kHz 采样率
    pub fn new() -> Self {
        Self {
            denoiser: DenoiseState::new(),
            enabled: true,
            frame_size: 480, // 10ms @ 48kHz
            input_buffer: Vec::with_capacity(480),
            vad_history: Vec::with_capacity(10),
        }
    }

    /// 处理音频数据
    /// 输入：48kHz f32 单声道
    /// 返回：(降噪后的数据, VAD 概率列表)
    pub fn process(&mut self, input: &[f32]) -> Result<(Vec<f32>, Vec<f32>), AudioError> {
        if !self.enabled {
            return Ok((input.to_vec(), vec![0.0; input.len() / self.frame_size]));
        }

        // 累积输入数据
        self.input_buffer.extend_from_slice(input);

        let mut output = Vec::with_capacity(input.len());
        let mut vad_probs = Vec::new();

        // 按帧处理
        while self.input_buffer.len() >= self.frame_size {
            let frame: Vec<f32> = self.input_buffer.drain(..self.frame_size).collect();
            
            // 降噪处理
            let mut output_frame = vec![0.0f32; self.frame_size];
            let vad_prob = self.denoiser.process_frame(&mut output_frame, &frame);

            output.extend_from_slice(&output_frame);
            vad_probs.push(vad_prob);

            // 更新 VAD 历史
            self.vad_history.push(vad_prob);
            if self.vad_history.len() > 10 {
                self.vad_history.remove(0);
            }
        }

        Ok((output, vad_probs))
    }

    /// 获取平均 VAD 概率（基于历史）
    pub fn average_vad(&self) -> f32 {
        if self.vad_history.is_empty() {
            return 0.0;
        }
        self.vad_history.iter().sum::<f32>() / self.vad_history.len() as f32
    }

    /// 计算 RMS 能量
    pub fn calculate_rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    /// 计算音量等级（0-1）
    pub fn calculate_level(samples: &[f32]) -> f32 {
        let rms = Self::calculate_rms(samples);
        // 将 RMS 映射到 0-1（假设最大 RMS 约 0.5）
        (rms * 2.0).min(1.0)
    }

    /// 启用/禁用降噪
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// 检查是否启用
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// 重置状态
    pub fn reset(&mut self) {
        self.denoiser = DenoiseState::new();
        self.input_buffer.clear();
        self.vad_history.clear();
    }

    /// 刷新剩余数据
    pub fn flush(&mut self) -> Vec<f32> {
        if self.input_buffer.is_empty() {
            return vec![];
        }

        // 填充到帧大小
        while self.input_buffer.len() < self.frame_size {
            self.input_buffer.push(0.0);
        }

        let frame: Vec<f32> = self.input_buffer.drain(..).collect();
        let mut output = vec![0.0f32; self.frame_size];
        let _ = self.denoiser.process_frame(&mut output, &frame);

        output
    }
}

impl Default for AudioProcessor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rms_calculation() {
        let silence = vec![0.0f32; 480];
        assert_eq!(AudioProcessor::calculate_rms(&silence), 0.0);

        let noise: Vec<f32> = (0..480).map(|i| (i as f32 / 48.0).sin() * 0.5).collect();
        let rms = AudioProcessor::calculate_rms(&noise);
        assert!(rms > 0.0 && rms < 0.5);
    }

    #[test]
    fn test_level_calculation() {
        let level = AudioProcessor::calculate_level(&[0.5, -0.5, 0.5, -0.5]);
        assert!(level > 0.0 && level <= 1.0);
    }
}
