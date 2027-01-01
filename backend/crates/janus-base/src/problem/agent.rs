//! An Agent (Claude Code, Codex, …) that would not start, sign in or answer, read from what it
//! or its process said: the sign-in it needs, the program that is missing, the quota that ran
//! out. What fixes most of these is in 设置 › Agent, on that Agent.

use super::{Place, Problem, Target, net, open_label, says, status};
use crate::here;
use crate::lang::Lang;
use crate::tr;

/// Which Agent failed: its name as shown, and its id for the button to it.
#[derive(Clone, Copy, Debug)]
pub struct Who<'a> {
    pub name: &'a str,
    pub agent: Option<&'a str>,
}

/// What `raw`, the error an Agent or its process failed with, comes down to; none when it is
/// none of the known ones.
pub fn failed(raw: &str, who: Who, l: Lang) -> Option<Problem> {
    let name = who.name;
    let settings = |p: Problem| p.open(open_label(Place::Agents, l), Place::Agents, who.agent);
    let code = status(raw).or_else(|| embedded_status(raw));
    let p = if account_unverified(raw) {
        settings(Problem::user(
            tr!(l, "{name} 的账号需要先验证", "{name}'s account has to be verified first"),
            here!(
                l,
                "在这台 Mac 上打开 Antigravity，按它的提示在浏览器里完成 Google 账号的验证；再到「设置 › Agent」打开 {}，点「检查」通过后重试。",
                "Open Antigravity on this Mac and verify the Google account in the browser as it asks; then open {} in Settings › Agents, run Check, and try again once it passes.",
                name
            ),
        ))
    } else if signed_out(raw) {
        sign_in_refused(who, l)
    } else if program_missing(raw) {
        settings(Problem::user(
            tr!(l, "找不到 {name} 的程序", "Could not find {name}'s program"),
            tr!(
                l,
                "{name} 可能没装好或被移走了。到「设置 › Agent」点「检查」，Janus 会重新安装它的运行组件；用自定义命令的话，核对命令的路径。",
                "{name} may not be installed, or was moved. Run Check in Settings › Agents and Janus reinstalls its runtime; if you set your own command, check its path."
            ),
        ))
    } else if out_of_quota(raw) {
        settings(Problem::user(
            tr!(l, "{name} 的账户额度用完了", "{name}'s account is out of quota"),
            tr!(
                l,
                "到服务商那里充值或等额度恢复，再点「继续」；也可以在「设置 › Agent」给 {name} 换一个账号或密钥。",
                "Top up with the provider or wait for the quota to reset, then Resume; or give {name} another account or key in Settings › Agents."
            ),
        ))
    } else if model_missing(raw, code) {
        settings(Problem::user(
            tr!(
                l,
                "{name} 用的模型不存在，或这个账号用不了",
                "{name}'s model does not exist, or this account cannot use it"
            ),
            tr!(
                l,
                "到「设置 › Agent」打开 {name}，核对默认模型的名字；数字员工自己选了模型的，给它换一个，再重试。",
                "In Settings › Agents, open {name} and check the name of its default model; if the employee picks a model of its own, give it another. Then try again."
            ),
        ))
    } else if code == Some(403) {
        settings(Problem::user(
            tr!(l, "{name} 的服务商拒绝了请求", "{name}'s provider refused the request"),
            tr!(
                l,
                "这个账号或密钥可能没有权限用所选的模型，或服务商不支持你所在的地区。到「设置 › Agent」给 {name} 换一个模型、账号或密钥，再重试。",
                "The account or key may not be allowed to use the chosen model, or the provider does not serve your region. Give {name} another model, account or key in Settings › Agents, then try again."
            ),
        ))
    } else if says(raw, &["rate limit", "rate_limit", "too many requests"]) || matches!(code, Some(429)) {
        Problem::wait(
            tr!(l, "{name} 的请求太频繁，被服务商限流了", "{name} was rate limited by its provider"),
            l.pick("过几分钟再点「继续」。", "Wait a few minutes, then Resume."),
        )
    } else if says(raw, &["overloaded", "service unavailable", "internal server error", "bad gateway"])
        || matches!(code, Some(500..=599))
    {
        Problem::wait(
            tr!(l, "{name} 的服务商暂时出了问题", "{name}'s provider is having trouble"),
            l.pick("这不是你的设置问题，稍后点「继续」。", "This isn't your settings. Resume in a little while."),
        )
    } else if says(
        raw,
        &["prompt is too long", "context length", "context_length_exceeded", "context window", "maximum context"],
    ) {
        Problem::user(
            tr!(l, "对话超出了 {name} 所用模型的上下文", "The conversation outgrew the context of {name}'s model"),
            l.pick(
                "开一个新会话接着做，或给它换一个上下文更长的模型。",
                "Continue in a new session, or switch it to a model with a longer context.",
            ),
        )
    } else if says(raw, &["acp 握手", "acp handshake", "秒内没有回复", "no reply within"]) {
        settings(Problem::user(
            tr!(l, "{name} 没有响应", "{name} did not respond"),
            tr!(
                l,
                "检查网络和代理后重试；一直这样就到「设置 › Agent」点「检查」，看是哪一步卡住了。",
                "Check the network and any proxy, then try again; if it keeps happening, run Check in Settings › Agents to see which step hangs."
            ),
        ))
    } else if says(raw, &["会话正被另一个进程使用"]) {
        Problem::wait(
            tr!(l, "{name} 的会话正被别的程序用着", "Another program is using {name}'s session"),
            l.pick(
                "在别处打开过这个会话的话，先把那边关掉；过一会儿再试，会接着原来的会话。",
                "If you opened this session elsewhere, close it there; try again in a moment and it goes on in the same session.",
            ),
        )
    } else if let Some(p) = net::reach(raw, Some(name), l) {
        p
    } else if says(raw, &["进程已退出", "process exited", "exited unexpectedly", "signal: 9", "killed"]) {
        Problem::unknown(tr!(l, "{name} 意外退出了", "{name} quit unexpectedly"), raw, l)
            .action(l.pick("继续", "Resume"), Target::Resume)
    } else {
        return None;
    };
    Some(p.detail(raw))
}

/// The Agent is not signed in, or its credentials are no good any more.
pub fn sign_in_refused(who: Who, l: Lang) -> Problem {
    let name = who.name;
    Problem::user(
        tr!(l, "{name} 没有登录，或凭据失效了", "{name} is not signed in, or its credentials expired"),
        tr!(
            l,
            "到「设置 › Agent」打开 {name}，重新登录或换一个 API 密钥，点「检查」通过后再重试。",
            "In Settings › Agents, open {name}, sign in again or enter another API key, and run Check before trying again."
        ),
    )
    .open(open_label(Place::Agents, l), Place::Agents, who.agent)
}

/// Whether `raw` says the Agent's account has no quota left: asked again it answers the same, so
/// the Agent is left alone until the person did something about it, or its members run on another
/// (`janus_agents::quota`). A rate limit is not that: it passes by itself in minutes.
pub fn out_of_quota(raw: &str) -> bool {
    !signed_out(raw)
        && !program_missing(raw)
        // What git and the system say of a full disk is no account's.
        && !says(raw, &["disk quota"])
        && (window_used_up(raw) || says(
            raw,
            &[
                "credit balance is too low",
                "insufficient balance",
                "insufficient credits",
                "insufficient_quota",
                "usage limit",
                "usage_limit",
                "hit your limit",
                "quota exceeded",
                "exceeded your current quota",
                "billing_hard_limit",
                "billing hard limit",
                "额度",
            ],
        ))
}

/// Whether a subscription's window is used up, by its name: 「You've hit your weekly limit」,
/// 「5-hour limit reached」, 「You've reached your Opus limit」. A rate limit is worded the same way
/// and is none.
fn window_used_up(raw: &str) -> bool {
    let lower = raw.to_lowercase();
    if lower.contains("rate limit") {
        return false;
    }
    let named = |after: &str| {
        lower.split(after).skip(1).any(|rest| {
            // Close by, as one phrase: a name of a word or two.
            rest.split_whitespace().take(4).any(|w| w.trim_matches(|c: char| !c.is_alphanumeric()) == "limit")
        })
    };
    named("hit your ")
        || named("reached your ")
        || ["hour", "daily", "weekly", "session"].iter().any(|w| lower.contains(&format!("{w} limit reached")))
}

/// Whether `raw` says Google wants the account Antigravity is signed in with verified: signing in
/// again would not help.
fn account_unverified(raw: &str) -> bool {
    says(raw, &["verification required", "verify your account to continue"])
}

/// Whether `raw` says the Agent is not signed in, or its credentials are no good any more.
pub fn signed_out(raw: &str) -> bool {
    says(
        raw,
        &[
            "authentication required",
            "invalid api key",
            "invalid x-api-key",
            "unauthorized",
            "not logged in",
            "please run /login",
            "login required",
            "auth_required",
            "oauth token has expired",
            "凭据无效",
            "authentication_error",
        ],
    ) || matches!(status(raw).or_else(|| embedded_status(raw)), Some(401))
}

/// Whether `raw`, with status `code`, says the provider has no such model.
fn model_missing(raw: &str, code: Option<u16>) -> bool {
    says(raw, &["model_not_found", "model not exist", "model not found", "no such model", "unknown model"])
        || (code == Some(404) && says(raw, &["model"]))
}

/// Whether `raw` says the Agent's program is not there to start.
fn program_missing(raw: &str) -> bool {
    says(
        raw,
        &[
            "no such file or directory",
            "enoent",
            "command not found",
            "not found in path",
            "找不到命令",
            "program not found",
        ],
    )
}

/// A status inside a provider's JSON (`"status":429`, `API Error: 529`), for Agents that wrap it.
fn embedded_status(raw: &str) -> Option<u16> {
    let at = raw.find("API Error: ").map(|i| i + "API Error: ".len())?;
    status(&raw[at..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::Owner;

    const CLAUDE: Who = Who { name: "Claude Code", agent: Some("c1") };

    #[test]
    fn a_failed_agent_says_what_to_do_and_opens_its_agent() {
        let p = failed("Authentication required", CLAUDE, Lang::Zh).unwrap();
        assert_eq!(p.title, "Claude Code 没有登录，或凭据失效了");
        assert_eq!(p.actions[0].to, Target::Open { place: Place::Agents, item: Some("c1".into()) });
        let agy = Who { name: "AG", agent: Some("a1") };
        let p = failed("Antigravity 没有回复，只提示账号需要验证：⚠ Verification Required", agy, Lang::Zh).unwrap();
        assert!(p.title == "AG 的账号需要先验证" && p.fix.contains("打开 Antigravity"), "{}", p.fix);
        assert_eq!(p.actions[0].to, Target::Open { place: Place::Agents, item: Some("a1".into()) });
        let p = failed("启动 claude-agent-acp 失败: No such file or directory (os error 2)", CLAUDE, Lang::Zh).unwrap();
        assert!(p.title.starts_with("找不到 Claude Code"));
        assert!(
            failed("API Error: 529 {\"type\":\"overloaded_error\"}", CLAUDE, Lang::Zh).unwrap().owner == Owner::Wait
        );
        assert!(
            failed("Your credit balance is too low to access the Anthropic API", CLAUDE, Lang::En)
                .unwrap()
                .title
                .contains("out of quota")
        );
        assert!(failed("429 Too Many Requests", CLAUDE, Lang::Zh).unwrap().title.contains("限流"));
        assert!(
            failed("prompt is too long: 210000 tokens > 200000 maximum", CLAUDE, Lang::Zh)
                .unwrap()
                .fix
                .contains("新会话")
        );
        assert!(failed("Agent 进程已退出", CLAUDE, Lang::Zh).unwrap().actions[0].to == Target::Resume);
        for raw in [
            "404: {\"message\":\"The model `x` does not exist\",\"code\":\"model_not_found\"}",
            "404 {\"type\":\"not_found_error\",\"message\":\"model: claude-x\"}",
            "400: {\"message\":\"Model Not Exist\"}",
        ] {
            assert!(failed(raw, CLAUDE, Lang::Zh).unwrap().title.contains("模型不存在"), "{raw}");
        }
        assert!(failed("403: {\"message\":\"Forbidden\"}", CLAUDE, Lang::Zh).unwrap().title.contains("拒绝了请求"));
        assert!(failed("404: page not found", CLAUDE, Lang::Zh).is_none());
        assert!(failed("模型说它做完了", CLAUDE, Lang::Zh).is_none());
    }

    #[test]
    fn only_an_account_with_nothing_left_is_out_of_quota() {
        for raw in [
            "You've hit your usage limit. Upgrade to Pro or try again at 5:14 PM.",
            "Claude AI usage limit reached|1767225600",
            "You've hit your limit · resets 3pm (Asia/Shanghai)",
            "You've hit your weekly limit · resets Dec 25, 3pm (Asia/Shanghai)",
            "You've hit your session limit · resets 3pm",
            "You've reached your Opus limit",
            "5-hour limit reached ∙ resets 3pm",
            "402 Insufficient Balance",
            "Your credit balance is too low to access the Anthropic API",
            "429 {\"error\":{\"code\":\"insufficient_quota\",\"message\":\"You exceeded your current quota\"}}",
        ] {
            assert!(out_of_quota(raw), "{raw}");
            assert!(failed(raw, CLAUDE, Lang::Zh).unwrap().title.contains("额度用完"), "{raw}");
        }
        for raw in [
            "429 Too Many Requests",
            "rate limit reached, try again in 20s",
            "You've hit your rate limit, try again in 20s",
            "Rate limit reached for gpt-5 on tokens per min. You can increase your rate limit by adding a \
             payment method to your account at https://platform.openai.com/account/billing",
            "fatal: sha1 file write error: Disk quota exceeded",
            "401 Unauthorized: check your billing account",
            "启动 codex-acp 失败: No such file or directory (os error 2)",
            "scripted failure",
        ] {
            assert!(!out_of_quota(raw), "{raw}");
        }
    }
}
