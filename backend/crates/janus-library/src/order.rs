//! The order the person put the projects in, which every list they see them in has. It is kept apart
//! from the projects: moving one writes this only, and saving a project moves none.

use crate::Library;
use crate::project::Project;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_store::{AppSetting, ConfigKind, Db};
use serde::{Deserialize, Serialize};

/// The order, as stored (`configs` kind `project_order`), one row. A project it does not name is
/// newer than the last move, or none was ever moved: it comes before those it names. One it names that
/// is gone counts for nothing.
#[derive(Serialize, Deserialize, Default)]
struct ProjectOrder {
    ids: Vec<String>,
}

impl AppSetting for ProjectOrder {
    const KIND: ConfigKind = ConfigKind::ProjectOrder;
}

/// Where the person put a project, by its neighbours there as they saw them (`POST
/// /api/projects/{id}/place`): right after `after`, or, that one gone, right before `before`. `None`
/// is an end of the list. Named by neighbours and not by number, it holds for a list others were added
/// to or deleted from since.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Between {
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
}

/// Why a project was not moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotPlaced {
    /// It is deleted.
    Gone,
    /// Both its neighbours are.
    BothGone,
    /// No neighbour was named.
    Nowhere,
}

impl NotPlaced {
    pub fn text(self, l: Lang) -> &'static str {
        match self {
            NotPlaced::Gone => l.pick("这个项目已经不在了", "This project is no longer there"),
            NotPlaced::BothGone => l.pick("旁边的项目刚被删掉", "The projects next to it were just deleted"),
            NotPlaced::Nowhere => l.pick("after 和 before 至少写一个", "Give after or before"),
        }
    }
}

/// `projects`, the oldest first, in `order`: those it does not name first, the newest before the others.
fn arranged<'a>(projects: &'a [Project], order: &ProjectOrder) -> Vec<&'a Project> {
    let at = |p: &Project| order.ids.iter().position(|id| *id == p.id);
    let mut all: Vec<&Project> = projects.iter().rev().collect();
    // Stable, and `None` is less than any place.
    all.sort_by_key(|p| at(p));
    all
}

/// `ids` with `id` moved to where `between` says.
fn moved(mut ids: Vec<String>, id: &str, between: &Between) -> Result<Vec<String>, NotPlaced> {
    let from = ids.iter().position(|x| x == id).ok_or(NotPlaced::Gone)?;
    let id = ids.remove(from);
    let of = |other: &Option<String>| other.as_ref().and_then(|o| ids.iter().position(|x| x == o));
    let at = match (of(&between.after), of(&between.before)) {
        (Some(i), _) => i + 1,
        (None, Some(i)) => i,
        (None, None) => match (&between.after, &between.before) {
            (None, None) => return Err(NotPlaced::Nowhere),
            (Some(_), Some(_)) => return Err(NotPlaced::BothGone),
            // It was put at an end, which is still there.
            (None, Some(_)) => 0,
            (Some(_), None) => ids.len(),
        },
    };
    ids.insert(at, id);
    Ok(ids)
}

impl Library {
    /// `projects`, the oldest first (`Library::projects`), as the person has them in their lists.
    pub fn in_order<'a>(&self, projects: &'a [Project]) -> Vec<&'a Project> {
        arranged(projects, &self.k.db.app_setting_or_default())
    }

    /// Move project `id` to where `between` says. The order that makes, by id.
    pub fn place_project(&self, id: &str, between: &Between) -> Result<Result<Vec<String>, NotPlaced>> {
        let ids = {
            // Read and written in one, so that two moves at a time are both made.
            let mut conn = self.k.db.conn();
            let tx = conn.transaction()?;
            let order: ProjectOrder =
                janus_base::config::logged(self.k.db.app_setting_in(&tx), "reading the order of the projects")
                    .unwrap_or_default();
            let projects = Db::list_in::<Project>(&tx)?;
            let now: Vec<String> = arranged(&projects, &order).into_iter().map(|p| p.id.clone()).collect();
            let ids = match moved(now.clone(), id, between) {
                Ok(ids) => ids,
                Err(why) => return Ok(Err(why)),
            };
            if ids == now {
                return Ok(Ok(ids));
            }
            let order = ProjectOrder { ids };
            self.k.db.put_app_setting_in(&tx, &order, now_ms())?;
            tx.commit()?;
            order.ids
        };
        self.projects_changed();
        Ok(Ok(ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{library, people};
    use janus_base::testkit::input;
    use janus_kernel::Change;
    use serde_json::json;

    fn between(after: Option<&str>, before: Option<&str>) -> Between {
        Between { after: after.map(Into::into), before: before.map(Into::into) }
    }

    /// A project lands right after the one it was put under; with that one gone, right before the one it
    /// was put over; an end of the list stays an end; and nothing else changes places.
    #[test]
    fn a_project_lands_by_its_neighbours() {
        let to = |id: &str, after, before| {
            let ids = ["a", "b", "c", "d"].map(String::from).to_vec();
            moved(ids, id, &between(after, before)).map(|ids| ids.concat())
        };
        assert_eq!(to("a", Some("b"), Some("c")).unwrap(), "bacd");
        assert_eq!(to("d", None, Some("a")).unwrap(), "dabc");
        assert_eq!(to("a", Some("d"), None).unwrap(), "bcda");
        assert_eq!(to("b", Some("a"), Some("c")).unwrap(), "abcd", "where it is");
        // The list it was moved in is out of date.
        assert_eq!(to("a", Some("gone"), Some("d")).unwrap(), "bcad");
        assert_eq!(to("a", Some("d"), Some("b")).unwrap(), "bcda", "they are not next to each other any more");
        assert_eq!(to("c", None, Some("gone")).unwrap(), "cabd", "the top");
        assert_eq!(to("a", Some("gone"), None).unwrap(), "bcda", "the end");
        for (id, after, before, why) in [
            ("gone", Some("a"), None, NotPlaced::Gone),
            ("a", Some("gone"), Some("gone too"), NotPlaced::BothGone),
            ("a", Some("a"), Some("a"), NotPlaced::BothGone),
            ("a", None, None, NotPlaced::Nowhere),
        ] {
            assert_eq!(to(id, after, before), Err(why), "{id} {after:?} {before:?}");
        }
    }

    /// The newest is first until the person moves one; from then on their order stays, a new project
    /// goes on top of it, and one deleted, renamed or edited moves no other. A move tells the app, one
    /// to where the project is does not.
    #[tokio::test]
    async fn the_persons_order_stays_and_a_new_project_is_on_top() {
        let dir = janus_base::testkit::scratch::dir("project-order");
        let app = library(&dir);
        people(&app, &[("dev", false)]);
        let make = |name: &str| {
            let folder = dir.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            app.save_project(&input(json!({ "name": name, "path": folder, "who": { "agent": "codex-1" } }))).unwrap().id
        };
        let order = || {
            let all = app.projects().unwrap();
            app.in_order(&all).into_iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(" ")
        };
        let (a, b, c) = (make("a"), make("b"), make("c"));
        assert_eq!(order(), "c b a");
        let mut heard = app.k.changes.subscribe();
        let mut told =
            || std::iter::from_fn(|| heard.try_recv().ok()).filter(|c| matches!(c, Change::Projects)).count();
        assert_eq!(
            app.place_project(&c, &between(Some(&b), Some(&a))).unwrap().unwrap(),
            [&b, &c, &a].map(Clone::clone)
        );
        assert_eq!((order().as_str(), told()), ("b c a", 1));
        app.place_project(&c, &between(Some(&b), Some(&a))).unwrap().unwrap();
        assert_eq!((order().as_str(), told()), ("b c a", 0), "it is there already");

        let d = make("d");
        assert_eq!(order(), "d b c a", "a new one is on top");
        app.save_project(&input(json!({ "id": c, "name": "c2" }))).unwrap();
        assert_eq!(order(), "d b c2 a");
        app.begin_deletion(&b).unwrap();
        assert_eq!(order(), "d c2 a");
        // Moved in a list that still had it.
        app.place_project(&a, &between(Some(&b), Some(&c))).unwrap().unwrap();
        assert_eq!(order(), "d a c2");
        assert_eq!(app.place_project(&b, &between(None, Some(&d))).unwrap(), Err(NotPlaced::Gone));

        // An order that does not read is the newest first, and the next move writes it anew.
        app.k.db.conn().execute("UPDATE configs SET data = '{}' WHERE kind = 'project_order'", []).unwrap();
        assert_eq!(order(), "d c2 a");
        app.place_project(&a, &between(None, Some(&d))).unwrap().unwrap();
        assert_eq!(order(), "a d c2");
    }
}
