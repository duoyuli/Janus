//! The thinking levels the steward's model takes, as pi's catalog says (`levels` in
//! `sidecar.mjs`): asked of the installed sidecar in the background whenever the model changes,
//! and kept in memory for the settings' picker. Asking reads the catalog only: no key, and no
//! request to the model.
// @project-doc docs/domains/20261202-steward.md#thinking

use super::Install;
use crate::app::App;
use crate::steward::{ApiKind, Settings, ThinkingLevel};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::time::Duration;

/// How long the sidecar may take to answer: it reads pi's catalog and asks no model.
const ASK_LIMIT: Duration = Duration::from_secs(30);

/// The model levels are asked for: its format, endpoint and id, as the settings name it.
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

/// What is known of the levels the steward's model takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum ModelLevels {
    /// Not asked: no model is set, or the sidecar is not installed yet (installing it, or the
    /// first try of the model, asks).
    #[default]
    Unasked,
    /// The sidecar is being asked about the model.
    Asking(ModelOf),
    /// The levels the model takes, lowest first; whether pi's catalog knows it (`known`; else
    /// they are the levels most servers take); and the level it was asked at then, the
    /// person's or the nearest it takes (`level`).
    Found { of: ModelOf, levels: Vec<ThinkingLevel>, known: bool, level: ThinkingLevel },
    /// The sidecar could not say: not asked again until the model changes or the service
    /// restarts.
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

impl App {
    /// The levels the model of settings `s` takes, as far as known. Not known for it (the
    /// model changed, or the service started), the installed sidecar is asked in the
    /// background, and the steward's page follows when it answers (`steward_changed`).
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
        let line = json!({ "type": "levels", "api": s.api, "baseUrl": s.endpoint(), "model": s.model, "thinking": s.thinking });
        rt.spawn(async move {
            let found = match tokio::time::timeout(ASK_LIMIT, app.ask_levels(&line)).await {
                Ok(Ok((levels, known, level))) => ModelLevels::Found { of: of.clone(), levels, known, level },
                Ok(Err(e)) => {
                    crate::base::config::log(format!("the steward's model levels: {e:#}"));
                    ModelLevels::Failed(of.clone())
                }
                Err(_) => {
                    crate::base::config::log("the steward's model levels: the sidecar did not answer");
                    ModelLevels::Failed(of.clone())
                }
            };
            let mut now = app.steward.levels.lock().unwrap();
            // The model changed meanwhile, and was asked about again: this answer is old.
            if now.of() == Some(&of) {
                *now = found;
                drop(now);
                app.steward_changed();
            }
        });
        now.clone()
    }

    /// Whether the model of settings `s` takes thinking `level`: yes unless its levels are known
    /// and it is not among them.
    pub(crate) fn model_takes(&self, s: &Settings, level: ThinkingLevel) -> bool {
        match &*self.steward.levels.lock().unwrap() {
            ModelLevels::Found { of, levels, .. } if *of == ModelOf::of(s) => levels.contains(&level),
            _ => true,
        }
    }

    /// Ask the sidecar with `line`: the levels, whether pi knows the model, and the level asked.
    async fn ask_levels(&self, line: &Value) -> Result<(Vec<ThinkingLevel>, bool, ThinkingLevel)> {
        let mut p = self.spawn_sidecar(&self.sidecar_dir())?;
        p.send(line).await?;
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
            let level = serde_json::from_value(v["level"].clone())?;
            if levels.is_empty() {
                bail!("no level the sidecar named is known: {}", v["levels"]);
            }
            return Ok((levels, v["known"] == true, level));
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
    pub(crate) fn thinking_row(&self, s: &Settings, l: crate::base::lang::Lang) -> Thinking {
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
            ModelLevels::Found { levels, known, level, .. } => {
                let at = if levels.contains(&s.thinking) { s.thinking } else { level };
                let which = if known {
                    l.pick("列出的是这个模型支持的级别。", "These are the levels this model takes. ")
                } else {
                    l.pick(
                        "Janus 不认识这个模型，列出的是多数模型服务支持的级别。",
                        "Janus does not know this model: these are the levels most model servers take. ",
                    )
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
