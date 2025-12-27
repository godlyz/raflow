//! 配置管理单元测试

#[cfg(test)]
mod tests {
    use crate::core::config::{Config, ConfigManager, InjectionSettings};

    /// 测试默认配置
    #[test]
    fn test_default_config() {
        let config = Config::default();
        
        assert_eq!(config.asr.preferred_engine, "elevenlabs");
        assert_eq!(config.asr.language, "zh");
        assert!(config.asr.auto_switch);
        assert!(!config.injection.blacklist.is_empty());
    }

    /// 测试黑名单检查
    #[test]
    fn test_blacklist() {
        let config = Config::default();
        let settings = &config.injection;
        
        // 默认黑名单应该包含密码管理器
        assert!(settings.blacklist.iter().any(|b| b.contains("1Password")));
        assert!(settings.blacklist.iter().any(|b| b.contains("Bitwarden")));
    }

    /// 测试配置序列化
    #[test]
    fn test_config_serialization() {
        let config = Config::default();
        let toml_str = toml::to_string_pretty(&config);
        
        assert!(toml_str.is_ok());
        let toml_str = toml_str.unwrap();
        assert!(toml_str.contains("elevenlabs"));
    }

    /// 测试配置反序列化
    #[test]
    fn test_config_deserialization() {
        let toml_str = r#"
[asr]
preferred_engine = "whisper"
language = "en"

[injection]
default_strategy = "l2"
blacklist = ["TestApp"]
"#;
        let config: Result<Config, _> = toml::from_str(toml_str);
        assert!(config.is_ok());
        
        let config = config.unwrap();
        assert_eq!(config.asr.preferred_engine, "whisper");
        assert_eq!(config.asr.language, "en");
        assert_eq!(config.injection.blacklist, vec!["TestApp"]);
    }
}
