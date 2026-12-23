//! Digital employees: saving and deleting them, the library items they use, and the default
//! employees a first start creates.

pub(crate) mod archive;
pub mod employee_files;
pub mod groups;
pub mod history;
mod names;
pub mod similar;
pub(crate) mod stats;
pub mod tidy;
pub mod usage;

use crate::Library;
use crate::employee::history::store::EmployeeHistoryDb;
use crate::employee::history::{Edit, Editor};
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_agents::kinds::AgentKind;
use janus_agents::session_options::employee_session;
use janus_base::lang::Lang;
use janus_base::util::check_id;
use janus_base::util::new_id;
use janus_base::util::now_ms;
use janus_kernel::told::{Happened, Listener};
use janus_model::employee::faces::{DefaultFace, picture_hash};
use janus_model::employee::file::EmployeeFile;
use janus_model::employee::seeds::EmployeeSeed;
use janus_model::who::One;
use janus_store::ConfigKind;
use janus_store::Setting;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use std::path::Path;

/// The default digital employee that designs and tidies up the others.
pub const RECRUITER: &str = "recruiter";

/// A digital employee, as stored (`configs` kind `employee`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Employee {
    pub id: String,
    /// The name the person gave it; a default one still going by its default's has that one in
    /// Chinese here, and is called by the one of the language it is read in (`names`).
    pub name: String,
    /// Whether it goes by its default's name. Its versions keep it too: one put back is called as
    /// it was then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default_name: bool,
    /// What it is responsible for, shown to the lead.
    pub duty: String,
    /// The group it is listed under, to manage people by project or trade; empty for none. Only
    /// the app shows it: no session is told.
    pub group: String,
    /// Its standing instructions.
    pub prompt: String,
    /// The agent it runs on; empty until one is bound.
    pub agent: String,
    pub model: String,
    pub effort: String,
    /// The session controls it chose from what its agent declares, by control id.
    pub session: Value,
    /// Whether it may lead a team.
    pub lead: bool,
    /// Whether, in a chat, it may propose new digital employees for the person to create
    /// (`propose_employees`). Only the person turns it on, in the editor: an employee file never does.
    pub propose_employees: bool,
    pub color: String,
    pub initials: String,
    /// The hash of its picture (`data/employees/<id>/avatar.png`); empty when it has none.
    pub avatar: String,
    /// When the person archived it: it is chosen for nothing until it is restored
    /// (`Library::archive_employee`). `None` for one at work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<i64>,
    /// The default it came from and the text it was given, for a default employee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<SeedMark>,
}

impl AsRef<Employee> for Employee {
    fn as_ref(&self) -> &Employee {
        self
    }
}

/// An employee as the app sees it (`Library::employees`): a default employee the person edited also
/// carries `seedUpdates`, the newer default text of the edited fields, and one with another name in
/// the other language `otherName`, to be found by.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeView {
    #[serde(flatten)]
    pub employee: Employee,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub seed_updates: serde_json::Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_name: Option<&'static str>,
}

impl AsRef<Employee> for EmployeeView {
    fn as_ref(&self) -> &Employee {
        &self.employee
    }
}

impl Setting for Employee {
    const KIND: ConfigKind = ConfigKind::Employee;
    fn id(&self) -> &str {
        &self.id
    }
}

/// Which default an employee came from, and the hashes of the text and picture it was given, so a
/// later build can tell what the person changed (`sync_seeds`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SeedMark {
    pub id: String,
    pub duty: String,
    pub prompt: String,
    /// Default employees have shipped pictures since data version 16; one given none has no hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

/// An employee as the editor sends it (`POST /api/setup/employees`): what the person sets. Where a default
/// employee came from and its picture are Janus's records, not something the editor sends.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct EmployeeInput {
    pub id: String,
    pub name: String,
    pub duty: String,
    pub group: String,
    pub prompt: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    pub session: Value,
    pub lead: bool,
    pub propose_employees: bool,
    pub color: String,
    pub initials: String,
}

impl From<&Employee> for EmployeeInput {
    /// The employee as its editor would send it back unchanged.
    fn from(employee: &Employee) -> EmployeeInput {
        EmployeeInput {
            id: employee.id.clone(),
            name: employee.name.clone(),
            duty: employee.duty.clone(),
            group: employee.group.clone(),
            prompt: employee.prompt.clone(),
            agent: employee.agent.clone(),
            model: employee.model.clone(),
            effort: employee.effort.clone(),
            session: employee.session.clone(),
            lead: employee.lead,
            propose_employees: employee.propose_employees,
            color: employee.color.clone(),
            initials: employee.initials.clone(),
        }
    }
}

/// The texts of a default employee that follow the build's defaults until the person edits them.
#[derive(Clone, Copy)]
enum SeedText {
    Duty,
    Prompt,
}

impl SeedText {
    const ALL: [SeedText; 2] = [SeedText::Duty, SeedText::Prompt];

    /// The field as the editor and `seedUpdates` name it.
    fn name(self) -> &'static str {
        match self {
            SeedText::Duty => "duty",
            SeedText::Prompt => "prompt",
        }
    }

    fn parse(name: &str) -> Option<SeedText> {
        SeedText::ALL.into_iter().find(|f| f.name() == name)
    }

    fn of(self, f: &EmployeeFile) -> &str {
        match self {
            SeedText::Duty => &f.duty,
            SeedText::Prompt => &f.prompt,
        }
    }

    fn mark(self, m: &SeedMark) -> &str {
        match self {
            SeedText::Duty => &m.duty,
            SeedText::Prompt => &m.prompt,
        }
    }

    fn employee(self, employee: &Employee) -> &str {
        match self {
            SeedText::Duty => &employee.duty,
            SeedText::Prompt => &employee.prompt,
        }
    }

    fn in_employee(self, employee: &mut Employee) -> &mut String {
        match self {
            SeedText::Duty => &mut employee.duty,
            SeedText::Prompt => &mut employee.prompt,
        }
    }

    fn in_mark(self, m: &mut SeedMark) -> &mut String {
        match self {
            SeedText::Duty => &mut m.duty,
            SeedText::Prompt => &mut m.prompt,
        }
    }
}

impl From<&EmployeeFile> for EmployeeInput {
    /// An employee file as the editor would send it, with no agent bound yet.
    fn from(f: &EmployeeFile) -> EmployeeInput {
        EmployeeInput {
            id: f.id.clone(),
            name: f.name.clone(),
            duty: f.duty.clone(),
            group: f.group.clone(),
            prompt: f.prompt.clone(),
            lead: f.lead,
            color: f.color.clone(),
            initials: f.initials.clone(),
            ..Default::default()
        }
    }
}

impl Library {
    /// Employees as the app sees them in `lang` (`EmployeeView`).
    pub fn employees(&self, lang: Lang) -> Result<Vec<EmployeeView>> {
        Ok(self
            .everyone(lang)?
            .into_iter()
            .map(|employee| EmployeeView {
                seed_updates: seed_updates(&employee, &self.k.assets.employees),
                other_name: self.other_name(&employee, lang),
                employee,
            })
            .collect())
    }

    /// Write an employee's record, with a new version in its history when something changed
    /// (`edit` says who and why), and tell the app it changed: the `janus` command saves employees
    /// too, and the app shows each one's agent and model from what it last read. The version it
    /// made, if any. One without a picture is given a default face here, whoever made it.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_history
    pub(crate) fn put_employee(&self, employee: &Employee, edit: &Edit) -> Result<Option<i64>> {
        let mut kept = self.as_kept(employee);
        if kept.avatar.is_empty() {
            self.give_face(&mut kept)?;
        }
        let version = self.k.db.put_employee(&kept, edit, now_ms())?;
        let _ = self.k.changes.send(janus_kernel::Change::Employees);
        Ok(version)
    }

    /// Unbind the employees bound to agent `agent`: each comes out as an employee saved without an
    /// agent, nothing chosen for one, by the person who deleted the agent.
    fn unbind_agent(&self, agent: &str) -> Result<()> {
        let _one_at_a_time = self.placing();
        for employee in self.k.db.list::<Employee>()?.into_iter().filter(|employee| employee.agent == agent) {
            let unbound = Employee {
                agent: String::new(),
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                ..employee
            };
            self.put_employee(&unbound, &Edit::user())?;
        }
        Ok(())
    }

    /// Save the digital employee `input` as the person saves it, in the app's language.
    pub fn save_employee(&self, input: &EmployeeInput) -> Result<Employee> {
        self.save_employee_in(input, self.k.language())
    }

    /// Save the digital employee `input`, its name as `lang` calls it, by whom `edit` says.
    fn save_employee_as(&self, input: &EmployeeInput, edit: &Edit, lang: Lang) -> Result<Employee> {
        let _one_at_a_time = self.placing();
        self.write_employee(input, edit, lang)
    }

    /// `save_employee_as` for one that holds `placing`.
    pub(crate) fn write_employee(&self, input: &EmployeeInput, edit: &Edit, lang: Lang) -> Result<Employee> {
        let employee = self.employee_of(input, lang)?;
        self.put_employee(&employee, edit)?;
        self.employee_in(&employee.id, lang)
    }

    /// The digital employee `input` saves, checked, its name as `lang` calls it; nothing written yet
    /// (`save_employee`).
    pub(crate) fn employee_of(&self, input: &EmployeeInput, lang: Lang) -> Result<Employee> {
        let name = input.name.trim();
        if name.is_empty() {
            bail!("数字员工需要一个名字");
        }
        let id = match input.id.as_str() {
            "" => new_id("r"),
            id => {
                check_id(id)?;
                id.to_string()
            }
        };
        if input.lead {
            self.check_lead_runtime(name, &input.agent)?;
        }
        // The session controls this employee chose, checked against what its agent declares.
        let session = match input.agent.as_str() {
            "" => json!({}),
            c => employee_session(&input.session, self.agents.agent(c)?.controls()),
        };
        let initials = match input.initials.as_str() {
            "" => name.chars().filter(|c| !c.is_whitespace()).take(2).collect::<String>().to_uppercase(),
            i => i.to_string(),
        };
        let prev = self.k.db.get::<Employee>(&id)?;
        let employee = Employee {
            id: id.clone(),
            name: name.to_string(),
            default_name: self.takes_default_name(prev.as_ref(), name, lang),
            duty: input.duty.clone(),
            group: janus_model::employee::file::group_name(&input.group)?,
            prompt: input.prompt.trim().to_string(),
            agent: input.agent.clone(),
            model: input.model.clone(),
            effort: input.effort.clone(),
            session,
            lead: input.lead,
            propose_employees: input.propose_employees,
            color: if input.color.is_empty() { "#64748b".into() } else { input.color.clone() },
            initials,
            // The picture changes through `set_employee_avatar`.
            avatar: prev.as_ref().map(|p| p.avatar.clone()).unwrap_or_default(),
            // It is archived and restored by the person's own action, not by an edit.
            archived_at: prev.as_ref().and_then(|p| p.archived_at),
            seed: prev.and_then(|p| p.seed),
        };
        Ok(employee)
    }

    /// A digital employee may lead only on an Agent that runs `/goal` (`Profile::can_lead`); one
    /// bound to nothing yet is checked once it is bound.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub fn check_lead_runtime(&self, name: &str, agent: &str) -> Result<()> {
        if agent.is_empty() {
            return Ok(());
        }
        let kind = self.agents.agent(agent)?.kind;
        if !kind.profile().can_lead() {
            bail!("数字员工「{name}」的 Agent 不支持 /goal，不能担任负责人：先关掉「可以担任负责人」");
        }
        Ok(())
    }

    /// Take a digital employee away with its history and its files, holding `placing`. Whether something still uses
    /// it is asked first by the caller, which knows the users (`delete_employee`, with the projects).
    pub(crate) fn remove_employee(&self, id: &str) -> Result<()> {
        check_id(id)?;
        self.k.db.delete_employee(id)?;
        for path in self.k.cfg.layout.employee_paths(id) {
            janus_base::layout::remove(&path);
        }
        let _ = self.k.changes.send(janus_kernel::Change::Employees);
        Ok(())
    }

    /// Give a digital employee the picture the person chose (`image`: base64): a default face as it
    /// is, or an image file in any still format a browser or the Mac offers, cropped to its largest
    /// centered square and scaled down here, so every client sends the file as it is. The record
    /// keeps the picture's hash, so a client knows when it changed.
    // @project-doc docs/domains/20261031-agents_and_employees.md#avatars
    pub fn set_employee_avatar(&self, id: &str, image: &str) -> Result<Employee> {
        use base64::Engine;
        check_id(id)?;
        self.employee(id)?;
        let data = image.split_once(";base64,").map_or(image, |(_, d)| d).trim();
        let mut bytes = base64::engine::general_purpose::STANDARD.decode(data).context("头像不是有效的 base64")?;
        if bytes.len() > MAX_AVATAR_SOURCE_BYTES {
            bail!("图片超过 {} MB", MAX_AVATAR_SOURCE_BYTES / 1024 / 1024);
        }
        if !self.faces().iter().any(|f| f.png == bytes) {
            bytes = square_png(&bytes)?;
        }
        // Read only now: making the picture takes a while, and they may have been changed meanwhile.
        let _one_at_a_time = self.placing();
        let mut employee = self.employee(id)?;
        janus_base::util::write_whole(&self.k.cfg.layout.employee_avatar(id), &bytes)?;
        employee.avatar = picture_hash(&bytes);
        self.put_employee(&employee, &Edit::user())?;
        Ok(employee)
    }

    /// The default faces, in the order they are given and shown to choose from.
    pub fn faces(&self) -> &'static [DefaultFace] {
        &self.k.assets.faces
    }

    /// Give digital employee `employee`, which has no picture, one: the default it came from has
    /// its own, anyone else gets the default face the fewest employees have. None when this build
    /// has no faces.
    fn give_face(&self, employee: &mut Employee) -> Result<()> {
        let from = employee.seed.as_ref().map(|s| s.id.as_str());
        if let Some(default) = self.k.assets.employees.iter().find(|d| from == Some(d.file.id.as_str())) {
            return self.ship_avatar(default, employee);
        }
        let taken: Vec<String> = self.k.db.list::<Employee>()?.into_iter().map(|e| e.avatar).collect();
        let Some(face) = self.faces().iter().min_by_key(|f| taken.iter().filter(|t| **t == f.hash).count()) else {
            return Ok(());
        };
        janus_base::util::write_whole(&self.k.cfg.layout.employee_avatar(&employee.id), face.png)?;
        employee.avatar = face.hash.clone();
        Ok(())
    }

    /// Give every digital employee without a picture one: those from before each had one.
    pub fn give_faces(&self) -> Result<()> {
        for employee in self.k.db.list::<Employee>()?.into_iter().filter(|e| e.avatar.is_empty()) {
            self.put_employee(&employee, &Edit::by(Editor::Default))?;
        }
        Ok(())
    }

    /// The digital employee's picture, if it has one.
    pub fn employee_avatar(&self, id: &str) -> Result<Option<Vec<u8>>> {
        check_id(id)?;
        match std::fs::read(self.k.cfg.layout.employee_avatar(id)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Claude Code runs `/goal` only in a workspace it trusts. The lead's agent has its own
    /// config directory, so record the trust there (never in the user's own Claude config).
    pub fn trust_claude_workspace(&self, id: &str, path: &Path) -> Result<()> {
        let file = self.agents.agent_config(id).join(".claude.json");
        let mut cfg: Value = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().to_string();
        if cfg["projects"][&key]["hasTrustDialogAccepted"] == true {
            return Ok(());
        }
        if !cfg["projects"].is_object() {
            cfg["projects"] = json!({});
        }
        if !cfg["projects"][&key].is_object() {
            cfg["projects"][&key] = json!({});
        }
        cfg["projects"][&key]["hasTrustDialogAccepted"] = json!(true);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&file, serde_json::to_vec_pretty(&cfg)?)?;
        Ok(())
    }

    /// The default employees. A first start creates them, each remembering in `seed` which default
    /// it came from and the hash of the text it was given. On later starts an employee's `duty` or
    /// `prompt` the person never edited moves to the text this build ships; an edited one stays as
    /// it is, and the app offers the new text (`seed_updates`). A default employee the person deleted
    /// stays deleted.
    // @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
    pub fn sync_seeds(&self) -> Result<()> {
        if self.k.db.get_config(ConfigKind::Meta, "seeded")?.is_none() {
            for default in self.k.assets.employees.iter() {
                let mut employee = self.employee_of(
                    &EmployeeInput {
                        propose_employees: default.propose_employees,
                        ..EmployeeInput::from(&default.file)
                    },
                    Lang::Zh,
                )?;
                employee.default_name = true;
                employee.seed = Some(SeedMark {
                    id: default.file.id.clone(),
                    duty: text_hash(&default.file.duty),
                    prompt: text_hash(&default.file.prompt),
                    avatar: None,
                });
                self.ship_avatar(default, &mut employee)?;
                self.put_employee(&employee, &Edit::by(Editor::Default))?;
            }
            return self.k.db.put_config(ConfigKind::Meta, "seeded", &json!(true), now_ms());
        }
        for (default, mut employee) in self.seeded_employees()? {
            let mut changed = false;
            for field in SeedText::ALL {
                let text = field.of(&default.file);
                let shipped = text_hash(text);
                let given = field.mark(employee.seed.as_ref().expect("a seeded employee")).to_string();
                if given == shipped {
                    continue;
                }
                let now = text_hash(field.employee(&employee));
                if now == given || now == shipped {
                    *field.in_employee(&mut employee) = text.to_string();
                    *field.in_mark(employee.seed.as_mut().expect("a seeded employee")) = shipped;
                    changed = true;
                }
            }
            // The picture follows the same rule: one the person never changed (or one from before
            // default employees had pictures) becomes this build's; one they chose stays.
            let shipped = picture_hash(default.avatar);
            let given = employee.seed.as_ref().and_then(|s| s.avatar.clone()).unwrap_or_default();
            if given != shipped && (employee.avatar == given || employee.avatar == shipped) {
                self.ship_avatar(default, &mut employee)?;
                changed = true;
            }
            if changed {
                self.put_employee(&employee, &Edit::by(Editor::Default))?;
            }
        }
        Ok(())
    }

    /// Give a default employee the picture this build ships, recording it as the one it was given.
    fn ship_avatar(&self, default: &EmployeeSeed, employee: &mut Employee) -> Result<()> {
        janus_base::util::write_whole(&self.k.cfg.layout.employee_avatar(&default.file.id), default.avatar)?;
        let hash = picture_hash(default.avatar);
        employee.avatar = hash.clone();
        if let Some(seed) = employee.seed.as_mut() {
            seed.avatar = Some(hash);
        }
        Ok(())
    }

    /// The default employees that still exist, each with the default it came from.
    fn seeded_employees(&self) -> Result<Vec<(&'static EmployeeSeed, Employee)>> {
        Ok(self
            .k
            .assets
            .employees
            .iter()
            .filter_map(|default| {
                let employee = self.k.db.get::<Employee>(&default.file.id).ok().flatten()?;
                employee.seed.as_ref().is_some_and(|s| s.id == default.file.id).then_some((default, employee))
            })
            .collect())
    }

    /// Adopt (`adopt: true`) or decline the newer default text of one field of a default employee the
    /// person edited. Either way the employee stops offering it until a later build ships another.
    pub fn seed_choice(&self, id: &str, field: &str, adopt: bool) -> Result<Employee> {
        let (default, mut employee) = self
            .seeded_employees()?
            .into_iter()
            .find(|(default, _)| default.file.id == id)
            .ok_or_else(|| anyhow!("{id} 不是默认数字员工"))?;
        let field = SeedText::parse(field).context("只能更新职责（duty）或指令（prompt）")?;
        let text = field.of(&default.file);
        if adopt {
            *field.in_employee(&mut employee) = text.to_string();
        }
        *field.in_mark(employee.seed.as_mut().expect("a seeded employee")) = text_hash(text);
        // Keeping their own text changes no field: no version is kept.
        self.put_employee(&employee, &Edit::by(if adopt { Editor::Default } else { Editor::User }))?;
        self.employee(id)
    }
}

/// The newer default text a default employee's edited fields could take, `{field: text}`; empty when
/// there is none. Shown in the employee editor.
fn seed_updates(employee: &Employee, defaults: &[EmployeeSeed]) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    let Some(seed) = &employee.seed else { return out };
    if let Some(default) = defaults.iter().find(|default| seed.id == default.file.id) {
        for field in SeedText::ALL {
            let text = field.of(&default.file);
            let shipped = text_hash(text);
            if field.mark(seed) != shipped && text_hash(field.employee(employee)) != shipped {
                out.insert(field.name().into(), json!(text));
            }
        }
    }
    out
}

/// The image file a picture is made from is at most this large.
const MAX_AVATAR_SOURCE_BYTES: usize = 20 * 1024 * 1024;
/// The side of a digital employee's picture, in pixels.
const AVATAR_SIDE: u32 = 256;

/// The picture a digital employee gets from an image file: its largest centered square, scaled to
/// `AVATAR_SIDE` pixels, as PNG. A file that is not a still image this build reads is refused.
pub(crate) fn square_png(bytes: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(bytes).map_err(|_| anyhow::anyhow!("这个文件不是图片"))?;
    let edge = img.width().min(img.height());
    if edge == 0 {
        bail!("这个文件不是图片");
    }
    let square = img.crop_imm((img.width() - edge) / 2, (img.height() - edge) / 2, edge, edge);
    let scaled = square.resize_exact(AVATAR_SIDE, AVATAR_SIDE, image::imageops::FilterType::Lanczos3);
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(scaled.to_rgba8()).write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// The hash a default text is remembered by: the first 16 hex digits of its SHA-256.
pub(crate) fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    janus_base::util::hex(&Sha256::digest(text.as_bytes())[..8])
}

/// What the library does on what happened (`Happened`): a deleted agent's employees are unbound.
impl Listener for Library {
    fn heard(&self, what: Happened<'_>) {
        if let Happened::AgentGone(agent) = what {
            janus_base::config::logged(self.unbind_agent(agent), "unbinding a deleted agent's employees");
        }
    }
}

/// Someone as their tile shows them: a digital employee, or an Agent itself.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Face {
    pub id: String,
    pub name: String,
    pub color: String,
    pub initials: String,
    /// The hash of its picture; empty when it has none.
    pub avatar: String,
    /// What an Agent itself runs on, whose logo is its tile; left out for a digital employee.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_kind: Option<AgentKind>,
}

impl From<&Employee> for Face {
    fn from(e: &Employee) -> Face {
        Face {
            id: e.id.clone(),
            name: e.name.clone(),
            color: e.color.clone(),
            initials: initials(&e.initials, &e.name),
            avatar: e.avatar.clone(),
            agent_kind: None,
        }
    }
}

impl Library {
    /// `one` as their tile shows them in `lang`; someone deleted since goes by their id.
    pub fn face(&self, one: &One, lang: Lang) -> Face {
        let gone = || Face::from(&Employee { id: one.id().into(), name: one.id().into(), ..Employee::default() });
        match one {
            One::Employee(id) => self.employee_in(id, lang).map_or_else(|_| gone(), |e| Face::from(&e)),
            One::Agent(id) => match self.agents.agent(id) {
                Ok(agent) => Face {
                    name: agent.name.clone(),
                    initials: initials("", &agent.name),
                    agent_kind: Some(agent.kind),
                    ..gone()
                },
                Err(_) => gone(),
            },
        }
    }
}

/// A digital employee's initials as its tile shows them: its own, or the first two letters of its
/// name without spaces, in capitals.
pub fn initials(given: &str, name: &str) -> String {
    if !given.is_empty() {
        return given.to_string();
    }
    name.chars().filter(|c| *c != ' ').take(2).collect::<String>().to_uppercase()
}

#[cfg(test)]
mod seed_tests {
    use super::*;
    use crate::testkit::assets;
    use crate::testkit::library as test_app;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn app(name: &str) -> (Arc<Library>, PathBuf) {
        let dir = janus_base::testkit::scratch::dir(&format!("seed-{name}"));
        (test_app(&dir), dir)
    }

    fn employee(app: &Library, id: &str) -> Option<Value> {
        app.k.db.get_config(ConfigKind::Employee, id).unwrap()
    }

    /// An image file of `w`×`h` pixels in `format`: the left half red, the rest blue.
    fn picture(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
        let img =
            image::RgbImage::from_fn(
                w,
                h,
                |x, _| if x < w / 2 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) },
            );
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// A digital employee's picture: any still image file is taken and cropped to its centered
    /// square on the server; it survives editing the employee and goes with the employee.
    #[test]
    fn a_employee_keeps_its_own_picture() {
        use base64::Engine;
        let (app, dir) = app("avatar");
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        app.save_employee(&janus_base::testkit::input(json!({ "id": "pic", "name": "画像" }))).unwrap();

        let wide = picture(400, 100, image::ImageFormat::Jpeg);
        assert!(app.set_employee_avatar("pic", &b64(b"GIF89a not a picture")).is_err(), "only an image");
        assert!(
            app.set_employee_avatar("pic", &b64(&vec![0xff; MAX_AVATAR_SOURCE_BYTES + 1])).is_err(),
            "not too large"
        );
        assert!(app.set_employee_avatar("nobody", &b64(&wide)).is_err(), "only an existing employee");
        assert!(app.set_employee_avatar("../x", &b64(&wide)).is_err(), "an id that leaves its folder");

        // A wide JPEG becomes a square PNG of its middle: both halves, red on the left.
        let saved = app.set_employee_avatar("pic", &format!("data:image/jpeg;base64,{}", b64(&wide))).unwrap();
        let png = app.employee_avatar("pic").unwrap().unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(saved.avatar, picture_hash(&png));
        let shown = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(shown.dimensions(), (AVATAR_SIDE, AVATAR_SIDE));
        assert!(
            shown.get_pixel(10, 128)[0] > 200 && shown.get_pixel(AVATAR_SIDE - 10, 128)[2] > 200,
            "the centered square"
        );
        for format in [image::ImageFormat::Png, image::ImageFormat::Gif, image::ImageFormat::WebP] {
            assert!(app.set_employee_avatar("pic", &b64(&picture(30, 60, format))).is_ok(), "{format:?}");
        }
        app.set_employee_avatar("pic", &b64(&wide)).unwrap();
        app.save_employee(&janus_base::testkit::input(json!({ "id": "pic", "name": "改了名", "avatar": "" }))).unwrap();
        assert_eq!(employee(&app, "pic").unwrap()["avatar"], json!(saved.avatar), "editing keeps the picture");

        app.delete_employee("pic").unwrap();
        assert!(
            app.k.cfg.layout.employee_paths("pic").iter().all(|p| !p.exists()),
            "the picture goes with the employee"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No digital employee goes without a picture: a new one, whoever makes it, gets the default
    /// face the fewest have, and so does one from before there were any. The person can choose
    /// another, which is kept as it is, so it counts as theirs.
    #[test]
    fn everyone_has_a_face() {
        use base64::Engine;
        let (app, dir) = app("faces");
        let [one, two, three] = app.faces() else { panic!("three faces in tests") };
        let make = |id: &str| app.save_employee(&janus_base::testkit::input(json!({ "id": id, "name": id }))).unwrap();
        assert_eq!([make("a").avatar, make("b").avatar], [one.hash.clone(), two.hash.clone()], "each a different one");
        assert_eq!(app.employee_avatar("b").unwrap().as_deref(), Some(two.png));

        let chosen = base64::engine::general_purpose::STANDARD.encode(three.png);
        assert_eq!(app.set_employee_avatar("a", &chosen).unwrap().avatar, three.hash, "a default face, as it is");
        assert_eq!(make("c").avatar, one.hash, "the one free again");
        assert_eq!(make("d").avatar, one.hash, "all taken alike: from the first");

        let mut old = employee(&app, "c").unwrap();
        old["avatar"] = json!("");
        app.k.db.put_config(ConfigKind::Employee, "c", &old, 1).unwrap();
        std::fs::remove_file(app.k.cfg.layout.employee_avatar("c")).unwrap();
        app.give_faces().unwrap();
        let given = employee(&app, "c").unwrap()["avatar"].as_str().unwrap().to_string();
        assert!(!given.is_empty() && app.employee_avatar("c").unwrap().is_some(), "one from before is given one");
        app.give_faces().unwrap();
        assert_eq!(employee(&app, "c").unwrap()["avatar"], given, "once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Default employees come with their pictures. A later build's picture replaces one the person never
    /// changed (and is given to employees seeded before pictures existed); one they replaced with their
    /// own stays as they left it.
    #[test]
    fn default_employees_follow_their_shipped_pictures() {
        use base64::Engine;
        let (app, dir) = app("seed-avatars");
        app.sync_seeds().unwrap();
        for default in assets().employees.iter() {
            assert_eq!(
                employee(&app, &default.file.id).unwrap()["avatar"],
                json!(picture_hash(default.avatar)),
                "{}",
                default.file.id
            );
            assert_eq!(app.employee_avatar(&default.file.id).unwrap().as_deref(), Some(default.avatar));
        }
        // As if seeded before pictures: no picture, nothing recorded as given.
        let mut old = employee(&app, "qiu-bojun").unwrap();
        old["avatar"] = json!("");
        old["seed"].as_object_mut().unwrap().remove("avatar");
        app.k.db.put_config(ConfigKind::Employee, "qiu-bojun", &old, 1).unwrap();
        std::fs::remove_file(app.k.cfg.layout.employee_avatar("qiu-bojun")).unwrap();
        // One the person took the picture away from, as they once could; one they gave their own.
        let mut bare = employee(&app, "lei-jun").unwrap();
        bare["avatar"] = json!("");
        app.k.db.put_config(ConfigKind::Employee, "lei-jun", &bare, 1).unwrap();
        let mine = picture(64, 64, image::ImageFormat::Png);
        app.set_employee_avatar("zhang-yiming", &base64::engine::general_purpose::STANDARD.encode(&mine)).unwrap();
        let mine = app.employee_avatar("zhang-yiming").unwrap();

        app.sync_seeds().unwrap();
        app.give_faces().unwrap();
        let shipped =
            |id: &str| picture_hash(assets().employees.iter().find(|default| default.file.id == id).unwrap().avatar);
        assert_eq!(
            employee(&app, "qiu-bojun").unwrap()["avatar"],
            json!(shipped("qiu-bojun")),
            "an older employee gets its picture"
        );
        assert_eq!(employee(&app, "lei-jun").unwrap()["avatar"], json!(shipped("lei-jun")), "no one goes without");
        assert_eq!(app.employee_avatar("zhang-yiming").unwrap(), mine, "the person's own picture stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every default employee's file (`janus-assets/employees/`) reads, its id its file name
    /// (`janus_model::testkit::default_employees`): ids are valid and unique, and a file that breaks
    /// the format says what is wrong.
    #[test]
    fn every_employee_file_reads() {
        for default in assets().employees.iter() {
            check_id(&default.file.id).unwrap();
        }
        let ids: std::collections::HashSet<_> =
            assets().employees.iter().map(|default| default.file.id.as_str()).collect();
        assert_eq!(ids.len(), assets().employees.len());
        assert!(EmployeeSeed::parse("---\nid: x\n---\n\n指令", b"").err().is_some_and(|e| e.contains("name")));
        assert!(
            EmployeeSeed::parse("---\nid: x\nname: n\nnameEn: N\n---\n\n指令", b"")
                .err()
                .is_some_and(|e| e.contains("缺少 duty"))
        );
        assert!(EmployeeSeed::parse("id: x", b"").is_err());
        for default in assets().employees.iter() {
            assert!(
                default.avatar.starts_with(b"\x89PNG\r\n\x1a\n") && default.avatar.len() <= 1024 * 1024,
                "{}.png",
                default.file.id
            );
        }
    }

    #[test]
    fn a_first_start_seeds_every_default_employee() {
        let (app, dir) = app("fresh");
        app.sync_seeds().unwrap();
        for default in assets().employees.iter() {
            let employee = employee(&app, &default.file.id).unwrap();
            assert_eq!(
                (employee["prompt"].as_str().unwrap(), employee["seed"]["prompt"].as_str().unwrap()),
                (default.file.prompt.as_str(), text_hash(&default.file.prompt).as_str())
            );
            assert_eq!(
                employee["proposeEmployees"],
                default.file.id == "recruiter",
                "only 招聘顾问 proposes employees: {}",
                default.file.id
            );
        }
        // A deleted default employee stays deleted on the next start.
        app.k.db.delete_config(ConfigKind::Employee, "lei-jun").unwrap();
        app.sync_seeds().unwrap();
        assert!(employee(&app, "lei-jun").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A default employee as an earlier build left it: given `old` for both texts.
    fn given(app: &Library, id: &str, duty: &str, prompt: &str) {
        let mut stored = employee(app, id).unwrap();
        stored["duty"] = json!(duty);
        stored["prompt"] = json!(prompt);
        stored["seed"]["duty"] = json!(text_hash("旧职责"));
        stored["seed"]["prompt"] = json!(text_hash("旧指令"));
        app.k.db.put_config(ConfigKind::Employee, id, &stored, 1).unwrap();
    }

    /// A newer build moves untouched default text forward and leaves edited text alone, offering
    /// the new text instead. The person can take it or keep theirs.
    #[test]
    fn new_default_text_replaces_only_what_the_person_never_edited() {
        let (app, dir) = app("sync");
        app.sync_seeds().unwrap();
        let developer = assets().employees.iter().find(|default| default.file.id == "qiu-bojun").unwrap();
        given(&app, "qiu-bojun", "旧职责", "旧指令");
        given(&app, "lei-jun", "旧职责", "我改过的指令");
        app.sync_seeds().unwrap();

        let stored = employee(&app, "qiu-bojun").unwrap();
        assert_eq!(
            (stored["duty"].as_str().unwrap(), stored["prompt"].as_str().unwrap()),
            (developer.file.duty.as_str(), developer.file.prompt.as_str())
        );
        assert!(seed_updates(&janus_base::testkit::input(stored.clone()), &assets().employees).is_empty());
        let qa = assets().employees.iter().find(|default| default.file.id == "lei-jun").unwrap();
        let stored = employee(&app, "lei-jun").unwrap();
        assert_eq!(stored["prompt"], "我改过的指令", "edited text is the person's");
        assert_eq!(stored["duty"], qa.file.duty, "the untouched field still moves");
        assert_eq!(
            Value::Object(seed_updates(&janus_base::testkit::input(stored.clone()), &assets().employees)),
            json!({ "prompt": qa.file.prompt })
        );
        let listed =
            json!(app.employees(Lang::Zh).unwrap().into_iter().find(|listed| listed.employee.id == "lei-jun").unwrap());
        assert_eq!(listed["seedUpdates"]["prompt"], qa.file.prompt, "the app is offered the new text");

        // Saving from the editor keeps the origin; the editor cannot set it.
        let mut body = stored.clone();
        body["seed"] = json!({ "id": "qiu-bojun" });
        app.save_employee(&janus_base::testkit::input(body)).unwrap();
        assert_eq!(employee(&app, "lei-jun").unwrap()["seed"], stored["seed"]);

        // Keeping the person's text stops the offer; a later start leaves it alone.
        let kept = app.seed_choice("lei-jun", "prompt", false).unwrap();
        assert_eq!(kept.prompt, "我改过的指令");
        app.sync_seeds().unwrap();
        let stored = employee(&app, "lei-jun").unwrap();
        assert_eq!(stored["prompt"], "我改过的指令");
        assert!(seed_updates(&janus_base::testkit::input(stored.clone()), &assets().employees).is_empty());

        // Taking the new text replaces it.
        given(&app, "lei-jun", &qa.file.duty, "又改了一次");
        let taken = app.seed_choice("lei-jun", "prompt", true).unwrap();
        assert_eq!(taken.prompt, qa.file.prompt);
        assert!(app.seed_choice("lei-jun", "name", true).is_err(), "only duty and prompt have default text");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod id_tests {
    use super::*;
    use crate::testkit::library as test_app;

    /// Ids name files under Janus home: one that could leave its folder is refused when an employee or a
    /// project is saved, and deleting an employee by such an id touches nothing outside.
    #[test]
    fn ids_that_could_leave_their_folder_are_refused() {
        let dir = janus_base::testkit::scratch::dir("ids");
        let app = test_app(&dir);
        // `<home>/../outside.json`, should an id ever name a path.
        let outside = dir.join("outside.json");
        std::fs::write(&outside, "keep").unwrap();
        for bad in ["../../outside", "a/b", "Upper", "-lead", "x".repeat(41).as_str()] {
            let err = app
                .save_employee(&janus_base::testkit::input(json!({ "id": bad, "name": "R" })))
                .unwrap_err()
                .to_string();
            assert!(err.contains("不合法"), "employee id {bad}: {err}");
            let err = app
                .save_project(&janus_base::testkit::input(
                    json!({ "id": bad, "name": "W", "path": dir.to_string_lossy() }),
                ))
                .unwrap_err()
                .to_string();
            assert!(err.contains("不合法"), "project id {bad}: {err}");
        }
        assert!(app.delete_employee("../../outside").is_err());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep", "nothing outside Janus home is removed");
        // An agent's id names the folder its deletion removes.
        let err = app
            .agents
            .save_agent(&janus_base::testkit::input(
                json!({ "id": "../x", "kind": "claude", "name": "A", "auth": "apikey", "apiKey": "k" }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不合法"), "{err}");
        assert!(app.agents.remove_agent("..").is_err());
        assert!(outside.exists(), "deleting an agent never leaves the agents folder");
        // Deleting an agent unbinds its employees completely, as if saved without one.
        let bound = crate::testkit::test_employee(
            "bound",
            json!({ "agent": "gone", "model": "m", "effort": "high", "session": { "mode": "full" } }),
        );
        app.k.db.put_config(ConfigKind::Employee, "bound", &bound, 1).unwrap();
        app.k
            .db
            .put_config(ConfigKind::Agent, "gone", &janus_agents::testkit::test_agent("gone", "claude", json!({})), 1)
            .unwrap();
        app.agents.remove_agent("gone").unwrap();
        let employee = app.k.db.get_config(ConfigKind::Employee, "bound").unwrap().unwrap();
        assert_eq!(
            [&employee["agent"], &employee["model"], &employee["effort"], &employee["session"]],
            [&json!(""), &json!(""), &json!(""), &json!({})]
        );
        // A valid id is kept as given.
        assert_eq!(
            app.save_employee(&janus_base::testkit::input(json!({ "id": "my-employee", "name": "R" }))).unwrap().id,
            "my-employee"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
