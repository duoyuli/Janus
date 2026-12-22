//! A project's Loops as they are stored: who watches (`by`), what to, when, and who gets what it
//! finds (`to`). They are kept here, beside the people and presets they name, so that taking one of
//! those away can say which Loop still needs it (`Library::used_by`), or give the Loop the people of
//! a preset that goes (`Library::delete_preset`); what a Loop does is above
//! (`janus_solos::loops`).

use crate::Library;
use crate::project::Project;
use anyhow::{Result, bail};
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_kernel::Change;
use janus_model::schedule::Schedule;
use janus_model::tools::Dispatches;
use janus_model::who::{One, Who};
use janus_store::{ConfigKind, Setting};
use serde::{Deserialize, Serialize};

wire_enum! {
    /// Whether a Loop's clock runs (`loop.state`).
    pub enum LoopState {
        Active = "active",
        Paused = "paused",
    }
}

/// A Loop as stored (`configs`, kind `loop`).
// @project-doc docs/domains/20261121-loops.md#loop_model
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoopDef {
    pub id: String,
    pub project: String,
    /// What the person called it; empty: the first line of its prompt (`title`).
    pub name: String,
    /// Who watches: one digital employee or an Agent itself, whose session it is.
    pub by: One,
    pub prompt: String,
    /// When it wakes by itself; `None`: only when the person wakes it (or answers it), or at a
    /// time it asked for.
    pub schedule: Option<Schedule>,
    /// Who gets what it finds to change: one person, in a chat of their own (the one who watches
    /// too), or a team, as a goal run. `None`: nobody, it only tells the person.
    pub to: Option<Who>,
    pub state: LoopState,
    /// The Solo of kind `loop` its session lives in.
    pub solo: String,
}

impl Setting for LoopDef {
    const KIND: ConfigKind = ConfigKind::Loop;
    fn id(&self) -> &str {
        &self.id
    }
}

impl LoopDef {
    /// What it is called: the name the person gave it, or the first line of its prompt.
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        clip(self.prompt.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""), 30)
    }

    /// What its `dispatch` starts, which follows from whom it hands work to.
    pub fn dispatches(&self) -> Dispatches {
        match &self.to {
            None => Dispatches::Nothing,
            Some(Who::Employee(_) | Who::Agent(_)) => Dispatches::Chats,
            Some(Who::Preset(_) | Who::Team(_)) => Dispatches::Runs,
        }
    }

    /// Whether `one` watches in it or gets what it finds, alone or in a team put together for it.
    pub(crate) fn needs(&self, one: &One) -> bool {
        self.by == *one
            || self.to.as_ref().is_some_and(|to| match to {
                Who::Team(team) => team.has(one),
                to => to.one().as_ref() == Some(one),
            })
    }
}

impl Library {
    /// Save Loop `def`, made from `was` (`None`: a new one). Refused, with nothing done, when the Loop
    /// is not as `was` any more (the person merged digital employees meanwhile, which puts someone
    /// else in it), or when whom it newly names has been taken away. `first` is what is to be done
    /// just before it is written.
    // @project-doc docs/domains/20261121-loops.md#handing_over
    pub fn save_loop(&self, was: Option<&LoopDef>, def: &LoopDef, first: impl FnOnce() -> Result<()>) -> Result<()> {
        let _one_at_a_time = self.placing();
        if self.k.db.get::<LoopDef>(&def.id)?.as_ref() != was {
            bail!("这个值班刚刚变了，重新打开再改");
        }
        if was.is_none_or(|was| was.by != def.by) {
            self.person(&def.by)?;
        }
        if let Some(to) = def.to.as_ref().filter(|to| was.is_none_or(|was| was.to.as_ref() != Some(to))) {
            self.checked_who(to)?;
        }
        first()?;
        self.k.db.put(def, now_ms())?;
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        Ok(())
    }

    pub fn loop_defs(&self) -> Result<Vec<LoopDef>> {
        self.k.db.list::<LoopDef>()
    }
}

/// The refusal to take away what one of `loops` still needs, naming the Loop and its project; `None`
/// when none does.
pub(crate) fn kept_by_a_loop(
    loops: &[LoopDef],
    projects: &[Project],
    needs: impl Fn(&LoopDef) -> bool,
) -> Option<String> {
    let def = loops.iter().find(|def| needs(def))?;
    let project = projects.iter().find(|p| p.id == def.project).map_or(&def.project, |p| &p.name);
    Some(format!("项目「{project}」的值班「{}」还在用它，先给值班换一个", def.title()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{library, people};
    use janus_base::util::now_ms;
    use serde_json::{Value, json};

    /// Whoever a Loop needs stays until the person gives it someone else, and the refusal says which
    /// Loop: the one who watches, whoever gets what it finds, alone or in a team put together for it,
    /// as the people of a deleted preset are. An Agent of the same id as an employee is someone else.
    #[test]
    fn who_a_loop_needs_is_not_deleted() {
        let dir = janus_base::testkit::scratch::dir("loop-needs");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false), ("qa", false)]);
        let preset = json!({ "name": "研发", "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "qa" }] });
        let preset = app.save_preset(&janus_base::testkit::input(preset)).unwrap();
        let project = json!({ "name": "官网", "path": dir.to_string_lossy(), "who": { "agent": "codex-1" } });
        let project = app.save_project(&janus_base::testkit::input(project)).unwrap();
        let put = |by: Value, to: Value| {
            let def: LoopDef = serde_json::from_value(json!({
                "id": "l", "project": project.id, "name": "", "by": by, "prompt": "看 CI\n细节", "schedule": null,
                "to": to, "state": "active", "solo": "r",
            }))
            .unwrap();
            app.k.db.put(&def, now_ms()).unwrap();
        };
        let team =
            json!({ "team": { "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] } });
        let agent = json!({ "agent": "codex-1" });
        for (by, to) in [
            (json!({ "employee": "dev" }), Value::Null),
            (agent.clone(), json!({ "employee": "dev" })),
            (agent.clone(), team),
        ] {
            put(by, to);
            let err = app.delete_employee("dev").unwrap_err().to_string();
            assert!(err.contains("项目「官网」的值班「看 CI」还在用它"), "{err}");
        }
        put(agent.clone(), json!({ "preset": preset.id }));
        app.delete_preset(&preset.id).unwrap();
        let err = app.delete_employee("qa").unwrap_err().to_string();
        assert!(err.contains("值班「看 CI」"), "{err}");

        put(json!({ "agent": "dev" }), Value::Null);
        app.delete_employee("dev").unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
