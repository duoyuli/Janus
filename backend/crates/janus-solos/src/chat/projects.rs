//! What the page says of the project a new chat would work in.

use super::*;
use janus_model::record::{RecordKind, SoloKind};

/// What the page says under the project a chat would work in (`GET /api/chats/project`): that the chat edits it in place, and its Git state; and a warning
/// for each run already at work in it.
#[derive(Serialize)]
pub struct ProjectNote {
    pub line: String,
    pub warnings: Vec<String>,
}

impl Solos {
    /// What a chat in project `id` will do there (`ProjectNote`), for the person to see before
    /// they start it.
    pub async fn project_note(&self, id: &str) -> Result<ProjectNote> {
        let path = self.library.existing_folder(&self.library.project(id)?.path)?;
        let l = self.k.language();
        let mut line =
            vec![l.pick("直接在这个文件夹里改，不另建副本", "Works in this folder itself, no copy").to_string()];
        match janus_base::git::state(&path).await {
            Some(git) => {
                let branch = git.branch;
                line.push(tr!(l, "分支 {branch}", "branch {branch}"));
                if git.dirty > 0 {
                    let n = git.dirty;
                    line.push(tr!(l, "{n} 个文件有没提交的改动", "{n} files with changes not committed"));
                }
            }
            None => line.push(l.pick("不是 Git 仓库", "not a Git repository").into()),
        }
        let warnings = self
            .sessions
            .at_work_in(&path, l)?
            .into_iter()
            .map(|(kind, title)| match kind {
                RecordKind::Solo(SoloKind::Chat) => tr!(
                    l,
                    "这个文件夹里还开着对话「{title}」，两个对话会改同一批文件。",
                    "A chat is still open in this folder: “{title}”. Both chats would edit the same files."
                ),
                _ => tr!(
                    l,
                    "任务「{title}」正在这个文件夹里干活，对话会和它改同一批文件。",
                    "The run “{title}” is working in this folder; the chat would edit the same files."
                ),
            })
            .collect();
        Ok(ProjectNote { line: line.join(" · "), warnings })
    }
}
