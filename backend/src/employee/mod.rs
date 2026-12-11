//! Digital employees: saving and deleting them, the library items they use, and the default
//! employees a first start creates.

pub(crate) mod employee_files;
pub(crate) mod session_options;
pub(crate) mod stats;

use crate::app::App;
use crate::app::told::{Happened, Listener};
use crate::base::util::check_id;
use crate::base::util::new_id;
use crate::base::util::now_ms;
use crate::employee::employee_files::EmployeeFile;
use crate::employee::session_options::employee_session;
use crate::store::db::ConfigKind;
use crate::store::db::Setting;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use std::path::Path;

/// A digital employee, as stored (`configs` kind `employee`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Employee {
    pub id: String,
    pub name: String,
    /// What it is responsible for, shown to the lead.
    pub duty: String,
    /// The group it is listed under, to manage people by team or trade; empty for none. Only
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
    /// The hash of its picture (`data/employees/<id>/avatar.png`); empty shows the initials.
    pub avatar: String,
    /// The default it came from and the text it was given, for a default employee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<SeedMark>,
}

impl Setting for Employee {
    const KIND: ConfigKind = ConfigKind::Employee;
    fn id(&self) -> &str {
        &self.id
    }
}

/// Which default an employee came from, and the hashes of the text and picture it was given, so a
/// later build can tell what the person changed (`sync_seeds`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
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

impl App {
    /// Employees as the app sees them: a default employee the person edited also carries `seedUpdates`,
    /// the newer default text of the edited fields.
    pub fn employees(&self) -> Result<Vec<Value>> {
        let mut out = vec![];
        for employee in self.db.list::<Employee>()? {
            let updates = seed_updates(&employee);
            let mut v = serde_json::to_value(&employee)?;
            if !updates.is_empty() {
                v["seedUpdates"] = Value::Object(updates);
            }
            out.push(v);
        }
        Ok(out)
    }

    /// Write an employee's record and tell the app it changed: the `janus` command saves employees too,
    /// and the app shows each one's agent and model from what it last read.
    pub(crate) fn put_employee(&self, employee: &Employee) -> Result<()> {
        self.db.put(employee, now_ms())?;
        let _ = self.changes.send(crate::app::Change::Employees);
        Ok(())
    }

    /// Unbind the employees bound to agent `agent`: each comes out as an employee saved without an
    /// agent, nothing chosen for one.
    fn unbind_agent(&self, agent: &str) -> Result<()> {
        for employee in self.db.list::<Employee>()?.into_iter().filter(|employee| employee.agent == agent) {
            let unbound = Employee {
                agent: String::new(),
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                ..employee
            };
            self.put_employee(&unbound)?;
        }
        Ok(())
    }

    /// The employee `id`.
    pub fn employee(&self, id: &str) -> Result<Employee> {
        self.db.get::<Employee>(id)?.ok_or_else(|| anyhow!("数字员工 {id} 不存在"))
    }

    pub fn save_employee(&self, input: &EmployeeInput) -> Result<Employee> {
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
            c => employee_session(&input.session, self.agent(c)?.controls()),
        };
        let initials = match input.initials.as_str() {
            "" => name.chars().filter(|c| !c.is_whitespace()).take(2).collect::<String>().to_uppercase(),
            i => i.to_string(),
        };
        let prev = self.db.get::<Employee>(&id)?;
        let employee = Employee {
            id: id.clone(),
            name: name.to_string(),
            duty: input.duty.clone(),
            group: crate::employee::employee_files::group_name(&input.group)?,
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
            seed: prev.and_then(|p| p.seed),
        };
        self.put_employee(&employee)?;
        Ok(employee)
    }

    /// A digital employee may lead only on an Agent that runs `/goal` (`AgentKind::can_lead`); one
    /// bound to nothing yet is checked once it is bound.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub(crate) fn check_lead_runtime(&self, name: &str, agent: &str) -> Result<()> {
        if agent.is_empty() {
            return Ok(());
        }
        let kind = self.agent(agent)?.kind;
        if !kind.can_lead() {
            bail!("数字员工「{name}」的 Agent 不支持 /goal，不能担任负责人：先关掉「可以担任负责人」");
        }
        Ok(())
    }

    pub fn delete_employee(&self, id: &str) -> Result<()> {
        if let Some(team) = self.teams()?.into_iter().find(|team| team.members.iter().any(|m| m.employee == id)) {
            bail!("团队「{}」正在使用这名数字员工，请先移除", team.name);
        }
        check_id(id)?;
        self.db.delete_config(ConfigKind::Employee, id)?;
        for path in self.cfg.layout.employee_paths(id) {
            crate::base::layout::remove(&path);
        }
        let _ = self.changes.send(crate::app::Change::Employees);
        Ok(())
    }

    /// Give a digital employee its own picture (`image`: the image file the person chose, base64,
    /// in any still format a browser or the Mac offers), cropped to its largest centered square and
    /// scaled down here, so every client sends the file as it is; or take it back to its initials
    /// (`None`). The record keeps the picture's hash, so a client knows there is one and when it
    /// changed.
    // @project-doc docs/domains/20261031-agents_and_employees.md#avatars
    pub fn set_employee_avatar(&self, id: &str, image: Option<&str>) -> Result<Employee> {
        use base64::Engine;
        check_id(id)?;
        let mut employee = self.employee(id)?;
        let file = self.cfg.layout.employee_avatar(id);
        match image {
            Some(data) => {
                let data = data.split_once(";base64,").map_or(data, |(_, d)| d).trim();
                let bytes = base64::engine::general_purpose::STANDARD.decode(data).context("头像不是有效的 base64")?;
                if bytes.len() > MAX_AVATAR_SOURCE_BYTES {
                    bail!("图片超过 {} MB", MAX_AVATAR_SOURCE_BYTES / 1024 / 1024);
                }
                let bytes = square_png(&bytes)?;
                crate::base::util::write_whole(&file, &bytes)?;
                employee.avatar = avatar_hash(&bytes);
                self.put_employee(&employee)?;
                Ok(employee)
            }
            None => {
                crate::base::layout::remove(&file);
                employee.avatar = String::new();
                self.put_employee(&employee)?;
                Ok(employee)
            }
        }
    }

    /// The digital employee's picture, if it has one.
    pub fn employee_avatar(&self, id: &str) -> Result<Option<Vec<u8>>> {
        check_id(id)?;
        match std::fs::read(self.cfg.layout.employee_avatar(id)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Claude Code runs `/goal` only in a workspace it trusts. The lead's agent has its own
    /// config directory, so record the trust there (never in the user's own Claude config).
    pub fn trust_claude_workspace(&self, id: &str, path: &Path) -> Result<()> {
        let file = self.agent_config(id).join(".claude.json");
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
        if self.db.get_config(ConfigKind::Meta, "seeded")?.is_none() {
            for default in SEEDS.iter() {
                let mut employee = self.save_employee(&EmployeeInput {
                    propose_employees: default.propose_employees,
                    ..EmployeeInput::from(&default.file)
                })?;
                employee.seed = Some(SeedMark {
                    id: default.file.id.clone(),
                    duty: text_hash(&default.file.duty),
                    prompt: text_hash(&default.file.prompt),
                    avatar: None,
                });
                self.ship_avatar(default, &mut employee)?;
                self.put_employee(&employee)?;
            }
            return self.db.put_config(ConfigKind::Meta, "seeded", &json!(true), now_ms());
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
            // default employees had pictures) becomes this build's; one they chose or removed stays.
            let shipped = avatar_hash(default.avatar);
            let given = employee.seed.as_ref().and_then(|s| s.avatar.clone()).unwrap_or_default();
            if given != shipped && (employee.avatar == given || employee.avatar == shipped) {
                self.ship_avatar(default, &mut employee)?;
                changed = true;
            }
            if changed {
                self.put_employee(&employee)?;
            }
        }
        Ok(())
    }

    /// Give a default employee the picture this build ships, recording it as the one it was given.
    fn ship_avatar(&self, default: &EmployeeSeed, employee: &mut Employee) -> Result<()> {
        crate::base::util::write_whole(&self.cfg.layout.employee_avatar(&default.file.id), default.avatar)?;
        let hash = avatar_hash(default.avatar);
        employee.avatar = hash.clone();
        if let Some(seed) = employee.seed.as_mut() {
            seed.avatar = Some(hash);
        }
        Ok(())
    }

    /// The default employees that still exist, each with the default it came from.
    fn seeded_employees(&self) -> Result<Vec<(&'static EmployeeSeed, Employee)>> {
        Ok(SEEDS
            .iter()
            .filter_map(|default| {
                let employee = self.db.get::<Employee>(&default.file.id).ok().flatten()?;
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
        self.put_employee(&employee)?;
        Ok(employee)
    }
}

/// The newer default text a default employee's edited fields could take, `{field: text}`; empty when
/// there is none. Shown in the employee editor.
fn seed_updates(employee: &Employee) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    let Some(seed) = &employee.seed else { return out };
    if let Some(default) = SEEDS.iter().find(|default| seed.id == default.file.id) {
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

fn avatar_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    crate::base::util::hex(&Sha256::digest(bytes)[..8])
}

/// The hash a default text is remembered by: the first 16 hex digits of its SHA-256.
pub(crate) fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    crate::base::util::hex(&Sha256::digest(text.as_bytes())[..8])
}

/// A default employee, created on a first start with no agent bound yet.
pub(crate) struct EmployeeSeed {
    /// What its file says, every field filled in.
    pub(crate) file: EmployeeFile,
    /// Whether it proposes digital employees in a chat; a default employee's file says so with
    /// `proposeEmployees: true`, which only default employees are read for.
    pub(crate) propose_employees: bool,
    /// Its picture, a square PNG.
    pub(crate) avatar: &'static [u8],
}

/// The default employees, two files each in `backend/src/assets/employees/`: `<id>.md` with the metadata in a `---`
/// header and the employee's instructions as the body, and `<id>.png`, its picture (256×256). They
/// are built into Janus,
/// in this order: the 产品研发 group, a lead and the specialists (research and market, PRD,
/// engineering, QA) a default team starts with, each named after the Chinese entrepreneur it
/// stands for; then the 对话 group, 老友 to talk something through with in a chat and 招聘顾问,
/// who designs digital employees in one.
const EMPLOYEE_FILES: &[(&str, &str, &[u8])] = &[
    (
        "zhang-yiming",
        include_str!("../assets/employees/zhang-yiming.md"),
        include_bytes!("../assets/employees/zhang-yiming.png"),
    ),
    (
        "li-yanhong",
        include_str!("../assets/employees/li-yanhong.md"),
        include_bytes!("../assets/employees/li-yanhong.png"),
    ),
    (
        "zhang-xiaolong",
        include_str!("../assets/employees/zhang-xiaolong.md"),
        include_bytes!("../assets/employees/zhang-xiaolong.png"),
    ),
    (
        "qiu-bojun",
        include_str!("../assets/employees/qiu-bojun.md"),
        include_bytes!("../assets/employees/qiu-bojun.png"),
    ),
    ("lei-jun", include_str!("../assets/employees/lei-jun.md"), include_bytes!("../assets/employees/lei-jun.png")),
    ("friend", include_str!("../assets/employees/friend.md"), include_bytes!("../assets/employees/friend.png")),
    (
        "recruiter",
        include_str!("../assets/employees/recruiter.md"),
        include_bytes!("../assets/employees/recruiter.png"),
    ),
];

// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
pub(crate) static SEEDS: std::sync::LazyLock<Vec<EmployeeSeed>> = std::sync::LazyLock::new(|| {
    EMPLOYEE_FILES
        .iter()
        .map(|(file, text, avatar)| {
            EmployeeSeed::parse(text, avatar)
                .unwrap_or_else(|err| panic!("backend/src/assets/employees/{file}.md：{err}"))
        })
        .collect()
});

impl EmployeeSeed {
    /// An employee file (`EmployeeFile`) that also names its `id`, `duty`, `color` and `initials`: a default
    /// employee leaves nothing to fill in.
    fn parse(text: &str, avatar: &'static [u8]) -> Result<EmployeeSeed, String> {
        let file = EmployeeFile::parse(text)?;
        for (key, value) in
            [("id", &file.id), ("duty", &file.duty), ("color", &file.color), ("initials", &file.initials)]
        {
            if value.is_empty() {
                return Err(format!("缺少 {key}"));
            }
        }
        let propose_employees = crate::base::front_matter::field(text, "proposeEmployees").is_some_and(|v| v == "true");
        Ok(EmployeeSeed { file, propose_employees, avatar })
    }
}

/// What employees do on what happened (`Happened`): a deleted agent's employees are unbound.
pub(crate) struct EmployeeListener;

impl Listener for EmployeeListener {
    fn heard(&self, app: &App, what: Happened<'_>) {
        if let Happened::AgentGone(agent) = what {
            crate::base::config::logged(app.unbind_agent(agent), "unbinding a deleted agent's employees");
        }
    }
}

/// An employee with every field a saved one has, plus `extra`, for tests that write one directly.
#[cfg(test)]
pub(crate) fn test_employee(id: &str, extra: Value) -> Value {
    let mut r = json!({
        "id": id, "name": id, "duty": "", "group": "", "prompt": "", "agent": "", "model": "", "effort": "",
        "session": {}, "lead": false, "proposeEmployees": false, "color": "#64748b", "initials": "", "avatar": "",
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        r[k] = v;
    }
    r
}

#[cfg(test)]
mod seed_tests {
    use super::*;
    use crate::app::{App, test_app};
    use std::path::PathBuf;
    use std::sync::Arc;

    fn app(name: &str) -> (Arc<App>, PathBuf) {
        let dir = crate::base::scratch::dir(&format!("seed-{name}"));
        (test_app(&dir), dir)
    }

    fn employee(app: &App, id: &str) -> Option<Value> {
        app.db.get_config(ConfigKind::Employee, id).unwrap()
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
    /// square on the server; it survives editing the employee, goes back to the initials when removed,
    /// and goes with the employee.
    #[test]
    fn a_employee_keeps_its_own_picture() {
        use base64::Engine;
        let (app, dir) = app("avatar");
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        app.save_employee(&crate::base::testkit::input(json!({ "id": "pic", "name": "画像" }))).unwrap();
        assert_eq!(employee(&app, "pic").unwrap()["avatar"], "", "a new employee shows its initials");
        assert!(app.employee_avatar("pic").unwrap().is_none());

        let wide = picture(400, 100, image::ImageFormat::Jpeg);
        assert!(app.set_employee_avatar("pic", Some(&b64(b"GIF89a not a picture"))).is_err(), "only an image");
        assert!(
            app.set_employee_avatar("pic", Some(&b64(&vec![0xff; MAX_AVATAR_SOURCE_BYTES + 1]))).is_err(),
            "not too large"
        );
        assert!(app.set_employee_avatar("nobody", Some(&b64(&wide))).is_err(), "only an existing employee");
        assert!(app.set_employee_avatar("../x", Some(&b64(&wide))).is_err(), "an id that leaves its folder");

        // A wide JPEG becomes a square PNG of its middle: both halves, red on the left.
        let saved = app.set_employee_avatar("pic", Some(&format!("data:image/jpeg;base64,{}", b64(&wide)))).unwrap();
        let png = app.employee_avatar("pic").unwrap().unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(saved.avatar, avatar_hash(&png));
        let shown = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(shown.dimensions(), (AVATAR_SIDE, AVATAR_SIDE));
        assert!(
            shown.get_pixel(10, 128)[0] > 200 && shown.get_pixel(AVATAR_SIDE - 10, 128)[2] > 200,
            "the centered square"
        );
        for format in [image::ImageFormat::Png, image::ImageFormat::Gif, image::ImageFormat::WebP] {
            assert!(app.set_employee_avatar("pic", Some(&b64(&picture(30, 60, format)))).is_ok(), "{format:?}");
        }
        app.set_employee_avatar("pic", Some(&b64(&wide))).unwrap();
        app.save_employee(&crate::base::testkit::input(json!({ "id": "pic", "name": "改了名", "avatar": "" })))
            .unwrap();
        assert_eq!(employee(&app, "pic").unwrap()["avatar"], json!(saved.avatar), "editing keeps the picture");

        assert_eq!(app.set_employee_avatar("pic", None).unwrap().avatar, "");
        assert!(app.employee_avatar("pic").unwrap().is_none() && !app.cfg.layout.employee_avatar("pic").exists());
        app.set_employee_avatar("pic", Some(&b64(&wide))).unwrap();
        app.delete_employee("pic").unwrap();
        assert!(app.cfg.layout.employee_paths("pic").iter().all(|p| !p.exists()), "the picture goes with the employee");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Default employees come with their pictures. A later build's picture replaces one the person never
    /// changed (and is given to employees seeded before pictures existed); one they removed or replaced
    /// with their own stays as they left it.
    #[test]
    fn default_employees_follow_their_shipped_pictures() {
        use base64::Engine;
        let (app, dir) = app("seed-avatars");
        app.sync_seeds().unwrap();
        for default in SEEDS.iter() {
            assert_eq!(
                employee(&app, &default.file.id).unwrap()["avatar"],
                json!(avatar_hash(default.avatar)),
                "{}",
                default.file.id
            );
            assert_eq!(app.employee_avatar(&default.file.id).unwrap().as_deref(), Some(default.avatar));
        }
        // As if seeded before pictures: no picture, nothing recorded as given.
        let mut old = employee(&app, "qiu-bojun").unwrap();
        old["avatar"] = json!("");
        old["seed"].as_object_mut().unwrap().remove("avatar");
        app.db.put_config(ConfigKind::Employee, "qiu-bojun", &old, 1).unwrap();
        std::fs::remove_file(app.cfg.layout.employee_avatar("qiu-bojun")).unwrap();
        // One the person took back to initials, one they gave their own picture.
        app.set_employee_avatar("lei-jun", None).unwrap();
        let mine = picture(64, 64, image::ImageFormat::Png);
        app.set_employee_avatar("zhang-yiming", Some(&base64::engine::general_purpose::STANDARD.encode(&mine)))
            .unwrap();
        let mine = app.employee_avatar("zhang-yiming").unwrap();

        app.sync_seeds().unwrap();
        let shipped = |id: &str| avatar_hash(SEEDS.iter().find(|default| default.file.id == id).unwrap().avatar);
        assert_eq!(
            employee(&app, "qiu-bojun").unwrap()["avatar"],
            json!(shipped("qiu-bojun")),
            "an older employee gets its picture"
        );
        assert_eq!(employee(&app, "lei-jun").unwrap()["avatar"], "", "a removed picture stays removed");
        assert_eq!(app.employee_avatar("zhang-yiming").unwrap(), mine, "the person's own picture stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every employee file in `backend/src/assets/employees/` is built in and reads: its id is its file name, ids
    /// are unique, and a file that breaks the format says what is wrong.
    #[test]
    fn every_employee_file_is_built_in() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets/employees");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".md"))
            .collect();
        files.sort();
        let mut listed: Vec<String> = EMPLOYEE_FILES.iter().map(|(id, _, _)| format!("{id}.md")).collect();
        listed.sort();
        assert_eq!(files, listed, "add each new file to EMPLOYEE_FILES in employees.rs");
        for ((file, _, _), default) in EMPLOYEE_FILES.iter().zip(SEEDS.iter()) {
            assert_eq!(default.file.id, *file, "the id is the file's name");
            check_id(&default.file.id).unwrap();
        }
        let ids: std::collections::HashSet<_> = SEEDS.iter().map(|default| default.file.id.as_str()).collect();
        assert_eq!(ids.len(), SEEDS.len());
        assert!(EmployeeSeed::parse("---\nid: x\n---\n\n指令", b"").err().is_some_and(|e| e.contains("name")));
        assert!(
            EmployeeSeed::parse("---\nid: x\nname: n\n---\n\n指令", b"").err().is_some_and(|e| e.contains("缺少 duty"))
        );
        assert!(EmployeeSeed::parse("id: x", b"").is_err());
        for default in SEEDS.iter() {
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
        for default in SEEDS.iter() {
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
        app.db.delete_config(ConfigKind::Employee, "lei-jun").unwrap();
        app.sync_seeds().unwrap();
        assert!(employee(&app, "lei-jun").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A default employee as an earlier build left it: given `old` for both texts.
    fn given(app: &App, id: &str, duty: &str, prompt: &str) {
        let mut stored = employee(app, id).unwrap();
        stored["duty"] = json!(duty);
        stored["prompt"] = json!(prompt);
        stored["seed"]["duty"] = json!(text_hash("旧职责"));
        stored["seed"]["prompt"] = json!(text_hash("旧指令"));
        app.db.put_config(ConfigKind::Employee, id, &stored, 1).unwrap();
    }

    /// A newer build moves untouched default text forward and leaves edited text alone, offering
    /// the new text instead. The person can take it or keep theirs.
    #[test]
    fn new_default_text_replaces_only_what_the_person_never_edited() {
        let (app, dir) = app("sync");
        app.sync_seeds().unwrap();
        let developer = SEEDS.iter().find(|default| default.file.id == "qiu-bojun").unwrap();
        given(&app, "qiu-bojun", "旧职责", "旧指令");
        given(&app, "lei-jun", "旧职责", "我改过的指令");
        app.sync_seeds().unwrap();

        let stored = employee(&app, "qiu-bojun").unwrap();
        assert_eq!(
            (stored["duty"].as_str().unwrap(), stored["prompt"].as_str().unwrap()),
            (developer.file.duty.as_str(), developer.file.prompt.as_str())
        );
        assert!(seed_updates(&crate::base::testkit::input(stored.clone())).is_empty());
        let qa = SEEDS.iter().find(|default| default.file.id == "lei-jun").unwrap();
        let stored = employee(&app, "lei-jun").unwrap();
        assert_eq!(stored["prompt"], "我改过的指令", "edited text is the person's");
        assert_eq!(stored["duty"], qa.file.duty, "the untouched field still moves");
        assert_eq!(
            Value::Object(seed_updates(&crate::base::testkit::input(stored.clone()))),
            json!({ "prompt": qa.file.prompt })
        );
        let listed = app.employees().unwrap().into_iter().find(|listed| listed["id"] == "lei-jun").unwrap();
        assert_eq!(listed["seedUpdates"]["prompt"], qa.file.prompt, "the app is offered the new text");

        // Saving from the editor keeps the origin; the editor cannot set it.
        let mut body = stored.clone();
        body["seed"] = json!({ "id": "qiu-bojun" });
        app.save_employee(&crate::base::testkit::input(body)).unwrap();
        assert_eq!(employee(&app, "lei-jun").unwrap()["seed"], stored["seed"]);

        // Keeping the person's text stops the offer; a later start leaves it alone.
        let kept = app.seed_choice("lei-jun", "prompt", false).unwrap();
        assert_eq!(kept.prompt, "我改过的指令");
        app.sync_seeds().unwrap();
        let stored = employee(&app, "lei-jun").unwrap();
        assert_eq!(stored["prompt"], "我改过的指令");
        assert!(seed_updates(&crate::base::testkit::input(stored.clone())).is_empty());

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
    use crate::app::test_app;

    /// Ids name files under Janus home: one that could leave its folder is refused when an employee or a
    /// team is saved, and deleting an employee by such an id touches nothing outside.
    #[test]
    fn ids_that_could_leave_their_folder_are_refused() {
        let dir = crate::base::scratch::dir("ids");
        let app = test_app(&dir);
        // `<home>/../outside.json`, should an id ever name a path.
        let outside = dir.join("outside.json");
        std::fs::write(&outside, "keep").unwrap();
        for bad in ["../../outside", "a/b", "Upper", "-lead", "x".repeat(41).as_str()] {
            let err = app
                .save_employee(&crate::base::testkit::input(json!({ "id": bad, "name": "R" })))
                .unwrap_err()
                .to_string();
            assert!(err.contains("不合法"), "employee id {bad}: {err}");
            let err = app
                .save_team(&crate::base::testkit::input(
                    json!({ "id": bad, "name": "W", "path": dir.to_string_lossy() }),
                ))
                .unwrap_err()
                .to_string();
            assert!(err.contains("不合法"), "team id {bad}: {err}");
        }
        assert!(app.delete_employee("../../outside").is_err());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep", "nothing outside Janus home is removed");
        // An agent's id names the folder its deletion removes.
        let err = app
            .save_agent(&crate::base::testkit::input(
                json!({ "id": "../x", "kind": "claude", "name": "A", "auth": "apikey", "apiKey": "k" }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不合法"), "{err}");
        assert!(app.delete_agent("..").is_err());
        assert!(outside.exists(), "deleting an agent never leaves the agents folder");
        // Deleting an agent unbinds its employees completely, as if saved without one.
        let bound = crate::employee::test_employee(
            "bound",
            json!({ "agent": "gone", "model": "m", "effort": "high", "session": { "mode": "full" } }),
        );
        app.db.put_config(ConfigKind::Employee, "bound", &bound, 1).unwrap();
        app.db
            .put_config(ConfigKind::Agent, "gone", &crate::agent::test_agent("gone", "claude", json!({})), 1)
            .unwrap();
        app.delete_agent("gone").unwrap();
        let employee = app.db.get_config(ConfigKind::Employee, "bound").unwrap().unwrap();
        assert_eq!(
            [&employee["agent"], &employee["model"], &employee["effort"], &employee["session"]],
            [&json!(""), &json!(""), &json!(""), &json!({})]
        );
        // A valid id is kept as given.
        assert_eq!(
            app.save_employee(&crate::base::testkit::input(json!({ "id": "my-employee", "name": "R" }))).unwrap().id,
            "my-employee"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
