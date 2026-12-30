//! Who does a piece of work: one person, or several as a team. One person is a digital employee or
//! an Agent itself, with no employee's instructions; a team is a lead and the others, each a `Seat`,
//! named as a preset or put together for the occasion. A project keeps the Agent its work goes to by
//! default, whoever starts something says who does it, and a Loop says who watches and who gets
//! what it finds: all in these words.

use janus_base::lang::Lang;
use serde::{Deserialize, Serialize};

/// The most sessions one collaborator may have at once.
pub const MAX_CLONES: i64 = 8;

/// One who works: a digital employee or an Agent itself, by id. `{"employee": id}` or
/// `{"agent": id}` wherever it is stored or sent.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum One {
    Employee(String),
    Agent(String),
}

impl One {
    pub fn id(&self) -> &str {
        match self {
            One::Employee(id) | One::Agent(id) => id,
        }
    }

    /// The digital employee it is; `None` for an Agent itself.
    pub fn employee(&self) -> Option<&str> {
        match self {
            One::Employee(id) => Some(id),
            One::Agent(_) => None,
        }
    }
}

/// What somebody is for, as whoever hands out the work is told it (`written` on the employee or on the
/// seat). An Agent itself with nothing written is there for whatever comes up; an employee with
/// nothing written (`employee`) has yet to be described.
pub fn duty(written: &str, employee: bool, lang: Lang) -> &str {
    match written.trim() {
        "" if employee => lang.pick("未填写", "Unspecified"),
        "" => lang.pick("通用，各类工作都能承担", "general-purpose, can take on any kind of work"),
        written => written,
    }
}

/// An Agent itself, where nobody else may stand: `{"agent": id}`, as `One` and `Who` write one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JustAgent {
    pub agent: String,
}

impl From<JustAgent> for One {
    fn from(just: JustAgent) -> One {
        One::Agent(just.agent)
    }
}

impl From<JustAgent> for Who {
    fn from(just: JustAgent) -> Who {
        Who::Agent(just.agent)
    }
}

impl Default for One {
    fn default() -> One {
        One::Employee(String::new())
    }
}

/// Who a piece of work goes to: one person, a preset by id, or a team put together for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Employee(String),
    Agent(String),
    Preset(String),
    Team(Team),
}

impl Default for Who {
    fn default() -> Who {
        Who::Employee(String::new())
    }
}

impl From<One> for Who {
    fn from(one: One) -> Who {
        match one {
            One::Employee(id) => Who::Employee(id),
            One::Agent(id) => Who::Agent(id),
        }
    }
}

impl Who {
    /// The one person it is; `None` for a team.
    pub fn one(&self) -> Option<One> {
        match self {
            Who::Employee(id) => Some(One::Employee(id.clone())),
            Who::Agent(id) => Some(One::Agent(id.clone())),
            Who::Preset(_) | Who::Team(_) => None,
        }
    }
}

/// Several who work together: the lead, one of `seats`, and what each does. Its people only: the
/// folder, the memory and the shared context are the project's.
// @project-doc docs/domains/20261031-agents_and_employees.md#teams
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub lead: One,
    pub seats: Vec<Seat>,
    /// The preset it was made from and changed for this once; `None` for one put together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

/// One person's place in a team.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seat {
    #[serde(flatten)]
    pub who: One,
    /// How many sessions of it work at once (分身); the lead has one.
    #[serde(default = "one_clone", skip_serializing_if = "is_one")]
    pub clones: i64,
    /// What it is there for this time, for an Agent itself, which has no duty of its own; empty
    /// leaves it to the lead.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub job: String,
}

fn one_clone() -> i64 {
    1
}

fn is_one(n: &i64) -> bool {
    *n == 1
}

impl Team {
    /// Everyone in it, the lead first, then as they were put in.
    pub fn people(&self) -> impl Iterator<Item = &Seat> {
        let lead = self.seats.iter().filter(|s| s.who == self.lead);
        lead.chain(self.seats.iter().filter(|s| s.who != self.lead))
    }

    /// How many sessions it has with everyone at work: the lead and every clone.
    pub fn size(&self) -> i64 {
        self.seats.iter().map(|s| if s.who == self.lead { 1 } else { s.clones.clamp(1, MAX_CLONES) }).sum()
    }

    /// Whether the same people are in it, as many of each, under the same lead: what makes a team
    /// a preset as it is, and not one changed.
    pub fn same_people(&self, other: &Team) -> bool {
        let sorted = |t: &Team| {
            let mut s = t.seats.clone();
            s.sort_by(|a, b| a.who.cmp(&b.who));
            s
        };
        self.lead == other.lead && sorted(self) == sorted(other)
    }

    pub fn has(&self, one: &One) -> bool {
        self.seats.iter().any(|s| s.who == *one)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The four ways to say who, as they are stored and sent.
    #[test]
    fn who_reads_and_writes_as_one_of_four() {
        for v in [
            json!({ "employee": "pm" }),
            json!({ "agent": "claude" }),
            json!({ "preset": "p1" }),
            json!({ "team": { "lead": { "agent": "claude" }, "seats": [
                { "agent": "claude" }, { "employee": "dev", "clones": 3 }, { "agent": "codex", "job": "写测试" }
            ], "preset": "p1" } }),
        ] {
            let who: Who = serde_json::from_value(v.clone()).unwrap();
            assert_eq!(serde_json::to_value(&who).unwrap(), v);
        }
        assert!(serde_json::from_value::<Who>(json!({ "employee": "pm", "agent": "claude" })).is_err());
    }

    /// The order they were put in does not make a team another one; a clone more, or another lead,
    /// does. Its size counts every clone, and one lead.
    #[test]
    fn a_team_is_the_same_by_its_people() {
        let team = |v| serde_json::from_value::<Team>(v).unwrap();
        let a = team(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "pm", "clones": 4 }, { "employee": "dev", "clones": 2 }
        ] }));
        let b = team(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "dev", "clones": 2 }, { "employee": "pm", "clones": 4 }
        ], "preset": "p" }));
        assert!(a.same_people(&b));
        assert_eq!(a.size(), 3);
        let more = team(json!({ "lead": { "employee": "pm" }, "seats": [
            { "employee": "pm", "clones": 4 }, { "employee": "dev", "clones": 3 }
        ] }));
        assert!(!a.same_people(&more));
        assert!(!a.same_people(&Team { lead: One::Employee("dev".into()), ..b }));
    }
}
