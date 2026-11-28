use crate::cache::{DB, in_memory_db};
use color_eyre::Result;
use futures_util::FutureExt;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::{SqliteConnection, types::Json};
use std::{
    any::{TypeId, type_name},
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
};

pub trait FromStorage {
    async fn get_from_storage(db: &mut SqliteConnection, reg: Reg<'_>) -> Self;
    async fn update_storage(&self, original: &Self, db: &mut SqliteConnection) -> Result<()>;
}

pub type DeserializeTest = fn(Value) -> bool;

pub trait ConfigRegistry {
    fn register_type(&mut self, ty: TypeId, name: &'static str, deserialize_test: DeserializeTest);
    fn register_val(&mut self, ty: TypeId, name: &'static str);
}

type Reg<'r> = &'r mut dyn ConfigRegistry;

fn register_config<T: DeserializeOwned + 'static>(name: &'static str, reg: Reg<'_>) {
    fn deserialize_test<T: DeserializeOwned>(val: Value) -> bool {
        serde_json::from_value::<T>(val).is_ok()
    }
    reg.register_type(TypeId::of::<T>(), type_name::<T>(), deserialize_test::<T>);
    reg.register_val(TypeId::of::<T>(), name);
}

#[track_caller]
fn handle_res<T>(v: sqlx::Result<Option<T>>) -> Option<T> {
    match v {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("error reading stored config value: {e:?}");
            None
        }
    }
}

fn get_string(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
    name: &'static str,
) -> impl Future<Output = Option<String>> {
    register_config::<String>(name, reg);
    sqlx::query_scalar!(
        r#"select val as "val: Json<String>" from config where config_name=?"#,
        name
    )
    .fetch_optional(db)
    .map(|j| handle_res(j).map(|j| j.0))
}
fn get_string_vec(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
    name: &'static str,
) -> impl Future<Output = Option<Vec<String>>> {
    register_config::<Vec<String>>(name, reg);
    sqlx::query_scalar!(
        r#"select val as "val: Json<Vec<String>>" from config where config_name=?"#,
        name
    )
    .fetch_optional(db)
    .map(|j| handle_res(j).map(|j| j.0))
}
fn get_u8(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
    name: &'static str,
) -> impl Future<Output = Option<u8>> {
    register_config::<u8>(name, reg);
    sqlx::query_scalar!(
        r#"select val as "val: Json<u8>" from config where config_name=?"#,
        name
    )
    .fetch_optional(db)
    .map(|j| handle_res(j).map(|j| j.0))
}
fn get_u16(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
    name: &'static str,
) -> impl Future<Output = Option<u16>> {
    register_config::<u16>(name, reg);
    sqlx::query_scalar!(
        r#"select val as "val: Json<u16>" from config where config_name=?"#,
        name
    )
    .fetch_optional(db)
    .map(|j| handle_res(j).map(|j| j.0))
}
fn get_bool(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
    name: &'static str,
) -> impl Future<Output = Option<bool>> {
    register_config::<bool>(name, reg);
    sqlx::query_scalar!(
        r#"select val as "val: Json<bool>" from config where config_name=?"#,
        name
    )
    .fetch_optional(db)
    .map(|j| handle_res(j).map(|j| j.0))
}

async fn store_val<T: Serialize>(
    db: &mut SqliteConnection,
    val: &T,
    name: &'static str,
    version: u8,
) -> Result<()> {
    let val = &serde_json::to_string(val)?;
    sqlx::query!(
        "insert or replace into config (config_name,val,version) values (?,?,?)",
        name,
        val,
        version
    )
    .execute(db)
    .await?;
    Ok(())
}

fn delete_val(db: &mut SqliteConnection, name: &'static str) -> impl Future<Output = Result<()>> {
    sqlx::query!("delete from config where config_name=?", name)
        .execute(db)
        .map(|v| match v {
            Ok(_) => Ok(()),
            Err(e) => Err(e.into()),
        })
}

#[derive(Debug)]
pub struct MpvConfig {
    pub hwdec: String,
    pub log_level: String,
    pub profiles: Vec<String>,
    pub config_file: Option<PathBuf>,
}

impl FromStorage for MpvConfig {
    async fn get_from_storage(db: &mut SqliteConnection, reg: Reg<'_>) -> Self {
        let hwdec = get_string(db, reg, "mpv.hwdec")
            .await
            .unwrap_or_else(|| "auto-safe".to_owned());
        let log_level = get_string(db, reg, "mpv.log_level")
            .await
            .unwrap_or_else(|| "info".to_owned());
        let profiles = get_string_vec(db, reg, "mpv.profiles")
            .await
            .unwrap_or_default();
        let config_file = get_string(db, reg, "mpv.config_file").await.map(Into::into);
        Self {
            hwdec,
            log_level,
            profiles,
            config_file,
        }
    }

    async fn update_storage(&self, original: &Self, db: &mut SqliteConnection) -> Result<()> {
        if self.hwdec != original.hwdec {
            if self.hwdec == "auto-safe" {
                delete_val(db, "mpv.hwdec").await
            } else {
                store_val(db, &self.hwdec, "mpv.hwdec", 1).await
            }?;
        }
        if self.log_level != original.log_level {
            if self.log_level == "info" {
                delete_val(db, "mpv.log_level").await
            } else {
                store_val(db, &self.log_level, "mpv.log_level", 1).await
            }?;
        }
        if self.profiles != original.profiles {
            if self.profiles.is_empty() {
                delete_val(db, "mpv.profiles").await
            } else {
                store_val(db, &self.profiles, "mpv.profiles", 1).await
            }?;
        }
        if self.config_file != original.config_file {
            if let Some(f) = &self.config_file {
                store_val(db, f, "mpv.config_file", 1).await
            } else {
                delete_val(db, "mpv.config_file").await
            }?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct DisplayConfig {
    pub entry_image_width: u16,
    pub editor: Arc<[String]>,
    pub force_image_fallback: bool,
}

impl FromStorage for DisplayConfig {
    async fn get_from_storage(db: &mut SqliteConnection, reg: Reg<'_>) -> Self {
        let entry_image_width = get_u16(db, reg, "display.entry_image_width")
            .await
            .unwrap_or(32);
        let editor = get_string_vec(db, reg, "display.editor")
            .await
            .unwrap_or_default()
            .into();
        let force_image_fallback = get_bool(db, reg, "display.force_image_fallback")
            .await
            .unwrap_or(false);
        Self {
            entry_image_width,
            editor,
            force_image_fallback,
        }
    }

    async fn update_storage(&self, original: &Self, db: &mut SqliteConnection) -> Result<()> {
        if self.entry_image_width != original.entry_image_width {
            if self.entry_image_width == 32 {
                delete_val(db, "display.entry_image_width").await
            } else {
                store_val(db, &self.entry_image_width, "display.entry_image_width", 1).await
            }?;
        }
        if self.editor != original.editor {
            if self.editor.is_empty() {
                delete_val(db, "display.editor").await
            } else {
                store_val(db, &self.editor, "display.editor", 1).await
            }?;
        }
        if self.force_image_fallback != original.force_image_fallback {
            if self.force_image_fallback {
                store_val(db, &true, "display.force_image_fallback", 1).await
            } else {
                delete_val(db, "display.force_image_fallback").await
            }?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct JellyfinConfig {
    pub concurrent_connections: u8,
    pub store_access_token: bool,
    pub dev_store_events: bool,
    pub fetch_timeout: u16,
}

impl FromStorage for JellyfinConfig {
    async fn get_from_storage(db: &mut SqliteConnection, reg: Reg<'_>) -> Self {
        let concurrent_connections = get_u8(db, reg, "jellyfin.concurrent_connections")
            .await
            .unwrap_or(2);
        let store_access_token = get_bool(db, reg, "jellyfin.store_access_token")
            .await
            .unwrap_or(false);
        let dev_store_events = get_bool(db, reg, "jellyfin.dev.store_events")
            .await
            .unwrap_or(false);
        let fetch_timeout = get_u16(db, reg, "jellyfin.fetch_timeout")
            .await
            .unwrap_or(15);
        Self {
            concurrent_connections,
            store_access_token,
            dev_store_events,
            fetch_timeout,
        }
    }

    async fn update_storage(&self, original: &Self, db: &mut SqliteConnection) -> Result<()> {
        if self.concurrent_connections != original.concurrent_connections {
            if self.concurrent_connections == 2 {
                delete_val(db, "jellyfin.concurrent_connections").await
            } else {
                store_val(
                    db,
                    &self.concurrent_connections,
                    "jellyfin.concurrent_connections",
                    1,
                )
                .await
            }?;
        }
        if self.store_access_token != original.store_access_token {
            if self.store_access_token {
                store_val(db, &true, "jellyfin.store_access_token", 1).await
            } else {
                delete_val(db, "jellyfin.store_access_token").await
            }?;
        }
        if self.dev_store_events != original.dev_store_events {
            if self.dev_store_events {
                store_val(db, &true, "jellyfin.dev.store_events", 1).await
            } else {
                delete_val(db, "jellyfin.dev.store_events").await
            }?;
        }
        if self.fetch_timeout != original.fetch_timeout {
            if self.fetch_timeout == 15 {
                delete_val(db, "jellyfin.fetch_timeout").await
            } else {
                store_val(db, &self.fetch_timeout, "jellyfin.fetch_timeout", 1).await
            }?;
        }
        Ok(())
    }
}

async fn read_config_inner(
    db: &mut SqliteConnection,
    reg: Reg<'_>,
) -> (MpvConfig, DisplayConfig, JellyfinConfig) {
    (
        MpvConfig::get_from_storage(db, reg).await,
        DisplayConfig::get_from_storage(db, reg).await,
        JellyfinConfig::get_from_storage(db, reg).await,
    )
}

struct NoOpRegistry;
impl ConfigRegistry for NoOpRegistry {
    fn register_type(
        &mut self,
        _ty: TypeId,
        _name: &'static str,
        _deserialize_test: fn(Value) -> bool,
    ) {
    }
    fn register_val(&mut self, _ty: TypeId, _name: &'static str) {}
}

#[derive(Debug, Default)]
pub struct ConfigValues {
    /// Map of config values to `type_id`
    pub values: HashMap<&'static str, TypeId>,
    /// Map of `type_id` to type name and value test function
    pub types: HashMap<TypeId, (&'static str, DeserializeTest)>,
}

impl ConfigRegistry for ConfigValues {
    fn register_type(
        &mut self,
        ty: TypeId,
        name: &'static str,
        deserialize_test: fn(Value) -> bool,
    ) {
        self.types.insert(ty, (name, deserialize_test));
    }

    fn register_val(&mut self, ty: TypeId, name: &'static str) {
        self.values.insert(name, ty);
    }
}

pub async fn read_config(db: &DB) -> (MpvConfig, DisplayConfig, JellyfinConfig) {
    let mut db = db.lock().await;
    read_config_inner(&mut db, &mut NoOpRegistry).await
}

pub async fn collect_config_values() -> ConfigValues {
    let mut values = ConfigValues::default();
    let mut db = in_memory_db().await;
    read_config_inner(&mut db, &mut values).await;
    values
}
