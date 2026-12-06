//! What the steward never reads, whatever source it comes from, and who it knows the person to
//! be. The rules run in Janus, before anything is kept or sent: what one stops stays on this Mac
//! as a title and a reason (`steward_skipped`), and never reaches the model.
//!
//! - Built in, each on until the person turns it off: codes and sign-in alerts, password resets
//!   and security alerts, banks, payments and bills; and what holds an ID card or bank card number
//!   keeps only its title, the number masked.
//! - The person's own: a sender, a sender's domain, or a word in the title or text.
// @project-doc docs/domains/20261206-steward_sources.md#privacy

use super::connectors::Why;
use crate::db::{Item, Skipped};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::util::now_ms;
use crate::wire::wire_enum;
use anyhow::Result;
use serde::{Deserialize, Serialize};

wire_enum! {
    /// A rule built in: on unless the person turned it off (`Settings::never_off`).
    pub enum Builtin {
        /// Verification codes and sign-in alerts.
        Codes = "codes",
        /// Password resets and security alerts.
        Resets = "resets",
        /// Banks, payments and bills.
        Money = "money",
        /// What holds an ID card or bank card number: only its title is kept, the number masked.
        Numbers = "numbers",
    }
}

wire_enum! {
    /// What a rule of the person's own matches.
    pub enum RuleKind {
        /// The sender: their address or name holds the text.
        Sender = "sender",
        /// The sender's address is at this domain (or under it).
        Domain = "domain",
        /// The title or the text holds the word.
        Word = "word",
    }
}

/// A rule the person added to what is never read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeverRule {
    pub kind: RuleKind,
    pub text: String,
}

impl NeverRule {
    /// The rule as the person wrote it, made comparable: trimmed, lower case, a domain without
    /// its `@`. None when nothing is left.
    pub fn tidy(kind: RuleKind, text: &str) -> Option<NeverRule> {
        let mut text = text.trim().to_lowercase();
        if kind == RuleKind::Domain {
            text = text.trim_start_matches('@').to_string();
        }
        (!text.is_empty()).then_some(NeverRule { kind, text })
    }

    fn matches(&self, x: &Seen) -> bool {
        let from = x.from.to_lowercase();
        match self.kind {
            RuleKind::Sender => from.contains(&self.text),
            RuleKind::Domain => address(&from).is_some_and(|a| {
                let domain = a.rsplit('@').next().unwrap_or_default();
                domain == self.text || domain.ends_with(&format!(".{}", self.text))
            }),
            RuleKind::Word => x.title.to_lowercase().contains(&self.text) || x.body.to_lowercase().contains(&self.text),
        }
    }

    /// The rule in words, for the settings and for what it stopped.
    pub fn line(&self, l: Lang) -> String {
        match self.kind {
            RuleKind::Sender => tr!(l, "发件人「{}」", "sender “{}”", self.text),
            RuleKind::Domain => tr!(l, "来自 @{}", "from @{}", self.text),
            RuleKind::Word => tr!(l, "关键词「{}」", "word “{}”", self.text),
        }
    }
}

impl Builtin {
    pub fn label(self, l: Lang) -> String {
        match self {
            Builtin::Codes => tr!(l, "验证码和登录提醒", "Codes and sign-in alerts"),
            Builtin::Resets => tr!(l, "密码重置和安全提醒", "Password resets and security alerts"),
            Builtin::Money => tr!(l, "银行、支付和账单", "Banks, payments and bills"),
            Builtin::Numbers => {
                tr!(l, "含证件号、银行卡号的内容只收标题", "Only the title of what holds an ID or card number")
            }
        }
    }

    pub fn sub(self, l: Lang) -> String {
        match self {
            Builtin::Codes => {
                tr!(l, "内置 · 例如「你的验证码是」「新设备登录」", "Built in · e.g. “your code is”, “new sign-in”")
            }
            Builtin::Resets => tr!(l, "内置", "Built in"),
            Builtin::Money => tr!(l, "内置 · 交易提醒、扣款、账单", "Built in · transactions, charges, statements"),
            Builtin::Numbers => tr!(l, "内置 · 按格式识别", "Built in · recognised by their form"),
        }
    }

    /// The words that give it away, lower case: in the title or the sender, and for codes in the
    /// beginning of the text too.
    fn words(self) -> &'static [&'static str] {
        match self {
            Builtin::Codes => &[
                "验证码",
                "校验码",
                "动态码",
                "动态密码",
                "登录提醒",
                "新设备登录",
                "登录通知",
                "异地登录",
                "verification code",
                "security code",
                "one-time",
                "one time code",
                "otp",
                "sign-in code",
                "login code",
                "new sign-in",
                "new login",
                "sign-in attempt",
                "2-step",
                "two-factor",
            ],
            Builtin::Resets => &[
                "重置密码",
                "密码重置",
                "找回密码",
                "修改密码",
                "密码已更改",
                "安全提醒",
                "安全警告",
                "账号安全",
                "password reset",
                "reset your password",
                "security alert",
                "password changed",
                "password was changed",
                "account security",
            ],
            Builtin::Money => &[
                "银行",
                "信用卡",
                "账单",
                "扣款",
                "交易提醒",
                "支付成功",
                "付款成功",
                "转账",
                "还款",
                "余额变动",
                "bank",
                "credit card",
                "statement",
                "payment received",
                "payment confirmation",
                "transaction",
                "your bill",
                "direct debit",
            ],
            Builtin::Numbers => &[],
        }
    }
}

/// One thing a source found, as the rules see it.
pub struct Seen<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// The sender or author: an address, a name, or both (`Name <a@b.c>`); empty when the source
    /// has none.
    pub from: &'a str,
}

/// What the rules say of one thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Keep,
    /// Only its title, numbers masked; no text.
    TitleOnly(String),
    /// Not read at all, by this rule.
    Never(Never),
}

/// The rule that stopped something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "camelCase")]
pub enum Never {
    Builtin { builtin: Builtin },
    Own { kind: RuleKind, text: String },
}

impl Never {
    pub fn line(&self, l: Lang) -> String {
        match self {
            Never::Builtin { builtin } => builtin.label(l),
            Never::Own { kind, text } => NeverRule { kind: *kind, text: text.clone() }.line(l),
        }
    }
}

/// What the person's rules (`never`) and the built-in ones they left on (all but `off`) say of
/// `x`. Their own rules come first: they named it.
pub fn judge(off: &[Builtin], never: &[NeverRule], x: &Seen) -> Verdict {
    if let Some(r) = never.iter().find(|r| r.matches(x)) {
        return Verdict::Never(Never::Own { kind: r.kind, text: r.text.clone() });
    }
    let head = format!("{}\n{}", x.title, x.from).to_lowercase();
    let start = crate::text::clip(x.body, 500).to_lowercase();
    for &b in Builtin::ALL.iter().filter(|b| !off.contains(b)) {
        let hit = match b {
            Builtin::Codes => b.words().iter().any(|w| head.contains(w) || start.contains(w)),
            Builtin::Numbers => false,
            _ => b.words().iter().any(|w| head.contains(w)),
        };
        if hit {
            return Verdict::Never(Never::Builtin { builtin: b });
        }
    }
    if !off.contains(&Builtin::Numbers) && (has_number(x.title) || has_number(x.body)) {
        return Verdict::TitleOnly(mask_numbers(x.title));
    }
    Verdict::Keep
}

/// The address in `from`: the part in `<…>`, or `from` itself when it is one.
fn address(from: &str) -> Option<&str> {
    let a = match (from.find('<'), from.rfind('>')) {
        (Some(i), Some(j)) if i < j => &from[i + 1..j],
        _ => from,
    };
    let a = a.trim();
    a.contains('@').then_some(a)
}

/// Runs of digits in `s`, a single space or `-` allowed between digits (`6222 0212 3456 7890`),
/// with where each starts and ends; an ID's last `X` is kept with its run.
fn digit_runs(s: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].1.is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut digits = String::new();
        let mut end = i;
        let mut j = i;
        while j < chars.len() {
            let c = chars[j].1;
            if c.is_ascii_digit() || (matches!(c, 'x' | 'X') && digits.len() == 17) {
                digits.push(c.to_ascii_uppercase());
                end = j;
                j += 1;
            } else if matches!(c, ' ' | '-') && chars.get(j + 1).is_some_and(|n| n.1.is_ascii_digit()) {
                j += 1;
            } else {
                break;
            }
        }
        let stop = chars.get(end + 1).map_or(s.len(), |c| c.0);
        out.push((start, stop, digits));
        i = end + 1;
    }
    out
}

/// Whether a run of digits is a bank card number (13 to 19 digits that pass Luhn's check) or a
/// mainland ID number (18 characters whose check character is right).
fn is_number(d: &str) -> bool {
    let id = d.len() == 18 && {
        const W: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
        const CHECK: &[u8; 11] = b"10X98765432";
        let sum: Option<u32> = d[..17].chars().zip(W).map(|(c, w)| c.to_digit(10).map(|v| v * w)).sum();
        sum.is_some_and(|s| d.as_bytes()[17] == CHECK[(s % 11) as usize])
    };
    let card = (13..=19).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit()) && {
        let sum: u32 = d
            .chars()
            .rev()
            .enumerate()
            .map(|(i, c)| {
                let v = c.to_digit(10).unwrap_or(0);
                if i % 2 == 1 { if v * 2 > 9 { v * 2 - 9 } else { v * 2 } } else { v }
            })
            .sum();
        sum.is_multiple_of(10)
    };
    id || card
}

fn has_number(s: &str) -> bool {
    digit_runs(s).iter().any(|(_, _, d)| is_number(d))
}

/// `s` with every card or ID number masked but its last four.
pub fn mask_numbers(s: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (start, stop, d) in digit_runs(s) {
        if is_number(&d) {
            out.push_str(&s[at..start]);
            out.push_str(&format!("****{}", &d[d.len() - 4..]));
            at = stop;
        }
    }
    out.push_str(&s[at..]);
    out
}

/// How long what was left aside is kept to show.
pub(crate) const SKIPPED_MS: i64 = 7 * 24 * 3600 * 1000;

/// The rules as the person has them now: their own, and the built-in ones they left on.
pub(crate) struct Rules {
    off: Vec<Builtin>,
    never: Vec<NeverRule>,
}

impl Rules {
    pub fn of(s: &super::Settings) -> Rules {
        Rules { off: s.never_off.clone(), never: s.never.clone() }
    }

    pub fn judge(&self, x: &Seen) -> Verdict {
        judge(&self.off, &self.never, x)
    }

    /// What the rules make of `item`, which they read as `x`: kept whole, kept as its title only
    /// (numbers masked, `who` its text), or left aside as a row naming `who` and the rule.
    pub fn sort(&self, item: Item, x: &Seen, who: &str) -> Sorted {
        self.judge(x).sort(item, who)
    }
}

/// What the rules made of one thing a source found.
pub(crate) enum Sorted {
    Keep(Item),
    Skip(Skipped),
}

impl Verdict {
    /// `item` as this verdict lets it be kept: whole, or only its title (numbers masked) with
    /// `who` for its text; or, never read, the row that says so.
    pub fn sort(self, mut item: Item, who: &str) -> Sorted {
        match self {
            Verdict::Keep => Sorted::Keep(item),
            Verdict::TitleOnly(title) => {
                item.title = title;
                item.body = who.to_string();
                Sorted::Keep(item)
            }
            Verdict::Never(never) => Sorted::Skip(skipped(&item, who, Why::Never { never })),
        }
    }
}

/// The row that says `item` was left aside for `why`: its title, numbers masked, and who.
pub(crate) fn skipped(item: &Item, who: &str, why: Why) -> Skipped {
    Skipped { key: item.key.clone(), title: mask_numbers(&item.title), who: who.to_string(), why, at: item.at }
}

impl App {
    pub(crate) fn never_rules(&self) -> Result<Rules> {
        Ok(Rules::of(&self.steward_settings()?))
    }

    /// Keep what the rules let through as `source`'s items and note what they left aside, in one
    /// transaction; what was left aside more than a week ago goes. Every kind of source but
    /// notifications (whose items go with their evidence) keeps what it found this way. How many
    /// items are new or changed comes back.
    pub(crate) fn keep_sorted(&self, source: &str, sorted: Vec<Sorted>) -> Result<usize> {
        let (items, skipped) = split(sorted);
        let new = self.db.keep_items(source, &items, &skipped)?;
        self.db.expire_skipped(now_ms() - SKIPPED_MS)?;
        Ok(new)
    }
}

/// What was kept, and what was left aside.
pub(crate) fn split(sorted: Vec<Sorted>) -> (Vec<Item>, Vec<Skipped>) {
    let mut items = vec![];
    let mut skipped = vec![];
    for s in sorted {
        match s {
            Sorted::Keep(i) => items.push(i),
            Sorted::Skip(s) => skipped.push(s),
        }
    }
    (items, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen<'a>(title: &'a str, body: &'a str, from: &'a str) -> Seen<'a> {
        Seen { title, body, from }
    }

    #[test]
    fn built_in_rules_stop_codes_resets_and_money() {
        let codes = Verdict::Never(Never::Builtin { builtin: Builtin::Codes });
        assert_eq!(judge(&[], &[], &seen("你的登录验证码", "", "Google <no-reply@google.com>")), codes);
        assert_eq!(judge(&[], &[], &seen("Welcome", "Your verification code is 123456", "x@y.z")), codes);
        let money = Verdict::Never(Never::Builtin { builtin: Builtin::Money });
        assert_eq!(judge(&[], &[], &seen("招商银行交易提醒", "", "")), money);
        // Turned off, it lets them through.
        assert_eq!(judge(&[Builtin::Money], &[], &seen("招商银行交易提醒", "", "")), Verdict::Keep);
        // Money is read from the title and sender, not a word deep in a work mail.
        assert_eq!(judge(&[], &[], &seen("Q4 plan", "we talked to the bank about it", "")), Verdict::Keep);
    }

    #[test]
    fn card_and_id_numbers_keep_only_the_title() {
        // A test card number (passes Luhn) in the text: the title stays, the text goes.
        let v = judge(&[], &[], &seen("付款信息", "卡号 4111 1111 1111 1111", ""));
        assert_eq!(v, Verdict::TitleOnly("付款信息".into()));
        // In the title, it is masked there too.
        let v = judge(&[], &[], &seen("身份证 11010519491231002X 已核验", "", ""));
        assert_eq!(v, Verdict::TitleOnly("身份证 ****002X 已核验".into()));
        // An order number that is not a card stays.
        assert_eq!(judge(&[], &[], &seen("订单 1234567890123", "", "")), Verdict::Keep);
        assert_eq!(judge(&[Builtin::Numbers], &[], &seen("付款信息", "4111111111111111", "")), Verdict::Keep);
    }

    #[test]
    fn the_persons_rules_match_sender_domain_and_word() {
        let domain = NeverRule::tidy(RuleKind::Domain, "@Family.example.com").unwrap();
        let word = NeverRule::tidy(RuleKind::Word, "工资条").unwrap();
        let rules = [domain.clone(), word];
        let from_family = seen("周末吃饭", "", "妈妈 <mom@mail.family.example.com>");
        assert!(matches!(judge(&[], &rules, &from_family), Verdict::Never(Never::Own { kind: RuleKind::Domain, .. })));
        assert!(matches!(judge(&[], &rules, &seen("十一月工资条", "", "hr@acme.com")), Verdict::Never(_)));
        // A domain that only ends the same way is another domain.
        assert_eq!(judge(&[], &rules, &seen("hi", "", "x@notfamily.example.com")), Verdict::Keep);
        assert!(NeverRule::tidy(RuleKind::Word, "  ").is_none());
    }
}
