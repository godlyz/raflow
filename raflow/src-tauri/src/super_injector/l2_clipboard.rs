//! L2 智能剪贴板注入
//!
//! 保存-写入-粘贴-恢复模式
//! 这是最可靠的注入方式，适用于大多数应用

use super::InjectionError;
use arboard::Clipboard;
use enigo::{Enigo, Key, Keyboard, Settings};
use std::time::Duration;

/// L2 剪贴板注入器
pub struct L2Clipboard {
    clipboard: Clipboard,
    enigo: Enigo,
}

impl L2Clipboard {
    /// 创建新的 L2 注入器
    pub fn new() -> Result<Self, InjectionError> {
        let clipboard = Clipboard::new()
            .map_err(|e| InjectionError::ClipboardError(format!("初始化剪贴板失败: {}", e)))?;
        
        let enigo = Enigo::new(&Settings::default())
            .map_err(|e| InjectionError::KeyboardError(format!("初始化键盘模拟失败: {}", e)))?;

        Ok(Self { clipboard, enigo })
    }

    /// 通过剪贴板注入文本
    pub async fn inject(
        &mut self,
        text: &str,
        restore_delay_ms: u64,
        protect_clipboard: bool,
    ) -> Result<(), InjectionError> {
        if text.is_empty() {
            return Ok(());
        }

        // 1. 保存当前剪贴板内容（如果启用保护）
        let original = if protect_clipboard {
            self.get_clipboard().ok()
        } else {
            None
        };

        // 2. 写入新文本到剪贴板
        self.set_clipboard(text)?;

        // 3. 短暂延迟确保剪贴板更新
        tokio::time::sleep(Duration::from_millis(50)).await;

        // 4. 模拟 Cmd/Ctrl+V 粘贴
        self.simulate_paste()?;

        // 5. 等待粘贴完成
        tokio::time::sleep(Duration::from_millis(restore_delay_ms)).await;

        // 6. 恢复原剪贴板内容
        if let Some(original_text) = original {
            let _ = self.set_clipboard(&original_text);
        }

        Ok(())
    }

    /// 获取剪贴板文本内容
    fn get_clipboard(&mut self) -> Result<String, InjectionError> {
        self.clipboard
            .get_text()
            .map_err(|e| InjectionError::ClipboardError(format!("读取剪贴板失败: {}", e)))
    }

    /// 设置剪贴板文本内容
    fn set_clipboard(&mut self, text: &str) -> Result<(), InjectionError> {
        self.clipboard
            .set_text(text)
            .map_err(|e| InjectionError::ClipboardError(format!("写入剪贴板失败: {}", e)))
    }

    /// 模拟粘贴快捷键 (Cmd+V on macOS, Ctrl+V on others)
    fn simulate_paste(&mut self) -> Result<(), InjectionError> {
        #[cfg(target_os = "macos")]
        let modifier = Key::Meta; // Command key

        #[cfg(not(target_os = "macos"))]
        let modifier = Key::Control;

        // 按下修饰键
        self.enigo.key(modifier, enigo::Direction::Press)
            .map_err(|e| InjectionError::KeyboardError(format!("按下修饰键失败: {}", e)))?;

        // 按下 V
        self.enigo.key(Key::Unicode('v'), enigo::Direction::Click)
            .map_err(|e| InjectionError::KeyboardError(format!("按下 V 键失败: {}", e)))?;

        // 释放修饰键
        self.enigo.key(modifier, enigo::Direction::Release)
            .map_err(|e| InjectionError::KeyboardError(format!("释放修饰键失败: {}", e)))?;

        Ok(())
    }
}

/// 静态方法版本（用于简单调用）
impl L2Clipboard {
    /// 快速注入（创建临时实例）
    pub async fn quick_inject(
        text: &str,
        restore_delay_ms: u64,
        protect_clipboard: bool,
    ) -> Result<(), InjectionError> {
        let mut injector = Self::new()?;
        injector.inject(text, restore_delay_ms, protect_clipboard).await
    }
}
