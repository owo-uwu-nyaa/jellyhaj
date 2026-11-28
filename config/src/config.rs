use std::path::PathBuf;

use crate::cache::DB;

trait ConfigStorage {
    async fn get_string(name: &str) -> Option<String>;
}

impl ConfigStorage for DB {}

pub struct MpvConfig {
    pub hwdec: String,
    pub mpv_log_level: String,
    pub mpv_profiles: Vec<String>,
    pub mpv_config_file: Option<PathBuf>,
}
