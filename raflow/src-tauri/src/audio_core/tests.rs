//! AudioCore 单元测试

#[cfg(test)]
mod tests {
    use crate::audio_core::resampler::{AudioResampler, ResampleQuality};
    use crate::audio_core::vad::{VoiceDetector, VadState};

    /// 测试重采样器创建
    #[test]
    fn test_resampler_creation() {
        let resampler = AudioResampler::new(48000, 16000, 480, ResampleQuality::Medium);
        assert!(resampler.is_ok());
    }

    /// 测试相同采样率无需重采样
    #[test]
    fn test_resampler_same_rate() {
        let mut resampler = AudioResampler::new(16000, 16000, 480, ResampleQuality::Medium)
            .expect("Failed to create resampler");
        
        let input: Vec<f32> = (0..480).map(|i| (i as f32 * 0.01).sin()).collect();
        let output = resampler.process(&input).expect("Failed to process");
        
        // 相同采样率应该返回相同数据
        assert_eq!(input.len(), output.len());
    }

    /// 测试 VAD 状态转换
    #[test]
    fn test_vad_state_transition() {
        let mut vad = VoiceDetector::new(0.5, 2000).expect("Failed to create VAD");
        
        // 初始状态应该是静音
        assert_eq!(vad.state(), VadState::Silent);
        
        // 模拟连续说话（高 VAD 概率）
        for _ in 0..5 {
            vad.process(0.8, 0.1);
        }
        assert_eq!(vad.state(), VadState::Speaking);
        
        // 模拟静音（低 VAD 概率）
        for _ in 0..15 {
            vad.process(0.1, 0.001);
        }
        // 由于静音超时未达到，状态仍为 Speaking
        assert_eq!(vad.state(), VadState::Speaking);
    }

    /// 测试 VAD 重置
    #[test]
    fn test_vad_reset() {
        let mut vad = VoiceDetector::new(0.5, 2000).expect("Failed to create VAD");
        
        // 切换到说话状态
        for _ in 0..5 {
            vad.process(0.8, 0.1);
        }
        assert_eq!(vad.state(), VadState::Speaking);
        
        // 重置
        vad.reset();
        assert_eq!(vad.state(), VadState::Silent);
    }

    /// 测试量化函数
    #[test]
    fn test_quantization() {
        let input = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let quantized = AudioResampler::quantize_to_i16(&input);
        
        assert_eq!(quantized.len(), input.len());
        assert_eq!(quantized[0], 0);
        assert!(quantized[1] > 0);
        assert!(quantized[2] < 0);
    }

    /// 测试反量化函数
    #[test]
    fn test_dequantization() {
        let input: Vec<i16> = vec![0, 16383, -16383, 32767, -32768];
        let dequantized = AudioResampler::dequantize_from_i16(&input);
        
        assert_eq!(dequantized.len(), input.len());
        assert!((dequantized[0] - 0.0).abs() < 0.01);
    }
}
