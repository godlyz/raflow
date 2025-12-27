//! 权限管理模块
//!
//! 检查和请求系统权限（如 macOS Accessibility）

use super::InjectionError;

/// 权限状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PermissionStatus {
    /// 已授权
    Granted,
    /// 未授权
    Denied,
    /// 未知/需要检查
    Unknown,
}

/// 检查 Accessibility 权限
pub fn check_accessibility() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    {
        // 使用 macOS Accessibility API 检查权限
        // AXIsProcessTrusted() 或 AXIsProcessTrustedWithOptions()
        use std::process::Command;
        
        // 通过 osascript 检测（简化方案）
        let output = Command::new("osascript")
            .args(["-e", "tell application \"System Events\" to return name of first process"])
            .output();

        match output {
            Ok(out) => {
                if out.status.success() {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::Denied
                }
            }
            Err(_) => PermissionStatus::Unknown,
        }
    }

    #[cfg(target_os = "windows")]
    {
        // Windows 不需要特殊权限
        PermissionStatus::Granted
    }

    #[cfg(target_os = "linux")]
    {
        // Linux X11/Wayland 权限检查
        // 大多数情况下不需要
        PermissionStatus::Granted
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        PermissionStatus::Unknown
    }
}

/// 请求 Accessibility 权限
pub fn request_accessibility() -> Result<(), InjectionError> {
    #[cfg(target_os = "macos")]
    {
        // 触发系统权限请求对话框
        // 通过执行一个需要权限的操作来触发
        use std::process::Command;
        
        let _ = Command::new("osascript")
            .args(["-e", "tell application \"System Events\" to keystroke \"\""])
            .output();

        // 打开系统偏好设置
        let _ = open_accessibility_settings();
        
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

/// 打开系统权限设置页面
pub fn open_accessibility_settings() -> Result<(), InjectionError> {
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        
        // 打开系统偏好设置 -> 隐私与安全性 -> 辅助功能
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn()
            .map_err(|e| InjectionError::PermissionError(format!("打开设置失败: {}", e)))?;

        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        
        // 打开 Windows 设置
        let _ = Command::new("control")
            .arg("access.cpl")
            .spawn();
        
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        // Linux 没有统一的辅助功能设置页面
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Ok(())
    }
}

/// 权限检查结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct PermissionCheckResult {
    pub accessibility: PermissionStatus,
    pub input_monitoring: PermissionStatus,
    pub screen_recording: PermissionStatus,
}

/// 检查所有需要的权限
pub fn check_all_permissions() -> PermissionCheckResult {
    PermissionCheckResult {
        accessibility: check_accessibility(),
        input_monitoring: check_accessibility(), // macOS 上通常一起授权
        screen_recording: PermissionStatus::Unknown, // 不需要
    }
}
