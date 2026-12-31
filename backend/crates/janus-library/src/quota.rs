//! What the start page says of who is about to work: whose Agent was out of quota when it was last
//! used, and who could do it this time. The same Agents as a record offers when one runs out
//! (`janus_agents::quota`).

use crate::Library;
use anyhow::Result;
use janus_agents::quota::{Needs, choices, suggested};
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_model::pending::{AgentName, QuotaChoice};
use janus_model::who::One;
use serde::Serialize;

/// An Agent some of the people about to start are on, out of quota when it was last used. They may
/// start on it all the same: it may be back.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaHint {
    pub agent: AgentName,
    /// Who is on it, by name.
    pub members: Vec<String>,
    /// The Agent to use this time instead; none when no other can take them.
    pub instead: Option<QuotaChoice>,
    /// What happens as it is, in words, and what does with `instead` (empty without one).
    pub line: String,
    pub swapped_line: String,
}

impl Library {
    /// The Agents `who` would start on that are out of quota, in their order. `leads`: the first of
    /// them leads a goal, so only an Agent that can lead takes them over.
    pub fn out_of_quota(&self, who: &[One], leads: bool, l: Lang) -> Result<Vec<QuotaHint>> {
        let people = who.iter().map(|one| self.person(one)).collect::<Result<Vec<_>>>()?;
        let mut hints: Vec<QuotaHint> = vec![];
        for p in &people {
            if hints.iter().any(|h| h.agent.id == p.agent) {
                continue;
            }
            let agent = self.agents.agent(&p.agent)?;
            if agent.out_of_quota_at.is_none() {
                continue;
            }
            let theirs: Vec<_> = people.iter().filter(|x| x.agent == p.agent).collect();
            let needs = Needs {
                lead: leads && people[0].agent == p.agent,
                models: theirs.iter().map(|x| x.model.clone()).filter(|m| !m.is_empty()).collect(),
            };
            let able = choices(&self.k, &agent.id, &needs, l)?;
            let best = suggested(&self.k, &agent.id, &able)?;
            let instead = able.into_iter().find(|c| c.agent == best);
            let members: Vec<String> = theirs.iter().map(|x| x.name.clone()).collect();
            let (name, names) = (&agent.name, members.join(l.pick("、", ", ")));
            let still = |how: &str| joined_zh(&[&format!("{name} 上次用到时额度用完了。"), &names, how]);
            let line = match self.agents.stand_in_for(&agent.id, &needs)?.and(instead.as_ref()) {
                Some(c) => {
                    let to = &c.name;
                    match l {
                        Lang::Zh => still(&format!("照旧用它，还没恢复的话会换成 {to} 接着做。")),
                        Lang::En => format!(
                            "{name} was out of quota when last used. {names} still use it, and go on on {to} if it is not back."
                        ),
                    }
                }
                None => match l {
                    Lang::Zh => still("照旧用它，还没恢复的话会停下来问你。"),
                    Lang::En => format!(
                        "{name} was out of quota when last used. {names} still use it, and stop to ask you if it is not back."
                    ),
                },
            };
            let swapped_line = instead.as_ref().map_or(String::new(), |c| {
                let to = &c.name;
                match l {
                    Lang::Zh => joined_zh(&[&names, &format!("这次先用 {to}。")]),
                    Lang::En => format!("{names} use {to} this time."),
                }
            });
            hints.push(QuotaHint {
                agent: AgentName { id: agent.id.clone(), name: agent.name.clone() },
                members,
                instead,
                line,
                swapped_line,
            });
        }
        Ok(hints)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{library, test_employee};
    use janus_agents::testkit::test_agent;
    use janus_base::testkit::scratch;
    use janus_store::ConfigKind;
    use serde_json::json;

    /// Only an Agent that is out and used by one of them is told of, with another account of its
    /// kind to use instead; the lead's only when that can lead.
    #[test]
    fn a_start_is_told_whose_quota_is_out() {
        let dir = scratch::dir("library-quota");
        let library = library(&dir);
        let db = &library.k.db;
        let agent = |id: &str, kind: &str, extra| {
            db.put_config(ConfigKind::Agent, id, &test_agent(id, kind, extra), 1).unwrap();
        };
        agent("cx", "codex", json!({ "name": "Codex", "outOfQuotaAt": 5 }));
        agent("cc", "claude", json!({ "name": "Claude" }));
        agent("pi", "pi", json!({ "name": "Pi", "outOfQuotaAt": 5 }));
        for (id, name, on) in [("a", "阿一", "cx"), ("b", "阿二", "cc"), ("c", "阿三", "cx")] {
            let e = test_employee(id, json!({ "name": name, "agent": on }));
            db.put_config(ConfigKind::Employee, id, &e, 1).unwrap();
        }
        let who = |ids: &[&str]| ids.iter().map(|id| One::Employee(id.to_string())).collect::<Vec<_>>();
        assert!(library.out_of_quota(&who(&["b"]), true, Lang::Zh).unwrap().is_empty(), "nobody is on it");
        assert!(library.out_of_quota(&who(&["nobody"]), true, Lang::Zh).is_err());

        let hints = library.out_of_quota(&who(&["b", "a", "c"]), true, Lang::Zh).unwrap();
        assert_eq!(hints.len(), 1, "Pi is out too, and none of them uses it");
        assert_eq!((hints[0].agent.id.as_str(), hints[0].members.join("、")), ("cx", "阿一、阿三".to_string()));
        assert_eq!(hints[0].instead.as_ref().unwrap().agent, "cc");
        assert_eq!(hints[0].line, "Codex 上次用到时额度用完了。阿一、阿三照旧用它，还没恢复的话会停下来问你。");
        assert_eq!(hints[0].swapped_line, "阿一、阿三这次先用 Claude。");

        // Another account comes before another kind, and a stand-in before both.
        agent("cx2", "codex", json!({ "name": "Codex 2" }));
        let of = || library.out_of_quota(&who(&["a"]), true, Lang::Zh).unwrap().remove(0);
        assert_eq!(of().instead.unwrap().agent, "cx2");
        library.agents.stand_in("cx", "cc").unwrap();
        let hint = of();
        assert_eq!(hint.instead.as_ref().unwrap().agent, "cc");
        assert!(hint.line.ends_with("还没恢复的话会换成 Claude 接着做。"), "{}", hint.line);

        // Nobody can take a lead over when what is left cannot lead.
        for id in ["cx2", "cc"] {
            library.agents.ran_out(id).unwrap();
        }
        library.agents.quota_back("pi").unwrap();
        assert!(library.out_of_quota(&who(&["a"]), true, Lang::Zh).unwrap()[0].instead.is_none());
        let alone = library.out_of_quota(&who(&["a"]), false, Lang::Zh).unwrap();
        assert_eq!(alone[0].instead.as_ref().unwrap().agent, "pi", "a chat needs no lead");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
