//! Why a digital employee cannot be deleted now: everywhere it is still used, what to do about it,
//! and the buttons that go there. The app says it as soon as the person asks to delete it, before
//! any confirmation (`inUse` of `GET /api/setup`); the refusal of the request itself is
//! `Library::used_by`.

use crate::Library;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::problem::{Place, Problem, Target};
use janus_base::tr;
use janus_model::who::One;

/// The most buttons a problem has (`Problem::actions`).
const BUTTONS: usize = 2;

/// One place the employee is used: what is said of it, and the button that goes there (its label, the
/// place and its item); none to a project being cloned, which has no page yet.
struct Use<'a> {
    said: String,
    to: Option<(String, Place, &'a str)>,
}

impl Library {
    /// What keeps the digital employee of an id and a name from being deleted; `None` when nothing does.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_delete
    pub fn employees_in_use(&self, l: Lang) -> Result<impl Fn(&str, &str) -> Option<Problem> + use<>> {
        let (presets, loops) = (self.presets()?, self.loop_defs()?);
        let (projects, to_come) = (self.projects()?, self.projects_and_to_come()?);
        Ok(move |id: &str, name: &str| {
            let one = One::Employee(id.to_string());
            let mut uses: Vec<Use> = vec![];
            for p in presets.iter().filter(|p| p.team().has(&one)) {
                let said = tr!(l, "团队预设「{}」里有它", "it is in the team preset “{}”", p.name);
                let label = tr!(l, "修改预设「{}」", "Edit “{}”", p.name);
                uses.push(Use { said, to: Some((label, Place::Preset, &p.id)) });
            }
            for p in to_come.iter().filter(|p| p.has(&one)) {
                let said = if p.keeper.as_ref() == Some(&one) {
                    tr!(l, "项目「{}」的记忆由它整理", "it keeps the memory of the project “{}”", p.name)
                } else {
                    tr!(l, "项目「{}」默认交给它", "the project “{}” goes to it by default", p.name)
                };
                let label = tr!(l, "项目「{}」的设置", "Settings of “{}”", p.name);
                let made = projects.iter().any(|made| made.id == p.id);
                uses.push(Use { said, to: made.then_some((label, Place::Project, &*p.id)) });
            }
            for def in loops.iter().filter(|def| def.needs(&one)) {
                let title = def.title();
                let project = to_come.iter().find(|p| p.id == def.project).map_or(&def.project, |p| &p.name);
                let said = if def.by == one {
                    tr!(l, "项目「{project}」的值班「{title}」由它看着", "it watches the Loop “{title}” of “{project}”")
                } else {
                    tr!(
                        l,
                        "项目「{project}」的值班「{title}」把发现交给它",
                        "the Loop “{title}” of “{project}” hands it what it finds"
                    )
                };
                let label = tr!(l, "去值班「{title}」", "Go to “{title}”");
                uses.push(Use { said, to: Some((label, Place::Loops, &def.project)) });
            }
            if uses.is_empty() {
                return None;
            }
            let said = uses.iter().map(|u| u.said.as_str()).collect::<Vec<_>>().join(l.pick("；", "; "));
            let fix = tr!(
                l,
                "{said}。先在这些地方换成别人，或者把它移出去，再来删除。",
                "Used here: {said}. Put someone else there or take it out, then delete it."
            );
            let problem = Problem::user(tr!(l, "「{name}」还在用，删不了", "“{name}” is still in use"), fix);
            Some(uses.into_iter().filter_map(|u| u.to).take(BUTTONS).fold(problem, |p, (label, place, item)| {
                p.action(label, Target::Open { place, item: Some(item.to_string()) })
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clone::ProjectClone;
    use crate::loops::LoopDef;
    use crate::project::Project;
    use crate::testkit::{library, people};
    use janus_base::testkit::input;
    use janus_base::util::now_ms;
    use serde_json::json;

    /// Everywhere the employee is used is said at once, with the buttons that go to the first two;
    /// someone used nowhere has nothing in the way, and what is said agrees with what the
    /// deletion itself refuses.
    #[test]
    fn everywhere_an_employee_is_used_is_said_before_it_is_deleted() {
        let dir = janus_base::testkit::scratch::dir("employee-in-use");
        let app = library(&dir);
        people(&app, &[("pm", true), ("dev", false), ("spare", false)]);
        let why = |id: &str, l: Lang| app.employees_in_use(l).unwrap()(id, id);
        assert_eq!(why("dev", Lang::Zh), None);

        let seats = json!([{ "employee": "pm" }, { "employee": "dev" }]);
        let preset = json!({ "name": "研发", "lead": { "employee": "pm" }, "seats": seats });
        let preset = app.save_preset(&input(preset)).unwrap();
        let site = json!({ "name": "官网", "path": dir.to_string_lossy(), "who": { "employee": "dev" } });
        let site = app.save_project(&input(site)).unwrap();
        let def: LoopDef = serde_json::from_value(json!({
            "id": "l", "project": site.id, "name": "看 CI", "by": { "employee": "dev" }, "prompt": "p",
            "schedule": null, "to": null, "state": "active", "solo": "s",
        }))
        .unwrap();
        app.k.db.put(&def, now_ms()).unwrap();

        let said = why("dev", Lang::Zh).unwrap();
        assert_eq!(said.title, "「dev」还在用，删不了");
        for part in
            ["团队预设「研发」里有它", "项目「官网」默认交给它", "项目「官网」的值班「看 CI」由它看着", "换成别人"]
        {
            assert!(said.fix.contains(part), "{part}: {}", said.fix);
        }
        let to: Vec<_> = said.actions.iter().map(|a| a.to.clone()).collect();
        let open = |place, item: &str| Target::Open { place, item: Some(item.into()) };
        assert_eq!(to, [open(Place::Preset, &preset.id), open(Place::Project, &site.id)]);
        assert!(why("dev", Lang::En).unwrap().fix.contains("it is in the team preset “研发”"));
        assert_eq!((why("spare", Lang::Zh), app.used_by(&One::Employee("spare".into())).unwrap()), (None, None));

        // A project being cloned keeps them too, with nowhere to go to yet.
        let coming =
            Project { id: "c".into(), name: "克隆中".into(), who: One::Employee("spare".into()).into(), ..site };
        let coming = ProjectClone { project: coming, url: "https://h/x.git".into(), started_at: 1, failure: None };
        app.k.db.put(&coming, now_ms()).unwrap();
        let said = why("spare", Lang::Zh).unwrap();
        assert!(said.fix.contains("项目「克隆中」默认交给它") && said.actions.is_empty(), "{said:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
