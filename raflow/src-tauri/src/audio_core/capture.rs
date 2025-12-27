//! 音频采集模块
//!
//! 使用 cpal 进行跨平台音频采集

use super::{AudioDevice, AudioError, AudioCoreConfig, RingBuffer};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Host, Stream, StreamConfig, SampleRate};
use std::sync::Arc;
use tokio::sync::mpsc;

/// 音频采集器
pub struct AudioCapture {
    config: AudioCoreConfig,
    host: Host,
    device: Option<Device>,
    stream: Option<Stream>,
    is_running: bool,
}

impl AudioCapture {
    /// 创建新的音频采集器
    pub fn new(config: AudioCoreConfig) -> Result<Self, AudioError> {
        let host = cpal::default_host();
        
        // 获取指定设备或默认设备
        let device = if let Some(ref device_name) = config.input_device {
            host.input_devices()
                .map_err(|e| AudioError::DeviceError(e.to_string()))?
                .find(|d| d.name().map(|n| n == *device_name).unwrap_or(false))
        } else {
            host.default_input_device()
        };

        Ok(Self {
            config,
            host,
            device,
            stream: None,
            is_running: false,
        })
    }

    /// 开始采集
    pub fn start(
        &mut self,
        buffer: Arc<RingBuffer>,
    ) -> Result<u32, AudioError> {
        if self.is_running {
            return Err(AudioError::CaptureError("采集器已在运行".to_string()));
        }

        let device = self.device.as_ref()
            .ok_or_else(|| AudioError::DeviceError("未找到输入设备".to_string()))?;

        // 获取支持的配置
        let supported_configs = device.supported_input_configs()
            .map_err(|e| AudioError::DeviceError(e.to_string()))?;

        // 选择最佳配置（优先 48kHz 单声道）
        let config = Self::select_best_config(supported_configs)?;
        let sample_rate = config.sample_rate.0;
        let channels = config.channels as usize;

        log::info!(
            "AudioCapture starting: {} Hz, {} ch",
            sample_rate, channels
        );

        // 构建音频流
        let stream = device.build_input_stream(
            &config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                // 转换为单声道（如果是立体声）
                let mono_data: Vec<f32> = if channels == 2 {
                    data.chunks(2)
                        .map(|chunk| (chunk[0] + chunk.get(1).unwrap_or(&0.0)) / 2.0)
                        .collect()
                } else {
                    data.to_vec()
                };

                // 推送到环形缓冲区
                if !buffer.push(&mono_data) {
                    log::warn!("Audio buffer full, dropping samples");
                }
            },
            move |err| {
                log::error!("Audio stream error: {}", err);
            },
            None, // 默认超时
        ).map_err(|e| AudioError::CaptureError(e.to_string()))?;

        // 启动流
        stream.play().map_err(|e| AudioError::CaptureError(e.to_string()))?;

        self.stream = Some(stream);
        self.is_running = true;

        log::info!("AudioCapture started successfully");
        Ok(sample_rate)
    }

    /// 停止采集
    pub fn stop(&mut self) -> Result<(), AudioError> {
        if !self.is_running {
            return Ok(());
        }

        // 丢弃流会自动停止
        self.stream = None;
        self.is_running = false;

        log::info!("AudioCapture stopped");
        Ok(())
    }

    /// 选择最佳音频配置
    fn select_best_config(
        mut configs: cpal::SupportedInputConfigs,
    ) -> Result<StreamConfig, AudioError> {
        // 优先级：48kHz > 44.1kHz > 其他
        let preferred_rates = [48000, 44100, 16000, 96000];
        
        let mut best_config = None;
        let mut best_score = 0;

        for config in configs {
            let min_rate = config.min_sample_rate().0;
            let max_rate = config.max_sample_rate().0;
            let channels = config.channels();

            for (priority, &rate) in preferred_rates.iter().enumerate() {
                if rate >= min_rate && rate <= max_rate {
                    // 分数：采样率优先级 + 单声道加分
                    let score = (10 - priority) * 10 + if channels == 1 { 5 } else { 0 };
                    
                    if score > best_score {
                        best_score = score;
                        best_config = Some(config.with_sample_rate(SampleRate(rate)));
                    }
                    break;
                }
            }
        }

        best_config
            .map(|c| c.into())
            .ok_or_else(|| AudioError::DeviceError("无法找到合适的音频配置".to_string()))
    }

    /// 枚举可用设备
    pub fn list_devices() -> Result<Vec<AudioDevice>, AudioError> {
        let host = cpal::default_host();
        let default_device_name = host.default_input_device()
            .and_then(|d| d.name().ok());

        let devices: Vec<AudioDevice> = host.input_devices()
            .map_err(|e| AudioError::DeviceError(e.to_string()))?
            .filter_map(|device| {
                let name = device.name().ok()?;
                let is_default = default_device_name.as_ref()
                    .map(|d| d == &name)
                    .unwrap_or(false);

                // 获取支持的采样率
                let sample_rates: Vec<u32> = device.supported_input_configs()
                    .ok()?
                    .flat_map(|c| {
                        let min = c.min_sample_rate().0;
                        let max = c.max_sample_rate().0;
                        [16000, 44100, 48000, 96000]
                            .into_iter()
                            .filter(move |&r| r >= min && r <= max)
                    })
                    .collect::<std::collections::HashSet<_>>()
                    .into_iter()
                    .collect();

                // 获取支持的通道数
                let channels: Vec<u16> = device.supported_input_configs()
                    .ok()?
                    .map(|c| c.channels())
                    .collect::<std::collections::HashSet<_>>()
                    .into_iter()
                    .collect();

                Some(AudioDevice {
                    id: name.clone(),
                    name,
                    sample_rates,
                    channels,
                    is_default,
                })
            })
            .collect();

        Ok(devices)
    }

    /// 获取默认设备
    pub fn default_device() -> Result<Option<AudioDevice>, AudioError> {
        let devices = Self::list_devices()?;
        Ok(devices.into_iter().find(|d| d.is_default))
    }

    /// 检查是否正在运行
    pub fn is_running(&self) -> bool {
        self.is_running
    }

    /// 获取当前设备名称
    pub fn device_name(&self) -> Option<String> {
        self.device.as_ref().and_then(|d| d.name().ok())
    }
}
