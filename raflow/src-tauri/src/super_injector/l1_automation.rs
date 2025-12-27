//! L1 UI 自动化注入
//!
//! 使用 accesskit 或原生 API 直接操作文本框
//! 这是最快的方式，但兼容性较差

use super::InjectionError;

/// L1 UI 自动化注入器
pub struct L1Automation;

impl L1Automation {
    /// 检查当前平台是否支持 L1 注入
    pub fn is_supported() -> bool {
        // 目前仅 macOS 有部分支持（通过 Accessibility API）
        #[cfg(target_os = "macos")]
        {
            // TODO: 检查 AXUIElement API 可用性
            false // 暂时禁用
        }

        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    /// 通过 UI 自动化注入文本
    pub fn inject(_text: &str) -> Result<(), InjectionError> {
        if !Self::is_supported() {
            return Err(InjectionError::AutomationError(
                "当前平台不支持 L1 注入".to_string()
            ));
        }

        // TODO: 实现 macOS Accessibility API
        // 1. 获取当前焦点元素 (AXFocusedUIElement)
        // 2. 检查是否为文本输入框 (AXRole == AXTextField/AXTextArea)
        // 3. 直接设置值 (AXValue)

        Err(InjectionError::AutomationError(
            "L1 注入尚未实现".to_string()
        ))
    }

    /// 检查当前焦点是否为可编辑文本框
    pub fn is_text_field_focused() -> bool {
        #[cfg(target_os = "macos")]
        {
            // TODO: 使用 AXUIElement 检查
            false
        }

        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }
}

// macOS 特定实现（预留）
#[cfg(target_os = "macos")]
mod macos {
    // use core_foundation::...
    // use accessibility::...
    
    // pub fn get_focused_element() -> Option<AXUIElement> { ... }
    // pub fn set_element_value(element: AXUIElement, value: &str) -> Result<(), Error> { ... }
}
