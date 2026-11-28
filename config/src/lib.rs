use std::{
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
};

use color_eyre::eyre::{Context, OptionExt, Result};
use serde::Deserialize;
use sqlx::SqliteConnection;
use tracing::{info, instrument};

use cache::cache;
pub use keybinds::check_keybinds_file;

use crate::{cache::DB, effects::EffectStore, keybind_defs::Keybinds};

mod cache;
mod config;
pub mod effects;
pub mod keybind_defs;
mod keybinds;

#[derive(Debug)]
pub struct Config {
    pub hwdec: String,
    pub keybinds: Keybinds,
    pub mpv_log_level: String,
    pub mpv_profiles: Vec<String>,
    pub help_prefixes: Vec<String>,
    pub mpv_config_file: Option<PathBuf>,
    pub entry_image_width: u16,
    pub concurrent_jellyfin_connections: u8,
    pub fetch_timeout: u16,
    pub effects: EffectStore,
    pub store_access_token: bool,
    pub dev_store_jellyfin_events: bool,
    pub editor: Arc<[String]>,
    pub force_image_fallback: bool,
}

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    #[serde(default)]
    db_file: PathBuf,
    #[serde(default)]
    keybinds_file: PathBuf,
    #[serde(default)]
    effects_file: PathBuf,
}

impl ConfigFile {
    pub fn db(&self) -> impl Future<Output = Result<DB>> {
        cache(&self.db_file)
    }
}

#[derive(Debug, Deserialize)]
struct ParseConfig {
    pub login_file: Option<PathBuf>,
    pub keybinds_file: Option<PathBuf>,
    pub effects_file: Option<PathBuf>,
    pub hwdec: Option<String>,
    #[serde(default)]
    pub mpv_profiles: Vec<String>,
    pub mpv_log_level: Option<String>,
    pub mpv_config_file: Option<PathBuf>,
    pub entry_image_width: Option<u16>,
    pub concurrent_jellyfin_connections: Option<u8>,
    pub fetch_timeout: Option<u16>,
    pub store_access_token: Option<bool>,
    #[serde(default)]
    pub dev_store_jellyfin_events: bool,
    #[serde(default)]
    pub editor: Vec<String>,
    #[serde(default)]
    pub force_image_fallback: bool,
}

pub fn init_config(config_file: Option<PathBuf>) -> Result<ConfigFile> {
    let (config_dir, config_file) = if let Some(config_file) = config_file {
        (
            config_file
                .parent()
                .ok_or_eyre("config file has no parent directory")?
                .to_path_buf(),
            config_file,
        )
    } else {
        let mut config_dir = dirs::config_dir().ok_or_eyre("Couldn't determine user config dir")?;
        config_dir.push("jellyhaj");
        let config_file = config_dir.join("config.toml");
        (config_dir, config_file)
    };

    let mut config: ConfigFile = if config_file.exists() {
        info!("loading config from {}.", config_file.display());
        toml::from_str(&std::fs::read_to_string(config_file).context("reading config file")?)?
    } else {
        Default::default()
    };
    if config.keybinds_file.is_empty() {
        config.keybinds_file = config_dir.join("keybinds.toml");
    } else if !config.keybinds_file.is_absolute() {
        config.keybinds_file = config_dir.join(config.keybinds_file);
    }
    if config.effects_file.is_empty() {
        config.effects_file = config_dir.join("effects.toml");
    } else if !config.effects_file.is_absolute() {
        config.effects_file = config_dir.join(config.effects_file);
    }
    if config.db_file.is_empty() {
        let mut db_file = dirs::cache_dir().ok_or_eyre("unable to detect cache dir")?;
        db_file.push("jellyhaj.sqlite");
        config.db_file = db_file;
    }
    Ok(config)
}

#[instrument]
#[allow(clippy::equatable_if_let)]
pub fn old_init_config(config_file: Option<PathBuf>) -> Result<Config> {
    let (config_dir, config_file) = if let Some(config_file) = config_file {
        (
            config_file
                .parent()
                .ok_or_eyre("config file has no parent directory")?
                .to_path_buf(),
            config_file,
        )
    } else {
        let mut config_dir = dirs::config_dir().ok_or_eyre("Couldn't determine user config dir")?;
        config_dir.push("jellyhaj");
        let mut config_file = config_dir.clone();
        config_file.push("config.toml");
        (config_dir, config_file)
    };

    let config: ConfigFile = if config_file.exists() {
        info!("loading config from {}.", config_file.display());
        toml::from_str(&std::fs::read_to_string(config_file).context("reading config file")?)
    } else {
        info!("loading default config file.");
        toml::from_str(include_str!("../config.toml"))
    }
    .context("parsing config")?;

    let default_keybinds = keybinds::from_str(include_str!("../keybinds.toml"), false)
        .context("parsing default keybinds")?;
    let (keybinds, help_prefixes) = if let Some(keybinds_file) = config.keybinds_file {
        let keybinds = if keybinds_file.is_absolute() {
            keybinds_file
        } else {
            let mut file = config_dir.clone();
            file.push(keybinds_file);
            file
        };
        keybinds::from_file(keybinds, false, default_keybinds.0).context("parsing keybindings")?
    } else if !use_builtin
        && let mut keybinds_file = config_dir.clone()
        && let () = keybinds_file.push("keybinds.toml")
        && keybinds_file.exists()
    {
        keybinds::from_file(keybinds_file, false, default_keybinds.0)
            .context("parsing keybindings")?
    } else {
        default_keybinds
    };

    let effects = if let Some(effects_file) = config.effects_file {
        let file = if effects_file.is_absolute() {
            effects_file
        } else {
            let mut file = config_dir.clone();
            file.push(effects_file);
            file
        };
        let content = std::fs::read_to_string(file).context("reading effects file")?;
        EffectStore::parse(&content)
    } else if !use_builtin
        && let mut effects_file = config_dir.clone()
        && let () = effects_file.push("effects.toml")
        && effects_file.exists()
    {
        let content = std::fs::read_to_string(effects_file).context("reading effects file")?;
        EffectStore::parse(&content)
    } else {
        EffectStore::parse(include_str!("../effects.toml"))
    }
    .context("parsing effects")?;

    let login_file = if let Some(login_file) = config.login_file {
        if login_file.is_absolute() {
            login_file
        } else {
            let mut file = config_dir;
            file.push(&login_file);
            file
        }
    } else {
        let mut login_file = config_dir;
        login_file.push("login.toml");
        login_file
    };

    Ok(Config {
        login_file,
        hwdec: config.hwdec.unwrap_or_else(|| "auto-safe".to_owned()),
        keybinds,
        mpv_log_level: config.mpv_log_level.unwrap_or_else(|| "info".to_owned()),
        mpv_profiles: config.mpv_profiles,
        help_prefixes,
        mpv_config_file: config.mpv_config_file,
        entry_image_width: config.entry_image_width.unwrap_or(32),
        concurrent_jellyfin_connections: config.concurrent_jellyfin_connections.unwrap_or(2),
        fetch_timeout: config.fetch_timeout.unwrap_or(15),
        effects,
        store_access_token: config.store_access_token.unwrap_or(false),
        dev_store_jellyfin_events: config.dev_store_jellyfin_events,
        editor: config.editor.into(),
        force_image_fallback: config.force_image_fallback,
    })
}

pub fn check_config_file(file: PathBuf) -> Result<()> {
    init_config(Some(file), false)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::init_config;
    use color_eyre::Result;
    #[test]
    fn check_default_config() -> Result<()> {
        init_config(None, true)?;
        Ok(())
    }
}
