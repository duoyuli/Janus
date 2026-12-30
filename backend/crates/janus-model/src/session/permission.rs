//! What an approval option does, as ACP names it, and how Janus words it whatever the agent wrote;
//! the options of a request (`offered`), and the one words pick (`picked`).

use crate::json::{list, text, truthy};
use janus_base::lang::Lang;
use janus_base::tr;
use serde_json::{Value, json};

janus_base::wire_enum! {
    /// What an approval option does, as ACP names it (`PermissionOptionKind`).
    pub enum PermissionKind {
        AllowOnce = "allow_once",
        AllowAlways = "allow_always",
        RejectOnce = "reject_once",
        RejectAlways = "reject_always",
    }
}

impl PermissionKind {
    /// The kind of an option as the agent sent it; none for one ACP does not name.
    pub fn of(option: &Value) -> Option<PermissionKind> {
        option["kind"].as_str().and_then(PermissionKind::parse)
    }

    pub fn allows(self) -> bool {
        matches!(self, PermissionKind::AllowOnce | PermissionKind::AllowAlways)
    }
}

impl PermissionKind {
    /// The option in the same words whatever the agent wrote.
    pub fn word(self, l: Lang) -> &'static str {
        match self {
            PermissionKind::AllowOnce => l.pick("允许一次", "Allow Once"),
            PermissionKind::AllowAlways => l.pick("始终允许", "Always Allow"),
            PermissionKind::RejectOnce => l.pick("拒绝", "Deny"),
            PermissionKind::RejectAlways => l.pick("始终拒绝", "Always Deny"),
        }
    }

    /// What the option does past this once: an "always" option's effect on what the agent asks
    /// next; none for the others.
    pub fn always_note(self, l: Lang) -> Option<&'static str> {
        match self {
            PermissionKind::AllowAlways => {
                Some(l.pick("之后同类操作不再询问", "Future operations of this kind will be allowed automatically"))
            }
            PermissionKind::RejectAlways => {
                Some(l.pick("之后同类操作直接拒绝", "Future operations of this kind will be denied automatically"))
            }
            PermissionKind::AllowOnce | PermissionKind::RejectOnce => None,
        }
    }
}

/// One of an approval's options, as it is read whoever decides.
#[derive(Clone, Debug, PartialEq)]
pub struct PermissionOption {
    /// The agent's `optionId`.
    pub id: String,
    /// The agent's own words for it.
    pub name: String,
    /// None for a kind ACP does not name.
    pub kind: Option<PermissionKind>,
    pub label: String,
    pub help: String,
}

impl PermissionOption {
    pub fn allows(&self) -> bool {
        self.kind.is_some_and(PermissionKind::allows)
    }

    /// Whether it cannot be picked in a request that holds characters that do not show (`hidden`,
    /// `Approval::hidden`): nothing is allowed for good that may not be what it looks like.
    pub fn disabled(&self, hidden: bool) -> bool {
        hidden && self.kind == Some(PermissionKind::AllowAlways)
    }

    /// What it goes by in words: its label in either language, the agent's own, and the plain words
    /// for allowing or refusing this once.
    pub fn words(&self) -> Vec<String> {
        let mut words = vec![self.label.clone(), self.name.clone()];
        words.extend(self.kind.iter().flat_map(|k| [Lang::Zh, Lang::En].map(|l| k.word(l).to_string())));
        let plain: &[&str] = match self.kind {
            Some(PermissionKind::AllowOnce) => &["允许", "批准", "同意", "allow", "approve"],
            Some(PermissionKind::RejectOnce) => &["不允许", "不批准", "不同意", "reject"],
            _ => &[],
        };
        words.extend(plain.iter().map(|w| w.to_string()));
        words.retain(|w| !w.trim().is_empty());
        words
    }
}

/// An approval's `options` in the same words whatever the agent wrote: allow once, always allow,
/// deny, always deny; the agent's own words and what "always" does are kept as the help. An agent that
/// gave none is allowed or denied once.
pub fn offered(options: &Value, l: Lang) -> Vec<PermissionOption> {
    let fallback = json!([{ "optionId": "", "name": "", "kind": "allow_once" }, { "optionId": "", "name": "", "kind": "reject_once" }]);
    let list = if list(options).is_empty() { list(&fallback) } else { list(options) };
    list.iter()
        .map(|o| {
            let kind = PermissionKind::of(o);
            let name = if truthy(&o["name"]) { text(&o["name"]) } else { text(&o["optionId"]) };
            let label = kind.map(|k| k.word(l).to_owned()).unwrap_or_else(|| name.clone());
            let note = kind.and_then(|k| k.always_note(l));
            let own =
                (!name.is_empty() && name != label).then(|| tr!(l, "Agent 的原话：{}", "Agent’s wording: {}", name));
            let help = note.map(str::to_owned).into_iter().chain(own).collect::<Vec<_>>().join(l.pick("。", ". "));
            PermissionOption {
                id: text(&o["optionId"]),
                name: if name.is_empty() { label.clone() } else { name },
                kind,
                label,
                help,
            }
        })
        .collect()
}

/// The option of `options` that `said` begins with, and what it says beyond that. The longest words
/// win (不允许 before 允许), and they must stand by themselves: 「允许它写」 picks nothing, as what is
/// allowed there is not what was asked.
pub fn picked<'a, 'b>(options: &'a [PermissionOption], said: &'b str) -> Option<(&'a PermissionOption, &'b str)> {
    let said = said.trim();
    let begins = |word: &str| {
        let mut rest = said.char_indices();
        for w in word.chars() {
            let (_, c) = rest.next()?;
            if !c.to_lowercase().eq(w.to_lowercase()) {
                return None;
            }
        }
        let rest = rest.as_str();
        rest.chars().next().is_none_or(|c| !c.is_alphanumeric()).then_some(rest)
    };
    let found = options.iter().flat_map(|o| o.words().into_iter().filter_map(move |w| Some((o, begins(w.trim())?))));
    let (option, rest) = found.min_by_key(|(_, rest)| rest.len())?;
    Some((option, rest.trim_matches(|c: char| c.is_whitespace() || "，,。.；;：:、".contains(c))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Value {
        json!([
            { "optionId": "a", "name": "Yes", "kind": "allow_once" },
            { "optionId": "b", "name": "Yes, and don't ask again", "kind": "allow_always" },
            { "optionId": "c", "name": "No", "kind": "reject_once" },
        ])
    }

    /// Words pick an option by its label in either language, the agent's own or a plain one, and what
    /// follows is kept apart.
    #[test]
    fn words_pick_an_option_and_may_say_more() {
        let offered = offered(&options(), Lang::Zh);
        let pick = |said| picked(&offered, said).map(|(o, more)| (o.id.as_str(), more));
        assert_eq!(pick("允许"), Some(("a", "")));
        assert_eq!(pick(" Allow once. "), Some(("a", "")));
        assert_eq!(pick("始终允许，别动旧接口"), Some(("b", "别动旧接口")));
        assert_eq!(pick("yes, and don't ask again"), Some(("b", "")));
        assert_eq!(pick("不允许：太危险"), Some(("c", "太危险")));
        assert_eq!(pick("拒绝\n换个包"), Some(("c", "换个包")));
        for vague in ["", "好", "允许它写", "allowed", "A", "先别拒绝"] {
            assert_eq!(pick(vague), None, "{vague}");
        }
    }

    #[test]
    fn an_agent_that_offers_nothing_is_allowed_or_denied_once() {
        let opts = offered(&Value::Null, Lang::Zh);
        assert_eq!(opts.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["允许一次", "拒绝"]);
        assert!(opts.iter().all(|o| o.id.is_empty()));
        let other = offered(&json!([{ "optionId": "x", "name": "Proceed", "kind": "other" }]), Lang::Zh);
        assert_eq!(other[0].label, "Proceed", "an unknown kind keeps the agent's words");
    }

    /// Nothing the agent did not offer is picked for it.
    #[test]
    fn an_option_that_is_not_offered_is_not_picked() {
        let only_always = json!([{ "optionId": "b", "name": "Always", "kind": "allow_always" }]);
        assert_eq!(picked(&offered(&only_always, Lang::Zh), "允许"), None);
    }
}
