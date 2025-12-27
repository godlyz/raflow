//! RAFlow v3.0 - 实时语音转文字应用
//!
//! 基于 Rust + Tauri v2 的高性能语音转写应用

mod audio_core;
mod asr_provider;
mod super_injector;
mod core;
mod commands;
mod state;

use state::AppState;
use tauri::Emitter;

/// 运行 RAFlow 应用
pub fn run() {
    // 初始化日志
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // 创建应用状态
    let (app_state, _state_handle) = AppState::new();

    tauri::Builder::default()
        // 注册插件
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // 注册全局状态
        .manage(app_state)
        // 注册命令
        .invoke_handler(tauri::generate_handler![
            commands::start_recording,
            commands::stop_recording,
            commands::toggle_recording,
            commands::get_config,
            commands::save_config,
            commands::get_transcript,
            commands::get_partial_transcript,
            commands::get_recording_state,
            commands::get_audio_level,
            commands::list_audio_devices,
            commands::check_permissions,
            commands::open_accessibility_settings,
            commands::switch_asr_engine,
            commands::list_models,
            commands::get_models_path,
            commands::download_model,
            commands::inject_text,
            commands::inject_text_replace,
            commands::reset_injection_state,
        ])
        // 设置回调
        .setup(|app| {
            log::info!("RAFlow v3.0 starting...");
            
            // 注册全局快捷键 ⌘+Shift+\
            use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, Code, Modifiers};
            
            let shortcut = Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::Backslash);
            let app_handle = app.handle().clone();
            
            if let Err(e) = app.global_shortcut().on_shortcut(shortcut, move |_app, _shortcut, event| {
                // 只响应按下事件，忽略释放事件
                use tauri_plugin_global_shortcut::ShortcutState;
                if event.state != ShortcutState::Pressed {
                    return;
                }
                
                log::info!("Global shortcut pressed!");
                
                // 直接调用录音切换逻辑
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    // 检查当前状态
                    let is_recording = commands::is_recording();
                    
                    if is_recording {
                        log::info!("Hotkey: stopping recording");
                        commands::stop_recording_internal();
                    } else {
                        log::info!("Hotkey: starting recording");
                        commands::start_recording_internal(handle);
                    }
                });
            }) {
                log::error!("Failed to register global shortcut: {:?}", e);
            } else {
                log::info!("Global shortcut ⌘+Shift+\\ registered");
            }
            
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
