//! The resource library in words: where each item came from, where an MCP server is, how many of
//! its values are set, how often a skill was read, the hints on its description, what keeps it
//! from working; and each GitHub source's name, its line and the skills not imported from it yet.

pub mod recommended;

use crate::library::{ResourceKind, Warm};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_base::util::s;
use serde::Serialize;
use serde_json::{Value, json};

/// What a library item as the library lists it is (`kind`), when it says something Janus knows.
pub(crate) fn resource_kind(item: &Value) -> Option<crate::library::ResourceKind> {
    serde::Deserialize::deserialize(&item["kind"]).ok()
}

/// Where an item came from, in a few words.
pub fn origin(item: &Value, lang: Lang) -> String {
    let o = &item["origin"];
    match s(&o["type"]) {
        "folder" => {
            let path = s(&o["path"]);
            tr!(lang, "复制自 {path}", "Copied from {path}")
        }
        "git" => {
            let from = s(&item["source"]["url"]).replace("https://github.com/", "");
            if item["source"]["inSource"] == true {
                tr!(lang, "来自 {from}", "From {from}")
            } else {
                tr!(lang, "来自 {from} · 来源中已删除", "From {from} · Removed upstream")
            }
        }
        _ if resource_kind(item) == Some(ResourceKind::Skill) => {
            lang.pick("在 Janus 中新建", "Created in Janus").into()
        }
        _ => lang.pick("手动添加", "Added Manually").into(),
    }
}

/// Where an MCP server is: "stdio · npx -y gh-mcp", "HTTP · https://…", "SSE · https://…".
fn endpoint(item: &Value) -> String {
    let srv = &item["server"];
    match s(&srv["transport"]) {
        "http" => format!("HTTP · {}", s(&srv["url"])),
        "sse" => format!("SSE · {}", s(&srv["url"])),
        _ => {
            let mut words = vec![s(&srv["command"]).to_string()];
            words.extend(srv["args"].as_array().into_iter().flatten().map(|a| s(a).to_string()));
            format!("stdio · {}", words.join(" "))
        }
    }
}

/// How many of a server's variables have values, e.g. "变量 1/2 已设置", and whether all do; empty
/// when it has none.
fn vars(item: &Value, lang: Lang) -> (String, bool) {
    let vars = item["vars"].as_array().map(Vec::as_slice).unwrap_or_default();
    if vars.is_empty() {
        return (String::new(), true);
    }
    let set = vars.iter().filter(|v| v["set"] == true).count();
    let n = vars.len();
    let what = if item["server"]["transport"] == "stdio" { lang.pick("变量", "Variables") } else { "Header" };
    (tr!(lang, "{what} {set}/{n} 已设置", "{what}: {set} of {n} set"), set == n)
}

/// How much a skill has been read, without when last: the client writes that time its own way.
fn usage(item: &Value, lang: Lang) -> String {
    match item["uses"]["sessions"].as_i64().unwrap_or(0) {
        0 => lang.pick("还没有会话读过", "Not read by any session yet").into(),
        n => tr!(lang, "被 {n} 个会话读过", "Sessions that read it: {n}"),
    }
}

/// One hint on how findable a skill is, in words.
fn hint(h: &Value, lang: Lang) -> String {
    match s(&h["kind"]) {
        "short" => lang
            .pick(
                "描述太短：Agent 只凭描述判断什么时候用它，写清它做什么、什么时候用",
                "The description is too short: the agent decides when to use a skill from its description alone, so say what it does and when to use it.",
            )
            .into(),
        "noWhen" => lang
            .pick(
                "描述没写什么时候用：加一句「在……时使用」，或写在 when_to_use 字段里",
                "The description never says when to use the skill: add “Use when …”, or put it in the when_to_use field.",
            )
            .into(),
        "long" => {
            let n = |k: &str| h[k].as_i64().unwrap_or(0);
            let (chars, kept) = match lang {
                Lang::Zh => (n("chars").to_string(), n("kept").to_string()),
                Lang::En => (janus_base::text::num(n("chars")), janus_base::text::num(n("kept"))),
            };
            tr!(
                lang,
                "描述有 {chars} 个字，目录里只保留前 {kept} 个：把关键用途和触发词写在开头",
                "The description has {chars} characters; the catalog keeps the first {kept}, so put the key use and trigger words first."
            )
        }
        "alike" => {
            let other = s(&h["skill"]);
            tr!(
                lang,
                "和 {other} 的描述很像，Agent 可能分不清用哪个：写出各自适用的场合",
                "Reads much like {other}'s description, so the agent may not tell them apart: say when each one applies."
            )
        }
        _ => String::new(),
    }
}

/// How preparing an MCP server went, as the library and a session's resources show it.
#[derive(Clone, Debug, Serialize)]
pub struct WarmStatus {
    /// The line under the server: 「已准备好 · 3 个工具」, 「启动失败：…」.
    pub text: String,
    pub tone: Tone,
    /// Beside its name while it prepares or after it failed.
    pub badge: Option<Pill>,
    /// 「重新准备」 is offered: it is not preparing now.
    pub rewarm: bool,
}

/// `warm` in words: preparing (a command downloading its packages, a URL being reached), ready
/// with how many tools, failed and why, or not prepared since this service started. `stdio`: it is
/// a command, not a URL.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router_cards
pub fn warm_status(warm: Option<&Warm>, stdio: bool, lang: Lang) -> WarmStatus {
    let (text, tone, badge) = match warm {
        Some(Warm::Preparing { .. }) => (
            if stdio {
                lang.pick(
                    "首次启动，正在下载依赖，大的包要等几分钟…",
                    "Starting for the first time and downloading its packages; big ones take a few minutes…",
                )
            } else {
                lang.pick("正在连接，列出它的工具…", "Connecting and listing its tools…")
            }
            .to_string(),
            Tone::Gray,
            Some(Pill { text: lang.pick("准备中…", "Preparing…").into(), tone: Tone::Blue }),
        ),
        Some(Warm::Ready { tools, .. }) => {
            (tr!(lang, "已准备好 · {tools} 个工具", "Ready · Tools: {tools}"), Tone::Green, None)
        }
        Some(Warm::Failed { error, .. }) => (
            tr!(lang, "启动失败：{error}", "Failed to start: {error}"),
            Tone::Red,
            Some(Pill { text: lang.pick("启动失败", "Failed to start").into(), tone: Tone::Red }),
        ),
        None => (
            lang.pick(
                "还没有准备过：任务里第一次用到时再启动或连接",
                "Not prepared yet: it starts or connects when a run first uses it",
            )
            .to_string(),
            Tone::Gray,
            None,
        ),
    };
    WarmStatus { text, tone, badge, rewarm: !matches!(warm, Some(Warm::Preparing { .. })) }
}

/// Over the tools a server last listed, which open under it: 「3 个工具」; empty before it listed any.
pub fn tools_title(n: usize, lang: Lang) -> String {
    if n == 0 { String::new() } else { tr!(lang, "{n} 个工具", "Tools: {n}") }
}

/// Add what the library shows of an item: `originText`, `endpoint`, `warmStatus` (from `warm`,
/// how preparing it went) and `toolsTitle` (a server), `varsText` and `varsComplete`,
/// `usageText` (a skill), `hintTexts` and `warning`, the one line of what keeps it from working
/// (values not filled in, gone from its source, a description to improve).
pub fn dress_item(item: &mut Value, warm: Option<&Warm>, lang: Lang) {
    let mcp = resource_kind(item) == Some(ResourceKind::Mcp);
    item["originText"] = json!(origin(item, lang));
    if mcp {
        item["endpoint"] = json!(endpoint(item));
        if let Some(w) = warm {
            item["warm"] = json!(w);
        }
        item["warmStatus"] = json!(warm_status(warm, item["server"]["transport"] == "stdio", lang));
        item["toolsTitle"] = json!(tools_title(item["tools"].as_array().map_or(0, Vec::len), lang));
    } else {
        item["usageText"] = json!(usage(item, lang));
    }
    let (vars_text, complete) = vars(item, lang);
    let hints: Vec<String> = item["hints"].as_array().into_iter().flatten().map(|h| hint(h, lang)).collect();
    let gone = item["origin"]["type"] == "git" && item["source"]["inSource"] != true;
    let mut warning = vec![];
    if !complete {
        warning.push(vars_text.clone());
    }
    if gone {
        warning.push(lang.pick("来源中已删除", "Removed upstream").to_string());
    }
    if !hints.is_empty() {
        warning.push(lang.pick("描述可以改进", "Description could be better").to_string());
    }
    item["varsText"] = json!(vars_text);
    item["varsComplete"] = json!(complete);
    item["hintTexts"] = json!(hints);
    item["warning"] = json!(warning.join(" · "));
}

/// Add what the library shows of a GitHub source: its `name` (`owner/repo`, with the folder and
/// branch its link names), the skills it offers not imported yet (`pending`) and its `caption`.
pub fn dress_source(src: &mut Value, lang: Lang) {
    let (path, git_ref) = (s(&src["path"]), s(&src["gitRef"]));
    let mut name = s(&src["repo"]).to_string();
    if !path.is_empty() {
        name = format!("{name}/{path}");
    }
    if !git_ref.is_empty() {
        name = format!("{name} @{git_ref}");
    }
    let imported: Vec<&str> = src["imported"].as_array().into_iter().flatten().map(|i| s(&i["path"])).collect();
    let pending: Vec<Value> = src["offers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| !imported.contains(&s(&o["path"])))
        .cloned()
        .collect();
    let commit = janus_base::text::short_sha(s(&src["commit"])).to_string();
    let mut caption = tr!(lang, "GitHub · 提交 {commit}", "GitHub · Commit {commit}");
    if !pending.is_empty() {
        let n = pending.len();
        caption += &tr!(lang, " · {n} 个未导入", " · {n} not imported");
    }
    src["name"] = json!(name);
    src["caption"] = json!(caption);
    src["pending"] = json!(pending);
    // A failed check, else a failed update made on its own: what went wrong reaching the
    // repository, and what to do.
    let failed = [
        (s(&src["checkError"]), lang.pick("检查更新失败", "Checking for updates failed")),
        (s(&src["updateError"]), lang.pick("自动更新失败", "Auto-update failed")),
    ];
    let problem = failed
        .into_iter()
        .find(|(e, _)| !e.is_empty())
        .map(|(error, doing)| janus_base::problem::Problem::read(error, Some(doing), lang));
    if let Some(p) = problem {
        src["problem"] = json!(p);
    }
}

/// The library as `GET /api/library` returns it, in words for `lang`; `warm` says how preparing
/// a server went, by its id and revision.
// @project-doc docs/architecture/20261217-macos_settings.md#setup_lines
pub fn dress_library(lib: &mut Value, warm: &dyn Fn(&str, &str) -> Option<Warm>, lang: Lang) {
    for i in lib["resources"].as_array_mut().into_iter().flatten() {
        let state = warm(s(&i["id"]), s(&i["revision"]));
        dress_item(i, state.as_ref(), lang);
    }
    for src in lib["sources"].as_array_mut().into_iter().flatten() {
        dress_source(src, lang);
    }
}

/// Names in a list as a sentence reads them: 「a、b」 / "a, b".
fn names(list: &[String], lang: Lang) -> String {
    list.join(lang.pick("、", ", "))
}

/// The strings of the list `v`.
fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

/// What checking the sources found (`POST /api/library/sources/check`): how many sources wait
/// with an update, else the items auto-update changed, else that all are current.
pub fn checked_text(result: &Value, lang: Lang) -> String {
    let waiting = result["sources"].as_array().map_or(0, |s| s.iter().filter(|s| s["updateAvailable"] == true).count());
    let auto = strings(&result["autoUpdated"]);
    if waiting > 0 {
        tr!(lang, "{waiting} 个来源有更新", "Sources with updates: {waiting}")
    } else if auto.is_empty() {
        lang.pick("所有来源都是最新的", "All sources are up to date").into()
    } else {
        let auto = names(&auto, lang);
        tr!(lang, "已自动更新 {auto}", "Auto-updated {auto}")
    }
}

/// What updating a source did (`POST /api/library/sources/{id}/update`): the items that changed,
/// and those the source no longer has.
pub fn updated_text(result: &Value, lang: Lang) -> String {
    let updated = strings(&result["updated"]);
    let missing = strings(&result["missing"]);
    let mut text = if updated.is_empty() {
        lang.pick("已更新来源，导入的资源没有变化", "Source updated. Imported resources are unchanged.").to_string()
    } else {
        let updated = names(&updated, lang);
        tr!(lang, "已更新 {updated}", "Updated {updated}")
    };
    if !missing.is_empty() {
        let missing = names(&missing, lang);
        text += &tr!(lang, "；{missing} 已不在来源中，保持原样", ". Kept {missing}, which is no longer in the source.");
    }
    text
}

/// What refreshing a folder skill did (`POST /api/library/resources/{id}/refresh`).
pub fn refreshed_text(name: &str, changed: bool, lang: Lang) -> String {
    if changed {
        tr!(lang, "已刷新 {name}，下个任务起生效", "Refreshed {name} · applies from the next run")
    } else {
        tr!(lang, "{name} 没有变化", "{name} is unchanged")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::lang::Lang::{En, Zh};

    #[test]
    fn checking_updating_and_refreshing_say_what_they_did() {
        let waiting =
            json!({ "sources": [{ "updateAvailable": true }, { "updateAvailable": false }], "autoUpdated": [] });
        assert_eq!(checked_text(&waiting, Zh), "1 个来源有更新");
        let auto = json!({ "sources": [], "autoUpdated": ["a", "b"] });
        assert_eq!(
            (checked_text(&auto, Zh), checked_text(&auto, En)),
            ("已自动更新 a、b".into(), "Auto-updated a, b".into())
        );
        assert_eq!(checked_text(&json!({ "sources": [] }), Zh), "所有来源都是最新的");
        let both = json!({ "updated": ["a"], "missing": ["b", "c"] });
        assert_eq!(updated_text(&both, Zh), "已更新 a；b、c 已不在来源中，保持原样");
        assert_eq!(
            updated_text(&json!({ "updated": [], "missing": [] }), En),
            "Source updated. Imported resources are unchanged."
        );
        assert_eq!(refreshed_text("s", false, Zh), "s 没有变化");
        assert_eq!(refreshed_text("s", true, En), "Refreshed s · applies from the next run");
    }

    #[test]
    fn a_server_says_how_preparing_it_went() {
        let r = String::new;
        let ready = warm_status(Some(&Warm::Ready { revision: r(), tools: 3 }), true, Zh);
        assert_eq!(
            (ready.text.as_str(), ready.tone, ready.badge.is_none(), ready.rewarm),
            ("已准备好 · 3 个工具", Tone::Green, true, true)
        );
        let failed = warm_status(Some(&Warm::Failed { revision: r(), error: "没有 npx".into() }), true, Zh);
        assert_eq!(
            (failed.text.as_str(), failed.badge.map(|b| b.text)),
            ("启动失败：没有 npx", Some("启动失败".into()))
        );
        let preparing = warm_status(Some(&Warm::Preparing { revision: r() }), false, Zh);
        assert_eq!((preparing.text.as_str(), preparing.rewarm), ("正在连接，列出它的工具…", false));
        let mut item = json!({ "kind": "mcp", "origin": {}, "server": { "transport": "stdio" } });
        let failed = Warm::Failed { revision: r(), error: "e".into() };
        dress_item(&mut item, Some(&failed), En);
        assert_eq!(item["warmStatus"]["text"], "Failed to start: e");
        assert_eq!(item["toolsTitle"], "");
        item["tools"] = json!([{ "name": "a" }, { "name": "b" }]);
        dress_item(&mut item, None, Zh);
        assert_eq!(item["toolsTitle"], "2 个工具");
    }

    #[test]
    fn an_item_says_where_it_came_from_and_what_keeps_it_from_working() {
        let mut gone = json!({
            "kind": "skill", "origin": { "type": "git" }, "source": { "url": "https://github.com/o/r", "inSource": false },
            "uses": { "sessions": 3 }, "hints": [{ "kind": "short" }, { "kind": "long", "chars": 900, "kept": 300 }],
        });
        dress_item(&mut gone, None, Zh);
        assert_eq!(gone["originText"], "来自 o/r · 来源中已删除");
        assert_eq!(gone["usageText"], "被 3 个会话读过");
        assert_eq!(gone["hintTexts"][1], "描述有 900 个字，目录里只保留前 300 个：把关键用途和触发词写在开头");
        assert_eq!(gone["warning"], "来源中已删除 · 描述可以改进");
        assert!(gone.get("endpoint").is_none());

        let mut server = json!({
            "kind": "mcp", "origin": {}, "server": { "transport": "stdio", "command": "npx", "args": ["-y", "gh-mcp"] },
            "vars": [{ "name": "A", "set": true }, { "name": "B", "set": false }],
        });
        dress_item(&mut server, None, En);
        assert_eq!(server["originText"], "Added Manually");
        assert_eq!(server["endpoint"], "stdio · npx -y gh-mcp");
        assert_eq!(
            (server["varsText"].as_str(), server["varsComplete"].as_bool()),
            (Some("Variables: 1 of 2 set"), Some(false))
        );
        assert_eq!(server["warning"], "Variables: 1 of 2 set");
        assert_eq!(server["warmStatus"]["text"], "Not prepared yet: it starts or connects when a run first uses it");
        assert_eq!(server["warmStatus"]["rewarm"], true);

        let mut http = json!({ "kind": "mcp", "origin": { "type": "folder", "path": "~/x" }, "server": { "transport": "http", "url": "https://h" }, "vars": [{ "set": true }] });
        dress_item(&mut http, None, Zh);
        assert_eq!(http["endpoint"], "HTTP · https://h");
        assert_eq!(http["varsText"], "Header 1/1 已设置");
        assert_eq!(http["warning"], "");
        assert_eq!(http["originText"], "复制自 ~/x");
        assert_eq!(
            hint(&json!({ "kind": "long", "chars": 1700, "kept": 1536 }), En),
            "The description has 1,700 characters; the catalog keeps the first 1,536, so put the key use and trigger words first."
        );
        assert_eq!(
            hint(&json!({ "kind": "alike", "skill": "review" }), Zh),
            "和 review 的描述很像，Agent 可能分不清用哪个：写出各自适用的场合"
        );
        assert!(
            !hint(&json!({ "kind": "short" }), En).is_empty() && !hint(&json!({ "kind": "noWhen" }), Zh).is_empty()
        );
        let mut fresh = json!({ "kind": "skill", "origin": { "type": "created" } });
        dress_item(&mut fresh, None, Zh);
        assert_eq!(
            (fresh["originText"].as_str(), fresh["usageText"].as_str()),
            (Some("在 Janus 中新建"), Some("还没有会话读过"))
        );
    }

    #[test]
    fn a_source_names_its_repository_and_the_skills_still_to_import() {
        let mut src = json!({
            "repo": "o/r", "path": "skills", "gitRef": "dev", "commit": "0123456789",
            "offers": [{ "path": "a" }, { "path": "b" }], "imported": [{ "path": "a", "name": "a" }],
        });
        dress_source(&mut src, Zh);
        assert_eq!(src["name"], "o/r/skills @dev");
        assert_eq!(src["caption"], "GitHub · 提交 01234567 · 1 个未导入");
        assert_eq!(src["pending"], json!([{ "path": "b" }]));
        let mut all =
            json!({ "repo": "o/r", "commit": "abc", "offers": [{ "path": "a" }], "imported": [{ "path": "a" }] });
        dress_source(&mut all, En);
        assert_eq!((all["name"].as_str(), all["caption"].as_str()), (Some("o/r"), Some("GitHub · Commit abc")));
    }
}
