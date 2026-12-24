use super::*;
use figment::Jail;

/// Runs `check` inside a figment jail (temp cwd, isolated env) and fails the test on error.
// figment's `Jail` API fixes the error type to `figment::Error`; boxing is not an option here.
#[allow(clippy::result_large_err)]
pub(super) fn jail(check: impl FnOnce(&mut Jail) -> Result<(), Box<dyn std::error::Error>>) {
    Jail::expect_with(|jail| check(jail).map_err(|e| e.to_string().into()));
}

const MINIMAL: &str = "[database]\npath = \"app.db\"\n";

fn load_error(text: &str) -> String {
    let mut message = String::new();
    jail(|jail| {
        jail.create_file("config.toml", text)?;
        message = AppConfig::load(None).map_or_else(|e| e.to_string(), |_| String::new());
        Ok(())
    });
    message
}

#[test]
fn missing_optional_tables_use_defaults() {
    jail(|jail| {
        jail.create_file("config.toml", MINIMAL)?;
        let config = AppConfig::load(None)?;
        assert_eq!(config.server, ServerConfig::default());
        assert_eq!(config.http, HttpConfig::default());
        assert_eq!(config.log, LogConfig::default());
        assert_eq!(config.database, DatabaseConfig::at("app.db".into()));
        Ok(())
    });
}

#[test]
fn environment_overrides_the_file() {
    jail(|jail| {
        jail.create_file("config.toml", "[server]\nport = 1\n[database]\npath = \"app.db\"\n")?;
        jail.set_env("ITSUPORT_SERVER__PORT", "2");
        assert_eq!(AppConfig::load(None)?.server.port, 2);
        Ok(())
    });
}

#[test]
fn invalid_files_name_the_problem() {
    assert!(load_error("[server]\nport = 1\n").contains("database"));
    assert!(load_error("[database]\npath = \"a\"\nurl = \"b\"\n").contains("url"));
    assert!(load_error("[server]\nport = \"many\"\n[database]\npath = \"a\"\n").contains("port"));
    assert!(load_error("not toml").contains("config.toml"));
}

#[test]
fn a_missing_file_is_an_error() {
    jail(|_| {
        let explicit = AppConfig::load(Some(Path::new("other.toml")));
        assert!(matches!(explicit, Err(ConfigError::ExplicitFileMissing(_))));
        let none = find_config_file(None, &[PathBuf::from("config.toml")]);
        assert!(matches!(none, Err(ConfigError::NoFileFound(_))));
        Ok(())
    });
}
