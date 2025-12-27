//! 配置管理模块
//!
//! 管理应用配置，包括黑名单、热键等

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 转写引擎配置
    pub asr: ASRSettings,
    /// 注入配置
    pub injection: InjectionSettings,
    /// 热键配置
    pub hotkeys: HotkeySettings,
    /// UI 配置
    pub ui: UISettings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            asr: ASRSettings::default(),
            injection: InjectionSettings::default(),
            hotkeys: HotkeySettings::default(),
            ui: UISettings::default(),
        }
    }
}

/// ASR 引擎配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ASRSettings {
    /// 首选引擎
    pub preferred_engine: String,
    /// ElevenLabs API Key
    pub elevenlabs_api_key: Option<String>,
    /// ElevenLabs 模型 ID
    pub elevenlabs_model_id: String,
    /// Whisper 模型大小
    pub whisper_model: String,
    /// 语言
    pub language: String,
    /// 自动切换
    pub auto_switch: bool,
}

impl Default for ASRSettings {
    fn default() -> Self {
        Self {
            preferred_engine: "elevenlabs".to_string(),
            elevenlabs_api_key: None,
            elevenlabs_model_id: "scribe_v1".to_string(),
            whisper_model: "base".to_string(),
            language: "zh".to_string(),
            auto_switch: true,
        }
    }
}

/// 注入配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InjectionSettings {
    /// 默认策略
    pub default_strategy: String,
    /// 黑名单应用
    pub blacklist: Vec<String>,
    /// 注入前延迟（毫秒）
    pub pre_inject_delay_ms: u64,
    /// 剪贴板恢复延迟（毫秒）
    pub clipboard_restore_delay_ms: u64,
    /// 按键间隔（毫秒）
    pub key_delay_ms: u64,
    /// 保护剪贴板内容
    pub protect_clipboard: bool,
}

impl Default for InjectionSettings {
    fn default() -> Self {
        Self {
            default_strategy: "auto".to_string(),
            blacklist: vec![
                "1Password".to_string(),
                "Keychain Access".to_string(),
                "LastPass".to_string(),
                "Bitwarden".to_string(),
                "KeePassXC".to_string(),
                "Secrets".to_string(),
                "Dashlane".to_string(),
                "Keeper".to_string(),
            ],
            pre_inject_delay_ms: 300,
            clipboard_restore_delay_ms: 150,
            key_delay_ms: 10,
            protect_clipboard: true,
        }
    }
}

/// 热键配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    /// 录音切换热键
    pub toggle_recording: String,
    /// 取消录音热键
    pub cancel_recording: String,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            toggle_recording: "CommandOrControl+Shift+\\".to_string(),
            cancel_recording: "Escape".to_string(),
        }
    }
}

/// UI 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UISettings {
    /// 显示托盘图标
    pub show_tray_icon: bool,
    /// 显示转写预览
    pub show_transcript_preview: bool,
    /// 主题
    pub theme: String,
}

impl Default for UISettings {
    fn default() -> Self {
        Self {
            show_tray_icon: true,
            show_transcript_preview: true,
            theme: "auto".to_string(),
        }
    }
}

/// 配置管理器
pub struct ConfigManager {
    config_path: PathBuf,
    config: Config,
}

impl ConfigManager {
    /// 创建配置管理器
    pub fn new() -> Self {
        let config_path = Self::default_config_path();
        let config = Self::load_from_path(&config_path).unwrap_or_default();
        Self { config_path, config }
    }

    /// 获取默认配置路径
    pub fn default_config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("raflow")
            .join("config.toml")
    }

    /// 从路径加载配置
    pub fn load_from_path(path: &PathBuf) -> Option<Config> {
        if path.exists() {
            let content = std::fs::read_to_string(path).ok()?;
            toml::from_str(&content).ok()
        } else {
            None
        }
    }

    /// 保存配置
    pub fn save(&self) -> Result<(), std::io::Error> {
        if let Some(parent) = self.config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(&self.config)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&self.config_path, content)
    }

    /// 获取配置
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// 获取可变配置
    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }

    /// 更新配置并保存
    pub fn update<F>(&mut self, f: F) -> Result<(), std::io::Error>
    where
        F: FnOnce(&mut Config),
    {
        f(&mut self.config);
        self.save()
    }

    /// 添加黑名单
    pub fn add_to_blacklist(&mut self, app: &str) -> Result<(), std::io::Error> {
        if !self.config.injection.blacklist.contains(&app.to_string()) {
            self.config.injection.blacklist.push(app.to_string());
            self.save()?;
        }
        Ok(())
    }

    /// 移除黑名单
    pub fn remove_from_blacklist(&mut self, app: &str) -> Result<(), std::io::Error> {
        self.config.injection.blacklist.retain(|a| a != app);
        self.save()
    }

    /// 检查是否在黑名单中
    pub fn is_blacklisted(&self, app: &str) -> bool {
        self.config.injection.blacklist.iter().any(|b| {
            app.to_lowercase().contains(&b.to_lowercase())
        })
    }
}

impl Default for ConfigManager {
    fn default() -> Self {
        Self::new()
    }
}
