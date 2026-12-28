//! What tests above the kernel share: a kernel or a database of their own, and the record-log
//! writes only a test makes (a record that starts as it likes, a status set without the legal
//! moves), and a part's routes served as the service serves them (`serve`).

use crate::{Config, Kernel};
use anyhow::Result;
use janus_base::layout::Layout;
use janus_model::record::RecordKind;
use janus_model::record::status::RecordStatus;
use janus_store::Db;
use rusqlite::params;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// A test's database of its own in a fresh home named after `name` (`janus_store::testkit::db`,
/// checking no setup object), and the home.
pub fn temp_db(name: &str) -> (Db, PathBuf) {
    let home = janus_base::testkit::scratch::dir(&format!("db-{name}"));
    (janus_store::testkit::db(&Layout::new(&home), |_, _| Vec::new()), home)
}

/// A kernel over a test's database of its own, with no listener and no built-in files.
pub fn kernel(name: &str) -> Arc<Kernel> {
    let (db, home) = temp_db(name);
    let cfg = Config {
        layout: Layout::new(&home),
        addr: "127.0.0.1:7878".into(),
        node: "node".into(),
        host_home: home.join("host-home"),
        local_remotes: true,
        features: janus_base::sys::Features::HERE,
    };
    Kernel::new(db, cfg, Box::leak(Box::default()))
}

/// `ms` go by for `k`: Janus was opened that much longer ago. A test moves what is on record itself.
pub fn time_passes(k: &Kernel, ms: i64) {
    k.opening.opened_earlier(ms);
}

/// The record-log writes only a test makes.
pub trait TestRecords {
    /// A record that starts now: a goal run into `runs`, a Solo the person started into `solos`.
    /// `goal` is a run's goal or a Solo's title.
    fn insert_record(
        &self,
        id: &str,
        kind: RecordKind,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()>;

    /// Put run `id` in `status` whatever it was, to set up a test.
    fn force_run_status(&self, id: &str, status: RecordStatus) -> Result<()>;
}

impl TestRecords for Db {
    fn insert_record(
        &self,
        id: &str,
        kind: RecordKind,
        goal: &str,
        workdir: &str,
        snapshot: &Value,
        now: i64,
    ) -> Result<()> {
        match kind {
            RecordKind::Goal => self.conn().execute(
                "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, goal, workdir, snapshot.to_string(), RecordStatus::Starting.as_str(), now],
            )?,
            RecordKind::Solo(kind) => self.conn().execute(
                "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, kind.as_str(), goal, workdir, snapshot.to_string(), RecordStatus::Starting.as_str(), now],
            )?,
        };
        Ok(())
    }

    fn force_run_status(&self, id: &str, status: RecordStatus) -> Result<()> {
        self.conn().execute("UPDATE runs SET status = ?2 WHERE id = ?1", params![id, status.as_str()])?;
        Ok(())
    }
}

/// Serve a part's `routes` on a loopback port of their own, without the service's check of who
/// asks; the base URL. Refusals are worded as the service words them (`http::word`).
pub async fn serve(routes: axum::Router, k: Arc<Kernel>) -> String {
    let app = routes.layer(axum::middleware::from_fn_with_state(k, crate::http::word));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    base
}
