//! The SQLite database Janus keeps, without what its rows mean: opening it with the upgrade the
//! caller brings (`Db::open_with`), the connection, reading rows, and the setup objects of
//! `configs` (`Setting`, `AppSetting`, `ConfigKind`) with their registered shapes (`shape`). The
//! queries of runs, Solos, events and each feature's tables are the features' own.

use anyhow::{Context, Result};
use janus_base::layout::Layout;
use janus_base::wire_enum;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};

pub mod dump;
pub mod shape;
pub mod testkit;

/// A setting stored as one row of `configs`: its kind and its id.
pub trait Setting: Serialize + serde::de::DeserializeOwned {
    const KIND: ConfigKind;
    fn id(&self) -> &str;
}

/// A setting that is the one row of its kind (`configs` row `KIND`, id `app`): the app's
/// language and time zone, the library's settings, the steward's
/// settings. `Default` is what it is before the person sets it.
pub trait AppSetting: Serialize + serde::de::DeserializeOwned + Default {
    const KIND: ConfigKind;
}

/// The id of the one row of an `AppSetting`.
const APP_SETTING: &str = "app";

wire_enum! {
    /// What a row of `configs` is (`configs.kind`): the setup objects, the library's items and
    /// sources, project Loops, the hidden paths of the person's home, and Janus's own marks.
    pub enum ConfigKind {
        Agent = "agent",
        /// What an Agent reported of its account's quota (`janus_agents::quota::account::AgentQuota`).
        AgentQuota = "agent_quota",
        /// The version of a runtime the person switched to by hand (`janus_agents::runtimes::PinnedRuntime`).
        PinnedRuntime = "pinned_runtime",
        Employee = "employee",
        Project = "project",
        /// A project on its way from a Git repository, or why it never came
        /// (`janus_library::clone::ProjectClone`).
        ProjectClone = "project_clone",
        /// A project being deleted, until nothing of it is left (`janus_library::deletion::ProjectDeletion`).
        ProjectDeletion = "project_deletion",
        /// The order the person put the projects in (`janus_library::order::ProjectOrder`), one row; none
        /// means the newest first.
        ProjectOrder = "project_order",
        /// The changes a project's deletion kept as patches, until the person has seen where they
        /// are (`janus_library::deletion::KeptPatches`).
        KeptPatches = "kept_patches",
        /// A team the person named, for any project to use (`janus_library::preset::Preset`).
        Preset = "preset",
        Loop = "loop",
        /// A resource of the library (`janus_library::Resource`): a skill or an MCP server.
        Resource = "resource",
        LibrarySource = "library_source",
        HostEnv = "host_env",
        /// The language the app is used in (`lang`), one row; none means Chinese.
        Language = "language",
        /// The library's settings (`autoUpdate`: whether a source with news is fetched on its own),
        /// one row; none means auto-update off.
        LibrarySettings = "library_settings",
        /// The time zone Janus keeps time in (`zone`), one row; none follows the system.
        TimeZone = "time_zone",
        /// Whether other devices may open the Artifact pages (`janus_access::other_devices`), one
        /// row; none means they may.
        OtherDevices = "other_devices",
        /// Whether the first steps show (`janus_holding::get_started::Setting`), one row; none means
        /// until they are done.
        GetStarted = "get_started",
        /// The steward's settings (`steward::Settings`), one row.
        Steward = "steward",
        /// A source of the steward (`steward::Source`).
        StewardSource = "steward_source",
        /// Janus's own marks, such as `seeded` once the default employees were written.
        Meta = "meta",
    }
}

/// What is wrong with a setup object about to be written, in words; empty when it has the latest
/// shape. A test's database checks every write with one (`testkit::db`).
pub type Check = fn(ConfigKind, &Value) -> Vec<String>;

/// The database: one connection, which every read and write takes in turn.
pub struct Db {
    conn: Mutex<Connection>,
    /// Checks every setup object written; only a test's database has one.
    check: Option<Check>,
}

impl Db {
    /// Opens the database of `layout` with WAL and foreign keys on, and brings it up to this
    /// build's data version with `upgrade` (the service's migrations), saying what that did.
    pub fn open_with<R>(
        layout: &Layout,
        upgrade: impl FnOnce(&mut Connection, &Layout) -> Result<R>,
    ) -> Result<(Db, R)> {
        let path = layout.db();
        std::fs::create_dir_all(path.parent().context("data")?)?;
        let mut conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let report = upgrade(&mut conn, layout)?;
        Ok((Db { conn: Mutex::new(conn), check: None }, report))
    }

    /// The connection, held until the guard goes: a read or write, or a transaction
    /// (`conn().transaction()`), runs alone.
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap()
    }

    /// The data version of this database (`PRAGMA user_version`).
    pub fn data_version(&self) -> Result<u32> {
        Ok(self.conn().pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Every row `sql` selects with `params`, each read by `row`, gathered into `C` (a list, a map).
    pub fn rows<T, C: FromIterator<T>>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        row: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<C> {
        let conn = self.conn();
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params, row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A typed setting by id (`Setting`), or `None` when there is none.
    pub fn get<T: Setting>(&self, id: &str) -> Result<Option<T>> {
        self.get_config(T::KIND, id)?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| anyhow::anyhow!("{} {id} 读不出来：{e}", T::KIND))
    }

    /// An app-wide setting (`AppSetting`): its row, or its default when none is set. A row that
    /// cannot be read is an error, not the default.
    pub fn app_setting<T: AppSetting>(&self) -> Result<T> {
        self.app_setting_in(&self.conn())
    }

    /// `app_setting` on a connection or transaction already held (from `conn()`).
    pub fn app_setting_in<T: AppSetting>(&self, conn: &Connection) -> Result<T> {
        config_in(conn, T::KIND, APP_SETTING)?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| anyhow::anyhow!("{} 读不出来：{e}", T::KIND))
            .map(Option::unwrap_or_default)
    }

    /// An app-wide setting, for code that goes on without it: a row that cannot be read is
    /// logged and taken as the default.
    pub fn app_setting_or_default<T: AppSetting>(&self) -> T {
        janus_base::config::logged(self.app_setting(), &format!("reading the {} setting", T::KIND)).unwrap_or_default()
    }

    pub fn put_app_setting<T: AppSetting>(&self, setting: &T, now: i64) -> Result<()> {
        self.put_app_setting_in(&self.conn(), setting, now)
    }

    /// `put_app_setting` on a connection or transaction already held (from `conn()`).
    pub fn put_app_setting_in<T: AppSetting>(&self, conn: &Connection, setting: &T, now: i64) -> Result<()> {
        self.put_config_in(conn, T::KIND, APP_SETTING, &serde_json::to_value(setting)?, now)
    }

    /// Every setting of a type, oldest first.
    pub fn list<T: Setting>(&self) -> Result<Vec<T>> {
        Self::list_in(&self.conn())
    }

    /// `list` on a connection or transaction already held (from `conn()`).
    pub fn list_in<T: Setting>(conn: &Connection) -> Result<Vec<T>> {
        configs_in(conn, T::KIND)?.into_iter().map(|v| Ok(serde_json::from_value(v)?)).collect()
    }

    /// Store a typed setting under its own id.
    pub fn put<T: Setting>(&self, setting: &T, now: i64) -> Result<()> {
        self.put_config(T::KIND, setting.id(), &serde_json::to_value(setting)?, now)
    }

    /// `put` on a connection or transaction already held (from `conn()`).
    pub fn put_in<T: Setting>(&self, conn: &Connection, setting: &T, now: i64) -> Result<()> {
        self.put_config_in(conn, T::KIND, setting.id(), &serde_json::to_value(setting)?, now)
    }

    /// Store a typed setting only if it is still there; whether it was comes back. An edit that
    /// raced a removal does not bring the setting back.
    pub fn replace<T: Setting>(&self, setting: &T, now: i64) -> Result<bool> {
        let data = serde_json::to_value(setting)?;
        self.checked(T::KIND, setting.id(), &data);
        let n = self.conn().execute(
            "UPDATE configs SET data = ?3, updated_at = ?4 WHERE kind = ?1 AND id = ?2",
            params![T::KIND.as_str(), setting.id(), data.to_string(), now],
        )?;
        Ok(n > 0)
    }

    pub fn put_config(&self, kind: ConfigKind, id: &str, data: &Value, now: i64) -> Result<()> {
        self.put_config_in(&self.conn(), kind, id, data, now)
    }

    /// `put_config` on a connection or transaction already held (from `conn()`).
    pub fn put_config_in(&self, conn: &Connection, kind: ConfigKind, id: &str, data: &Value, now: i64) -> Result<()> {
        self.checked(kind, id, data);
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (kind, id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
            params![kind.as_str(), id, data.to_string(), now],
        )?;
        Ok(())
    }

    pub fn get_config(&self, kind: ConfigKind, id: &str) -> Result<Option<Value>> {
        config_in(&self.conn(), kind, id)
    }

    pub fn list_config(&self, kind: ConfigKind) -> Result<Vec<Value>> {
        configs_in(&self.conn(), kind)
    }

    pub fn delete_config(&self, kind: ConfigKind, id: &str) -> Result<()> {
        Db::delete_config_in(&self.conn(), kind, id)
    }

    /// `delete_config` in a transaction of the caller's.
    pub fn delete_config_in(conn: &Connection, kind: ConfigKind, id: &str) -> Result<()> {
        conn.execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", params![kind.as_str(), id])?;
        Ok(())
    }

    /// In a test's database, every write must have the shape the current migrations leave behind.
    fn checked(&self, kind: ConfigKind, id: &str, data: &Value) {
        if let Some(check) = self.check {
            let problems = check(kind, data);
            assert!(problems.is_empty(), "{kind} {id} 的字段不符合登记的数据结构：{problems:?}");
        }
    }
}

fn config_in(conn: &Connection, kind: ConfigKind, id: &str) -> Result<Option<Value>> {
    let mut stmt = conn.prepare("SELECT data FROM configs WHERE kind = ?1 AND id = ?2")?;
    let mut rows = stmt.query(params![kind.as_str(), id])?;
    Ok(match rows.next()? {
        Some(row) => Some(serde_json::from_str(&row.get::<_, String>(0)?)?),
        None => None,
    })
}

fn configs_in(conn: &Connection, kind: ConfigKind) -> Result<Vec<Value>> {
    let mut stmt = conn.prepare("SELECT data FROM configs WHERE kind = ?1 ORDER BY rowid")?;
    let rows = stmt.query_map(params![kind.as_str()], |r| r.get::<_, String>(0))?;
    rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
}

/// A status as SQL writes it (`'queued'`), from its enum: no query names a status by hand
/// (`architecture.rs` checks).
pub fn sql_status(status: &'static str) -> String {
    format!("'{status}'")
}

/// A stored string as the wire enum it names; a string no value has is an error, not a default.
pub fn wire<T>(r: &rusqlite::Row<'_>, i: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let s = r.get::<_, String>(i)?;
    parse(&s).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, format!("不认识的值 {s}").into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A one-row setting is its default until set, under the one id every such setting has; a
    /// row that cannot be read is an error, which code that goes on without it logs.
    #[test]
    fn an_app_setting_is_its_default_until_set_and_a_broken_one_is_an_error() {
        #[derive(Serialize, serde::Deserialize, Default, Debug, PartialEq)]
        struct Sample {
            enabled: bool,
        }
        impl AppSetting for Sample {
            const KIND: ConfigKind = ConfigKind::LibrarySettings;
        }
        let db = testkit::db(&Layout::new(janus_base::testkit::scratch::dir("app-settings")), |_, _| vec![]);
        assert_eq!(db.app_setting::<Sample>().unwrap(), Sample::default());
        db.put_app_setting(&Sample { enabled: true }, 1).unwrap();
        assert_eq!(db.app_setting::<Sample>().unwrap(), Sample { enabled: true });
        assert_eq!(db.get_config(ConfigKind::LibrarySettings, "app").unwrap(), Some(json!({ "enabled": true })));
        db.put_config(ConfigKind::LibrarySettings, "app", &json!({ "enabled": "yes" }), 2).unwrap();
        assert!(db.app_setting::<Sample>().is_err());
        assert_eq!(db.app_setting_or_default::<Sample>(), Sample::default());
    }
}
