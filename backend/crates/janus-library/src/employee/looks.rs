//! How a digital employee looks: its picture, and the color it goes by where there is no room for
//! one, worked out from the picture. Everything that shows someone asks here, so they have the same
//! color on every page.

use super::{Employee, Face};
use crate::Library;
use anyhow::Result;
use janus_agents::kinds::AgentKind;
use janus_base::lang::Lang;
use janus_kernel::records::RecordRow;
use janus_model::employee::faces::picture_hash;
use janus_model::employee::hue::Hue;
use janus_model::json::text;
use janus_model::who::{One, Who};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

/// The picture and the color digital employees have now, by id.
#[derive(Clone, Debug, Default)]
pub struct Looks(HashMap<String, Look>);

#[derive(Clone, Debug)]
struct Look {
    avatar: String,
    hue: Hue,
}

impl Looks {
    /// The hash of `id`'s picture; empty for one with none, or deleted since.
    pub fn avatar(&self, id: &str) -> String {
        self.0.get(id).map(|l| l.avatar.clone()).unwrap_or_default()
    }

    /// The color of each of `people` seen together, given by id with whether they lead
    /// (`Hue::apart`). One deleted since goes by their id.
    pub fn together<'a>(&self, people: impl IntoIterator<Item = (&'a str, bool)>) -> HashMap<String, Hue> {
        let own = |id: &str| self.0.get(id).map_or_else(|| Hue::of_id(id), |l| l.hue);
        Hue::apart(people.into_iter().map(|(id, lead)| (id.to_string(), own(id), lead)))
    }

    /// `together`, for the digital employees among a record's `members`: those who left too, so
    /// nobody's color changes when someone leaves.
    pub fn of_members(&self, members: &Value) -> HashMap<String, Hue> {
        let members = members.as_array().map(Vec::as_slice).unwrap_or_default();
        let employees = members.iter().filter_map(|m| Some((m["employee"].as_str()?, m["lead"] == true)));
        self.together(employees.filter(|(id, _)| !id.is_empty()))
    }
}

impl FromIterator<(String, String, Hue)> for Looks {
    /// From each one's id, picture and color.
    fn from_iter<T: IntoIterator<Item = (String, String, Hue)>>(all: T) -> Looks {
        Looks(all.into_iter().map(|(id, avatar, hue)| (id, Look { avatar, hue })).collect())
    }
}

impl Library {
    /// How every digital employee looks.
    pub fn looks(&self) -> Result<Looks> {
        Ok(self.looks_in(self.k.db.list::<Employee>()?))
    }

    /// How the digital employees `ids` look, those there still are.
    pub fn looks_of<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Result<Looks> {
        let found: Vec<Employee> =
            ids.into_iter().filter_map(|id| self.k.db.get::<Employee>(id).transpose()).collect::<Result<_>>()?;
        Ok(self.looks_in(found))
    }

    fn looks_in(&self, employees: Vec<Employee>) -> Looks {
        employees.into_iter().map(|e| (e.id.clone(), e.avatar.clone(), self.hue(&e))).collect()
    }

    /// The color `employee` goes by: the one its picture stands on, or one by its id when the
    /// picture has none to speak of (a photo before a white wall). Another name, Agent or start
    /// changes nothing; another picture does.
    pub(crate) fn hue(&self, employee: &Employee) -> Hue {
        self.picture_hue(employee).unwrap_or_else(|| Hue::of_id(&employee.id))
    }

    /// Read off the picture once and remembered by its hash.
    fn picture_hue(&self, employee: &Employee) -> Option<Hue> {
        if employee.avatar.is_empty() {
            return None;
        }
        if let Some(known) = self.state.hues.lock().unwrap().get(&employee.avatar) {
            return *known;
        }
        // Being changed right now, the file is not the picture the record names yet: read it next time.
        let png = std::fs::read(self.k.cfg.layout.employee_avatar(&employee.id)).ok()?;
        if picture_hash(&png) != employee.avatar {
            return None;
        }
        let hue = ground(&png);
        self.state.hues.lock().unwrap().insert(employee.avatar.clone(), hue);
        hue
    }

    /// A digital employee as its tile shows it.
    pub(crate) fn face_of(&self, employee: &Employee) -> Face {
        Face {
            id: employee.id.clone(),
            name: employee.name.clone(),
            hue: self.hue(employee),
            avatar: employee.avatar.clone(),
            agent_kind: None,
        }
    }

    /// `one` as their tile shows them in `lang`; someone deleted since goes by their id.
    pub fn face(&self, one: &One, lang: Lang) -> Face {
        let gone = || Face {
            id: one.id().into(),
            name: one.id().into(),
            hue: Hue::of_id(one.id()),
            avatar: String::new(),
            agent_kind: None,
        };
        match one {
            One::Employee(id) => self.employee_in(id, lang).map_or_else(|_| gone(), |e| self.face_of(&e)),
            One::Agent(id) => match self.agents.agent(id) {
                Ok(agent) => Face { name: agent.name, hue: Hue::Grey, agent_kind: Some(agent.kind), ..gone() },
                Err(_) => gone(),
            },
        }
    }

    /// Who does the work the record of `snapshot` is, the lead first: its members as they were taken
    /// but for those who left, each as its digital employee looks now (`looks`; one deleted since has
    /// no picture), in the colors its own page tells them apart by; while a goal waits to be set up,
    /// whom it was given to.
    pub fn people_of(&self, snapshot: &Value, looks: &Looks) -> Vec<Face> {
        let Some(members) = snapshot["members"].as_array() else {
            let who = Who::deserialize(&snapshot["who"]).ok();
            // A preset deleted meanwhile has nobody to show.
            let crew = who.and_then(|who| self.crew(&who).ok());
            let mut faces: Vec<Face> =
                crew.iter().flat_map(|c| c.people()).map(|one| self.face(&one, Lang::of_snapshot(snapshot))).collect();
            let employees = faces.iter().enumerate().filter(|(_, f)| f.agent_kind.is_none());
            let hues = looks.together(employees.map(|(i, f)| (f.id.as_str(), i == 0)));
            for face in faces.iter_mut().filter(|f| f.agent_kind.is_none()) {
                face.hue = hues[&face.id];
            }
            return faces;
        };
        let hues = looks.of_members(&snapshot["members"]);
        let mut members: Vec<&Value> = members.iter().filter(|m| m["left"] != true).collect();
        members.sort_by_key(|m| m["lead"] != true);
        members
            .into_iter()
            .map(|m| {
                let (employee, name) = (text(&m["employee"]), text(&m["name"]));
                let itself = employee.is_empty();
                Face {
                    hue: hues.get(&employee).copied().unwrap_or(Hue::Grey),
                    avatar: looks.avatar(&employee),
                    agent_kind: m["kind"].as_str().and_then(AgentKind::parse).filter(|_| itself),
                    id: if itself { text(&m["agent"]) } else { employee },
                    name,
                }
            })
            .collect()
    }

    /// Who does record `row`, by name: the one person as they were taken, or the team, whose lead
    /// answers for one put together out of a chat.
    pub fn who_does(&self, row: &RecordRow, lang: Lang) -> Result<String> {
        let who = Who::deserialize(&row.snapshot["who"]).ok().filter(|_| row.kind.solo().is_none());
        who.map_or_else(|| Ok(text(&row.snapshot["members"][0]["name"])), |who| self.who_name(&who, lang))
    }
}

/// The color a picture stands on: the one most of its two upper sides, beside the head, are nearest
/// to; `None` when they are mostly of no color, or of no one color.
fn ground(png: &[u8]) -> Option<Hue> {
    let picture = image::load_from_memory(png).ok()?.to_rgb8();
    let (width, height) = picture.dimensions();
    let side = width / 6;
    let mut votes: HashMap<Hue, usize> = HashMap::new();
    let mut all = 0;
    for y in 0..height * 3 / 8 {
        for x in (0..side).chain(width - side..width) {
            all += 1;
            if let Some(hue) = Hue::near(picture.get_pixel(x, y).0) {
                *votes.entry(hue).or_default() += 1;
            }
        }
    }
    votes.into_iter().find(|(_, n)| n * 2 > all).map(|(hue, _)| hue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::library;
    use base64::Engine;
    use janus_base::testkit::input;
    use serde_json::json;

    /// A picture `[left, right]` of two plain halves, as a file.
    fn halves(colors: [[u8; 3]; 2]) -> String {
        let picture = image::RgbImage::from_fn(64, 64, |x, _| image::Rgb(colors[(x >= 32) as usize]));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    }

    const GREEN: [u8; 3] = [0x0c, 0x84, 0x50];
    const PINK: [u8; 3] = [0xc2, 0x33, 0x7a];
    const WALL: [u8; 3] = [0xe8, 0xe4, 0xdc];

    /// Someone's color is their picture's, whatever they are called and run on and after a restart;
    /// a picture with none of its own leaves them the one of their id, the same as without one.
    #[test]
    fn a_picture_gives_its_color_and_nothing_else_does() {
        let dir = janus_base::testkit::scratch::dir("looks");
        let app = library(&dir);
        crate::testkit::people(&app, &[("ada", false)]);
        let hue = |app: &Library| app.hue(&app.employee("ada").unwrap());
        let by_id = Hue::of_id("ada");
        assert_eq!(hue(&app), by_id, "the stand-in faces are no pictures");

        app.set_employee_avatar("ada", &halves([GREEN, GREEN])).unwrap();
        assert_eq!(hue(&app), Hue::Green);
        app.save_employee(&input(json!({ "id": "ada", "name": "Grace", "duty": "d" }))).unwrap();
        assert_eq!((hue(&app), app.face(&One::Employee("ada".into()), Lang::Zh).hue), (Hue::Green, Hue::Green));
        drop(app);
        let app = library(&dir);
        assert_eq!(hue(&app), Hue::Green, "after a restart");

        for none in [[WALL, WALL], [GREEN, PINK], [WALL, GREEN]] {
            app.set_employee_avatar("ada", &halves(none)).unwrap();
            assert_eq!(hue(&app), by_id, "{none:?}");
        }
        app.set_employee_avatar("ada", &halves([PINK, PINK])).unwrap();
        assert_eq!(hue(&app), Hue::Pink);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Those in one record are told apart, whoever left it included; an Agent itself has no color.
    #[test]
    fn the_members_of_a_record_are_told_apart() {
        let looks: Looks = ["a", "b", "c"].map(|id| (id.to_string(), "p".to_string(), Hue::Blue)).into_iter().collect();
        let member =
            |employee: &str, lead: bool, left: bool| json!({ "employee": employee, "lead": lead, "left": left });
        let mut members = vec![
            member("b", false, false),
            member("c", true, false),
            member("", false, false),
            member("a", false, false),
        ];
        let hues = looks.of_members(&json!(members));
        assert_eq!((hues.len(), hues["c"], hues["a"], hues["b"]), (3, Hue::Blue, Hue::Green, Hue::Orange));
        members[3] = member("a", false, true);
        members.rotate_left(1);
        assert_eq!(looks.of_members(&json!(members)), hues, "someone who leaves changes nobody's");
        assert!(looks.of_members(&Value::Null).is_empty());
        assert_eq!(looks.together([("gone", false)])["gone"], Hue::of_id("gone"));
    }
}
