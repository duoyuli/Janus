//! What an approval option does, as ACP names it, and how Janus words it whatever the agent wrote;
//! the options of a request (`offered`), and the one words pick (`picked`).

use crate::json::{list, text, truthy};
use crate::session::plan_answer::PlanAnswer;
use janus_base::lang::Lang;
use janus_base::text::show_hidden;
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
    /// What it does of a plan; none in any other request.
    pub plan: Option<PlanAnswer>,
    /// What it is listed as: no two of a request's are the same (`tell_apart`).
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

    /// What it goes by in words, first as it is listed (`begun_with`): its label in either language, the
    /// agent's own, and the plain words for allowing or refusing this once.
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
/// deny, always deny; the agent's own words and what "always" does are kept as the help. Two that would
/// read the same have the agent's words beside Janus's. An agent that gave none is allowed or denied once.
pub fn offered(options: &Value, l: Lang) -> Vec<PermissionOption> {
    let fallback = json!([{ "optionId": "", "name": "", "kind": "allow_once" }, { "optionId": "", "name": "", "kind": "reject_once" }]);
    let list = if list(options).is_empty() { list(&fallback) } else { list(options) };
    let mut options: Vec<PermissionOption> = list
        .iter()
        .map(|o| {
            let kind = PermissionKind::of(o);
            let name = if truthy(&o["name"]) { text(&o["name"]) } else { text(&o["optionId"]) };
            let plan = PlanAnswer::of(o);
            let word = plan.map(|p| p.word(l)).or(kind.map(|k| k.word(l)));
            let label = word.map(str::to_owned).unwrap_or_else(|| name.clone());
            // A plan is approved once, whatever kind the agent calls that.
            let note = kind.filter(|_| plan.is_none()).and_then(|k| k.always_note(l));
            let own =
                (!name.is_empty() && name != label).then(|| tr!(l, "Agent 的原话：{}", "Agent’s wording: {}", name));
            let help = note.map(str::to_owned).into_iter().chain(own).collect::<Vec<_>>().join(l.pick("。", ". "));
            PermissionOption {
                id: text(&o["optionId"]),
                name: if name.is_empty() { label.clone() } else { name },
                kind,
                plan,
                label,
                help,
            }
        })
        .collect();
    tell_apart(&mut options, l);
    options
}

/// The option `decided` (an approval's `approval.granted` or `approval.denied`) picked of `options`, as it is
/// listed; the words on record when it names none of them.
pub fn decided_on(options: &Value, decided: &Value, l: Lang) -> String {
    let id = text(&decided["option"]);
    let picked = offered(options, l).into_iter().find(|o| !id.is_empty() && o.id == id);
    picked.map_or_else(|| text(&decided["label"]), |o| o.label)
}

/// Two options of one kind may do quite different things (Claude Code offers two that allow for good):
/// those labelled the same get the agent's own name for each, and its id where the names are the same too.
fn tell_apart(options: &mut [PermissionOption], l: Lang) {
    for own in [|o: &PermissionOption| o.name.clone(), |o: &PermissionOption| o.id.clone()] {
        let labels: Vec<String> = options.iter().map(|o| o.label.to_lowercase()).collect();
        for (o, label) in options.iter_mut().zip(&labels) {
            let own = show_hidden(&own(o)).split_whitespace().collect::<Vec<_>>().join(" ");
            let alike = labels.iter().filter(|other| *other == label).count() > 1;
            if alike && !own.is_empty() && own != o.label {
                o.label = tr!(l, "{}（{own}）", "{} ({own})", o.label);
            }
        }
    }
}

/// What words say of the options they are held against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Begun<'a> {
    /// They begin with the option of this place, and this follows, punctuation and all.
    With(usize, &'a str),
    /// They fit more than one, so none is picked: one may do more than was meant.
    Several,
    Nothing,
}

/// Which of the options `named` `said` begins with, each given by the words it goes by, the first of them
/// as it is listed. The longest words win (不允许 before 允许); as long, those listed do.
pub fn begun_with<'a>(named: &[Vec<String>], said: &'a str) -> Begun<'a> {
    let words = named.iter().enumerate().flat_map(|(i, ws)| ws.iter().enumerate().map(move |(at, w)| (i, at, w)));
    let fits = words.filter_map(|(i, at, w)| {
        let w = w.trim();
        let rest = after(said, w).filter(|_| !w.is_empty())?;
        Some(((rest.len(), at > 0), i, rest))
    });
    let fits: Vec<_> = fits.collect();
    let Some((best, i, rest)) = fits.iter().min_by_key(|(rank, ..)| *rank) else { return Begun::Nothing };
    match fits.iter().any(|(rank, other, _)| rank == best && other != i) {
        true => Begun::Several,
        false => Begun::With(*i, rest),
    }
}

/// What follows `word` in `text`, which begins with it standing by itself: 「允许它写」 does not begin with
/// 「允许」, as what is allowed there is not what was asked.
pub fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for w in word.chars() {
        if !rest.next()?.to_lowercase().eq(w.to_lowercase()) {
            return None;
        }
    }
    let rest = rest.as_str();
    rest.chars().next().is_none_or(|c| !c.is_alphanumeric()).then_some(rest)
}

/// The option of `options` that `said` begins with, and what it says beyond that; none when it fits no
/// option or more than one (`begun_with`).
pub fn picked<'a, 'b>(options: &'a [PermissionOption], said: &'b str) -> Option<(&'a PermissionOption, &'b str)> {
    let named: Vec<Vec<String>> = options.iter().map(PermissionOption::words).collect();
    let Begun::With(i, rest) = begun_with(&named, said.trim()) else { return None };
    Some((&options[i], rest.trim_matches(|c: char| c.is_whitespace() || "，,。.；;：:、".contains(c))))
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

    /// Two options of one kind are listed with the agent's words for each, and what fits both picks
    /// neither: the wider may not be what was meant.
    #[test]
    fn options_that_would_read_the_same_are_told_apart() {
        let always = |id: &str, name: &str| json!({ "optionId": id, "name": name, "kind": "allow_always" });
        let once = json!({ "optionId": "a", "name": "Yes", "kind": "allow_once" });
        let two = json!([once, always("b", "use auto mode"), always("c", "auto-accept edits")]);
        let labels = |options: &Value, l| offered(options, l).into_iter().map(|o| o.label).collect::<Vec<_>>();
        assert_eq!(labels(&two, Lang::Zh), ["允许一次", "始终允许（use auto mode）", "始终允许（auto-accept edits）"]);
        assert_eq!(labels(&two, Lang::En)[1..], ["Always Allow (use auto mode)", "Always Allow (auto-accept edits)"]);
        for l in [Lang::Zh, Lang::En] {
            let offered = offered(&two, l);
            for o in &offered {
                for said in [o.label.clone(), o.name.clone(), format!("{}，别删旧的", o.label)] {
                    assert_eq!(picked(&offered, &said).map(|(p, _)| &p.id), Some(&o.id), "{said}");
                }
            }
            for both in ["始终允许", "Always allow, go on", "始终允许（别的）"] {
                assert_eq!(picked(&offered, both), None, "{both}");
            }
            assert_eq!(picked(&offered, "允许").map(|(o, _)| o.id.as_str()), Some("a"), "one goes by it");
        }

        // The agent's words are the same too, or missing: its ids tell them apart.
        let same = offered(&json!([always("b", "Always"), always("c", "Always"), always("d", "")]), Lang::Zh);
        let shown: Vec<&str> = same.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(shown, ["始终允许（Always）（b）", "始终允许（Always）（c）", "始终允许（d）"]);
        assert!(same.iter().all(|o| picked(&same, &o.label).unwrap().0.id == o.id));
        assert_eq!(picked(&same, "always"), None);

        // What fits both never falls back to a shorter word of a third.
        let long = json!([once, always("b", "Allow always"), always("c", "Allow always")]);
        assert_eq!(picked(&offered(&long, Lang::Zh), "Allow always"), None);
        // What one is listed as is its own, though the agent calls another that.
        let borrowed = json!([once, always("b", "Allow Once")]);
        assert_eq!(picked(&offered(&borrowed, Lang::En), "Allow Once").map(|(o, _)| o.id.as_str()), Some("a"));
    }
}
