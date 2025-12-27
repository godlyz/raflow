//! SuperInjector SDK - 文本注入模块
//!
//! 多策略文本注入，解决各类应用兼容性问题
//!
//! # 注入策略
//! - L1: UI 自动化（accesskit）- 最快，兼容性较差
//! - L2: 智能剪贴板（保存-写入-粘贴-恢复）- 推荐，平衡速度和兼容性
//! - L3: 按键序列（enigo）- 最慢，兼容性最好

mod window;
mod l1_automation;
mod l2_clipboard;
mod l3_keyboard;
mod permissions;

pub use window::{WindowTracker, WindowInfo};
pub use permissions::{PermissionStatus, check_accessibility, request_accessibility, open_accessibility_settings};
use l1_automation::L1Automation;
use l2_clipboard::L2Clipboard;
use l3_keyboard::L3Keyboard;

use thiserror::Error;
use std::time::Duration;

/// 注入错误类型
#[derive(Error, Debug)]
pub enum InjectionError {
    #[error("窗口错误: {0}")]
    WindowError(String),
    
    #[error("权限错误: {0}")]
    PermissionError(String),
    
    #[error("剪贴板错误: {0}")]
    ClipboardError(String),
    
    #[error("键盘错误: {0}")]
    KeyboardError(String),
    
    #[error("自动化错误: {0}")]
    AutomationError(String),
    
    #[error("目标被阻止: {0}")]
    Blacklisted(String),
}

/// 注入策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InjectionStrategy {
    /// 自动选择最佳策略（L1 -> L2 -> L3）
    Auto,
    /// 仅 UI 自动化
    L1Only,
    /// 仅智能剪贴板
    L2Only,
    /// 仅按键序列
    L3Only,
}

impl Default for InjectionStrategy {
    fn default() -> Self {
        Self::Auto
    }
}

/// 注入结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct InjectionResult {
    /// 是否成功
    pub success: bool,
    /// 实际使用的策略
    pub strategy_used: InjectionStrategy,
    /// 注入的字符数
    pub chars_injected: usize,
    /// 耗时（毫秒）
    pub duration_ms: u64,
    /// 失败原因（如果失败）
    pub error_message: Option<String>,
}

/// SuperInjector 配置
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct InjectorConfig {
    /// 默认注入策略
    pub default_strategy: InjectionStrategy,
    /// 黑名单应用列表
    pub blacklist: Vec<String>,
    /// 注入前等待时间（毫秒）
    pub pre_inject_delay_ms: u64,
    /// 剪贴板恢复等待时间（毫秒）
    pub clipboard_restore_delay_ms: u64,
    /// 按键输入间隔（毫秒）
    pub key_delay_ms: u64,
    /// 启用剪贴板保护
    pub protect_clipboard: bool,
}

impl Default for InjectorConfig {
    fn default() -> Self {
        Self {
            default_strategy: InjectionStrategy::Auto,
            blacklist: vec![
                "1Password".to_string(),
                "Keychain Access".to_string(),
                "LastPass".to_string(),
                "Bitwarden".to_string(),
                "KeePassXC".to_string(),
                "Secrets".to_string(),
            ],
            pre_inject_delay_ms: 300,
            clipboard_restore_delay_ms: 150,
            key_delay_ms: 10,
            protect_clipboard: true,
        }
    }
}

/// 超级注入器
pub struct SuperInjector {
    config: InjectorConfig,
    window_tracker: WindowTracker,
    l2_injector: Option<L2Clipboard>,
    l3_injector: Option<L3Keyboard>,
}

impl SuperInjector {
    /// 创建新的 SuperInjector 实例
    pub fn new(config: InjectorConfig) -> Result<Self, InjectionError> {
        let window_tracker = WindowTracker::new()?;
        
        // 预先初始化注入器
        let l2_injector = L2Clipboard::new().ok();
        let l3_injector = L3Keyboard::new().ok();

        Ok(Self {
            config,
            window_tracker,
            l2_injector,
            l3_injector,
        })
    }

    /// 执行注入（自动重试降级）
    pub async fn inject(&mut self, text: &str) -> Result<InjectionResult, InjectionError> {
        let start = std::time::Instant::now();
        
        if text.is_empty() {
            return Ok(InjectionResult {
                success: true,
                strategy_used: self.config.default_strategy,
                chars_injected: 0,
                duration_ms: 0,
                error_message: None,
            });
        }

        // 1. 获取当前活跃窗口
        let window = self.window_tracker.get_active_window()?;
        
        // 2. 检查黑名单
        if self.is_blacklisted(&window) {
            return Err(InjectionError::Blacklisted(window.app_name.clone()));
        }
        
        // 3. 等待焦点稳定
        tokio::time::sleep(Duration::from_millis(self.config.pre_inject_delay_ms)).await;
        
        // 4. 根据策略执行注入
        let result = match self.config.default_strategy {
            InjectionStrategy::Auto => self.inject_auto(text).await,
            InjectionStrategy::L1Only => self.inject_l1(text).await,
            InjectionStrategy::L2Only => self.inject_l2(text).await,
            InjectionStrategy::L3Only => self.inject_l3(text).await,
        };
        
        let duration_ms = start.elapsed().as_millis() as u64;
        
        match result {
            Ok(strategy) => Ok(InjectionResult {
                success: true,
                strategy_used: strategy,
                chars_injected: text.chars().count(),
                duration_ms,
                error_message: None,
            }),
            Err(e) => Ok(InjectionResult {
                success: false,
                strategy_used: self.config.default_strategy,
                chars_injected: 0,
                duration_ms,
                error_message: Some(e.to_string()),
            }),
        }
    }

    /// 自动策略：L1 -> L2 -> L3
    async fn inject_auto(&mut self, text: &str) -> Result<InjectionStrategy, InjectionError> {
        // 尝试 L1（如果支持）
        if L1Automation::is_supported() {
            if self.inject_l1(text).await.is_ok() {
                return Ok(InjectionStrategy::L1Only);
            }
        }
        
        // 尝试 L2
        if self.inject_l2(text).await.is_ok() {
            return Ok(InjectionStrategy::L2Only);
        }
        
        // 尝试 L3
        self.inject_l3(text).await?;
        Ok(InjectionStrategy::L3Only)
    }

    /// L1: UI 自动化注入
    async fn inject_l1(&self, text: &str) -> Result<InjectionStrategy, InjectionError> {
        L1Automation::inject(text)?;
        Ok(InjectionStrategy::L1Only)
    }

    /// L2: 智能剪贴板注入
    async fn inject_l2(&mut self, text: &str) -> Result<InjectionStrategy, InjectionError> {
        if let Some(ref mut injector) = self.l2_injector {
            injector.inject(
                text,
                self.config.clipboard_restore_delay_ms,
                self.config.protect_clipboard,
            ).await?;
            Ok(InjectionStrategy::L2Only)
        } else {
            // 尝试创建新实例
            let mut injector = L2Clipboard::new()?;
            injector.inject(
                text,
                self.config.clipboard_restore_delay_ms,
                self.config.protect_clipboard,
            ).await?;
            self.l2_injector = Some(injector);
            Ok(InjectionStrategy::L2Only)
        }
    }

    /// L3: 按键序列注入
    async fn inject_l3(&mut self, text: &str) -> Result<InjectionStrategy, InjectionError> {
        if let Some(ref mut injector) = self.l3_injector {
            injector.inject(text, self.config.key_delay_ms)?;
            Ok(InjectionStrategy::L3Only)
        } else {
            // 尝试创建新实例
            let mut injector = L3Keyboard::new()?;
            injector.inject(text, self.config.key_delay_ms)?;
            self.l3_injector = Some(injector);
            Ok(InjectionStrategy::L3Only)
        }
    }

    /// 检查是否在黑名单中
    fn is_blacklisted(&self, window: &WindowInfo) -> bool {
        self.config.blacklist.iter().any(|app| {
            window.app_name.to_lowercase().contains(&app.to_lowercase()) ||
            window.title.to_lowercase().contains(&app.to_lowercase())
        })
    }

    /// 检查 Accessibility 权限
    pub fn check_permissions() -> PermissionStatus {
        check_accessibility()
    }

    /// 请求权限
    pub fn request_permissions() -> Result<(), InjectionError> {
        request_accessibility()
    }

    /// 打开权限设置页面
    pub fn open_permission_settings() -> Result<(), InjectionError> {
        open_accessibility_settings()
    }

    /// 获取当前配置
    pub fn config(&self) -> &InjectorConfig {
        &self.config
    }

    /// 更新配置
    pub fn update_config(&mut self, config: InjectorConfig) {
        self.config = config;
    }

    /// 添加应用到黑名单
    pub fn add_to_blacklist(&mut self, app_name: &str) {
        if !self.config.blacklist.contains(&app_name.to_string()) {
            self.config.blacklist.push(app_name.to_string());
        }
    }

    /// 从黑名单移除应用
    pub fn remove_from_blacklist(&mut self, app_name: &str) {
        self.config.blacklist.retain(|a| a != app_name);
    }
}
