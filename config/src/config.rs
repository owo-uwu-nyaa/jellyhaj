use std::{cell::RefCell, fs, path::PathBuf, rc::Rc, sync::Arc};

use color_eyre::{
    Result, Section,
    eyre::{Context, eyre},
};
use serde::Deserialize;
use toml_edit::{DocumentMut, Item, Value};

type RC<C> = Rc<RefCell<C>>;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub general: RC<GeneralConfig>,
    pub mpv: RC<MpvConfig>,
    pub jellyfin: RC<JellyfinConfig>,
    pub display: RC<DisplayConfig>,
}

pub struct ConfigFile {
    path: PathBuf,
    document: RefCell<DocumentMut>,
}

impl ConfigFile {
    pub fn new(path: PathBuf) -> Result<Self> {
        let context = || format!("reading config file {}", path.display());
        let document: DocumentMut = fs::read_to_string(&path)
            .with_context(context)?
            .parse()
            .with_context(context)?;
        Ok(Self {
            path,
            document: RefCell::new(document),
        })
    }
    async fn write(&self) -> Result<()> {
        let new = self.document.borrow().to_string();
        tokio::fs::write(&self.path, new)
            .await
            .with_context(|| format!("writing config file {}", self.path.display()))
    }
}

macro_rules! replace {
    ($table: expr, $s: expr, $f: ident, $field: ident) => {
        if let Some(v) = $table.$f(stringify!($field))? {
            $s.$field = v;
        }
    };
}

macro_rules! update {
    ($table: expr, $s: expr, $o: expr, $m: expr , $field: ident) => {
        if $s.$field != $o.$field {
            $s.$field = $o.$field;
            $table.insert(stringify!($field), $m($s.$field.clone()));
        }
    };
}

#[derive(Debug, Deserialize, Clone)]
pub struct GeneralConfig {
    pub keybinds_file: PathBuf,
    pub effects_file: PathBuf,
}

impl GeneralConfig {
    fn parse_user_config(&mut self, table: &dyn TableExt) -> Result<()> {
        replace!(table, self, get_path, keybinds_file);
        replace!(table, self, get_path, effects_file);
        Ok(())
    }
    pub async fn update(&mut self, new: Self, file: &ConfigFile) -> Result<()> {
        {
            let mut doc = file.document.borrow_mut();
            let table = doc.table_mut("general")?;
            update!(
                table,
                self,
                new,
                |v: PathBuf| v.into_string().expect("should be valid utf-8").into(),
                keybinds_file
            );
            update!(
                table,
                self,
                new,
                |v: PathBuf| v.into_string().expect("should be valid utf-8").into(),
                effects_file
            );
        }
        file.write().await
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct MpvConfig {
    pub hwdec: String,
    pub log_level: String,
    pub profiles: Vec<String>,
    pub config_file: PathBuf,
}

impl MpvConfig {
    fn parse_user_config(&mut self, table: &dyn TableExt) -> Result<()> {
        replace!(table, self, get_string, hwdec);
        replace!(table, self, get_string, log_level);
        replace!(table, self, get_string_vec, profiles);
        replace!(table, self, get_path, config_file);
        Ok(())
    }
    pub async fn update(&mut self, new: Self, file: &ConfigFile) -> Result<()> {
        {
            let mut doc = file.document.borrow_mut();
            let table = doc.table_mut("mpv")?;
            update!(table, self, new, Into::into, hwdec);
            update!(table, self, new, Into::into, log_level);
            update!(
                table,
                self,
                new,
                |v: Vec<String>| v
                    .into_iter()
                    .map(Value::from)
                    .collect::<toml_edit::Array>()
                    .into(),
                profiles
            );
            update!(
                table,
                self,
                new,
                |v: PathBuf| v.into_string().expect("should be valid utf-8").into(),
                config_file
            );
        }
        file.write().await
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct JellyfinConfig {
    pub login_file: PathBuf,
    pub concurrent_connections: u8,
    pub fetch_timeout: u16,
    pub store_access_token: bool,
    pub dev_store_events: bool,
}

impl JellyfinConfig {
    fn parse_user_config(&mut self, table: &dyn TableExt) -> Result<()> {
        replace!(table, self, get_path, login_file);
        replace!(table, self, get_u8, concurrent_connections);
        replace!(table, self, get_u16, fetch_timeout);
        replace!(table, self, get_bool, store_access_token);
        replace!(table, self, get_bool, dev_store_events);
        Ok(())
    }
    pub async fn update(&mut self, new: Self, file: &ConfigFile) -> Result<()> {
        {
            let mut doc = file.document.borrow_mut();
            let table = doc.table_mut("jellyfin")?;
            update!(
                table,
                self,
                new,
                |v: PathBuf| v.into_string().expect("should be valid utf-8").into(),
                login_file
            );

            update!(
                table,
                self,
                new,
                |i| i64::from(i).into(),
                concurrent_connections
            );
            update!(table, self, new, |i| i64::from(i).into(), fetch_timeout);
            update!(table, self, new, Into::into, store_access_token);
            update!(table, self, new, Into::into, dev_store_events);
        }
        file.write().await
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct DisplayConfig {
    pub entry_image_width: u16,
    pub editor: Arc<[String]>,
    pub force_image_fallback: bool,
}
impl DisplayConfig {
    fn parse_user_config(&mut self, table: &dyn TableExt) -> Result<()> {
        replace!(table, self, get_u16, entry_image_width);
        replace!(table, self, get_string_slice, editor);
        replace!(table, self, get_bool, force_image_fallback);
        Ok(())
    }
    pub async fn update(&mut self, new: Self, file: &ConfigFile) -> Result<()> {
        {
            let mut doc = file.document.borrow_mut();
            let table = doc.table_mut("jellyfin")?;
            update!(table, self, new, |i| i64::from(i).into(), entry_image_width);
            update!(
                table,
                self,
                new,
                |v: Arc<[String]>| v
                    .iter()
                    .map(Value::from)
                    .collect::<toml_edit::Array>()
                    .into(),
                editor
            );
            update!(table, self, new, Into::into, force_image_fallback);
        }
        file.write().await
    }
}

fn str_from_val(value: &Value) -> Result<String> {
    match value {
        Value::String(s) => Ok(s.value().clone()),
        _ => Err(eyre!("expected string, found {}", value.type_name())),
    }
}

fn str_vec_from_val(value: &Value) -> Result<Vec<String>> {
    match value {
        Value::Array(a) => a.iter().map(str_from_val).collect(),
        _ => Err(eyre!("expected array, found {}", value.type_name())),
    }
}

fn int_from_val(value: &Value) -> Result<i64> {
    match value {
        Value::Integer(s) => Ok(*s.value()),
        _ => Err(eyre!("expected integer, found {}", value.type_name())),
    }
}

fn bool_from_val(value: &Value) -> Result<bool> {
    match value {
        Value::Boolean(s) => Ok(*s.value()),
        _ => Err(eyre!("expected boolean, found {}", value.type_name())),
    }
}

fn u8_from_val(value: &Value) -> Result<u8> {
    int_from_val(value)?
        .try_into()
        .map_err(|_| eyre!("unable to convert integer to u8"))
}

fn u16_from_val(value: &Value) -> Result<u16> {
    int_from_val(value)?
        .try_into()
        .map_err(|_| eyre!("unable to convert integer to u8"))
}

trait TableExt: toml_edit::TableLike {
    fn get_table_and(
        &self,
        key: &str,
        f: &mut dyn FnMut(&dyn TableExt) -> Result<()>,
    ) -> Result<()>;

    fn table_mut(&mut self, key: &str) -> Result<&mut dyn TableExt>;

    fn get_val(&self, key: &str) -> Result<Option<&Value>>;
    fn get_string(&self, key: &str) -> Result<Option<String>> {
        match self.get_val(key) {
            Ok(Some(v)) => Ok(Some(str_from_val(v).with_note(|| format!("key: {key:?}"))?)),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn get_u8(&self, key: &str) -> Result<Option<u8>> {
        match self.get_val(key) {
            Ok(Some(v)) => Ok(Some(u8_from_val(v).with_note(|| format!("key: {key:?}"))?)),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn get_u16(&self, key: &str) -> Result<Option<u16>> {
        match self.get_val(key) {
            Ok(Some(v)) => Ok(Some(u16_from_val(v).with_note(|| format!("key: {key:?}"))?)),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn get_bool(&self, key: &str) -> Result<Option<bool>> {
        match self.get_val(key) {
            Ok(Some(v)) => Ok(Some(
                bool_from_val(v).with_note(|| format!("key: {key:?}"))?,
            )),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn get_path(&self, key: &str) -> Result<Option<PathBuf>> {
        self.get_string(key).map(|v| v.map(PathBuf::from))
    }
    fn get_string_vec(&self, key: &str) -> Result<Option<Vec<String>>> {
        match self.get_val(key) {
            Ok(Some(v)) => Ok(Some(
                str_vec_from_val(v).with_note(|| format!("key: {key:?}"))?,
            )),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn get_string_slice(&self, key: &str) -> Result<Option<Arc<[String]>>> {
        self.get_string_vec(key).map(|v| v.map(Arc::from))
    }
}

impl TableExt for toml_edit::Table {
    fn get_table_and(
        &self,
        key: &str,
        f: &mut dyn FnMut(&dyn TableExt) -> Result<()>,
    ) -> Result<()> {
        match self.get(key) {
            Some(i) => match i {
                Item::None => Ok(()),
                Item::Value(value) => match value {
                    Value::String(_)
                    | Value::Integer(_)
                    | Value::Float(_)
                    | Value::Boolean(_)
                    | Value::Datetime(_)
                    | Value::Array(_) => Err(eyre!("expected table, found {}", value.type_name()))
                        .with_note(|| format!("key: {key:?}")),
                    Value::InlineTable(inline_table) => f(inline_table),
                },
                Item::Table(table) => f(table),
                Item::ArrayOfTables(_) => Err(eyre!("found array of table instead of table"))
                    .with_note(|| format!("key: {key:?}")),
            },
            None => Ok(()),
        }
    }

    fn get_val(&self, key: &str) -> Result<Option<&Value>> {
        match self.get(key) {
            Some(Item::Value(v)) => Ok(Some(v)),
            Some(Item::Table(_)) => {
                Err(eyre!("expected value, found table")).with_note(|| format!("key: {key:?}"))
            }
            Some(Item::ArrayOfTables(_)) => Err(eyre!("expected value, found array of tables"))
                .with_note(|| format!("key: {key:?}")),
            Some(Item::None) | None => Ok(None),
        }
    }

    fn table_mut(&mut self, key: &str) -> Result<&mut dyn TableExt> {
        let e = 'e: {
            match self.entry(key).or_insert(Item::Table(Self::new())) {
                v @ Item::None => {
                    *v = Item::Table(Self::new());
                    let Item::Table(t) = v else { unreachable!() };
                    return Ok(t);
                }
                Item::Value(value) => match value {
                    Value::String(_)
                    | Value::Integer(_)
                    | Value::Float(_)
                    | Value::Boolean(_)
                    | Value::Datetime(_)
                    | Value::Array(_) => {
                        break 'e eyre!("expected table, found {}", value.type_name());
                    }
                    Value::InlineTable(inline_table) => return Ok(inline_table),
                },
                Item::Table(table) => return Ok(table),
                Item::ArrayOfTables(_) => break 'e eyre!("found array of table instead of table"),
            }
        };
        Err(e).with_note(|| format!("key: {key:?}"))
    }
}

impl TableExt for toml_edit::InlineTable {
    fn get_table_and(
        &self,
        key: &str,
        f: &mut dyn FnMut(&dyn TableExt) -> Result<()>,
    ) -> Result<()> {
        match self.get(key) {
            Some(value) => match value {
                Value::String(_)
                | Value::Integer(_)
                | Value::Float(_)
                | Value::Boolean(_)
                | Value::Datetime(_)
                | Value::Array(_) => Err(eyre!("expected table, found {}", value.type_name()))
                    .with_note(|| format!("key: {key:?}")),
                Value::InlineTable(inline_table) => f(inline_table),
            },
            None => Ok(()),
        }
    }

    fn get_val(&self, key: &str) -> Result<Option<&Value>> {
        match self.get(key) {
            Some(v) => Ok(Some(v)),
            None => Ok(None),
        }
    }

    fn table_mut(&mut self, key: &str) -> Result<&mut dyn TableExt> {
        match self.entry(key).or_insert(Value::InlineTable(Self::new())) {
            v @ (Value::String(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Boolean(_)
            | Value::Datetime(_)
            | Value::Array(_)) => Err(eyre!("expected table, found {}", v.type_name()))
                .with_note(|| format!("key: {key:?}")),
            Value::InlineTable(inline_table) => Ok(inline_table),
        }
    }
}

impl Config {
    pub fn parse_user_config(&mut self, client_config: &ConfigFile) -> Result<()> {
        let client_config = client_config.document.borrow();
        client_config.get_table_and("general", &mut |t| {
            self.general.borrow_mut().parse_user_config(t)
        })?;
        client_config.get_table_and("mpv", &mut |t| self.mpv.borrow_mut().parse_user_config(t))?;
        client_config.get_table_and("jellyfin", &mut |t| {
            self.jellyfin.borrow_mut().parse_user_config(t)
        })?;
        client_config.get_table_and("display", &mut |t| {
            self.display.borrow_mut().parse_user_config(t)
        })?;
        Ok(())
    }
}

static DEFAULT_CONFIG: &str = include_str!("../config.toml");

impl Default for Config {
    fn default() -> Self {
        toml::from_str(DEFAULT_CONFIG).expect("default config is malformed")
    }
}

#[cfg(test)]
mod test {
    use crate::config::Config;

    #[test]
    fn parse_default_config() {
        Config::default();
    }
}
