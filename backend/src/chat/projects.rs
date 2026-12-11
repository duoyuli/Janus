//! The projects a new chat can work in: the ones offered, and what the page says of the one picked.

use super::*;
use crate::engine::record::{RecordKind, SoloKind};

/// A project as the new-chat page offers it: where it is and what it is called (the
/// team's name when a team works in it).
#[derive(Serialize)]
pub struct Project {
    pub path: String,
    pub name: String,
}

/// What the new-chat page says under a project the person picked
/// (`GET /api/chats/project`): that the chat edits it in place, and its Git state; and a warning
/// for each run already at work in it.
#[derive(Serialize)]
pub struct ProjectNote {
    #[serde(flatten)]
    pub project: Project,
    pub line: String,
    pub warnings: Vec<String>,
}

/// How many projects the new-chat page offers.
const OFFERED_PROJECTS: usize = 6;

impl App {
    /// The projects the new-chat page offers, the ones chats were started in most recently
    /// first, then the teams' folders; only those still there.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub fn chat_projects(&self) -> Result<Vec<Project>> {
        let teams = self.teams()?;
        let recent = self.db.chat_projects(OFFERED_PROJECTS)?;
        let mut seen = HashSet::new();
        let projects = recent
            .into_iter()
            .chain(teams.iter().map(|team| team.path.clone()))
            .filter(|p| seen.insert(p.clone()) && Path::new(p).is_dir())
            .take(OFFERED_PROJECTS)
            .map(|path| {
                let name = teams.iter().find(|team| team.path == path).map(|team| team.name.clone());
                Project { name: name.unwrap_or_else(|| project_name(Path::new(&path))), path }
            })
            .collect();
        Ok(projects)
    }

    /// What a chat in project `typed` will do there (`ProjectNote`), for the person to see before
    /// they start it.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub async fn project_note(&self, typed: &str) -> Result<ProjectNote> {
        let path = self.existing_folder(typed)?;
        let l = self.language();
        let mut line =
            vec![l.pick("直接在这个文件夹里改，不另建副本", "Works in this folder itself, no copy").to_string()];
        match crate::base::git::state(&path).await {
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
        let teams = self.teams()?;
        let path_text = path.to_string_lossy().into_owned();
        let name = teams.iter().find(|team| team.path == path_text).map(|team| team.name.clone());
        let project = Project { name: name.unwrap_or_else(|| project_name(&path)), path: path_text };
        Ok(ProjectNote { project, line: line.join(" · "), warnings })
    }
}

/// The last part of a project's path, what it is called in the lists.
pub(crate) fn project_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}
