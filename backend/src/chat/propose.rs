//! A chat whose digital employee designs digital employees: its proposals, what changes in each,
//! saving or declining them, and the tools it does it with.

use super::*;
use janus_base::turn::Turns;
use janus_kernel::records::RecordsDb;
use janus_library::employee::employee_files::Saving;
use janus_library::employee::history::{Edit, Editor};
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::tools::{act_hints, read_hints};

/// The most digital employees one proposal holds.
const MAX_PROPOSED: usize = 20;

/// One employee of a proposal as the chat put it on record (`employees.proposed`), whole, as it would
/// be saved: a new digital employee, or a change to the saved one `changes` names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposedEmployee {
    #[serde(flatten)]
    pub employee: EmployeeFile,
    /// The id of the saved digital employee this changes; `None` for a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<String>,
    /// Why the chat designed or changed it, when it said: kept in the employee's history once
    /// saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The digital employees a chat proposed that the person has not created or declined yet: the
/// chat's latest proposal (each new one replaces the one before), by its event's seq.
#[derive(Serialize)]
pub struct Proposal {
    pub proposal: i64,
    pub employees: Vec<NumberedEmployee>,
}

impl Proposal {
    /// Its employees in groups, listed as the settings list digital employees
    /// (`janus_library::employee::groups::employee_groups`): each group with its employees' numbers.
    pub fn groups(&self, lang: Lang) -> Vec<janus_library::employee::groups::EmployeeGroup> {
        let numbered: Vec<janus_library::employee::Employee> = self
            .employees
            .iter()
            .map(|numbered_employee| janus_library::employee::Employee {
                id: numbered_employee.n.clone(),
                group: numbered_employee.employee.group.clone(),
                ..Default::default()
            })
            .collect();
        janus_library::employee::groups::employee_groups(&numbered, lang)
    }
}

/// One employee of a proposal, numbered from 1 (`n`, what the person ticks). A new one carries the
/// saved digital employee of the same name, if any, which the app leaves unticked; a change carries
/// the employee it changes as saved now and what it changes there.
#[derive(Serialize)]
pub struct NumberedEmployee {
    pub n: String,
    #[serde(flatten)]
    pub employee: EmployeeFile,
    pub existing: Option<String>,
    pub change: Option<EmployeeChange>,
    /// Why the chat proposed it, when it said.
    pub reason: Option<String>,
}

/// A proposed change to the saved digital employee `id`.
#[derive(Serialize)]
pub struct EmployeeChange {
    pub id: String,
    /// It as saved now; `None` when it was deleted since.
    pub was: Option<EmployeeFile>,
    /// What the change gives it that differs from now.
    pub fields: Vec<EmployeeField>,
}

impl EmployeeChange {
    /// The change in one line for the person, in `lang`: what it changes (a new name says the old
    /// one), or that the employee is gone.
    pub fn summary(&self, lang: Lang) -> String {
        let Some(was) = &self.was else {
            return lang
                .pick(
                    "这位数字员工已经删除了，不能再修改",
                    "This digital employee was deleted and can no longer be changed",
                )
                .into();
        };
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|f| match f {
                EmployeeField::Name => tr!(lang, "名字（原来叫「{}」）", "name (was “{}”)", was.name),
                f => f.label(lang).to_string(),
            })
            .collect();
        tr!(lang, "改动：{}", "Changes: {}", fields.join(lang.list_sep()))
    }
}

wire_enum! {
    /// What a proposed change sets on a digital employee, as the person reads it.
    pub enum EmployeeField {
        Name = "name",
        Duty = "duty",
        Group = "group",
        Avatar = "avatar",
        Lead = "lead",
        Instructions = "instructions",
    }
}

impl EmployeeField {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            EmployeeField::Name => lang.pick("名字", "name"),
            EmployeeField::Duty => lang.pick("职责", "duty"),
            EmployeeField::Group => lang.pick("分组", "group"),
            EmployeeField::Avatar => lang.pick("头像", "avatar"),
            EmployeeField::Lead => lang.pick("能否担任负责人", "whether it may lead"),
            EmployeeField::Instructions => lang.pick("指令", "instructions"),
        }
    }

    /// The fields `to` sets differently from `from`.
    pub fn changed(from: &EmployeeFile, to: &EmployeeFile) -> Vec<EmployeeField> {
        EmployeeField::ALL
            .iter()
            .copied()
            .filter(|f| match f {
                EmployeeField::Name => from.name != to.name,
                EmployeeField::Duty => from.duty != to.duty,
                EmployeeField::Group => from.group != to.group,
                EmployeeField::Avatar => from.color != to.color || from.initials != to.initials,
                EmployeeField::Lead => from.lead != to.lead,
                EmployeeField::Instructions => from.prompt != to.prompt,
            })
            .collect()
    }
}

/// A saved digital employee as a proposal reads it: its fields, without its id.
fn as_proposed(employee: &Employee) -> EmployeeFile {
    EmployeeFile { id: String::new(), ..employee.file() }
}

/// Held while a chat's proposal is acted on: checking it is still open, making its digital
/// employees (each id found free) and recording what became of it go one at a time, so two clicks
/// never settle it twice nor give two employees one id.
#[derive(Default)]
pub(crate) struct Settling(Turns);

impl App {
    /// `propose_employees`: check the employees the chat's digital employee designed, new ones and
    /// changes to saved ones, and put them on record for the person, who sees them in the chat and
    /// saves the ones they pick. A change names the employee by id and gives only what it changes:
    /// the rest stays as saved.
    // @project-doc docs/domains/20261120-chats.md#proposed_employees
    pub(crate) fn propose_employees(&self, run: &Solo, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let list = args["employees"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| {
            tr!(lang, "employees 要列出至少一位数字员工", "employees must list at least one digital employee")
        })?;
        if list.len() > MAX_PROPOSED {
            return Err(tr!(lang, "一次最多 {MAX_PROPOSED} 位", "At most {MAX_PROPOSED} at a time"));
        }
        let saved = self.k.db.list::<Employee>().map_err(|e| e.to_string())?;
        let mut employees: Vec<ProposedEmployee> = vec![];
        for (i, e) in list.iter().enumerate() {
            let n = i + 1;
            let at = |why: String| tr!(lang, "第 {n} 位：{why}", "Employee {n}: {why}");
            let changes = e["id"].as_str().map(str::trim).filter(|id| !id.is_empty());
            let was = match changes {
                None => EmployeeFile::default(),
                Some(id) => {
                    let Some(employee) = saved.iter().find(|employee| employee.id == id) else {
                        return Err(at(tr!(
                            lang,
                            "没有 id 为 {id} 的数字员工，用 list_employees 看看现有的",
                            "No digital employee has the id {id}; list_employees shows who there is"
                        )));
                    };
                    if employees.iter().any(|p| p.changes.as_deref() == Some(id)) {
                        return Err(at(tr!(lang, "{id} 在这一批里出现了两次", "{id} is in this set twice")));
                    }
                    as_proposed(employee)
                }
            };
            // A change keeps what it does not give; a new one starts from nothing.
            let text = |k: &str, now: &str| e[k].as_str().unwrap_or(now).to_string();
            let employee = EmployeeFile {
                id: String::new(),
                name: text("name", &was.name),
                duty: text("duty", &was.duty),
                group: text("group", &was.group),
                color: text("color", &was.color),
                initials: text("initials", &was.initials),
                lead: e["lead"].as_bool().unwrap_or(was.lead),
                prompt: text("instructions", &was.prompt),
            }
            .checked()
            .map_err(at)?;
            if changes.is_none() && employee.duty.is_empty() {
                return Err(at(lang.pick("没有职责", "It has no duty").into()));
            }
            if changes.is_some() && employee == was {
                return Err(at(lang
                    .pick("和现在一模一样，没有要改的", "It is the same as now: nothing to change")
                    .into()));
            }
            let reason = e["reason"].as_str().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string);
            employees.push(ProposedEmployee { employee, changes: changes.map(str::to_string), reason });
        }
        let names = |changes: bool| {
            employees
                .iter()
                .filter(|e| e.changes.is_some() == changes)
                .map(|e| e.employee.name.as_str())
                .collect::<Vec<_>>()
        };
        let (new, changed) = (names(false), names(true));
        let mut parts = vec![];
        if !new.is_empty() {
            parts.push(tr!(lang, "新建 {} 位（{}）", "{} new ({})", new.len(), new.join(lang.list_sep())));
        }
        if !changed.is_empty() {
            parts.push(tr!(
                lang,
                "修改 {} 位（{}）",
                "changes to {} ({})",
                changed.len(),
                changed.join(lang.list_sep())
            ));
        }
        let what = parts.join(lang.list_sep());
        let e = ev(EventKind::EmployeesProposed, Actor::Lead, format!("提议了数字员工：{what}"))
            .data(json!({ "employees": employees }));
        self.sessions.emit_kept(run, e).ok_or_else(|| tr!(lang, "没能记下这一批", "Could not record them"))?;
        Ok(tr!(
            lang,
            "已交给用户：{what}。用户在对话里逐个看过、勾选后才会保存；再交一批会替换这一批。",
            "Handed to the person: {what}. Nothing is saved until the person reads them in the chat and ticks the ones they want; another proposal replaces this one."
        ))
    }

    /// `list_employees`: the saved digital employees, for a chat that changes some of them; with
    /// `ids`, only those, with their instructions.
    pub(crate) fn list_employees(&self, run: &Solo, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub.lang;
        let saved = self.k.db.list::<Employee>().map_err(|e| e.to_string())?;
        let one = |employee: &Employee, full: bool| {
            let mut v = json!({
                "id": employee.id, "name": employee.name, "duty": employee.duty, "group": employee.group, "color": employee.color, "initials": employee.initials, "lead": employee.lead,
            });
            if full {
                v["instructions"] = json!(employee.prompt);
            }
            v
        };
        let out: Vec<Value> = match args["ids"].as_array() {
            None => saved.iter().map(|employee| one(employee, false)).collect(),
            Some(ids) => {
                ids.iter()
                    .map(|id| {
                        let id = id.as_str().unwrap_or("");
                        saved.iter().find(|employee| employee.id == id).map(|employee| one(employee, true)).ok_or_else(
                            || tr!(lang, "没有 id 为 {id} 的数字员工", "No digital employee has the id {id}"),
                        )
                    })
                    .collect::<std::result::Result<_, _>>()?
            }
        };
        serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
    }

    /// The chat's open proposal, if any (`Proposal`).
    pub fn open_proposal(&self, run_id: &str) -> Result<Option<Proposal>> {
        let Some(asked) = self.k.db.latest_event(run_id, EventKind::EmployeesProposed)? else { return Ok(None) };
        let settled =
            [EventKind::EmployeesCreated, EventKind::EmployeesDeclined].into_iter().try_fold(false, |done, kind| {
                Ok::<_, anyhow::Error>(
                    done || self
                        .k
                        .db
                        .events_of(run_id, kind, asked.seq)?
                        .iter()
                        .any(|e| e.data.as_ref().is_some_and(|d| d["proposal"] == asked.seq)),
                )
            })?;
        if settled {
            return Ok(None);
        }
        let employees: Vec<ProposedEmployee> =
            asked.data.as_ref().and_then(|d| serde_json::from_value(d["employees"].clone()).ok()).unwrap_or_default();
        let saved = self.k.db.list::<Employee>()?;
        let employees = employees
            .into_iter()
            .enumerate()
            .map(|(i, ProposedEmployee { employee, changes, reason })| {
                let (existing, change) = match changes {
                    None => {
                        (saved.iter().find(|known| known.name == employee.name).map(|known| known.id.clone()), None)
                    }
                    Some(id) => {
                        let was = saved.iter().find(|known| known.id == id).map(as_proposed);
                        let fields = was.as_ref().map(|w| EmployeeField::changed(w, &employee)).unwrap_or_default();
                        (None, Some(EmployeeChange { id, was, fields }))
                    }
                };
                NumberedEmployee { n: (i + 1).to_string(), employee, existing, change, reason }
            })
            .collect();
        Ok(Some(Proposal { proposal: asked.seq, employees }))
    }

    /// The person saves the employees `picks` (their numbers) of the chat's open proposal
    /// `proposal`, and the chat records it: the new ones are created on `agent`,
    /// the changes are made to the saved employees they name, which keep their agent, model and
    /// options. `edits` are the person's changes to some of them, by number, checked as the
    /// proposal itself was: one that does not pass, or a change to an employee deleted since,
    /// saves nobody.
    pub fn create_proposed(
        &self,
        run_id: &str,
        proposal: i64,
        picks: &[String],
        edits: &HashMap<String, EmployeeFile>,
        agent: &str,
    ) -> Result<Vec<Employee>> {
        if picks.is_empty() {
            bail!("没有勾选要保存的数字员工；一个也不要时选「不用了」");
        }
        let _one = self.settling.0.take();
        let mut open = self.still_open(run_id, proposal)?.employees;
        // Every change is checked, also one to someone left unticked: one that does not pass
        // saves nobody.
        let mut changed = HashMap::new();
        for (n, edit) in edits {
            if !open.iter().any(|numbered| &numbered.n == n) {
                bail!("这一批里没有第 {n} 位");
            }
            let employee = EmployeeFile { id: String::new(), ..edit.clone() }
                .checked()
                .map_err(|why| anyhow!("第 {n} 位：{why}"))?;
            changed.insert(n.as_str(), employee);
        }
        let mut edited = vec![];
        let (mut new, mut updates) = (vec![], vec![]);
        // Each one saved is the person's saving of this chat's proposal, with the chat's reason.
        let edit = |reason: Option<String>| Edit {
            by: Editor::Proposal { chat: run_id.to_string() },
            reason: reason.unwrap_or_default(),
        };
        for n in picks {
            let at =
                open.iter().position(|numbered| &numbered.n == n).ok_or_else(|| anyhow!("这一批里没有第 {n} 位"))?;
            let NumberedEmployee { employee: proposed, change, reason, .. } = open.swap_remove(at);
            let employee = match changed.remove(n.as_str()) {
                Some(employee) if employee != proposed => {
                    edited.push(n.clone());
                    employee
                }
                _ => proposed,
            };
            match change {
                None => new.push((employee, edit(reason))),
                Some(EmployeeChange { id, .. }) => {
                    let saved = self
                        .k
                        .db
                        .get::<Employee>(&id)?
                        .ok_or_else(|| anyhow!("第 {n} 位要修改的数字员工已经删除了"))?;
                    if employee.lead {
                        self.library.check_lead_runtime(&employee.name, &saved.agent)?;
                    }
                    let changed = self.library.changed_employee(&saved, employee)?;
                    updates.push(Saving { employee: changed, before: Some(saved), edit: edit(reason) });
                }
            }
        }
        // Everything is checked before anything is written, and written together with the record
        // that the proposal was acted on: a failure leaves nobody saved and the proposal open, so
        // saving it again does not make anyone twice.
        let (files, edits): (Vec<EmployeeFile>, Vec<Edit>) = new.into_iter().unzip();
        let made = self.library.new_employees(files, agent)?;
        let made: Vec<Saving> =
            made.into_iter().zip(edits).map(|(employee, edit)| Saving { employee, before: None, edit }).collect();
        let saving: Vec<Saving> = made.into_iter().chain(updates).collect();
        let saved = self.library.put_employees(&saving)?;
        let (made, updated): (Vec<Employee>, Vec<Employee>) = {
            let (m, u): (Vec<&Saving>, Vec<&Saving>) = saving.iter().partition(|s| s.before.is_none());
            (m.into_iter().map(|s| s.employee.clone()).collect(), u.into_iter().map(|s| s.employee.clone()).collect())
        };
        let list = |employees: &[Employee]| {
            employees.iter().map(|employee| employee.name.as_str()).collect::<Vec<_>>().join("、")
        };
        let mut what = vec![];
        if !made.is_empty() {
            what.push(format!("创建了 {} 位数字员工：{}", made.len(), list(&made)));
        }
        if !updated.is_empty() {
            what.push(format!("修改了 {} 位数字员工：{}", updated.len(), list(&updated)));
        }
        let ids = |employees: &[Employee]| {
            employees.iter().map(|employee| json!({ "id": employee.id, "name": employee.name })).collect::<Vec<_>>()
        };
        let e = ev(EventKind::EmployeesCreated, Actor::User, what.join("；"))
            .data(json!({ "proposal": proposal, "employees": ids(&made), "updated": ids(&updated), "edited": edited }));
        if let Err(err) = self.sessions.note(&self.solos, run_id, e) {
            self.library.take_back_employees(&saved);
            return Err(err);
        }
        Ok(made.into_iter().chain(updated).collect())
    }

    /// The person saves none of the chat's open proposal `proposal`.
    pub fn decline_proposed(&self, run_id: &str, proposal: i64) -> Result<()> {
        let _one = self.settling.0.take();
        self.still_open(run_id, proposal)?;
        self.sessions.note(
            &self.solos,
            run_id,
            ev(EventKind::EmployeesDeclined, Actor::User, "不要这一批数字员工").data(json!({ "proposal": proposal })),
        )?;
        Ok(())
    }

    /// The chat's open proposal, when it is `proposal`: one already acted on, or replaced by a
    /// newer one, is not acted on again.
    fn still_open(&self, run_id: &str, proposal: i64) -> Result<Proposal> {
        self.open_proposal(run_id)?
            .filter(|p| p.proposal == proposal)
            .ok_or_else(|| anyhow!("这一批数字员工已经处理过，或者被新的一批替换了"))
    }
}

wire_enum! {
    /// A tool a chat has, for what its digital employee may do (`Toolset::Proposer`).
    pub(crate) enum ChatTool {
        ListEmployees = "list_employees",
        ProposeEmployees = "propose_employees",
    }
}

impl ChatTool {
    /// What the `janus` server's `instructions` say of these tools, one line each.
    pub(crate) const LINES: &[(&str, &str)] = &[
        (
            "list_employees：看用户已有的数字员工，修改之前先看。",
            "list_employees: see the person's digital employees, before changing any.",
        ),
        (
            "propose_employees：把你为用户设计的一批数字员工（新的人，或对已有的人的修改）交给用户，由用户挑选后保存。",
            "propose_employees: hand the person a set of digital employees you designed (new ones, or changes to ones they have); they pick which to save.",
        ),
    ];

    /// What `tools/list` says about the tool, in `lang`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#chat_tools
    pub(crate) fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let mut d = match self {
            ChatTool::ListEmployees => json!({
                "description": t(
                    "列出用户已有的数字员工：每位的 id、名字、职责、分组、颜色、头像字、能不能当负责人。给了 ids 时只列这几位，并附上指令全文。要修改已有的人之前先用它看看。",
                    "List the person's digital employees: each one's id, name, duty, group, avatar color and initials, and whether it may lead. With ids, only those, with their full instructions. Use it before changing anyone."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "ids": { "type": "array", "items": { "type": "string" }, "description": t("要看指令全文的数字员工的 id。", "The ids of the digital employees whose instructions to read.") }
                } },
                "annotations": read_hints()
            }),
            ChatTool::ProposeEmployees => json!({
                "description": t(
                    "把你为用户设计的一批数字员工交给用户：新的人，或对已有的人的修改（写上它的 id，只写要改的项，没写的保持原样）。用户在对话里逐个看过、勾选后才保存：新的人由用户选好 Agent 后创建，修改不动它的 Agent、模型和权限。这一批没处理之前再调用，新的一批替换它。",
                    "Hand the person a set of digital employees you designed: new ones, or changes to ones they have (give its id and only what changes; the rest stays as it is). Nothing is saved until the person reads them in the chat and ticks the ones they want: new ones are created on the agent the person picks, and a change leaves the employee's agent, model and permissions alone. Calling again before they act replaces this set."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "employees": { "type": "array", "items": { "type": "object", "properties": {
                        "id": s("要修改的数字员工的 id（list_employees 列出的）。新的人不写。", "The id of the digital employee to change (as list_employees gives it). Leave out for a new one."),
                        "name": s("名字。新的人必填。", "Name. Required for a new one."),
                        "duty": s("一句话写什么样的子任务交给它：负责人只凭名字和这句话派活。新的人必填。", "One sentence on which subtasks go to it: a lead assigns work by name and this alone. Required for a new one."),
                        "group": s("分组名，同一支团队用同一个。", "Group name, the same for one team."),
                        "color": s("头像颜色，# 加 6 位十六进制，每人不同。", "Avatar color, # and 6 hex digits, different for each."),
                        "initials": s("头像上的一两个字。", "One or two characters on the avatar."),
                        "lead": { "type": "boolean", "description": t("能不能当负责人。", "Whether it may lead a team.") },
                        "instructions": s("指令全文：用第二人称写给它，怎样做事、做到什么程度算完、怎样核对、什么时候停下来问人。新的人必填；修改时写改好后的全文。", "Its full instructions, addressed to it: how it works, when it is done, how it checks its work, when it stops to ask. Required for a new one; for a change, the whole text as changed."),
                        "reason": s("一句话写为什么这样设计或这样改。保存后记进这位数字员工的历史版本。", "One sentence on why you designed it or changed it this way. Once saved, it is kept in the employee's history.")
                    } } }
                }, "required": ["employees"] },
                "annotations": act_hints()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}
