//! Who a piece of work can be handed to, whoever hands it out (the steward, the project hub, a Loop): an
//! Agent that can work now, or a team; no digital employee.

use crate::Library;
use anyhow::{Result, bail};
use janus_agents::AgentView;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_model::who::Who;

impl Library {
    /// Who `named` is, by id or by name, of those work can go to (`roster`). The error says why not and
    /// who there is.
    pub fn who_for_work(&self, named: &str, l: Lang) -> Result<Who> {
        let named = named.trim();
        let agents = self.agents.agents()?;
        let presets = self.presets()?;
        if let Some(p) = presets.iter().find(|p| p.id == named) {
            return Ok(Who::Preset(p.id.clone()));
        }
        let called: Vec<&AgentView> = match agents.iter().find(|a| a.agent.id == named) {
            Some(a) => vec![a],
            None => agents.iter().filter(|a| a.agent.name == named).collect(),
        };
        let by_id = called.first().is_some_and(|a| a.agent.id == named);
        let teams: Vec<_> = presets.iter().filter(|p| !by_id && p.name == named).collect();
        let ready: Vec<&AgentView> = called.iter().copied().filter(|a| a.ready()).collect();
        match (&ready[..], &teams[..]) {
            ([a], []) => return Ok(Who::Agent(a.agent.id.clone())),
            ([], [p]) if called.is_empty() => return Ok(Who::Preset(p.id.clone())),
            _ => {}
        }
        let why = if named.is_empty() {
            l.pick("要用 to 写明交给谁。", "Say in `to` who it goes to.").to_string()
        } else if ready.len() + teams.len() > 1 || !teams.is_empty() {
            let ids = called.iter().map(|a| format!("Agent {}", a.agent.id));
            let ids: Vec<String> = ids.chain(teams.iter().map(|p| tr!(l, "团队 {}", "team {}", p.id))).collect();
            let ids = ids.join(l.pick("、", ", "));
            tr!(l, "叫「{named}」的不止一个，写编号：{ids}。", "More than one is called “{named}”; give the id: {ids}.")
        } else if let Some(a) = called.first() {
            let how = a.pill(l).text;
            tr!(l, "Agent「{named}」现在用不了：{how}。", "Agent “{named}” cannot work now: {how}.")
        } else if self.employee_named(named).is_ok() {
            tr!(
                l,
                "「{named}」是数字员工，活只能派给 Agent 或团队。",
                "“{named}” is a digital employee; work goes only to an Agent or a team."
            )
        } else {
            tr!(l, "没有叫「{named}」的 Agent 或团队。", "No Agent or team is called “{named}”.")
        };
        let roster = self.roster(l);
        bail!(tr!(l, "{why}可以派给：\n{roster}", "{why} Who there is:\n{roster}"))
    }

    /// Who work can go to, one a line with the id: the Agents that can work now, and the teams.
    pub fn roster(&self, l: Lang) -> String {
        let read = |what| format!("reading who work can go to: {what}");
        let agents = janus_base::config::logged(self.agents.agents(), &read("Agents")).unwrap_or_default();
        let mut lines = vec![];
        for a in agents.iter().filter(|a| a.ready()) {
            // It still takes work, which waits for the person then.
            let out = a.agent.out_of_quota_at.map(|_| l.pick("，额度用完了", ", out of quota")).unwrap_or_default();
            lines.push(tr!(l, "- {}（{}）：Agent{out}", "- {} ({}): an Agent{out}", a.agent.name, a.agent.id));
        }
        if lines.is_empty() {
            let none = l.pick(
                "- 现在没有能用的 Agent：告诉用户到设置的「Agent」里接入一个，或检查已有的",
                "- No Agent can work now: tell the user to add one, or check those there are, under Agents in Settings",
            );
            lines.push(none.into());
        }
        for p in janus_base::config::logged(self.presets(), &read("teams")).into_iter().flatten() {
            lines.push(tr!(l, "- {}（{}）：团队", "- {} ({}): a team", p.name, p.id));
        }
        lines.join("\n")
    }
}
