use std::path::Path;

use color_eyre::{Result, eyre::Context};

use crate::keybind_defs::Keybinds;

pub static DEFAULT_KEYBINDS_FILE: &str = include_str!("../keybinds.toml");

pub fn check_keybinds_file(file: impl AsRef<Path>) -> Result<()> {
    from_file(file, true, from_str(DEFAULT_KEYBINDS_FILE, true)?)?;
    Ok(())
}

pub fn from_str(config: impl AsRef<str>, strict: bool) -> Result<Keybinds> {
    let config = toml::from_str(config.as_ref()).context("de-serializing keybinds")?;
    let binds = Keybinds::from_config(config, strict).context("checking keybinds")?;
    Ok(binds)
}

pub fn from_file(config: impl AsRef<Path>, strict: bool, default: Keybinds) -> Result<Keybinds> {
    let config = std::fs::read_to_string(config).context("reading keybinds file")?;
    let config = toml::from_str(config.as_ref()).context("de-serializing keybinds")?;
    let binds =
        Keybinds::from_config_with_default(config, strict, default).context("checking keybinds")?;
    Ok(binds)
}

#[cfg(test)]
mod tests {
    use super::Keybinds;
    use crate::keybinds::{DEFAULT_KEYBINDS_FILE, from_str};
    use color_eyre::Result;
    #[test]
    fn check_default_keybinds() -> Result<()> {
        from_str(DEFAULT_KEYBINDS_FILE, true)?;
        Ok(())
    }
    #[test]
    fn check_commands_unique() {
        Keybinds::assert_uniqueness();
    }
}
