//! L3 按键序列注入
//!
//! 使用 enigo 模拟键盘输入
//! 这是最基础的注入方式，兼容性最好但速度较慢

use super::InjectionError;
use enigo::{Enigo, Keyboard, Settings};
use std::time::Duration;

/// L3 按键注入器
pub struct L3Keyboard {
    enigo: Enigo,
}

impl L3Keyboard {
    /// 创建新的 L3 注入器
    pub fn new() -> Result<Self, InjectionError> {
        let enigo = Enigo::new(&Settings::default())
            .map_err(|e| InjectionError::KeyboardError(format!("初始化键盘模拟失败: {}", e)))?;

        Ok(Self { enigo })
    }

    /// 通过按键序列注入文本
    pub fn inject(&mut self, text: &str, key_delay_ms: u64) -> Result<(), InjectionError> {
        if text.is_empty() {
            return Ok(());
        }

        // 使用 enigo 的文本输入功能
        // 这比逐字符输入更高效，会自动处理特殊字符
        self.enigo.text(text)
            .map_err(|e| InjectionError::KeyboardError(format!("文本输入失败: {}", e)))?;

        // 如果需要延迟（用于慢速应用）
        if key_delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(key_delay_ms));
        }

        Ok(())
    }

    /// 逐字符注入（用于需要精细控制的场景）
    pub fn inject_char_by_char(&mut self, text: &str, char_delay_ms: u64) -> Result<(), InjectionError> {
        for c in text.chars() {
            self.enigo.text(&c.to_string())
                .map_err(|e| InjectionError::KeyboardError(format!("输入字符 '{}' 失败: {}", c, e)))?;

            if char_delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(char_delay_ms));
            }
        }
        Ok(())
    }

    /// 模拟按键
    pub fn press_key(&mut self, key: enigo::Key) -> Result<(), InjectionError> {
        self.enigo.key(key, enigo::Direction::Click)
            .map_err(|e| InjectionError::KeyboardError(format!("按键失败: {}", e)))
    }

    /// 模拟 Enter 键
    pub fn press_enter(&mut self) -> Result<(), InjectionError> {
        self.press_key(enigo::Key::Return)
    }

    /// 模拟 Tab 键
    pub fn press_tab(&mut self) -> Result<(), InjectionError> {
        self.press_key(enigo::Key::Tab)
    }

    /// 模拟 Escape 键
    pub fn press_escape(&mut self) -> Result<(), InjectionError> {
        self.press_key(enigo::Key::Escape)
    }
}

/// 静态方法版本
impl L3Keyboard {
    /// 快速注入（创建临时实例）
    pub fn quick_inject(text: &str, key_delay_ms: u64) -> Result<(), InjectionError> {
        let mut injector = Self::new()?;
        injector.inject(text, key_delay_ms)
    }
}
