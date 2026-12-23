//! Tidying the digital employees up in a chat: the suggestions its digital employee makes
//! (`propose_tidy`), which the person decides on one by one where the employees are listed, and the
//! chat that button starts.

use super::*;
use janus_library::employee::RECRUITER;
use janus_library::employee::tidy::Suggested;

/// What `propose_tidy` takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TidyArgs {
    suggestions: Vec<Suggested>,
}

impl Solos {
    /// `propose_tidy`: keep the chat's suggestions for the person (`Library::suggest_tidy`).
    // @project-doc docs/domains/20261031-agents_and_employees.md#tidy
    pub fn propose_tidy(&self, run: &Solo, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let TidyArgs { suggestions } = serde_json::from_value(args.clone())
            .map_err(|e| tr!(lang, "参数不对：{e}", "The arguments are not right: {e}"))?;
        let me = &run.hub.members()[0].employee;
        let titles = self.library.suggest_tidy(&run.hub.id, me, suggestions, lang)?;
        let what = titles.join(lang.item_sep());
        Ok(tr!(
            lang,
            "已交给用户：{what}。用户在数字员工页逐条决定，接受了才会改；再交一次会替换还没决定的。",
            "Handed to the person: {what}. They decide on each on the digital employees page, and nothing changes until they accept it; calling again replaces those not decided on."
        ))
    }

    /// The person asks for the digital employees to be looked over: a temporary chat with the
    /// recruiter, or, when they archived or never bound it, someone else who may propose digital
    /// employees. Its id.
    pub fn ask_tidy(self: &Arc<Self>) -> Result<String> {
        let mut who: Vec<Employee> = self.library.employees_at_work(self.k.language())?;
        who.retain(|e| e.propose_employees && !e.agent.is_empty());
        let at = who.iter().position(|e| e.id == RECRUITER).unwrap_or(0);
        if who.is_empty() {
            bail!("没有能整理名单的数字员工：招聘顾问要没有归档、选好 Agent，并打开「可以在对话里提议数字员工」");
        }
        let text = self.k.language().pick(
            "看一下我现在有哪些数字员工：职责重复的建议合并，用不上的建议归档。没有要动的就直接说。",
            "Look over my digital employees: suggest merging those who do the same and archiving those I don't need. If nothing should change, just say so.",
        );
        let who = One::Employee(who.swap_remove(at).id);
        self.start_chat(NewChat { who, text: text.into(), ..NewChat::default() }, RecordOrigin::User)
    }
}
