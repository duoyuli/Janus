//! The thinking levels the steward's model takes: as the model server lists them (its list of
//! models), else as models.dev lists them, else as pi's catalog says (`levels` in `sidecar.mjs`),
//! else the levels most servers take. Found in the background whenever the model changes, and
//! kept in memory for the settings' picker and the sidecar's `start`.

use super::Install;
use crate::app::App;
use crate::steward::{ApiKind, Settings, ThinkingLevel};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::time::Duration;

/// How long finding the levels may take, all the sources together.
const FIND_LIMIT: Duration = Duration::from_secs(30);
/// How long the model server may take to give its list of models.
const LIST_LIMIT: Duration = Duration::from_secs(10);
/// A list of models larger than this is not read.
const LIST_MAX_BYTES: usize = 16 * 1024 * 1024;

/// The model levels are found for: its format, endpoint and id, as the settings name it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModelOf {
    api: ApiKind,
    endpoint: String,
    model: String,
}

impl ModelOf {
    fn of(s: &Settings) -> ModelOf {
        ModelOf { api: s.api, endpoint: s.endpoint().to_string(), model: s.model.clone() }
    }
}

/// Where the levels of a model were found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LevelsFrom {
    /// The model server's list of models names them.
    Server,
    /// models.dev lists them.
    ModelsDev,
    /// pi's catalog knows the model.
    Pi,
    /// Nothing knows the model: the levels most model servers take.
    Unknown,
}

/// What is known of the levels the steward's model takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum ModelLevels {
    /// Not asked: no model is set, or the sidecar is not installed yet (installing it, or the
    /// first try of the model, asks).
    #[default]
    Unasked,
    /// The levels are being found.
    Asking(ModelOf),
    /// The levels the model takes, lowest first, and where they were found.
    Found { of: ModelOf, levels: Vec<ThinkingLevel>, from: LevelsFrom },
    /// They could not be found: not asked again until the model changes or the service restarts.
    Failed(ModelOf),
}

impl ModelLevels {
    fn of(&self) -> Option<&ModelOf> {
        match self {
            ModelLevels::Unasked => None,
            ModelLevels::Asking(of) | ModelLevels::Failed(of) | ModelLevels::Found { of, .. } => Some(of),
        }
    }
}

impl ThinkingLevel {
    /// The level a model taking `levels` is asked at for this one: itself, else the nearest above,
    /// else below (as pi's `clampThinkingLevel`).
    pub(crate) fn nearest(self, levels: &[ThinkingLevel]) -> ThinkingLevel {
        let i = ThinkingLevel::ALL.iter().position(|l| *l == self).unwrap_or(0);
        let (below, above) = ThinkingLevel::ALL.split_at(i);
        above.iter().chain(below.iter().rev()).find(|l| levels.contains(l)).copied().unwrap_or(ThinkingLevel::Off)
    }

    /// The level a model listing names `name`: pi's names, and `none` for off.
    fn named(name: &str) -> Option<ThinkingLevel> {
        let name = if name == "none" { "off" } else { name };
        serde_json::from_value(json!(name)).ok()
    }
}

/// The thinking levels a model's listing names, lowest first: an entry of a model server's list
/// of models (`supported_reasoning_levels`, as `[{"effort"}]` or names, or `reasoning_levels`), or
/// models.dev's `reasoning_options` (its efforts; `toggle` turns thinking off). None when it names
/// no level Janus knows: a bare `reasoning` flag says no level.
pub(crate) fn levels_listed(m: &Value) -> Option<Vec<ThinkingLevel>> {
    let names = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().or_else(|| x["effort"].as_str()).map(str::to_string))
            .collect()
    };
    let mut said = names(&m["supported_reasoning_levels"]);
    said.extend(names(&m["reasoning_levels"]));
    let options = m["reasoning_options"].as_array().map(Vec::as_slice).unwrap_or_default();
    for o in options.iter().filter(|o| o["type"] == "effort") {
        said.extend(names(&o["values"]));
    }
    let mut levels: Vec<ThinkingLevel> = said.iter().filter_map(|n| ThinkingLevel::named(n)).collect();
    if levels.is_empty() {
        return None;
    }
    if options.iter().any(|o| o["type"] == "toggle") {
        levels.push(ThinkingLevel::Off);
    }
    Some(ThinkingLevel::ALL.iter().copied().filter(|l| levels.contains(l)).collect())
}

impl App {
    /// The levels the model of settings `s` takes, as far as known. Not known for it (the
    /// model changed, or the service started), they are found in the background, and the
    /// steward's page follows when they are (`steward_changed`).
    pub(crate) fn model_levels(&self, s: &Settings) -> ModelLevels {
        let of = ModelOf::of(s);
        let mut now = self.steward.levels.lock().unwrap();
        if now.of() == Some(&of) {
            return now.clone();
        }
        if s.model.trim().is_empty() || self.sidecar_install() != Install::Ready {
            return ModelLevels::Unasked;
        }
        let (Some(app), Ok(rt)) = (self.me.upgrade(), tokio::runtime::Handle::try_current()) else {
            return ModelLevels::Unasked;
        };
        *now = ModelLevels::Asking(of.clone());
        let s = s.clone();
        rt.spawn(async move { app.find_and_keep(&s, of).await });
        now.clone()
    }

    /// The levels the model of settings `s` takes, for a sidecar about to start: as known, else
    /// found now and kept, so that the first sidecar after the model changed or the service
    /// started asks among them too. None when they cannot be found (nor are tried again for it).
    pub(crate) async fn levels_for(&self, s: &Settings) -> Option<Vec<ThinkingLevel>> {
        let of = ModelOf::of(s);
        {
            let mut now = self.steward.levels.lock().unwrap();
            match &*now {
                ModelLevels::Found { of: o, levels, .. } if *o == of => return Some(levels.clone()),
                ModelLevels::Failed(o) if *o == of => return None,
                _ => {}
            }
            if s.model.trim().is_empty() || self.sidecar_install() != Install::Ready {
                return None;
            }
            *now = ModelLevels::Asking(of.clone());
        }
        match self.find_and_keep(s, of).await {
            ModelLevels::Found { levels, .. } => Some(levels),
            _ => None,
        }
    }

    /// Find the levels of the model of settings `s` and keep them, unless the model changed
    /// meanwhile and was asked about again (this answer is then old); the steward's page follows.
    async fn find_and_keep(&self, s: &Settings, of: ModelOf) -> ModelLevels {
        let found = match tokio::time::timeout(FIND_LIMIT, self.find_levels(s)).await {
            Ok(Ok((levels, from))) => ModelLevels::Found { of: of.clone(), levels, from },
            Ok(Err(e)) => {
                janus_base::config::log(format!("the steward's model levels: {e:#}"));
                ModelLevels::Failed(of.clone())
            }
            Err(_) => {
                janus_base::config::log("the steward's model levels: not found in time");
                ModelLevels::Failed(of.clone())
            }
        };
        let mut now = self.steward.levels.lock().unwrap();
        if now.of() == Some(&of) {
            *now = found.clone();
            drop(now);
            self.steward_changed();
        }
        found
    }

    /// The levels the model of settings `s` takes, when they are known.
    fn levels_known(&self, s: &Settings) -> Option<Vec<ThinkingLevel>> {
        match &*self.steward.levels.lock().unwrap() {
            ModelLevels::Found { of, levels, .. } if *of == ModelOf::of(s) => Some(levels.clone()),
            _ => None,
        }
    }

    /// Whether the model of settings `s` takes thinking `level`: yes unless its levels are known
    /// and it is not among them.
    pub(crate) fn model_takes(&self, s: &Settings, level: ThinkingLevel) -> bool {
        self.levels_known(s).is_none_or(|levels| levels.contains(&level))
    }

    /// The levels of the model of settings `s`, from the first source that names them.
    // @project-doc docs/domains/20261202-steward.md#thinking
    async fn find_levels(&self, s: &Settings) -> Result<(Vec<ThinkingLevel>, LevelsFrom)> {
        match self.server_levels(s).await {
            Ok(Some(levels)) => return Ok((levels, LevelsFrom::Server)),
            Ok(None) => {}
            Err(e) => janus_base::config::log(format!("the steward's model server's list of models: {e:#}")),
        }
        if let Some(levels) = self.agents.prices().as_deref().and_then(|t| t.reasoning_of(&s.model)).and_then(|m| {
            // models.dev's word that a model cannot think is taken; a model server's is not.
            if m["reasoning"] == false { Some(vec![ThinkingLevel::Off]) } else { levels_listed(m) }
        }) {
            return Ok((levels, LevelsFrom::ModelsDev));
        }
        let (levels, known) = self.pi_levels(s).await?;
        Ok((levels, if known { LevelsFrom::Pi } else { LevelsFrom::Unknown }))
    }

    /// The levels the model server's list of models names for the model of settings `s`: none
    /// when its entry names none. Asked with the key, as the sidecar asks the model (no system
    /// proxy), and no redirect followed, so the key goes to that server only.
    async fn server_levels(&self, s: &Settings) -> Result<Option<Vec<ThinkingLevel>>> {
        let url = format!("{}{}", s.endpoint().trim_end_matches('/'), s.api.models_path());
        let client = reqwest::Client::builder()
            .timeout(LIST_LIMIT)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let mut ask = client.get(&url);
        if let Ok(key) = self.steward_key(s) {
            ask = match s.api {
                ApiKind::Anthropic => ask.header("x-api-key", key).header("anthropic-version", "2023-06-01"),
                ApiKind::OpenAi | ApiKind::OpenAiResponses => ask.bearer_auth(key),
            };
        }
        let failed = || format!("GET {url}");
        let mut res = ask.send().await.with_context(failed)?.error_for_status().with_context(failed)?;
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.with_context(failed)? {
            body.extend_from_slice(&chunk);
            if body.len() > LIST_MAX_BYTES {
                bail!("{url}: the list of models is too large");
            }
        }
        let list: Value = serde_json::from_slice(&body).with_context(|| format!("{url}: not JSON"))?;
        let model = s.model.trim();
        let entry = list["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(model)));
        Ok(entry.and_then(levels_listed))
    }

    /// Ask the installed sidecar which levels pi's catalog gives the model of settings `s`, and
    /// whether it knows it.
    async fn pi_levels(&self, s: &Settings) -> Result<(Vec<ThinkingLevel>, bool)> {
        let line = json!({ "type": "levels", "api": s.api, "baseUrl": s.endpoint(), "model": s.model });
        let mut p = self.spawn_sidecar(&self.sidecar_dir())?;
        p.send(&line).await?;
        while let Some(out) = p.lines.next_line().await? {
            let Ok(v) = serde_json::from_str::<Value>(&out) else { continue };
            if v["type"] != "levels" {
                continue;
            }
            // A level of a newer pi this Janus has no name for is left out.
            let levels: Vec<ThinkingLevel> = v["levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| serde_json::from_value(l.clone()).ok())
                .collect();
            if levels.is_empty() {
                bail!("no level the sidecar named is known: {}", v["levels"]);
            }
            return Ok((levels, v["known"] == true));
        }
        bail!("the sidecar ended without the levels")
    }
}

/// The thinking row of the steward's settings: the level it thinks at, the levels to pick from
/// (none to pick while they are not known, or when the model takes one only), and what to say.
pub(crate) struct Thinking {
    pub at: ThinkingLevel,
    pub levels: Vec<ThinkingLevel>,
    pub note: String,
}

impl App {
    /// The thinking row for settings `s`, in `l`.
    pub(crate) fn thinking_row(&self, s: &Settings, l: janus_base::lang::Lang) -> Thinking {
        let how = l.pick(
            "模型先想清楚再回答：级别越高，答得越周到，也越慢、用的 token 越多；想的内容不出现在回答里。",
            "The model thinks things through before it answers: the higher the level, the more careful the answer, and the slower and the more tokens it takes; what it thinks stays out of the answer. ",
        );
        let row = |levels: Vec<ThinkingLevel>, at: ThinkingLevel, note: String| Thinking { at, levels, note };
        match self.model_levels(s) {
            ModelLevels::Found { levels, .. } if levels == [ThinkingLevel::Off] => row(
                vec![],
                ThinkingLevel::Off,
                l.pick("这个模型不会思考，直接回答。", "This model cannot think: it answers straight away.").into(),
            ),
            ModelLevels::Found { levels, from, .. } => {
                let at = s.thinking.nearest(&levels);
                let which = match from {
                    LevelsFrom::Server => l.pick(
                        "列出的是模型服务在模型列表里给这个模型写的级别。",
                        "These are the levels the model server lists for this model. ",
                    ),
                    LevelsFrom::ModelsDev => {
                        l.pick("列出的是 models.dev 上这个模型的级别。", "These are the levels models.dev lists for this model. ")
                    }
                    LevelsFrom::Pi => l.pick("列出的是这个模型支持的级别。", "These are the levels this model takes. "),
                    LevelsFrom::Unknown => l.pick(
                        "模型服务和 models.dev 都没写这个模型的级别，列出的是多数模型服务支持的级别。",
                        "Neither the model server nor models.dev lists this model's levels: these are the levels most model servers take. ",
                    ),
                };
                let when = l.pick("改了从下一句回答起生效。", "A change applies from the next answer.");
                row(levels, at, format!("{how}{which}{when}"))
            }
            ModelLevels::Asking(_) => row(
                vec![],
                s.thinking,
                l.pick("正在读取这个模型支持的思考级别…", "Reading the thinking levels this model takes…").into(),
            ),
            ModelLevels::Failed(_) => row(
                vec![],
                s.thinking,
                format!(
                    "{how}{}",
                    l.pick(
                        "读不到这个模型支持哪些级别，管家按最接近你选的级别问它。",
                        "The levels this model takes could not be read: the steward asks it at the nearest it takes to yours."
                    )
                ),
            ),
            ModelLevels::Unasked if s.model.trim().is_empty() => row(
                vec![],
                s.thinking,
                l.pick("选好模型后，这里列出它支持的思考级别。", "Once a model is set, the thinking levels it takes are listed here.").into(),
            ),
            ModelLevels::Unasked => row(
                vec![],
                s.thinking,
                l.pick(
                    "试一下模型、装好管家的运行组件后，这里列出它支持的思考级别。",
                    "Once you try the model and the steward's runtime is installed, the thinking levels it takes are listed here.",
                )
                .into(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ThinkingLevel::*;

    /// A model server names levels its own ways; models.dev as its options, `toggle` for off.
    /// Levels Janus has no name for are left out, and a bare flag names none.
    #[test]
    fn the_levels_a_listing_names() {
        let read = |v: Value| levels_listed(&v);
        assert_eq!(
            read(
                json!({ "reasoning": true, "supported_reasoning_levels": [{ "effort": "none" }, { "effort": "low" }, { "effort": "high" }, { "effort": "xhigh" }] })
            ),
            Some(vec![Off, Low, High, Xhigh])
        );
        assert_eq!(read(json!({ "reasoning_levels": ["max", "low", "ultra", "persistent"] })), Some(vec![Low, Max]));
        assert_eq!(read(json!({ "supported_reasoning_levels": ["minimal", "medium"] })), Some(vec![Minimal, Medium]));
        assert_eq!(
            read(
                json!({ "reasoning_options": [{ "type": "toggle" }, { "type": "effort", "values": ["low", "high", "max"] }] })
            ),
            Some(vec![Off, Low, High, Max])
        );
        assert_eq!(
            read(json!({ "reasoning_options": [{ "type": "toggle" }, { "type": "budget_tokens" }] })),
            None,
            "no effort named"
        );
        assert_eq!(read(json!({ "reasoning": false })), None);
        assert_eq!(read(json!({ "reasoning": true, "reasoning_levels": ["ultra"] })), None);
    }

    /// As pi's `clampThinkingLevel`: itself, else the nearest above, else below.
    #[test]
    fn a_level_the_model_does_not_take_is_the_nearest_it_does() {
        let qwen = [Off, Low, High, Xhigh];
        assert_eq!(Xhigh.nearest(&qwen), Xhigh);
        assert_eq!(Medium.nearest(&qwen), High);
        assert_eq!(Max.nearest(&qwen), Xhigh);
        assert_eq!(Off.nearest(&[Low, Max]), Low);
        assert_eq!(High.nearest(&[]), Off);
    }
}
