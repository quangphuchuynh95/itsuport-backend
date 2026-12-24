//! The root config sample loads (rules/A02 §1.1).

use super::tests::jail;
use super::*;

#[test]
fn dev_sample_loads_as_it_is() {
    jail(|jail| {
        jail.create_file("dev.toml", include_str!("../../../../config.dev.example.toml"))?;
        let config = AppConfig::from_file(Path::new("dev.toml"))?;
        assert_eq!(config.log.format, LogFormat::Pretty);
        assert_eq!(config.server, ServerConfig::default());
        Ok(())
    });
}
