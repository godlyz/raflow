//! 音频重采样模块
//!
//! 使用 rubato 进行自适应重采样（任意采样率 → 16kHz）

use super::AudioError;
use rubato::{
    SincFixedIn, SincInterpolationParameters, SincInterpolationType,
    Resampler, WindowFunction,
};

/// 重采样质量
#[derive(Debug, Clone, Copy)]
pub enum ResampleQuality {
    Low,
    Medium,
    High,
}

impl ResampleQuality {
    fn to_sinc_len(self) -> usize {
        match self {
            ResampleQuality::Low => 64,
            ResampleQuality::Medium => 128,
            ResampleQuality::High => 256,
        }
    }
}

/// 音频重采样器
pub struct AudioResampler {
    resampler: Option<SincFixedIn<f32>>,
    input_rate: u32,
    output_rate: u32,
    chunk_size: usize,
    input_buffer: Vec<Vec<f32>>,
    output_buffer: Vec<Vec<f32>>,
    remainder: Vec<f32>,
}

impl AudioResampler {
    /// 创建新的重采样器
    pub fn new(
        input_rate: u32,
        output_rate: u32,
        chunk_size: usize,
        quality: ResampleQuality,
    ) -> Result<Self, AudioError> {
        // 如果采样率相同，不需要重采样器
        if input_rate == output_rate {
            return Ok(Self {
                resampler: None,
                input_rate,
                output_rate,
                chunk_size,
                input_buffer: vec![],
                output_buffer: vec![],
                remainder: vec![],
            });
        }

        let params = SincInterpolationParameters {
            sinc_len: quality.to_sinc_len(),
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 256,
            window: WindowFunction::BlackmanHarris2,
        };

        let resampler = SincFixedIn::new(
            output_rate as f64 / input_rate as f64,
            2.0,
            params,
            chunk_size,
            1, // 单声道
        ).map_err(|e| AudioError::ResampleError(format!("初始化重采样器失败: {}", e)))?;

        // 计算输出缓冲区大小
        let output_frames = resampler.output_frames_max();
        
        Ok(Self {
            resampler: Some(resampler),
            input_rate,
            output_rate,
            chunk_size,
            input_buffer: vec![vec![0.0; chunk_size]],
            output_buffer: vec![vec![0.0; output_frames]],
            remainder: vec![],
        })
    }

    /// 处理音频块（返回重采样后的数据）
    pub fn process(&mut self, input: &[f32]) -> Result<Vec<f32>, AudioError> {
        // 如果不需要重采样
        let Some(ref mut resampler) = self.resampler else {
            return Ok(input.to_vec());
        };

        // 将输入添加到余数缓冲
        self.remainder.extend_from_slice(input);

        let mut output = Vec::new();

        // 处理完整的块
        while self.remainder.len() >= self.chunk_size {
            // 填充输入缓冲区
            self.input_buffer[0].clear();
            self.input_buffer[0].extend_from_slice(&self.remainder[..self.chunk_size]);
            self.remainder.drain(..self.chunk_size);

            // 重采样
            let (_, frames_out) = resampler.process_into_buffer(
                &self.input_buffer,
                &mut self.output_buffer,
                None,
            ).map_err(|e| AudioError::ResampleError(format!("重采样失败: {}", e)))?;

            output.extend_from_slice(&self.output_buffer[0][..frames_out]);
        }

        Ok(output)
    }

    /// 刷新剩余数据
    pub fn flush(&mut self) -> Result<Vec<f32>, AudioError> {
        if self.remainder.is_empty() {
            return Ok(vec![]);
        }

        // 填充剩余数据到块大小
        let padding = self.chunk_size - self.remainder.len();
        self.remainder.extend(vec![0.0; padding]);

        let result = self.process(&[])?;
        self.remainder.clear();
        
        Ok(result)
    }

    /// 量化为 i16（用于网络传输）
    pub fn quantize_to_i16(samples: &[f32]) -> Vec<i16> {
        samples
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect()
    }

    /// 从 i16 反量化为 f32
    pub fn dequantize_from_i16(samples: &[i16]) -> Vec<f32> {
        samples
            .iter()
            .map(|&s| s as f32 / 32767.0)
            .collect()
    }

    /// 获取输入采样率
    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }

    /// 获取输出采样率
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// 获取转换比例
    pub fn ratio(&self) -> f64 {
        self.output_rate as f64 / self.input_rate as f64
    }

    /// 重置状态
    pub fn reset(&mut self) {
        self.remainder.clear();
        if let Some(ref mut resampler) = self.resampler {
            resampler.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_passthrough() {
        let mut resampler = AudioResampler::new(16000, 16000, 512, ResampleQuality::Low).unwrap();
        let input: Vec<f32> = (0..512).map(|i| (i as f32 / 512.0).sin()).collect();
        let output = resampler.process(&input).unwrap();
        assert_eq!(input, output);
    }

    #[test]
    fn test_quantization() {
        let samples = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let quantized = AudioResampler::quantize_to_i16(&samples);
        let dequantized = AudioResampler::dequantize_from_i16(&quantized);
        
        for (orig, deq) in samples.iter().zip(dequantized.iter()) {
            assert!((orig - deq).abs() < 0.001);
        }
    }
}
