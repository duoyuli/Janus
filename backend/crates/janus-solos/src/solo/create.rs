//! Making a Solo: its working directory when it has its own, its one member, its record and its
//! `run.created` data. A chat (`chat`), a Loop's session (`loops`) and a consolidation
//! (`memory::consolidation`) are each made this way.

use super::copy::ChatCopy;
use super::{Solo, SoloKind, SoloRecord};
use crate::Solos;
use anyhow::{Context, Result};
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::util::now_ms;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_kernel::told::Happened;
use janus_library::employee::Employee;
use janus_model::record::RecordKind;
use janus_model::record::status::RecordStatus;
use janus_model::seats::Asker;
use janus_session::Member;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

impl Solos {
    /// The working directory of a Solo that has its own (a chat, a consolidation), made now: the
    /// path the agent's own tools report, so the files it names resolve against it.
    pub fn own_workdir(&self, kind: SoloKind, id: &str) -> Result<PathBuf> {
        let dir = RecordKind::Solo(kind).dirs(&self.k.cfg.layout, id).work;
        std::fs::create_dir_all(&dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
        Ok(dir.real_path().unwrap_or(dir))
    }

    /// A digital employee as the one member of a run's main session (a chat, a Loop's session, a
    /// consolidation),
    /// with the library as it is now, pinned like for a run's members; its agent must be able to run.
    pub fn single_member(&self, employee: &Employee) -> Result<Member> {
        let member = self.sessions.employee_member(employee, &self.library.items()?, true)?;
        self.sessions.spec_for(&member.agent)?;
        Ok(member)
    }

    /// Record a Solo whose member is `member` (a chat, a Loop's session, a consolidation), working
    /// in `workdir`, started by `origin`: its skills bundled, its snapshot (`extra` adds to it) and
    /// the Solo, not yet live. The lists hear it is there (`Happened::Relisted`).
    pub fn new_solo(
        &self,
        (kind, origin): (SoloKind, RecordOrigin),
        id: &str,
        member: Member,
        workdir: PathBuf,
        goal: &str,
        extra: Value,
    ) -> Result<Arc<Solo>> {
        let lang = self.k.language();
        self.sessions.bundle_members(
            &RecordKind::Solo(kind).dirs(&self.k.cfg.layout, id),
            std::slice::from_ref(&member),
            lang,
        )?;
        let mut config = json!({ "members": [member], "git": false, "baseRef": "", "language": lang });
        if let (Some(c), Some(more)) = (config.as_object_mut(), extra.as_object()) {
            c.extend(more.clone());
        }
        self.k.db.insert_solo(id, (kind, &origin), goal, &workdir.written(), &config, now_ms())?;
        self.k.tell(Happened::Relisted(id));
        Ok(Arc::new(Solo::new(SoloRecord {
            id: id.to_string(),
            kind,
            project: janus_session::RecordSnapshot::project_in(&config).map(|p| p.id),
            copy: ChatCopy::of(&janus_session::RecordSnapshot::of(&config)?).filter(|_| kind == SoloKind::Chat),
            dispatches: kind == SoloKind::Chat && origin.dispatches(&config),
            workdir,
            member,
            lang,
            last_seq: 0,
            status: RecordStatus::Starting,
            // What a Loop hands out waits for a seat behind the person.
            asker: if matches!(origin, RecordOrigin::Loop { .. }) { Asker::Schedule } else { Asker::Person },
            solos: self.me.clone(),
        })))
    }
}

/// What `run.created` says of a Solo: its kind, directory and the employee it is.
pub fn created_data(solo: &Solo, employee: &str) -> Value {
    json!({
        "kind": solo.kind, "workdir": solo.hub.workdir, "git": false, "employee": { "id": employee, "name": solo.hub.member_name("lead") },
    })
}
