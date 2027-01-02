//! What went wrong calling the steward's model, said so the person knows what to change: the
//! sidecar hands back the provider's own error (`404 {"error":…}`, `Connection error.`), which
//! names neither the setting at fault nor where to change it. What passes by itself is waited out
//! there first (`sidecar::PATIENCE`), and what the run waits for is said here too (`Fault::waiting`).

use crate::{ApiKind, Settings};
use janus_base::lang::Lang;
use janus_base::problem::{Place, Problem, open_label, says, status};
use janus_base::tr;
use serde::Deserialize;

/// The failed request a run waits after or ended with, as the sidecar tells of it (its `waiting` and `error` lines).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct ModelFailure {
    /// The provider's or the connection's own words.
    pub message: String,
    /// The HTTP error it was answered with; none when the connection or the answer broke.
    pub status: Option<u16>,
    /// Whether it may be over by itself.
    pub passing: bool,
    /// How many requests in a row failed, this one the last.
    pub tries: u32,
    /// What it failed with, fit for a log: nothing of the key or of what was said.
    pub reason: String,
    /// How long the wait after it is, or, for one a run ended with, how long the provider asked for.
    pub ms: Option<u64>,
}

/// What a failed call to the model comes down to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fault {
    /// Nothing at the address and path requested (404): the address or the format is wrong.
    Address,
    /// The provider does not know the model name.
    Model,
    /// The key was refused (401, 403).
    Key,
    /// Too many requests (429).
    Limit,
    /// The account has nothing left.
    Spent,
    /// The address could not be reached at all.
    Unreachable,
    /// The provider failed on its side, or is overloaded; with the status (5xx) when it gave one.
    Server(Option<u16>),
    /// The connection or the answer broke off half way.
    Cut,
}

impl Fault {
    /// What the page says while a run waits for it to be over.
    pub(crate) fn waiting(self, l: Lang) -> &'static str {
        match self {
            Fault::Limit => l.pick(
                "模型的服务商限流了，等它放行就接着做…",
                "The model's provider is limiting requests; going on once it lets up…",
            ),
            Fault::Unreachable => {
                l.pick("连不上模型，等连上就接着做…", "Can't reach the model; going on once it answers…")
            }
            Fault::Cut => l.pick("模型没答完就断开了，正在重试…", "The model's answer broke off; trying again…"),
            _ => l.pick(
                "模型的服务商出错了，等它恢复就接着做…",
                "The model's provider is failing; going on once it recovers…",
            ),
        }
    }

    /// The same for a chat app, once it has taken a while: the person need do nothing.
    pub(crate) fn told_waiting(self, l: Lang) -> String {
        let what = match self {
            Fault::Limit => l.pick("模型的服务商限流了", "The model's provider is limiting requests"),
            Fault::Unreachable | Fault::Cut => l.pick("连不上模型", "I can't reach the model"),
            _ => l.pick("模型的服务商出错了", "The model's provider is failing"),
        };
        tr!(
            l,
            "{what}，我在等它恢复，好了就接着做，不用再发一遍。",
            "{what}. I'm waiting for it and will go on once it is back; no need to send this again."
        )
    }
}

impl Settings {
    /// What the model call failed with (`failure`), as the person can act on it: what is wrong,
    /// which setting to change in 设置 › 管家, and the provider's own words in the details.
    pub(crate) fn model_error(&self, failure: &ModelFailure, l: Lang) -> Problem {
        let raw = failure.message.as_str();
        let settings = |p: Problem| p.open(open_label(Place::Steward, l), Place::Steward, None).detail(raw);
        let Some(fault) = failure.fault(&self.model) else {
            return settings(Problem::unknown(l.pick("管家调用模型失败", "The steward's model call failed"), raw, l));
        };
        let (url, model) = (self.endpoint().trim_end_matches('/'), &self.model);
        let path = self.api.path();
        let p = settings(match fault {
            Fault::Address => Problem::user(
                tr!(
                    l,
                    "模型接口的地址不对：{url}{path} 不存在（404）",
                    "The model's address is wrong: {url}{path} does not exist (404)"
                ),
                self.address_fix(l),
            ),
            Fault::Model => Problem::user(
                tr!(l, "这个接口没有模型「{model}」", "This endpoint has no model \"{model}\""),
                l.pick(
                    "到「设置 › 管家」核对模型名，要和服务商给的一字不差。",
                    "Check the model name in Settings › Steward: it must match the provider's exactly.",
                ),
            ),
            Fault::Key => Problem::user(
                l.pick("模型接口拒绝了密钥", "The model's endpoint refused the key"),
                tr!(
                    l,
                    "到「设置 › 管家」重新填密钥，确认它属于 {url} 这个服务商。",
                    "Enter it again in Settings › Steward, and make sure it is for {url}."
                ),
            ),
            Fault::Limit => Problem::wait(
                l.pick("模型的服务商限流了（429）", "The model's provider is limiting requests (429)"),
                match failure.ms {
                    Some(ms) => tr!(
                        l,
                        "它要求等 {}再试；经常这样就检查账户的额度。",
                        "It asks to wait {} before trying again; if it happens often, check the account's quota.",
                        janus_base::text::duration(ms as i64, l)
                    ),
                    None => l
                        .pick(
                            "稍后再试；一直这样就检查服务商账户的额度。",
                            "Try again later; if it keeps happening, check the account's quota.",
                        )
                        .into(),
                },
            ),
            Fault::Spent => Problem::user(
                l.pick("模型账户的额度用完了", "The model account's quota is used up"),
                tr!(
                    l,
                    "到 {url} 这个服务商的账户里检查余额和额度。",
                    "Check the balance and quota of your account at {url}."
                ),
            ),
            Fault::Unreachable => Problem::user(
                tr!(l, "连不上模型接口 {url}", "Could not reach the model at {url}"),
                l.pick(
                    "检查「设置 › 管家」里的地址、网络和代理。",
                    "Check the address in Settings › Steward, the network and any proxy.",
                ),
            ),
            Fault::Server(code) => Problem::wait(
                match code {
                    Some(code) => tr!(l, "模型的服务商出错了（{code}）", "The model's provider failed ({code})"),
                    None => tr!(l, "模型的服务商出错了", "The model's provider failed"),
                },
                l.pick("这不是你的设置问题，稍后再试。", "This isn't your settings. Try again later."),
            ),
            Fault::Cut => Problem::wait(
                l.pick("模型没答完就断开了", "The model's answer broke off"),
                l.pick(
                    "稍后再试；一直这样就检查网络和代理。",
                    "Try again later; if it keeps happening, check the network and any proxy.",
                ),
            ),
        });
        match failure.tries {
            n @ 2.. => {
                let fix = tr!(l, "试了 {n} 次都没成。{}", "Tried {n} times. {}", p.fix);
                Problem { fix, ..p }
            }
            _ => p,
        }
    }

    /// How to correct an address that answered 404, for the format chosen: the Anthropic SDK
    /// adds `/v1` itself, the OpenAI formats want it in the address.
    fn address_fix(&self, l: Lang) -> String {
        let url = self.endpoint().trim_end_matches('/');
        let v1 = url.ends_with("/v1");
        let default = self.api.default_url();
        match self.api {
            ApiKind::Anthropic if v1 => {
                let fixed = url.trim_end_matches("/v1");
                tr!(
                    l,
                    "Anthropic 格式会自己加上 /v1，到「设置 › 管家」把地址末尾的 /v1 去掉，改成 {fixed}。",
                    "The Anthropic format adds /v1 itself: in Settings › Steward, drop the /v1 at the end of the address, making it {fixed}."
                )
            }
            ApiKind::OpenAi | ApiKind::OpenAiResponses if !v1 => tr!(
                l,
                "OpenAI 格式的地址一般以 /v1 结尾，到「设置 › 管家」试试改成 {url}/v1；也确认服务商支持这个接口格式。",
                "An OpenAI-format address usually ends in /v1: in Settings › Steward, try {url}/v1, and make sure the provider supports this format."
            ),
            _ => tr!(
                l,
                "到「设置 › 管家」核对地址和接口格式：服务商要支持所选的格式，地址照它的文档填（例如 {default}）。",
                "Check the address and format in Settings › Steward: the provider must support the format chosen, and the address is as its docs give it (for example {default})."
            ),
        }
    }
}

impl ModelFailure {
    /// What it comes down to, `model` the name asked for; none when it is none of the known ones.
    pub(crate) fn fault(&self, model: &str) -> Option<Fault> {
        let raw = self.message.as_str();
        let names_model = (!model.is_empty() && raw.contains(model)) || says(raw, &["model_not_found"]);
        match self.status.or_else(|| status(raw)) {
            Some(400 | 404) if names_model => Some(Fault::Model),
            Some(404) => Some(Fault::Address),
            Some(401 | 403) => Some(Fault::Key),
            Some(402) => Some(Fault::Spent),
            // The sidecar tells a used-up quota from a limit that lifts.
            Some(429) if self.status.is_some() && !self.passing => Some(Fault::Spent),
            Some(429) => Some(Fault::Limit),
            Some(code @ 500..=599) => Some(Fault::Server(Some(code))),
            Some(_) if self.passing => Some(Fault::Server(None)),
            Some(_) => None,
            None if says(raw, &UNREACHABLE) => Some(Fault::Unreachable),
            None if !self.passing => None,
            // Said in the middle of an answer that had begun well.
            None if says(raw, &["rate_limit", "rate limit"]) => Some(Fault::Limit),
            None if says(raw, &["overloaded", "server_error", "api_error"]) => Some(Fault::Server(None)),
            None => Some(Fault::Cut),
        }
    }
}

/// How the connection says that it never came about.
const UNREACHABLE: [&str; 6] =
    ["connection error", "fetch failed", "enotfound", "econnrefused", "etimedout", "request timed out"];

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::problem::{Owner, Target};

    fn settings(api: ApiKind, url: &str) -> Settings {
        Settings { api, base_url: url.into(), model: "claude-sonnet-5-5".into(), ..Default::default() }
    }

    fn said(raw: &str) -> ModelFailure {
        ModelFailure { message: raw.into(), ..Default::default() }
    }

    /// The error of issue #21: an Anthropic-format address ending in /v1, so the SDK asked for
    /// /v1/v1/messages and the gateway listed what it does serve.
    const GATEWAY_404: &str = r#"404 {"error":{"code":null,"message":"magpie serves /v1/chat/completions, /v1/responses, /v1/messages, /v1beta/models/* and /v1beta/interactions","param":null,"type":"not_found_error"}}"#;

    #[test]
    fn a_404_says_which_part_of_the_address_to_change() {
        let s = settings(ApiKind::Anthropic, "https://gw.example.com/v1/");
        let p = s.model_error(&said(GATEWAY_404), Lang::Zh);
        assert_eq!(p.title, "模型接口的地址不对：https://gw.example.com/v1/v1/messages 不存在（404）");
        assert!(p.fix.contains("末尾的 /v1 去掉，改成 https://gw.example.com。"), "{p:?}");
        assert!(p.detail.starts_with("404 {"), "the provider's words stay in the details: {p:?}");
        assert_eq!(p.actions[0].to, Target::Open { place: Place::Steward, item: None });

        let s = settings(ApiKind::OpenAi, "https://gw.example.com");
        assert!(
            s.model_error(&said("404 status code (no body)"), Lang::En).fix.contains("try https://gw.example.com/v1")
        );
        let s = settings(ApiKind::OpenAiResponses, "https://gw.example.com/v1");
        assert!(s.model_error(&said("404 Not Found"), Lang::Zh).fix.contains("服务商要支持所选的格式"));
    }

    #[test]
    fn each_kind_of_failure_names_the_setting_to_change() {
        let s = settings(ApiKind::Anthropic, "");
        let model = r#"404 {"type":"error","error":{"type":"not_found_error","message":"model: claude-sonnet-5-5"}}"#;
        assert!(s.model_error(&said(model), Lang::Zh).title.starts_with("这个接口没有模型「claude-sonnet-5-5」"));
        assert!(s.model_error(&said(r#"401 {"error":"invalid x-api-key"}"#), Lang::Zh).title.contains("拒绝了密钥"));
        assert_eq!(s.model_error(&said("429 rate limited"), Lang::Zh).owner, Owner::Wait);
        assert!(
            s.model_error(&said("Connection error."), Lang::Zh)
                .title
                .starts_with("连不上模型接口 https://api.anthropic.com")
        );
        assert!(
            s.model_error(&said("503 overloaded"), Lang::En).title.starts_with("The model's provider failed (503)")
        );
        let other = s.model_error(&said("the summary was cut off"), Lang::Zh);
        assert_eq!((other.owner, other.detail.as_str()), (Owner::Unknown, "the summary was cut off"));
        assert_eq!(s.model_error(&said("4040 tokens left"), Lang::Zh).owner, Owner::Unknown, "not a status");
    }
    /// As the sidecar tells it: the status it was answered with, whatever the words begin with
    /// (the Responses format puts its own before it), and what has none.
    #[test]
    fn what_the_sidecar_tells_is_read_whole() {
        let s = settings(ApiKind::OpenAiResponses, "https://gw.example.com/v1");
        let failed = |status: Option<u16>, message: &str| ModelFailure {
            status,
            message: message.into(),
            passing: true,
            tries: 4,
            ..Default::default()
        };
        let p = s.model_error(&failed(Some(502), "janus API error (502): <html>"), Lang::Zh);
        assert_eq!(p.title, "模型的服务商出错了（502）");
        assert_eq!(p.fix, "试了 4 次都没成。这不是你的设置问题，稍后再试。");
        let cut = failed(None, "terminated: other side closed (UND_ERR_SOCKET)");
        assert_eq!(s.model_error(&cut, Lang::Zh).title, "模型没答完就断开了");
        let busy = failed(None, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#);
        assert_eq!(s.model_error(&busy, Lang::Zh).title, "模型的服务商出错了");

        let limited = failed(Some(429), "429 slow down");
        let hour = ModelFailure { tries: 1, ms: Some(3_600_000), ..limited.clone() };
        assert_eq!(s.model_error(&hour, Lang::Zh).fix, "它要求等 1 小时 0 分再试；经常这样就检查账户的额度。");
        let spent = ModelFailure { passing: false, tries: 1, ..limited };
        let p = s.model_error(&spent, Lang::Zh);
        assert_eq!((p.title.as_str(), p.owner), ("模型账户的额度用完了", Owner::User));
        let refused = ModelFailure { passing: false, ..failed(Some(403), "janus API error (403): no") };
        assert!(s.model_error(&refused, Lang::Zh).title.contains("拒绝了密钥"));
    }
}
