//! The two ways a server speaks MCP, and what tells them apart. A legacy server (2025-11-25 and
//! earlier) opens with `initialize`; a modern one (2026-07-28) has no opening: every request says
//! which version it is and what the client can do (`meta`), and over HTTP repeats some of it in
//! headers (`request_headers`). Which one a server is, is found by asking it `server/discover`
//! (`mcp::open`) and read here from its answer (`discovered`). Nothing here reaches a server.

use super::client::Said;
use super::rpc::{INVALID_PARAMS, METHOD_NOT_FOUND};
use super::web::Unlike;
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};

wire_enum! {
    /// How a server speaks MCP, kept once it is known (`Card::era`, a connector's `Way::Mcp`).
    pub enum Era {
        /// No opening and no session: each request stands alone (2026-07-28).
        Modern = "modern",
        /// `initialize` first (2025-11-25 and earlier).
        Legacy = "legacy",
    }
}

/// The modern version Janus speaks.
pub(crate) const MODERN: &str = "2026-07-28";
/// The legacy versions Janus speaks, newest first: what the router and the board agree to with an
/// agent, and what the router accepts from a library server. Every one has `initialize` and the
/// same `tools/list` and `tools/call`.
pub(crate) const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// MCP: the headers of a request do not match its body, or one is missing.
pub(crate) const HEADER_MISMATCH: i64 = -32020;
/// MCP: the server needs something of the client that the client did not say it has.
pub(crate) const MISSING_CAPABILITY: i64 = -32021;
/// MCP: the server does not speak the version asked for.
pub(crate) const UNSUPPORTED_VERSION: i64 = -32022;

const PROTOCOL_KEY: &str = "io.modelcontextprotocol/protocolVersion";

/// The version to answer a client's `initialize` with: the one it asked for when Janus speaks it,
/// otherwise the newest Janus speaks, and the client decides whether to go on.
pub(crate) fn agreed_version(asked: &Value) -> &'static str {
    legacy_version(asked).unwrap_or(VERSIONS[0])
}

/// `said` as one of the legacy versions Janus speaks.
pub(crate) fn legacy_version(said: &Value) -> Option<&'static str> {
    VERSIONS.into_iter().find(|v| said.as_str() == Some(*v))
}

/// What every modern request carries in `params._meta`: the version, who asks, and what Janus can
/// give a server that asks back: the working directory (`roots`), nothing of the person or a model.
fn meta() -> Value {
    json!({
        PROTOCOL_KEY: MODERN,
        "io.modelcontextprotocol/clientInfo": { "name": "janus", "version": janus_base::config::version() },
        "io.modelcontextprotocol/clientCapabilities": { "roots": {} },
    })
}

/// `params` as a modern request carries them.
pub(crate) fn with_meta(mut params: Value) -> Value {
    params["_meta"] = meta();
    params
}

/// An error a server answered a request with, in its own words.
#[derive(Clone, Debug)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Value,
}

impl RpcError {
    /// The error `reply` carries, if it is one.
    pub(crate) fn of(reply: &Value, lang: Lang) -> Option<RpcError> {
        let e = reply.get("error").filter(|e| !e.is_null())?;
        let message = e["message"]
            .as_str()
            .map_or_else(|| tr!(lang, "服务器返回了错误", "The server answered with an error"), str::to_string);
        Some(RpcError { code: e["code"].as_i64().unwrap_or_default(), message, data: e["data"].clone() })
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RpcError {}

/// Read the answer to `server/discover`: what a modern server says of itself, `None` from a
/// legacy one, an error when Janus speaks none of its versions. Only what the specification has a
/// modern server answer counts as one: anything else, whatever its code or words, is what a
/// legacy server made of a request it does not know.
pub(crate) fn discovered(reply: &Value, lang: Lang) -> Result<Option<Said>> {
    if let Some(e) = RpcError::of(reply, lang) {
        return refused_discovery(&e, lang).map(|modern| modern.then(Said::default));
    }
    let result = &reply["result"];
    let versions = strings(&result["supportedVersions"]);
    if versions.is_empty() || !result["capabilities"].is_object() {
        return Ok(None);
    }
    Ok(speaks_modern(&versions, lang)?.then(|| Said::of_modern(result)))
}

/// Read an error `server/discover` was answered with: whether it is a modern server's all the
/// same. The two errors of a modern server that no other answer to it can mend are its error.
pub(crate) fn refused_discovery(e: &RpcError, lang: Lang) -> Result<bool> {
    match e.code {
        UNSUPPORTED_VERSION => {
            let versions = strings(&e.data["supported"]);
            if versions.is_empty() { Ok(false) } else { speaks_modern(&versions, lang) }
        }
        HEADER_MISMATCH | MISSING_CAPABILITY => Err(e.clone().into()),
        _ => Ok(false),
    }
}

/// Whether a server of `versions` is spoken to as a modern one; as a legacy one when that is all
/// they share.
fn speaks_modern(versions: &[&str], lang: Lang) -> Result<bool> {
    if versions.contains(&MODERN) {
        return Ok(true);
    }
    if versions.iter().any(|v| VERSIONS.contains(v)) {
        return Ok(false);
    }
    Err(Unlike(unspoken(&versions.join(lang.list_sep()), lang)).into())
}

/// A server speaks only `theirs`.
pub(crate) fn unspoken(theirs: &str, lang: Lang) -> String {
    let ours = [&[MODERN][..], &VERSIONS].concat().join(lang.list_sep());
    tr!(
        lang,
        "服务器要用 MCP 协议版本「{theirs}」，Janus 支持的是 {ours}",
        "The server wants MCP version “{theirs}”; Janus speaks {ours}"
    )
}

/// The strings of the list `v`; none when it is not a list of strings.
fn strings(v: &Value) -> Vec<&str> {
    v.as_array().and_then(|all| all.iter().map(Value::as_str).collect()).unwrap_or_default()
}

/// The answer a modern server gives instead of a result when it needs something first (MCP's
/// multi round-trip requests): the params to ask `params` again with. Janus gives it the working
/// directory (`root`); what only the person or a model could answer is an error that says what
/// the server wanted, for the agent to act on.
pub(crate) fn answered(params: &Value, result: &Value, root: &str, lang: Lang) -> Result<Value> {
    let mut again = params.clone();
    let asked = result["inputRequests"].as_object();
    let mut responses = serde_json::Map::new();
    for (key, req) in asked.into_iter().flatten() {
        let method = req["method"].as_str().unwrap_or_default();
        if method != "roots/list" {
            return Err(anyhow!(needs(method, &req["params"], lang)));
        }
        responses.insert(key.clone(), roots(root));
    }
    match result["requestState"].as_str() {
        Some(state) => again["requestState"] = json!(state),
        None if responses.is_empty() => bail!(tr!(
            lang,
            "服务器说还需要信息才能完成，但没有说明要什么",
            "The server needs more to finish this, but did not say what"
        )),
        None => {}
    }
    if !responses.is_empty() {
        again["inputResponses"] = Value::Object(responses);
    }
    Ok(again)
}

/// The answer to `roots/list`: the working directory.
pub(crate) fn roots(root: &str) -> Value {
    json!({ "roots": [{ "uri": root, "name": "workspace" }] })
}

/// A tool stopped to ask the client `method`, which Janus cannot answer.
fn needs(method: &str, params: &Value, lang: Lang) -> String {
    let words = janus_base::text::one_line(params["message"].as_str().unwrap_or_default(), 300);
    match method {
        "elicitation/create" if !words.is_empty() => tr!(
            lang,
            "工具没有完成：服务器要用户先回答「{words}」，Janus 不能代为转达。如果工具的参数里能写明，就写上再调用；不能就告诉用户",
            "The tool did not finish: the server wants the person to answer “{words}” first, which Janus cannot pass on. If the tool's arguments can say it, call it again with that; otherwise tell the person"
        ),
        "elicitation/create" => tr!(
            lang,
            "工具没有完成：服务器要用户在调用中途填写信息，Janus 里没有填的地方，再调用一次也一样。告诉用户，这个工具在 Janus 里用不了",
            "The tool did not finish: the server wants the person to fill something in during the call, and Janus has no place for that; calling it again changes nothing. Tell the person this tool does not work in Janus"
        ),
        "sampling/createMessage" => tr!(
            lang,
            "工具没有完成：服务器要 Janus 替它调用模型，Janus 不提供",
            "The tool did not finish: the server wants Janus to call a model for it, which Janus does not do"
        ),
        other => tr!(
            lang,
            "工具没有完成：服务器要 Janus 先回答「{other}」，Janus 不支持",
            "The tool did not finish: the server wants an answer to “{other}” first, which Janus does not support"
        ),
    }
}

/// A modern server's error as the agent reads it: what it lacks from Janus said in words.
pub(crate) fn plainly(e: RpcError, lang: Lang) -> RpcError {
    if e.code != MISSING_CAPABILITY {
        return e;
    }
    let wants: Vec<&str> =
        e.data["requiredCapabilities"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
    let method = match wants.first() {
        Some(&"elicitation") => "elicitation/create",
        Some(&"sampling") => "sampling/createMessage",
        Some(other) => other,
        None => return e,
    };
    RpcError { message: needs(method, &Value::Null, lang), ..e }
}

/// Whether `e`, answering a request sent the legacy way, is a modern server turning it away.
pub(crate) fn turns_legacy_away(e: &RpcError) -> bool {
    matches!(e.code, HEADER_MISMATCH | UNSUPPORTED_VERSION | INVALID_PARAMS)
}

/// Whether `e`, answering a modern call with an HTTP error, may be a legacy server turning it
/// away: none of the errors a modern server has for a call it understood.
pub(crate) fn may_turn_modern_away(e: &RpcError) -> bool {
    !matches!(e.code, HEADER_MISMATCH | MISSING_CAPABILITY | INVALID_PARAMS | METHOD_NOT_FOUND)
}

/// The headers of a modern request over HTTP: the version, the method, the name of what it calls
/// and, for a call of `tool` (as the server listed it), the arguments its schema marks
/// (`x-mcp-header`).
pub(crate) fn request_headers(method: &str, params: &Value, tool: Option<&Value>) -> HeaderMap {
    let mut out = HeaderMap::new();
    let mut put = |name: HeaderName, text: &str| {
        if let Ok(v) = HeaderValue::from_str(&header_text(text)) {
            out.insert(name, v);
        }
    };
    put(HeaderName::from_static("mcp-protocol-version"), MODERN);
    put(HeaderName::from_static("mcp-method"), method);
    if let Some(name) = params["name"].as_str() {
        put(HeaderName::from_static("mcp-name"), name);
    }
    for (path, name) in tool.and_then(|t| marked(&t["inputSchema"]).ok()).unwrap_or_default() {
        let value = path.iter().fold(&params["arguments"], |v, key| &v[key]);
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            // `42.0` is the integer 42.
            Value::Number(n) => match n.as_f64() {
                Some(f) if !n.is_i64() && !n.is_u64() && f.fract() == 0.0 => format!("{f:.0}"),
                _ => n.to_string(),
            },
            _ => continue,
        };
        if let Ok(name) = HeaderName::from_bytes(format!("mcp-param-{name}").as_bytes()) {
            put(name, &text);
        }
    }
    out
}

/// `text` as a header carries it: as it is when it is plain ASCII, else in Base64 between MCP's marks.
fn header_text(text: &str) -> String {
    let plain = text.bytes().all(|b| matches!(b, b'\t' | 0x20..=0x7e))
        && text.trim_matches([' ', '\t']) == text
        && !(text.starts_with("=?base64?") && text.ends_with("?="));
    if plain {
        return text.to_string();
    }
    format!("=?base64?{}?=", base64::engine::general_purpose::STANDARD.encode(text))
}

/// The arguments the schema of a tool wants repeated in headers (`x-mcp-header`): where each is
/// and its header's name. A mark MCP does not allow makes the whole tool one not to use: why.
pub(crate) fn marked(schema: &Value) -> Result<Vec<(Vec<String>, String)>, String> {
    let mut out = vec![];
    find_marks(schema, &mut vec![], true, &mut out)?;
    let mut names: Vec<String> = out.iter().map(|(_, n)| n.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    if names.len() != out.len() { Err("x-mcp-header repeats a name".into()) } else { Ok(out) }
}

/// Find the marks under `schema`, the property at `path`. `reached`: only through `properties`,
/// where alone a mark may be.
fn find_marks(
    schema: &Value,
    path: &mut Vec<String>,
    reached: bool,
    out: &mut Vec<(Vec<String>, String)>,
) -> Result<(), String> {
    let map = match schema {
        Value::Object(map) => map,
        Value::Array(all) => return all.iter().try_for_each(|s| find_marks(s, path, false, out)),
        _ => return Ok(()),
    };
    if let Some(mark) = map.get("x-mcp-header") {
        let name = mark.as_str().unwrap_or_default();
        let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
        if name.is_empty() || !name.bytes().all(token) {
            return Err(format!("x-mcp-header {mark} is not a header's name"));
        }
        if !reached || path.is_empty() {
            return Err(format!("x-mcp-header {name} is not on a property of its own"));
        }
        let kinds = match &map.get("type") {
            Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).filter(|t| *t != "null").collect(),
            Some(Value::String(one)) => vec![one.as_str()],
            _ => vec![],
        };
        if kinds.is_empty() || !kinds.iter().all(|t| matches!(*t, "string" | "integer" | "boolean")) {
            return Err(format!("x-mcp-header {name} is on a value that is no text, integer or yes-or-no"));
        }
        out.push((path.clone(), name.to_string()));
    }
    for (key, under) in map {
        match (key.as_str(), under) {
            // Values, not schemas.
            ("default" | "const" | "enum" | "examples" | "x-mcp-header", _) => {}
            ("properties", Value::Object(props)) => {
                for (name, prop) in props {
                    path.push(name.clone());
                    find_marks(prop, path, reached, out)?;
                    path.pop();
                }
            }
            _ => find_marks(under, path, false, out)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(reply: Value) -> Result<Option<Said>> {
        discovered(&reply, Lang::Zh)
    }

    /// Only what the specification has a modern server answer counts as one.
    #[test]
    fn a_modern_server_is_told_by_what_the_specification_says_alone() {
        let ok = json!({ "result": { "resultType": "complete", "supportedVersions": ["2026-07-28", "2025-11-25"],
            "capabilities": { "tools": {} }, "instructions": "\nLooks things up.\nMore.",
            "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "x", "title": "X" } } } });
        let said = read(ok).unwrap().unwrap();
        assert_eq!((said.title.as_str(), said.says.as_str()), ("X", "Looks things up."));
        let unsupported = |supported: Value| json!({ "error": { "code": -32022, "message": "no", "data": { "supported": supported } } });
        assert!(read(unsupported(json!(["2026-07-28"]))).unwrap().is_some());

        for legacy in [
            json!({ "error": { "code": -32601, "message": "Method not found" } }),
            // mcp-grafana 1.6.0's, which a client reading the words took for a modern server's.
            json!({ "error": { "code": -32601, "message": "\"server/discover\" requires protocol version 2026-07-28 or later" } }),
            json!({ "error": { "code": -32602, "message": "Invalid request parameters", "data": "" } }),
            json!({ "error": { "code": -32022, "message": "2026-07-28" } }),
            unsupported(json!("2026-07-28")),
            // Modern in form, but the versions it shares with Janus are legacy ones.
            unsupported(json!(["2025-11-25"])),
            json!({ "result": { "supportedVersions": ["2025-11-25"], "capabilities": {} } }),
            json!({ "result": {} }),
            json!({ "result": { "supportedVersions": "2026-07-28", "capabilities": {} } }),
            json!({ "result": { "supportedVersions": ["2026-07-28"] } }),
            json!({ "result": { "protocolVersion": "2025-11-25", "capabilities": {} } }),
        ] {
            assert_eq!(read(legacy.clone()).unwrap(), None, "{legacy}");
        }
        let newer = read(unsupported(json!(["2027-03-30"]))).unwrap_err().to_string();
        assert!(newer.contains("2027-03-30") && newer.contains("2026-07-28"), "{newer}");
        assert!(read(json!({ "error": { "code": -32020, "message": "Header mismatch" } })).is_err());
    }

    #[test]
    fn header_values_are_plain_or_in_base64() {
        // The specification's own examples.
        assert_eq!(header_text("us-west1"), "us-west1");
        assert_eq!(header_text("Hello, 世界"), "=?base64?SGVsbG8sIOS4lueVjA==?=");
        assert_eq!(header_text(" padded "), "=?base64?IHBhZGRlZCA=?=");
        assert_eq!(header_text("line1\nline2"), "=?base64?bGluZTEKbGluZTI=?=");
        assert_eq!(header_text("=?base64?literal?="), "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?=");
    }

    #[test]
    fn marked_arguments_go_into_headers() {
        let tool = json!({ "inputSchema": { "type": "object", "properties": {
            "region": { "type": "string", "x-mcp-header": "Region" },
            "opts": { "type": "object", "properties": { "n": { "type": ["integer", "null"], "x-mcp-header": "N" } } },
            "dry": { "type": "boolean", "x-mcp-header": "Dry" },
            "left": { "type": "string", "x-mcp-header": "Left" },
        } } });
        let params = json!({ "name": "查询", "arguments": { "region": "eu", "opts": { "n": 42.0 }, "dry": false, "left": null } });
        let h = request_headers("tools/call", &params, Some(&tool));
        let get = |k: &str| h.get(k).map(|v| v.to_str().unwrap().to_string());
        assert_eq!(get("mcp-protocol-version").as_deref(), Some("2026-07-28"));
        assert_eq!(get("mcp-method").as_deref(), Some("tools/call"));
        assert_eq!(get("mcp-name").as_deref(), Some("=?base64?5p+l6K+i?="));
        assert_eq!(get("mcp-param-region").as_deref(), Some("eu"));
        assert_eq!(get("mcp-param-n").as_deref(), Some("42"));
        assert_eq!(get("mcp-param-dry").as_deref(), Some("false"));
        assert_eq!(get("mcp-param-left"), None, "no value, no header");
    }

    #[test]
    fn a_mark_mcp_does_not_allow_is_refused() {
        let prop = |p: Value| marked(&json!({ "type": "object", "properties": { "a": p } }));
        assert!(prop(json!({ "type": "string", "x-mcp-header": "A" })).is_ok());
        assert!(prop(json!({ "type": "string", "default": { "x-mcp-header": 1 } })).unwrap().is_empty());
        assert!(prop(json!({ "type": "string", "x-mcp-header": "" })).is_err());
        assert!(prop(json!({ "type": "string", "x-mcp-header": "a b" })).is_err());
        assert!(prop(json!({ "type": "number", "x-mcp-header": "A" })).is_err());
        assert!(prop(json!({ "type": "array", "items": { "type": "string", "x-mcp-header": "A" } })).is_err());
        assert!(prop(json!({ "anyOf": [{ "type": "string", "x-mcp-header": "A" }] })).is_err());
        let twice = json!({ "properties": { "a": { "type": "string", "x-mcp-header": "Id" }, "b": { "type": "string", "x-mcp-header": "id" } } });
        assert!(marked(&twice).is_err());
    }

    /// The official SDK's servers refuse at once what Janus did not say it can do, without the
    /// question: a real agent told only that sent the person to fill it in in Janus, and tried again.
    #[test]
    fn a_tool_that_needs_what_janus_lacks_says_that_nothing_here_helps() {
        let refused = |wants: Value| {
            RpcError {
            code: MISSING_CAPABILITY,
            message: "Cannot request input 'who' (elicitation/create): the request's client capabilities do not declare the required capability".into(),
            data: json!({ "requiredCapabilities": wants }),
        }
        };
        let form = || refused(json!({ "elicitation": { "form": {} } }));
        let zh = plainly(form(), Lang::Zh);
        assert_eq!(zh.code, MISSING_CAPABILITY);
        assert!(zh.message.contains("Janus 里没有填的地方") && zh.message.contains("告诉用户"), "{zh}");
        let en = plainly(form(), Lang::En).message;
        assert!(en.contains("Janus has no place for that") && en.contains("Tell the person"), "{en}");
        assert!(plainly(refused(json!({ "sampling": {} })), Lang::Zh).message.contains("调用模型"));
        assert_eq!(plainly(refused(Value::Null), Lang::Zh).message, form().message, "its own words when it names none");
    }

    /// The working directory is given; what only the person or a model can answer is said.
    #[test]
    fn what_a_server_needs_first_is_given_or_named() {
        let params = json!({ "name": "t", "arguments": {} });
        let ask = |requests: Value| json!({ "resultType": "input_required", "inputRequests": requests, "requestState": "s1" });
        let again = answered(&params, &ask(json!({ "r": { "method": "roots/list" } })), "file:///w", Lang::Zh).unwrap();
        assert_eq!(again["inputResponses"]["r"]["roots"][0]["uri"], "file:///w");
        assert_eq!((&again["requestState"], &again["name"]), (&json!("s1"), &json!("t")));
        let login =
            ask(json!({ "q": { "method": "elicitation/create", "params": { "message": "你的 GitHub 用户名？" } } }));
        for (lang, words) in [(Lang::Zh, "用户先回答"), (Lang::En, "wants the person to answer")] {
            let why = answered(&params, &login, "file:///w", lang).unwrap_err().to_string();
            assert!(why.contains(words) && why.contains("你的 GitHub 用户名？"), "{why}");
        }
        assert!(answered(&params, &json!({ "resultType": "input_required" }), "file:///w", Lang::Zh).is_err());
        let wait = answered(&params, &json!({ "requestState": "later" }), "file:///w", Lang::Zh).unwrap();
        assert!(wait.get("inputResponses").is_none() && wait["requestState"] == "later");
    }
}
