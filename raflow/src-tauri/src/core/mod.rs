//! 核心控制模块

mod app;
mod config;

#[cfg(test)]
mod tests;

pub use app::AppController;
pub use config::{Config, ConfigManager};
