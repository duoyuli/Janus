//! What went wrong calling the steward's model, said so the person knows what to change: the
//! sidecar hands back the provider's own error (`404 {"error":…}`, `Connection error.`), which
//! names neither the setting at fault nor where to change it.

use crate::steward::{ApiKind, Settings};
use janus_base::lang::Lang;
use janus_base::problem::{Place, Problem, open_label, says, status};
use janus_base::tr;

/// What a failed call to the model comes down to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    /// Nothing at the address and path requested (404): the address or the format is wrong.
    Address,
    /// The provider does not know the model name.
    Model,
    /// The key was refused (401, 403).
    Key,
    /// Too many requests, or the account's quota is spent (429).
    Limit,
    /// The address could not be reached at all.
    Unreachable,
    /// The provider failed on its side (5xx).
    Server(u16),
}

impl Settings {
    /// `raw`, the error the model call failed with, as the person can act on it: what is wrong,
    /// which setting to change in 设置 › 管家, and the provider's own words in the details.
    // @project-doc docs/domains/20261202-steward.md#model_errors
    pub(crate) fn model_error(&self, raw: &str, l: Lang) -> Problem {
        let settings = |p: Problem| p.open(open_label(Place::Steward, l), Place::Steward, None).detail(raw);
        let Some(fault) = fault(raw, &self.model) else {
            return settings(Problem::unknown(l.pick("管家调用模型失败", "The steward's model call failed"), raw, l));
        };
        let (url, model) = (self.endpoint().trim_end_matches('/'), &self.model);
        let path = self.api.path();
        settings(match fault {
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
                l.pick("模型接口限流或额度用完了（429）", "The model's endpoint is rate limited or out of quota (429)"),
                l.pick(
                    "管家稍后会再试；一直这样就检查服务商账户的额度。",
                    "The steward tries again later; if it keeps happening, check the account's quota.",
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
                tr!(l, "模型的服务商出错了（{code}）", "The model's provider failed ({code})"),
                l.pick("这不是你的设置问题，稍后再试。", "This isn't your settings. Try again later."),
            ),
        })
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

/// What `raw` comes down to, `model` the name asked for; none when it is none of the known ones.
fn fault(raw: &str, model: &str) -> Option<Fault> {
    let names_model = (!model.is_empty() && raw.contains(model)) || says(raw, &["model_not_found"]);
    match status(raw) {
        Some(400 | 404) if names_model => Some(Fault::Model),
        Some(404) => Some(Fault::Address),
        Some(401 | 403) => Some(Fault::Key),
        Some(429) => Some(Fault::Limit),
        Some(code @ 500..=599) => Some(Fault::Server(code)),
        Some(_) => None,
        None => says(
            raw,
            &["connection error", "fetch failed", "enotfound", "econnrefused", "etimedout", "request timed out"],
        )
        .then_some(Fault::Unreachable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::problem::{Owner, Target};

    fn settings(api: ApiKind, url: &str) -> Settings {
        Settings { api, base_url: url.into(), model: "claude-sonnet-5-5".into(), ..Default::default() }
    }

    /// The error of issue #21: an Anthropic-format address ending in /v1, so the SDK asked for
    /// /v1/v1/messages and the gateway listed what it does serve.
    const GATEWAY_404: &str = r#"404 {"error":{"code":null,"message":"magpie serves /v1/chat/completions, /v1/responses, /v1/messages, /v1beta/models/* and /v1beta/interactions","param":null,"type":"not_found_error"}}"#;

    #[test]
    fn a_404_says_which_part_of_the_address_to_change() {
        let s = settings(ApiKind::Anthropic, "https://gw.example.com/v1/");
        let p = s.model_error(GATEWAY_404, Lang::Zh);
        assert_eq!(p.title, "模型接口的地址不对：https://gw.example.com/v1/v1/messages 不存在（404）");
        assert!(p.fix.contains("末尾的 /v1 去掉，改成 https://gw.example.com。"), "{p:?}");
        assert!(p.detail.starts_with("404 {"), "the provider's words stay in the details: {p:?}");
        assert_eq!(p.actions[0].to, Target::Open { place: Place::Steward, item: None });

        let s = settings(ApiKind::OpenAi, "https://gw.example.com");
        assert!(s.model_error("404 status code (no body)", Lang::En).fix.contains("try https://gw.example.com/v1"));
        let s = settings(ApiKind::OpenAiResponses, "https://gw.example.com/v1");
        assert!(s.model_error("404 Not Found", Lang::Zh).fix.contains("服务商要支持所选的格式"));
    }

    #[test]
    fn each_kind_of_failure_names_the_setting_to_change() {
        let s = settings(ApiKind::Anthropic, "");
        let model = r#"404 {"type":"error","error":{"type":"not_found_error","message":"model: claude-sonnet-5-5"}}"#;
        assert!(s.model_error(model, Lang::Zh).title.starts_with("这个接口没有模型「claude-sonnet-5-5」"));
        assert!(s.model_error(r#"401 {"error":"invalid x-api-key"}"#, Lang::Zh).title.contains("拒绝了密钥"));
        assert_eq!(s.model_error("429 rate limited", Lang::Zh).owner, Owner::Wait);
        assert!(
            s.model_error("Connection error.", Lang::Zh).title.starts_with("连不上模型接口 https://api.anthropic.com")
        );
        assert!(s.model_error("503 overloaded", Lang::En).title.starts_with("The model's provider failed (503)"));
        let other = s.model_error("the summary was cut off", Lang::Zh);
        assert_eq!((other.owner, other.detail.as_str()), (Owner::Unknown, "the summary was cut off"));
        assert_eq!(s.model_error("4040 tokens left", Lang::Zh).owner, Owner::Unknown, "not a status");
    }
}
