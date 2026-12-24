use std::{
    collections::BTreeMap,
    env, fs, io,
    num::NonZeroU64,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::{constants::MACHINE_SECONDS, panels::changelogs};

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub panels: Vec<String>,
    pub rotate_seconds: u64,
    pub nitter: String,
    pub changelogs: Vec<String>,
    pub players: Vec<String>,
    pub quotas: Vec<String>,
    pub accounts: BTreeMap<String, String>,
    pub machines: BTreeMap<String, Machine>,
    pub services: BTreeMap<String, String>,
    pub weather: Option<Location>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub fahrenheit: bool,
}

#[derive(Clone, Deserialize)]
#[serde(from = "MachineEntry")]
pub struct Machine {
    pub host: String,
    pub seconds: NonZeroU64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum MachineEntry {
    Host(String),
    Table(MachineTable),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MachineTable {
    host: String,
    seconds: NonZeroU64,
}

impl From<MachineEntry> for Machine {
    fn from(entry: MachineEntry) -> Self {
        match entry {
            MachineEntry::Host(host) => Self {
                host,
                seconds: MACHINE_SECONDS,
            },
            MachineEntry::Table(MachineTable { host, seconds }) => Self { host, seconds },
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            panels: Vec::new(),
            rotate_seconds: 30,
            nitter: "https://nitter.cf".to_owned(),
            changelogs: Vec::new(),
            players: Vec::new(),
            quotas: Vec::new(),
            accounts: BTreeMap::new(),
            machines: BTreeMap::new(),
            services: BTreeMap::new(),
            weather: None,
        }
    }
}

impl Config {
    pub fn follows(&self, source: &str) -> bool {
        self.changelogs.is_empty()
            || !changelogs::PANEL.sources.contains(&source)
            || self.changelogs.iter().any(|name| name == source)
    }

    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("invalid config {}", path.display()))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("failed to read {}", path.display())),
        }
    }
}

fn directory(variable: &str, fallback: &str) -> PathBuf {
    env::var_os(variable)
        .map_or_else(
            || env::home_dir().unwrap_or_default().join(fallback),
            PathBuf::from,
        )
        .join("dash")
}

pub fn default_path() -> PathBuf {
    directory("XDG_CONFIG_HOME", ".config").join("config.toml")
}

pub fn cache_path() -> PathBuf {
    directory("XDG_CACHE_HOME", ".cache").join("state.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machines_can_set_their_own_interval() {
        let config: Config = toml::from_str(
            r#"
            [machines]
            quick = { host = "a.example", seconds = 5 }
            usual = "b.example"
            "#,
        )
        .unwrap();
        assert_eq!(config.machines["quick"].host, "a.example");
        assert_eq!(config.machines["quick"].seconds.get(), 5);
        assert_eq!(config.machines["usual"].seconds, MACHINE_SECONDS);
        assert!(
            toml::from_str::<Config>(r#"machines.idle = { host = "c.example", seconds = 0 }"#)
                .is_err()
        );
    }
}
