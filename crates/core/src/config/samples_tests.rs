//! The root config samples: each loads, and both list the same keys (rules/A02 §1.1).

use std::collections::BTreeSet;

use super::tests::jail;
use super::*;

const DEV: &str = include_str!("../../../../config.dev.example.toml");
const SERVER: &str = include_str!("../../../../config.server.example.toml");

/// The dotted key paths a sample lists, commented out or not: `[table]` lines open a table and
/// `key = value` lines name a key in it.
fn listed_keys(sample: &str) -> BTreeSet<String> {
    let mut table = String::new();
    let mut keys = BTreeSet::new();
    for line in sample.lines() {
        let line = line.trim_start_matches('#').trim();
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            name.clone_into(&mut table);
            keys.insert(table.clone());
        } else if let Some((key, _)) = line.split_once('=') {
            let key = key.trim();
            if !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                keys.insert(format!("{table}.{key}"));
            }
        }
    }
    keys
}

#[test]
fn both_samples_load_as_they_are() {
    jail(|jail| {
        jail.create_file("dev.toml", DEV)?;
        jail.create_file("server.toml", SERVER)?;
        let dev = AppConfig::from_file(Path::new("dev.toml"))?;
        assert_eq!(dev.log.format, LogFormat::Pretty);
        assert_eq!(dev.server, ServerConfig::default());
        let server = AppConfig::from_file(Path::new("server.toml"))?;
        assert_eq!(server.log.format, LogFormat::Json);
        assert_eq!(server.server.host, "0.0.0.0");
        Ok(())
    });
}

#[test]
fn both_samples_list_the_same_keys() {
    let dev = listed_keys(DEV);
    let server = listed_keys(SERVER);
    assert!(dev.contains("database.path"), "{dev:?}");
    assert_eq!(
        dev.difference(&server).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "keys only in config.dev.example.toml"
    );
    assert_eq!(
        server.difference(&dev).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "keys only in config.server.example.toml"
    );
}
