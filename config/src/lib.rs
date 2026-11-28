use std::{fs, path::PathBuf};

use color_eyre::eyre::{Context, OptionExt, Result};
use serde::Deserialize;
use tracing::{info, instrument};

use cache::cache;
pub use keybinds::check_keybinds_file;

use crate::{
    cache::DB,
    config::{DisplayConfig, JellyfinConfig, MpvConfig},
    effects::EffectStore,
    keybind_defs::Keybinds,
    keybinds::DEFAULT_KEYBINDS_FILE,
};

mod cache;
pub mod config;
pub mod effects;
pub mod keybind_defs;
mod keybinds;

#[derive(Debug)]
pub struct Config {
    pub keybinds: Keybinds,
    pub effects: EffectStore,
    pub mpv: MpvConfig,
    pub display: DisplayConfig,
    pub jellyfin: JellyfinConfig,
}

#[derive(Debug, Deserialize, Default)]
pub struct ConfigFile {
    #[serde(default)]
    db: PathBuf,
    #[serde(default)]
    keybinds: PathBuf,
    #[serde(default)]
    effects: PathBuf,
}

impl ConfigFile {
    pub async fn build_config(&self) -> Result<(DB, Config)> {
        let _effects = effects::EffectStore::parse(&fs::read_to_string(&self.effects)?);
        let _keybinds = keybinds::from_file(
            &self.keybinds,
            false,
            keybinds::from_str(DEFAULT_KEYBINDS_FILE, true)?,
        )?;
        let db = cache(&self.db).await?;
        let (_mpv, _display, _jellyfin) = config::read_config(&db).await;
        todo!()
    }
}

#[instrument]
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
        ConfigFile::default()
    };
    if config.keybinds.is_empty() {
        config.keybinds = config_dir.join("keybinds.toml");
    } else if !config.keybinds.is_absolute() {
        config.keybinds = config_dir.join(config.keybinds);
    }
    if config.effects.is_empty() {
        config.effects = config_dir.join("effects.toml");
    } else if !config.effects.is_absolute() {
        config.effects = config_dir.join(config.effects);
    }
    if config.db.is_empty() {
        let mut db_file = dirs::cache_dir().ok_or_eyre("unable to detect cache dir")?;
        db_file.push("jellyhaj.sqlite");
        config.db = db_file;
    }
    Ok(config)
}

pub fn check_config_file(file: PathBuf) -> Result<()> {
    init_config(Some(file))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::init_config;
    use color_eyre::Result;
    #[test]
    fn check_default_config() -> Result<()> {
        init_config(None)?;
        Ok(())
    }
}
