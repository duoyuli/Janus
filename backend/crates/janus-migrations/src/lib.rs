//! Data upgrades. Everything Janus keeps in `janus.db` has a data version (`PRAGMA user_version`).
//! A release that changes what is stored (a table, a field of a setup object or of a run's
//! snapshot, the default roles) adds one `Migration` to the end of `MIGRATIONS`; the service runs
//! the missing ones when it opens the database, after copying it to `backups/`. Readers only ever
//! see the latest shape, so no code keeps reading old shapes. The events of a run are history: a
//! migration adds none and takes none that says something happened. It renames in them (where a file
//! now is, `layout::Relocation`, version 77; a kind, field or value, 53, 77), and when what an event
//! records is something else today it says the same in today's words (140: a verification is a
//! critique, a result is one text, an acceptance is a merge asked for).

use anyhow::{Context, Result, bail};
use janus_base::layout::Layout;
use janus_base::paths::Written;
use janus_model::employee::seeds::EmployeeSeed;
pub use relocate::{adopt_db, current_db};
use rusqlite::{Connection, Transaction, params};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// One data version: what changed and how existing data gets there.
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub steps: &'static [Step],
}

/// A change to stored data. Field steps edit JSON objects in place and leave rows they do not
/// apply to alone, so running one twice changes nothing.
pub enum Step {
    /// Schema changes: new tables, columns, indexes.
    Sql(&'static str),
    /// A new field, with the value existing objects take.
    Add {
        at: Target,
        field: &'static str,
        default: fn() -> Value,
    },
    Drop {
        at: Target,
        field: &'static str,
    },
    /// Anything else (a default computed from other fields, a type change); returns how many
    /// objects it changed.
    Custom(fn(&Transaction) -> Result<usize>),
    /// A change that also reaches files in Janus home (credentials, a move of folders). It gets
    /// the home as that data version laid it out; the dry run passes none and changes no file. Files
    /// do not roll back with the transaction: change them last, and so that running the step again is
    /// safe.
    Home(fn(&Transaction, Option<&Path>) -> Result<usize>),
    /// A change that writes today's default digital employees (an older version giving a default
    /// today's text, `steps::employees::seed_once_named`), and may also reach files in Janus home
    /// as `Home` does: it gets both (`Given`).
    Defaults(fn(&Transaction, &Given) -> Result<usize>),
    /// A change only data already there needs, which a new database must not get: keeping what a
    /// setting's old default did for those who never set it, when the default changes.
    Existing(fn(&Transaction) -> Result<usize>),
    /// Nothing any more: what the version did was undone whole by the later version named here,
    /// and nothing in between read it. The version keeps its number and name.
    UndoneBy(u32),
}

/// What a step is given besides its transaction: the home it may move files in, as that data
/// version laid it out (none for the dry run and a database in memory, which change no file),
/// today's default digital employees, and whether the database is a new one. The service passes the defaults built into it
/// (`janus_assets::EMPLOYEE_FILES`): the data upgrades do not build them in, so a change to one
/// rebuilds the service, not the migrations.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub home: Option<&'a Path>,
    pub defaults: &'a [EmployeeSeed],
    pub fresh: bool,
}

/// Where a field step applies.
#[derive(Clone, Copy)]
pub enum Target {
    /// Setup objects of one kind in `configs`, by the kind's name as it was stored when the
    /// migration was written (`role`, `assistant`, ...): a migration is history, and a kind may be
    /// renamed by a later one.
    Config(&'static str),
    /// Each member in a run's snapshot, read back when a run resumes: `runs.config.team` for the
    /// migrations that edit members, all written before data version 81 named the list `members`.
    /// A new migration does not use it: it edits `snapshot.members` of `runs` and `solos` itself.
    RunMember,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "数字员工去掉「定位」，Run 快照的成员去掉定位和模型标签",
        steps: &[
            Step::Drop { at: Target::Config("role"), field: "role" },
            Step::Drop { at: Target::RunMember, field: "role" },
            Step::Drop { at: Target::RunMember, field: "model_label" },
        ],
    },
    Migration {
        version: 2,
        name: "默认数字员工记录来源，之后可以更新没改过的职责和指令",
        steps: &[Step::Defaults(steps::employees::record_seed_origins)],
    },
    Migration {
        version: 3,
        name: "操作的 commandId 记录执行状态，服务重启时还在执行的标为中断",
        // Commands recorded before this version are ones whose action finished (a failed one
        // released its id); one a crash left behind could not be told apart and counts as done.
        steps: &[Step::Sql(steps::runs::COMMANDS_KEEP_STATE)],
    },
    Migration {
        version: 4,
        name: "去掉 Run 租约：一个 Janus home 只有一个服务，由目录锁保证",
        steps: &[Step::Sql(steps::runs::NO_LEASES)],
    },
    Migration {
        version: 5,
        name: "资源记录给谁用：Skill 给所有数字员工，MCP 只给选中它的数字员工",
        steps: &[Step::UndoneBy(11)],
    },
    Migration { version: 6, name: "新增默认的通用数字员工", steps: &[Step::UndoneBy(28)] },
    Migration {
        version: 7,
        name: "去掉预设的 Agent 类型：DeepSeek、MiniMax、GLM over Claude Code 改为用 API Key 登录的 Claude Code，原来的变量写进它自己的环境变量",
        steps: &[Step::Custom(steps::agents::drop_preset_kinds)],
    },
    Migration {
        version: 8,
        name: "命令启动的 MCP 服务器记录 MCP 路由怎样运行它：默认同一个任务共用一个进程",
        steps: &[Step::UndoneBy(29)],
    },
    Migration {
        version: 9,
        name: "去掉「自定义命令」的 Agent：删除这类 Agent，绑定它的数字员工改为没有绑定 Agent，旧 Run 里用它的成员记为 Claude Code（只能查看，不能继续）",
        steps: &[Step::Custom(steps::agents::drop_custom_agents)],
    },
    Migration {
        version: 10,
        name: "worktree 中的 Run 记录验收时合并回哪个分支：旧 Run 取升级时工作目录检出、并且包含 Run 起点的分支",
        steps: &[Step::Custom(steps::runs::record_source_branch)],
    },
    Migration {
        version: 11,
        name: "资源库的每项资源都给所有数字员工：资源和 Run 快照中的资源去掉「给谁用」，数字员工去掉选中的资源",
        steps: &[
            Step::Custom(steps::library::drop_reach),
            Step::Drop { at: Target::Config("role"), field: "resources" },
        ],
    },
    Migration {
        version: 12,
        name: "Run 记录是目标还是和一名数字员工的对话：已有的 Run 都是目标",
        steps: &[Step::Sql(steps::runs::RUNS_HAVE_A_KIND)],
    },
    Migration {
        version: 13,
        name: "Claude 的自定义 API 改用环境变量：单独保存的 API Key 成为 ANTHROPIC_API_KEY，私有变量移出数据库",
        steps: &[Step::Home(steps::agents::migrate_claude_env)],
    },
    Migration {
        version: 14,
        name: "Janus home 按类别整理：data、work、cache、tmp、logs，任务和对话分开存放",
        steps: &[Step::Home(relocate::move_to_categories)],
    },
    Migration {
        version: 15,
        name: "新增默认的数字员工「老友」",
        steps: &[Step::Defaults(steps::employees::add_old_friend)],
    },
    Migration {
        version: 16,
        name: "数字员工可以有自己的头像：已有的数字员工没有头像，显示文字",
        steps: &[Step::Add { at: Target::Config("role"), field: "avatar", default: || serde_json::json!("") }],
    },
    Migration {
        version: 17,
        name: "默认数字员工的 id 改为它的职能：pmo、marketing、developer、qa、friend",
        steps: &[Step::Home(steps::employees::rename_default_roles)],
    },
    Migration {
        version: 18,
        name: "去掉任务的时间和费用上限：等你追加预算的任务改为已中断，快照去掉费用上限",
        steps: &[Step::Sql(steps::runs::NO_TIME_OR_COST_LIMITS)],
    },
    Migration {
        version: 19,
        name: "工作区 Loop：Run 记录是谁派出的（用户或哪个 Loop）、派发的 key 和来源链接，同一工作区的 key 不重复",
        // Every run so far was the person's own.
        steps: &[Step::Custom(steps::runs::add_run_origin)],
    },
    Migration {
        version: 20,
        name: "值班的节奏改为时间表（cron）：固定间隔换成对应的 cron，自己决定换成每 30 分钟，只手动换成不按时间",
        steps: &[Step::Custom(steps::settings::rhythm_to_schedule)],
    },
    Migration {
        version: 21,
        name: "本机环境改为默认镜像用户目录、只挡列出的路径：去掉原来逐项共享的记录",
        steps: &[Step::Custom(steps::settings::drop_host_links)],
    },
    Migration {
        version: 22,
        name: "工作区的团队记忆：Agent 在 Run 里记下、之后的 Run 读到的笔记，记着是谁在哪个 Run 里写的",
        steps: &[Step::Sql(steps::memories::MEMORIES_TABLE)],
    },
    Migration {
        version: 23,
        name: "Run 快照的成员按它的意思命名字段：Agent 连接是 connection（原来叫 runtime），连接的名字是 connection_name，Codex 或 Claude Code 是 runtime（原来叫 kind）",
        steps: &[Step::Custom(steps::runs::rename_member_connection)],
    },
    Migration {
        version: 24,
        name: "Run 快照记下会话用的语言（lang），以前的 Run 记为中文",
        steps: &[Step::Custom(steps::runs::add_run_lang)],
    },
    Migration {
        version: 25,
        name: "数字员工分组：默认数字员工归入各自的组（产品上线、通用、对话），其余不分组",
        steps: &[Step::Defaults(steps::employees::add_role_groups)],
    },
    Migration {
        version: 26,
        name: "默认数字员工加上招聘顾问：在对话里为你设计一组数字员工，写成可以导入的文件",
        steps: &[Step::Defaults(steps::employees::add_recruiter)],
    },
    Migration {
        version: 27,
        name: "数字员工多一个「可以在对话里提议数字员工」（hires）：只有招聘顾问打开，Run 快照的成员记下它",
        steps: &[
            Step::Add { at: Target::Config("role"), field: "hires", default: || serde_json::json!(false) },
            Step::Custom(steps::employees::recruiter_hires),
            Step::Add { at: Target::RunMember, field: "hires", default: || serde_json::json!(false) },
        ],
    },
    Migration {
        version: 28,
        name: "默认数字员工只留两个组：「产品上线」改名「产品研发」，去掉通用数字员工和「通用」组（工作区在用或改过的留给用户）",
        steps: &[Step::Home(steps::employees::retire_generalist)],
    },
    Migration {
        version: 29,
        name: "MCP 路由一个任务只运行每个服务器一次：命令启动的服务器去掉「每个会话单独运行」（process）",
        steps: &[Step::Custom(steps::library::drop_mcp_process)],
    },
    Migration {
        version: 30,
        name: "Run 的 loop_id 只表示派出它的值班：值班自己的会话 Run 不再记 loop_id，由值班的 run 找到",
        steps: &[Step::Sql(steps::runs::LOOP_SESSIONS_ARE_NOT_DISPATCHED)],
    },
    Migration {
        version: 31,
        name: "收件箱的「稍后」和「忽略」记在服务端（inbox_marks），每个客户端看到同一个收件箱",
        steps: &[Step::Sql(steps::runs::INBOX_MARKS)],
    },
    Migration {
        version: 32,
        name: "默认数字员工按中国企业家命名：产品研发组的 5 位换成新名字和拼音 id，没改过名字的跟着换",
        steps: &[Step::Defaults(steps::employees::name_default_roles_after_people)],
    },
    Migration {
        version: 33,
        name: "默认的质量工程师改名雷军：id 换成 lei-jun，名字还是张瑞敏的跟着换",
        steps: &[Step::Defaults(steps::employees::rename_people)],
    },
    Migration {
        version: 34,
        name: "团队记忆：笔记记下依据的文件和写的时候读没读过外部内容，改写和整理删掉的旧版本留在修订历史里（memory_revisions）",
        steps: &[Step::Custom(steps::memories::add_note_history)],
    },
    Migration {
        version: 35,
        name: "Run 表加索引：列表按类型和创建时间读，排队名次按状态和创建时间数，不再每次扫整张表",
        steps: &[Step::Sql(steps::runs::RUN_INDEXES)],
    },
    Migration {
        version: 36,
        name: "个人助理：信息源收集的条目、它对用户的记忆、整理文件夹的方案、待办、对话和简报、它做过的事",
        steps: &[Step::Sql(steps::steward::ASSISTANT_TABLES)],
    },
    Migration {
        version: 37,
        name: "助理可以改名字：设置加 name，已有的为空（叫 Janus）",
        steps: &[Step::Sql(steps::steward::ASSISTANT_NAME)],
    },
    Migration {
        version: 38,
        name: "值班的时间表不再各存时区，都按 Janus 的时区（通用设置里选，默认跟随系统）到点",
        steps: &[Step::Sql(steps::settings::LOOPS_KEEP_NO_TIME_ZONE)],
    },
    Migration {
        version: 39,
        name: "助理写的每份简报在「它做过的事」里各记一行，删掉简报后这一行还在，当天也不再重写",
        steps: &[Step::Sql(steps::steward::BRIEFS_LOGGED)],
    },
    Migration {
        version: 40,
        name: "助理可以每隔几小时整理一次新内容：设置加 organizeEvery，已有的为 0（只在写简报时整理）",
        steps: &[Step::Add {
            at: Target::Config("assistant"),
            field: "organizeEvery",
            default: || serde_json::json!(0),
        }],
    },
    Migration {
        version: 41,
        name: "整理间隔改按分钟存（organizeMinutes），可选 5 分钟到每天：0（只在写简报时）成为每天，几小时换成分钟，12 小时不再可选，成为 8 小时",
        steps: &[Step::Sql(steps::steward::ORGANIZE_IN_MINUTES)],
    },
    Migration {
        version: 42,
        name: "助理的 Agent 会话也读 Janus 自己的对话和团队里用户说的话：信息源加 janus，已有的会话信息源两个都读，其他种类为空",
        steps: &[Step::Sql(steps::steward::SESSIONS_READ_JANUS)],
    },
    Migration {
        version: 43,
        name: "助理的系统通知每分钟读一次：读到的每个版本存成证据，记下读到了哪里和看到的缺口；读哪些应用改成每个应用一档，原来勾上的都是「只收集」；以前收进来的 Janus 自己的通知删掉",
        steps: &[Step::Sql(steps::steward::NOTICE_EVIDENCE)],
    },
    Migration {
        version: 44,
        name: "助理接微信：对话的消息记来源（已有的都是应用里的），新增微信的连接、收过的微信消息和每条微信消息的回答发回去没有",
        steps: &[Step::Custom(steps::steward::messages_say_where), Step::Sql(steps::steward::WEIXIN_TABLES)],
    },
    Migration {
        version: 45,
        name: "助理会主动判断：应用可以设成「主动判断」，新通知成为事件，空闲时一批批判断，要告诉你的写进对话，安静时段和没处理成的列进「留下的事」；设置加主动提醒开关（开）和安静时段（22:00–08:00）",
        steps: &[
            Step::Sql(steps::steward::JUDGING_TABLES),
            Step::Add { at: Target::Config("assistant"), field: "proactive", default: || serde_json::json!(true) },
            Step::Add { at: Target::Config("assistant"), field: "quietFrom", default: || serde_json::json!("22:00") },
            Step::Add { at: Target::Config("assistant"), field: "quietTo", default: || serde_json::json!("08:00") },
            // A key saved before carries no version: the empty one.
            Step::Add { at: Target::Config("assistant"), field: "keyVersion", default: || serde_json::json!("") },
        ],
    },
    Migration {
        version: 46,
        name: "系统通知去掉「主动判断（安静时段也）」这一档：设成它的应用改成「主动判断」，入档时刻不变，安静时段来的事都先留着",
        steps: &[Step::Sql(steps::steward::NO_JUDGE_ALWAYS)],
    },
    Migration {
        version: 47,
        name: "助理能看图片：对话的消息记下带了哪些图片（已有的都没有）",
        steps: &[Step::Custom(steps::steward::messages_say_their_pictures)],
    },
    Migration {
        version: 48,
        name: "每日简报可以同时发到微信：设置加上要不要发（已有的不发），记下每份简报发到微信没有",
        steps: &[
            Step::Sql(steps::steward::WEIXIN_BRIEFS),
            Step::Add { at: Target::Config("assistant"), field: "briefWeixin", default: || serde_json::json!(false) },
        ],
    },
    Migration {
        version: 49,
        name: "助理能把事交给团队：设置加上每个工作区让不让它派（已有的都不让），记下它起草和派出的任务、团队那边的动态",
        steps: &[
            Step::Sql(steps::steward::DELEGATION_TABLES),
            Step::Add { at: Target::Config("assistant"), field: "teams", default: || serde_json::json!({}) },
        ],
    },
    Migration {
        version: 50,
        name: "对话可以直接和 Agent 聊、在用户的项目文件夹里做：对话的快照记下和谁、在哪（已有的都是和数字员工、在自己的目录里）",
        steps: &[Step::Sql(steps::runs::CHATS_SAY_WITH_WHOM_AND_WHERE)],
    },
    Migration {
        version: 51,
        name: "Pi 的 API Key 改为和 Codex 一样的自定义 API（接口格式、Base URL、API Key、默认模型）：环境变量里只有 DeepSeek、Anthropic 或 OpenAI 一个 Key 的换成对应的地址和格式，其余的变量留在环境变量里、等用户补上 Base URL",
        steps: &[Step::Home(steps::agents::pi_custom_api)],
    },
    Migration {
        version: 52,
        name: "助理对你的了解改成 Wiki（文件在 Janus home 的 data/assistant/wiki，Git 记历史）：「关于我」的记忆和它的记录删掉；待办改成跟进，可以记下是哪个团队的事、派出去的任务；新增 Wiki 引用的证据和给你写的内容提的建议",
        steps: &[Step::Sql(steps::steward::WIKI_TABLES), Step::Custom(steps::steward::todos_become_follow_ups)],
    },
    Migration {
        version: 53,
        name: "个人助理改名「管家」（Steward）：assistant_* 表和索引、设置和信息源的种类、它派出的任务和事件、Janus home 里的 assistant 目录都换成 steward；sidecar 下次唤醒时重新安装",
        steps: &[
            Step::Custom(steps::steward::assistant_becomes_steward),
            Step::Home(steps::steward::assistant_files_become_steward),
        ],
    },
    Migration {
        version: 54,
        name: "管家的 Wiki 按种类分文件夹：人、组织、项目、主题的页移进各自的文件夹（「我」和没写种类的页留在最上层），去掉页里的 kind 一行，写索引 index.md；新增一张表，记下管家改过、你还没看的页",
        steps: &[Step::Home(steps::steward::wiki_into_folders)],
    },
    Migration {
        version: 55,
        name: "整理间隔只留 15 分钟、30 分钟、1 小时、2 小时、4 小时：原来的间隔换成最接近的一档（每天、8 小时成为 4 小时，5 分钟、10 分钟成为 15 分钟）",
        steps: &[Step::Sql(steps::steward::ORGANIZE_TIERS)],
    },
    Migration {
        version: 56,
        name: "管家给你写的内容提的建议按页的路径记（同名的两页分得开）；每份简报记下当时收进了多少条，删掉每次收集的记录；记下整理读到了哪里（Wiki 已经写过的，从升级时接着读）；整理文件夹的记录记下当时的文件夹",
        steps: &[
            Step::Home(steps::steward::suggestions_name_pages_by_path),
            Step::Custom(steps::steward::briefs_keep_what_came_in),
            Step::Sql(steps::steward::ORGANIZED_FROM_THE_UPGRADE),
            Step::Sql(steps::steward::APPLIED_KEEP_THEIR_FOLDER),
        ],
    },
    Migration {
        version: 57,
        name: "管家不再整理文件夹：删掉整理方案（steward_proposals）和操作记录里提方案、按方案整理的行，文件夹信息源去掉「允许提整理方案」（organize），只读",
        steps: &[Step::Sql(steps::steward::NO_PROPOSALS)],
    },
    Migration {
        version: 58,
        name: "管家能改和关掉跟进：跟进记下管家关掉它的原因（closed_why），已有的为空（开着的，或你自己勾掉的）",
        steps: &[Step::Custom(steps::steward::follow_ups_keep_why_closed)],
    },
    Migration {
        version: 59,
        name: "管家能连 GitHub、Gmail、Notion 和你自己的远程 MCP：信息源记下连接器（已有的都没有），条目记下原文链接（已有的为空），回答记下查了哪些连接器（已有的为空），新增一张表记下连接器跳过的内容；设置加上「永远不读」（内置的都开着，没有自己加的）和「管家认得的你」（空）",
        steps: &[
            Step::Custom(steps::steward::items_keep_links_and_replies_what_they_looked_into),
            Step::Sql(steps::steward::SKIPPED_TABLE),
            Step::Add { at: Target::Config("steward_source"), field: "connector", default: || serde_json::Value::Null },
            Step::Add { at: Target::Config("steward"), field: "neverOff", default: || serde_json::json!([]) },
            Step::Add { at: Target::Config("steward"), field: "never", default: || serde_json::json!([]) },
            Step::Add { at: Target::Config("steward"), field: "me", default: || serde_json::json!([]) },
        ],
    },
    Migration {
        version: 60,
        name: "Gmail 改用邮箱和应用专用密码（IMAP）读，GitHub 改在浏览器里授权：已连的这两种换成新的登录方式，旧的令牌和 Google 客户端从登录文件删掉，要重新登录一次",
        steps: &[Step::Home(steps::steward::gmail_over_imap_and_github_in_the_browser)],
    },
    Migration {
        version: 61,
        name: "管家不读短信、通讯录和照片：以前从「信息」「通讯录」「照片」的通知收进来的条目删掉，证据的内容清空，系统通知信息源里这几个应用的档去掉",
        steps: &[Step::Custom(steps::steward::red_line_notifications_forgotten)],
    },
    Migration {
        version: 62,
        name: "管家的系统通知：数据版本 42 以行号为键收的条目，在升级时按通知中心的数据库改用现在的键（行号、送达时间和应用都对上的才改，条目的 id 不变）；对不上的留着，30 天后照常删掉",
        steps: &[Step::Custom(steps::steward::notices_kept_by_row_take_their_key)],
    },
    Migration {
        version: 63,
        name: "管家只写不读的列删掉：主动判断的决定不再存没打扰的原因、备注和告诉你的第几组，通知的证据不再存第一次读到的时间",
        steps: &[Step::Custom(steps::steward::write_only_columns_go)],
    },
    Migration {
        version: 64,
        name: "管家的简报时间和安静时段改存一天中的第几分钟（0 到 1439），不再存「HH:MM」文字；没有简报存空值",
        steps: &[Step::Custom(steps::steward::times_of_day_in_minutes)],
    },
    Migration {
        version: 65,
        name: "管家在密钥有版本之前存的模型密钥补上版本，写进密钥文件和设置；之后只认版本对上的密钥",
        steps: &[Step::Home(steps::steward::keys_saved_before_versions_get_one)],
    },
    Migration {
        version: 66,
        name: "管家的信息源只存用户起的名字：存成默认名（「Agent 会话」「系统通知」、文件夹自己的名字、连接的服务名）的清空，按界面语言显示",
        steps: &[Step::Custom(steps::steward::default_source_names_go)],
    },
    Migration {
        version: 67,
        name: "管家发到微信的东西放进一个发件箱：回答、简报和团队消息的发送结果从三处（回答表、简报表、团队消息的列）搬进 steward_weixin_outbox，每行写明是哪一种",
        steps: &[Step::Custom(steps::steward::weixin_outbox_in_one_table)],
    },
    Migration {
        version: 68,
        name: "Agent 的类型就是它的运行时：Agent 的记录去掉和 base 一样的 kind",
        steps: &[Step::Drop { at: Target::Config("connection"), field: "kind" }],
    },
    Migration {
        version: 69,
        name: "管家的操作记录按种类读成各自的结构：改名前以助理身份写进 Wiki 的行记成用户写的，种类已经没有、数据不是 JSON 或缺了该有的字段的行删掉",
        steps: &[Step::Custom(steps::steward::log_rows_fit_their_kind)],
    },
    Migration {
        version: 70,
        name: "管家发回微信的回答分出「写好了、还没发出」（sending）：已经写好回答、仍记为等回答（pending）的消息改记为它，重新启动后在 24 小时内补发，过了记为中途停了",
        steps: &[Step::Custom(steps::steward::weixin_answers_kept_are_sending)],
    },
    Migration {
        version: 71,
        name: "管家去掉「永远不读」：设置去掉内置规则的开关和自己加的规则，连接器跳过的内容里因它跳过的那些删掉",
        steps: &[
            Step::Drop { at: Target::Config("steward"), field: "neverOff" },
            Step::Drop { at: Target::Config("steward"), field: "never" },
            Step::Custom(steps::steward::skipped_never_read_go),
        ],
    },
    Migration {
        version: 72,
        name: "管家按你的允许整理文件夹：新增整理方案（steward_tidy_plans），文件夹信息源加「让管家整理」（tidy），已有的都是不整理（off）",
        steps: &[
            Step::Sql(steps::steward::TIDY_PLANS_TABLE),
            Step::Add { at: Target::Config("steward_source"), field: "tidy", default: || serde_json::json!("off") },
        ],
    },
    Migration {
        version: 73,
        name: "管家的 Wiki 能同步到你自己的 Git 仓库：设置加上仓库地址（wikiRemote），已有的都是没有连接（空值）",
        steps: &[Step::Add { at: Target::Config("steward"), field: "wikiRemote", default: || serde_json::Value::Null }],
    },
    Migration {
        version: 74,
        name: "管家的对话不再按天截断：新增对话的起点和摘要（steward_context），已有的对话从还在的最早一句开始，没有对话的从现在开始，都还没有摘要",
        steps: &[Step::Sql(steps::steward::CONVERSATION_TABLE)],
    },
    Migration {
        version: 75,
        name: "管家分前台和后台：去掉主动判断（判断用的表、告诉你和汇总的消息、主动和安静时段的设置），团队只能起草（直接派的改成先问我），通知应用只分收或不收，连接的账号由收集的 Agent 按「想收什么」去收（各自填上原来的默认说法，跳过的记录重新开始），条目加上收集时的摘要，跟进记下提醒过的截止时间",
        steps: &[
            Step::Sql(steps::steward::JUDGING_GOES),
            Step::Custom(steps::steward::columns_follow_the_roles),
            Step::Drop { at: Target::Config("steward"), field: "proactive" },
            Step::Drop { at: Target::Config("steward"), field: "quietFrom" },
            Step::Drop { at: Target::Config("steward"), field: "quietTo" },
            Step::Custom(steps::steward::teams_ask_first),
            Step::Custom(steps::steward::notification_apps_by_name),
            Step::Custom(steps::steward::connectors_say_what_they_want),
        ],
    },
    Migration {
        version: 76,
        name: "任务失败的记录分开存原因：已有的按它写下的文字补上原因（对话的会话结束、没能开始或失败），没存出错原因的从文字里取",
        steps: &[Step::Sql(steps::runs::RUN_FAILURES_HAVE_A_REASON)],
    },
    Migration {
        version: 77,
        name: "子任务每次尝试留下的报告和 diff 改叫「输出」（outputs），Artifacts 留给 Agent 发布的网页：artifacts 表改名 outputs，宣布它们的事件改为 output.created，每个 Run 的 artifacts/ 目录改名 outputs/，表和事件里记下的路径跟着改",
        steps: &[Step::Home(steps::runs::artifacts_become_outputs)],
    },
    Migration {
        version: 78,
        name: "协作者写到看板上的消息不再有「阻塞」：要等负责人决定的用提问，已有的阻塞改记为备注",
        steps: &[Step::Sql(steps::runs::BOARD_POSTS_HAVE_NO_BLOCKER)],
    },
    Migration {
        version: 79,
        name: "交付的每条证据把所属子任务写进单独的字段（task），不再写在文字前面：已有交付里「T1：…」开头的证据，把子任务移到字段里",
        steps: &[Step::Custom(steps::runs::delivery_evidence_names_its_task)],
    },
    Migration {
        version: 80,
        name: "每个完成的独立验证都在结论里记下判定（verdict），应用只读不再自己判断：以前没记的，按当时的规则补上（验收标准里有没达到的或检查少于标准时为「需要修改」，否则为「通过」）",
        steps: &[Step::Custom(steps::runs::verifications_record_their_verdict)],
    },
    Migration {
        version: 81,
        name: "Run 快照里的成员改叫 members，和词汇表、代码里的「成员」一致：已有 Run 的 config.team 改名 config.members",
        steps: &[Step::Custom(steps::runs::snapshot_members_are_members)],
    },
    Migration {
        version: 82,
        name: "工作区成员的分身数改叫 clones，和界面上的「分身」一致：工作区和 Run 快照里工作区成员的 slots 改名 clones",
        steps: &[Step::Custom(steps::teams::workspace_members_have_clones)],
    },
    Migration {
        version: 83,
        name: "管家读系统通知的游标表改叫 steward_notification_cursors，和信息源的名字 notifications（系统通知）一致：steward_notice_cursors 改名，行不变",
        steps: &[Step::Custom(steps::steward::notification_cursors_are_named_so)],
    },
    Migration {
        version: 84,
        name: "团队记忆的整理改叫 consolidation，和界面上的「整理」（Consolidate）、路由和事件一致：Run 的类型和宣布它的 run.created 里的 dream 改为 consolidation，收件箱里推迟或忽略过的整理条目跟着改键，Janus home 里 data、work、logs 下的 dreams/ 目录改名 consolidations/、会话日志 dream.log 改名 consolidation.log，这些 Run 记下的路径跟着改",
        steps: &[Step::Home(steps::runs::dreams_become_consolidations)],
    },
    Migration {
        version: 85,
        name: "工作区的共享资料改叫 sharedContext，和界面上的「共享资料」（Shared Context）一致，不再和管家的简报（brief）同名：工作区和 Run 快照里工作区的 brief 改名 sharedContext，负责人用 remember 建议写进共享资料的那一行（memory.saved 的 brief）改名 sharedContext，交付列出的这些建议（run.delivered 的 briefSuggestions）改名 sharedContextSuggestions",
        steps: &[Step::Custom(steps::teams::workspaces_have_shared_context)],
    },
    Migration {
        version: 86,
        name: "数字员工在代码和存储里改叫 employee，和界面上的「数字员工」（Digital Employee）一致：设置对象的种类 role 改为 employee，工作区和 Run 快照里工作区成员的 role 改名 employee，Run 快照成员的 role_id、role_prompt 改名 employee_id、employee_prompt，对话的 chat.with 的 role 改为 employee，对话提议数字员工的事件 roles.proposed、roles.created、roles.declined 改为 employees.*（roles.created 里的 roles 改名 employees），单成员 Run 的 run.created 里的 role 改名 employee，Janus home 里放头像的 data/roles/ 目录改名 data/employees/",
        steps: &[Step::Home(steps::employees::roles_become_employees)],
    },
    Migration {
        version: 87,
        name: "尝试记下的工作目录改叫 workdir，和词汇表的「工作目录」一致，把 workspace 让给团队：attempts 表的 workspace 列改名 workdir；attempt.started 和目标 Run 的 run.created 里描述工作目录的中文一行（workspace）删掉，它们能由同一事件的 path、worktree 和 baseRef 推出，界面按语言自己写",
        steps: &[Step::Custom(steps::runs::workdirs_are_workdirs)],
    },
    Migration {
        version: 88,
        name: "工作区在代码和存储里改叫 team，和界面上的「团队」（Team）一致：设置对象的种类 workspace 改为 team，值班的 workspace、Run 快照的 config.workspace（和按它去重的派发 key 索引）、团队记忆的笔记和历史版本的 workspace 列（和它们的索引）、管家起草的目标的 workspace 列、排队事件 run.queued 里的 workspace 都改名 team",
        steps: &[Step::Custom(steps::teams::workspaces_become_teams)],
    },
    Migration {
        version: 89,
        name: "Run 里的成员在代码和存储里改叫 member，把 agent 让给界面上的「Agent」：尝试表的 agent 列改名 member，事件表的 to_agent 列改名 to_member，成员会话的状态事件 agent.status 改为 member.status，orchestration.accepted 里各子任务的 agent、task.assigned、approval.requested 和 input.requested 里的 agent 改名 member，context.handoff 里的 fromAgent 改名 fromMember",
        steps: &[Step::Custom(steps::runs::agents_become_members)],
    },
    Migration {
        version: 90,
        name: "Agent 在代码和存储里改叫 agent，和界面上的「Agent」一致：设置对象的种类 connection 改为 agent，数字员工绑定的 connection 改名 agent，Run 快照成员的 connection、connection_name 改名 agent、agent_name",
        steps: &[Step::Custom(steps::agents::connections_become_agents)],
    },
    Migration {
        version: 91,
        name: "子任务在代码和存储里改叫 subtask，和界面上的「子任务」（Subtask）一致，把「任务」留给 Run：attempts、events、outputs、verifications 表的 task 列改名 subtask，子任务的事件 task.* 改为 subtask.*，orchestration.accepted、task.ready 和 run.recovered 里的 tasks 改名 subtasks，run.delivered 里风险、证据、验收记录和其中独立验证的 task 改名 subtask，负责人和协作者调用看板工具时记下的参数（tool.started、tool.completed 的 args）里的 task、tasks 改名 subtask、subtasks，orchestrate 每个子任务的 assignee 改名 member",
        steps: &[Step::Custom(steps::runs::tasks_become_subtasks)],
    },
    Migration {
        version: 92,
        name: "Agent 和运行组件在代码和存储里用界面上的词：Agent 的 base 改名 kind（Agent 类型）、bin 改名 commandPath（命令路径）、testStartedAt 改名 checkStartedAt，检查状态 untested、testing 改为 unchecked、checking，检查的「运行时」一步改叫「启动命令」；Run 快照成员的键改用驼峰并和团队成员同名（runtime、agent_name、employee_prompt、employee_id 改名 kind、agentName、employeePrompt、employee）；attempts 表的 runtime 列改名 agent，attempt.started 里的 runtime、path 改名 agentName、workdir；Janus home 的 cache/adapters/、logs/adapters/ 改名 cache/runtimes/、logs/runtimes/，各版本目录的 .janus-adapter.json 改名 .janus-runtime.json，Agent 的检查日志 test.log 改名 check.log",
        steps: &[
            Step::Custom(steps::agents::agents_use_the_screens_words),
            Step::Custom(steps::runs::members_and_attempts_name_their_agent),
            Step::Home(steps::agents::runtimes_and_checks_take_their_names),
        ],
    },
    Migration {
        version: 93,
        name: "管家的表、值和设置在代码和存储里改用界面上的名字：微信 weixin 改为 wechat（steward_weixin、steward_weixin_outbox、steward_weixin_seen 表和发件箱的索引，消息和派活记下的 via，设置 briefWeixin 改名 briefWechat，Janus home 里的 data/secrets/steward/weixin.json 改名 wechat.json）；派活 steward_delegations 表改名 steward_dispatches，操作记录里的 delegated 改为 dispatched、其中的 delegation 改名 dispatch；日志 steward_log 改名操作记录 steward_activity；团队的消息 steward_team_notes 改名 steward_team_messages；对话 steward_context 改名 steward_conversation；夜里的回看 reviewed 改为 revisited；采纳的建议 accepted 改为 adopted；Agent 会话信息源读的 Janus 团队 teams 改为 Janus 任务 runs，它收进的条目的键、标题和正文跟着改；派活、跟进和团队消息里指向 Run 的 run 列改名 run_id",
        steps: &[Step::Custom(steps::steward::names_follow_the_screens), Step::Home(steps::steward::wechat_token_file)],
    },
    Migration {
        version: 94,
        name: "Run 的事件、状态和其中的取值改用界面上的名字：用户验收的 risk.accepted 改为 run.accepted；成员说的话、思考和计划 agent.message、agent.thought、agent.plan 改为 member.*，和 member.status 一致；接管和交还的 control.taken、control.released 改为 session.taken_over、session.handed_back，记下的这两个操作 takeover、release 改为 takeOver、handBack；Run 的状态 planning 改为 starting（runs.status 和 run.recovered 的 phase）；member.status 的 waiting_approval 改为 waiting_for_approval；member.status 和 run.recovered 里存状态的 phase 改名 status；run.delivered 里 merge.state 的 inPlace 改为 in_place；session.prompt 里 Janus 注入的协作说明的 channel 从 system 改为 collaboration；负责人给每个子任务写的内容改叫 description：orchestration.accepted 各子任务的 desc、subtask.reopened 和 orchestration.rejected 的 submitted 里的 instructions、调用 orchestrate 和 retry 时记下的参数（tool.started、tool.completed 的 args）里的 instructions 都改名 description",
        steps: &[Step::Custom(steps::runs::events_follow_the_screens)],
    },
    Migration {
        version: 95,
        name: "Run 的记录、输出和目录按界面和词汇表命名：runs 表的 cwd 列改名 workdir（工作目录）、config 列改名 snapshot（快照，按团队去重的派发 key 索引跟着改），run.created 记下的 cwd 也改名 workdir，快照里的 lang 改名 language、tokenLimit 改名 tokenReference（Token 用量参考值）；子任务和整个任务的改动这两种输出 git_diff、run_diff 改为 subtask_changes、run_changes（输出表、output.created 和 run.delivered 的交付物里一起改）；Janus home 里 data、work、logs 下目标 Run 的 runs/ 目录改名 goals/，负责人继续对话的会话日志 lead-chat.log 改名 lead-conversation.log，记下的路径、worktree 在仓库里的登记和 Claude Code 的项目跟着改；config.toml 里的 run_token_budget 改名 run_token_reference",
        steps: &[Step::Home(steps::runs::run_records_named_as_shown)],
    },
    Migration {
        version: 96,
        name: "设置里的功能在存储里和界面上的名字一致：手机访问的开关（设置种类 lan_access）改为 phone_access；资源库的资源（设置种类 library_item）改为 resource；代码模式的开关（设置种类 mcp_router）改为 code_mode，它的 code 改名 enabled；数字员工的职责 desc 改名 duty、头像上的文字 init 改名 initials、「可以在对话里提议数字员工」hires 改名 proposeEmployees（默认数字员工记下的 seed.desc 跟着改），Run 快照成员的 desc、init、hires 改名 duty、initials、proposeEmployees，对话提议数字员工的 employees.proposed 和 propose_employees 调用的参数里每位的 desc、init 改名 duty、initials；团队记忆的写入事件 memory.saved 改为 memory.remembered，和工具 remember 以及 memory.recalled、memory.forgotten 对得上，已有 Run 事件里的类型跟着改",
        steps: &[
            Step::Custom(steps::settings::phone_access_is_named_so),
            Step::Custom(steps::library::resources_are_named_so),
            Step::Custom(steps::library::code_mode_is_named_so),
            Step::Custom(steps::employees::employee_fields_follow_the_screens),
            Step::Custom(steps::memories::saved_memories_are_remembered),
        ],
    },
    Migration {
        version: 97,
        name: "对话、值班的会话和整理团队记忆不再是 Run，而是 Solo（一名 Agent 单独做的事）：它们从 runs 表移到新的 solos 表（goal 列在那里叫 title），runs 表只留目标、去掉 kind 列；两者共用的事件表 events 加 owner 列（run 或 solo），写明每条事件属于谁，不再指向 runs 表，commands 表也不再指向它；值班设置里指向它的会话的 run 改名 solo",
        steps: &[Step::Custom(steps::runs::solos_leave_runs)],
    },
    Migration {
        version: 98,
        name: "Run 和 Solo 共用的记录按记录命名：事件表 events 和命令表 commands 指向所属 Run 或 Solo 的 run_id 列改名 record_id；团队记忆 memories 和它的历史版本 memory_revisions 记下写它的 Run 或整理（Solo）的 run_id 列也改名 record_id",
        steps: &[
            Step::Custom(steps::runs::logs_name_their_record),
            Step::Custom(steps::memories::memories_name_their_record),
        ],
    },
    Migration {
        version: 99,
        name: "管家能用资源库的 Skill 和 MCP 服务器：设置加上开关（library），已有的都是打开",
        steps: &[Step::UndoneBy(137)],
    },
    Migration {
        version: 100,
        name: "管家能运行命令：设置加上开关（shell），已有的都是打开",
        steps: &[Step::UndoneBy(137)],
    },
    Migration {
        version: 101,
        name: "管家按词找信息源条目时按相关程度排：新建全文索引 steward_items_terms（SQLite FTS5），存每个条目切好的词，空着建好，第一次搜索时补齐",
        steps: &[Step::Sql(
            "CREATE VIRTUAL TABLE IF NOT EXISTS steward_items_terms USING fts5(
               id UNINDEXED, seen UNINDEXED, title, summary, body,
               tokenize = \"unicode61 remove_diacritics 0 categories 'L* N* Co M*'\"
             )",
        )],
    },
    Migration {
        version: 102,
        name: "对话和团队的会话带上「关于你」（Wiki「我」页的偏好和做事的方式）：管家的设置和每个团队各加一个开关（aboutYou），已有的都是打开",
        steps: &[
            Step::Add { at: Target::Config("steward"), field: "aboutYou", default: || serde_json::json!(true) },
            Step::Add { at: Target::Config("team"), field: "aboutYou", default: || serde_json::json!(true) },
        ],
    },
    Migration {
        version: 103,
        name: "团队记忆写明从哪来（basis）：用户说的、核对过的、推断的；已有的记忆和它们的历史版本都算推断的",
        steps: &[Step::Custom(steps::memories::add_memory_basis)],
    },
    Migration {
        version: 104,
        name: "跟进有了状态（state）：开着、完成、撤销（不算跟进）、管家关掉、删除；删掉的不再从库里抹去，留着免得再记一次。done_at 改名 closed_at；已有的按原样算开着、管家关掉（有 closed_why）或完成",
        steps: &[Step::Custom(steps::steward::follow_ups_have_a_state)],
    },
    Migration {
        version: 105,
        name: "管家能把事转交给对话：派活 steward_dispatches 写明交给谁（target：团队 team 或对话 chat），对话的项目文件夹（project，空为对话自己的目录）、和哪名数字员工或哪个 Agent 对话（employee、agent），以及管家往对话里说过几次话（chat_sends），已有的都是交给团队；操作记录里起草、派出、转达、代答和停止（drafted、dispatched、relayed、answered、stopped）写明交给谁（to），已有的都是 team；Solo 记下是谁开的（origin：用户 user 或管家 steward），已有的都是用户",
        steps: &[Step::Custom(steps::steward::dispatches_go_to_chats)],
    },
    Migration {
        version: 106,
        name: "管家的回答记下 Janus 按用户说到的名字给它附了哪几页 Wiki（pages），回答下面写「参考了」；已有的回答都没有附页",
        steps: &[Step::Custom(steps::steward::replies_keep_the_pages_given)],
    },
    Migration {
        version: 107,
        name: "收件箱的标记二选一：推迟（snoozed，带回来的时间）或忽略（ignored），记在 state；每条标记写明属于哪个 Run（run）。已有的按 key 中 / 前面的部分记 run，既推迟又忽略的算忽略，两样都没有的删掉",
        steps: &[Step::Custom(steps::runs::inbox_marks_name_their_run)],
    },
    Migration {
        version: 108,
        name: "资源库的 Git 来源把自动更新失败的原因（updateError）和检查失败的原因（checkError）分开记，检查成功不再抹掉更新失败；已有的以「自动更新失败：」开头的检查错误挪到 updateError，其余的 updateError 为空",
        steps: &[Step::Custom(steps::library::sources_keep_update_errors)],
    },
    Migration {
        version: 109,
        name: "Agent 的会话选项都带上各模型的推理强度（effortByModel）；在检查会读它之前通过检查的 Agent 记为空，状态改为 outdated（照常可用，启动时在后台重新检查一次），不再按缺不缺这个键认旧数据",
        steps: &[Step::Custom(steps::agents::agents_read_each_models_effort)],
    },
    Migration {
        version: 110,
        name: "派发的 key 只在同一种来源（值班、管家）派给同一个团队的任务里唯一：唯一索引 runs_dispatch_key 加上 origin，值班的 key 和管家的不会互相占用",
        steps: &[Step::Sql(steps::runs::DISPATCH_KEYS_BY_ORIGIN)],
    },
    Migration {
        version: 111,
        name: "只有一行的设置都存在 id app 下：代码模式和资源库的设置原来是 settings",
        steps: &[Step::Custom(steps::settings::app_settings_share_one_id)],
    },
    Migration {
        version: 112,
        name: "管家的条目记下来自信息源的哪一处（place_kind、place）：会话信息源的来自 Janus 的哪种会话或哪个会话目录，其余的为整个信息源；不再读的那一处的条目按它删，不按 key 的样子猜",
        steps: &[Step::Custom(steps::steward::items_say_where_they_came_from)],
    },
    Migration {
        version: 113,
        name: "管家的连接器只存预设推不出的连接方式：自己加的服务器存传输方式（transport），MCP 服务器存登录方式（login，用令牌的再存 header）；预设的传输方式、邮件服务器和本机应用的登录方式、不用令牌时的 header 都删掉",
        steps: &[Step::Custom(steps::steward::connectors_keep_only_their_own_way)],
    },
    Migration {
        version: 114,
        name: "管家的设置也存在 id app 下，和其他只有一行的设置一样；原来是 steward",
        steps: &[Step::Custom(steps::settings::steward_settings_share_the_app_id)],
    },
    Migration {
        version: 115,
        name: "管家的模型先思考再回答：设置加上思考的级别（thinking），已有的都是高",
        steps: &[Step::Add { at: Target::Config("steward"), field: "thinking", default: || serde_json::json!("high") }],
    },
    Migration {
        version: 116,
        name: "管家看得到所有团队，不是它派出的任务提问、等你审批、等你输入和失败也写进它的对话：设置加上开关（otherRuns），已有的都是打开",
        steps: &[Step::UndoneBy(137)],
    },
    Migration {
        version: 117,
        name: "团队记忆的整理读仓库的提交记录，团队目录是 git 仓库、还没有记忆时由它开始第一次整理：团队加上开关（readCommits），已有的都是打开",
        steps: &[Step::Add { at: Target::Config("team"), field: "readCommits", default: || serde_json::json!(true) }],
    },
    Migration {
        version: 118,
        name: "任务的结果合并回分支时记下它的提交从哪里开始（onto），整理读提交记录时去掉 Janus 任务产生的；之前的合并记为那次合并的起点（同一分支上一次的结果，或任务开始时的提交）",
        steps: &[Step::Custom(steps::runs::merges_say_where_the_runs_commits_start)],
    },
    Migration {
        version: 119,
        name: "用户在对话里发给负责人的消息不再撤回负责人交出的问题，改为附上还开着的问题（data.questions），由负责人撤回答到的；以前这样的消息撤回了哪些问题（data.withdrew）不再读，删掉",
        steps: &[Step::Sql(steps::runs::MESSAGES_WITHDRAW_NO_QUESTIONS)],
    },
    Migration {
        version: 120,
        name: "数字员工每次保存都留一版（employee_revisions：整份配置、谁改的、原因、时间），已有的每位员工补一版起始版本，来源记为迁移；Run 和 Solo 快照的成员记下用的是员工的哪一版（employeeVersion），已有的成员记为空",
        steps: &[
            Step::Sql(steps::employees::EMPLOYEE_REVISIONS),
            Step::Custom(steps::employees::members_record_their_employee_version),
        ],
    },
    Migration {
        version: 121,
        name: "管家连接的账号（GitHub、Gmail、Notion 和自己加的服务器）由用户在卡片上选多久收一次（every：5m、15m、30m、1h、2h、4h）；已有的按原来写死的间隔：GitHub、Gmail 5 分钟，Notion 和自己加的 15 分钟。本机应用不存，仍按固定的间隔",
        steps: &[Step::Custom(steps::steward::accounts_pick_how_often)],
    },
    Migration {
        version: 122,
        name: "管家每晚回看 Wiki 的时间能设置（revisitAt，一天中的第几分钟，整点）；已有的是原来写死的 03:00",
        steps: &[Step::Add { at: Target::Config("steward"), field: "revisitAt", default: || serde_json::json!(180) }],
    },
    Migration {
        version: 123,
        name: "跟进能交给数字员工或 Agent，开一个和它的对话：跟进记下是谁记的（source：管家 steward，或 Janus 整理团队记忆时 consolidation），已有的都是管家；记下交给了哪一种（sent_to：团队的任务 team 或对话 chat），已派出的都是团队。派活记下为什么开（source：用户的消息 message，或交出的跟进 follow_up，跟进的 id 在 follow_up），已有的都是消息",
        steps: &[Step::Custom(steps::steward::follow_ups_go_to_chats)],
    },
    Migration {
        version: 124,
        name: "团队记忆整理按用户的纠正新写或改写了偏好、做法时，Janus 记一条跟进：跟进记下来自哪次整理（consolidation，整理的 id，一次整理最多一条）和 Janus 为交出时的目标写好的内容（detail：这些记忆、用户的原话和对谁说的、来自哪些任务）。已有的跟进都是管家记的，两项都没有",
        steps: &[Step::Custom(steps::steward::follow_ups_keep_their_consolidation)],
    },
    Migration {
        version: 125,
        name: "子任务的痕迹里不算对不上的提醒（改了工作目录之外的文件）单独记在 traceNotes，不再混在 traceGaps 里：子任务的结论（subtask.succeeded）和交付的验收记录里，traceGaps 中这样的一行移到 traceNotes；有 traceGaps 的记录都补上 traceNotes（没有就是空）",
        steps: &[Step::Custom(steps::runs::trace_notes_leave_trace_gaps)],
    },
    Migration {
        version: 126,
        name: "管家对话里的一条消息可以说几件团队的事（启动时补读的「期间有 N 件事」）：团队消息 steward_team_messages 改为按事件（run_id、seq）为主键，message 不再唯一，已有的照旧一条消息一件。新表 steward_team_watch 记下团队的事件读到了什么时候（read_to），Janus 再启动时从这里接着补读；升级的从升级的那一刻算起",
        steps: &[Step::Custom(steps::steward::team_messages_catch_up_as_one)],
    },
    Migration {
        version: 127,
        name: "交给负责人处理的合并停止点（run.merge_handed_back）记下停在哪里（at：交付时 delivery，或用户验收时 acceptance）：用户验收过的，负责人处理完再次交付时不再因为有没完成的事先不合并。已有的都按交付时算",
        steps: &[Step::Custom(steps::runs::merge_handbacks_say_where)],
    },
    Migration {
        version: 128,
        name: "任务记下负责人在看板上读到了哪里（runs.lead_read_to，事件序号）：负责人断开后重新打开或服务重启后，从这里接着带来这期间需要它处理的消息（协作者的提问、用户的回答），不再跳到最新。已有的任务从升级的那一刻算起",
        steps: &[Step::Custom(steps::runs::lead_reads_the_board_to)],
    },
    Migration {
        version: 129,
        name: "任务可以改名：任务记下用户起的标题（runs.title），列表和任务页用它，目标不变。已有的任务都没有，照旧用目标的第一行",
        steps: &[Step::Custom(steps::runs::runs_take_a_title)],
    },
    Migration {
        version: 130,
        name: "列出 Artifacts 并进 read_artifact（不写 artifact 就列出全部）：对话和任务里记下的 janus.list_artifacts 调用改为 janus.read_artifact，一轮的汇总照旧把它算作其他操作",
        steps: &[Step::Sql(steps::runs::LISTING_ARTIFACTS_IS_READING)],
    },
    Migration {
        version: 131,
        name: "手机访问整个去掉：删掉它的开关（设置种类 phone_access），以及已配对设备的文件（Janus home 里的 data/secrets/devices/）",
        steps: &[Step::Home(steps::settings::phone_access_is_gone)],
    },
    Migration {
        version: 132,
        name: "团队拆成项目和团队预设：文件夹、共享资料和记忆归项目（沿用团队的 id），成员归预设；同一个文件夹的几个团队合成一个项目；在文件夹里开的对话归到那个文件夹的项目，没有就建一个；任务、值班、对话、记忆和管家的记录都改记项目",
        steps: &[Step::Custom(steps::projects::teams_become_projects_and_presets)],
    },
    Migration {
        version: 133,
        name: "招聘顾问整理数字员工名单的建议存进 employee_tidy，一条一行（合并或归档、为什么、在哪次对话里提的），等用户逐条决定；没有要改的数据",
        steps: &[Step::Sql(steps::employees::EMPLOYEE_TIDY)],
    },
    Migration {
        version: 134,
        name: "值班记下谁来值班（by，一名数字员工或一个 Agent）和发现之后交给谁（to，一个人、预设或团队，没有就只告诉用户）：已有的值班照旧，by 是它的会话里的那个人，to 是项目默认交给的；值班交给一个人时开的是对话，对话记下是哪个值班开的（solos 的 loop_id、dispatch_key、source_url），同一个项目里一个 key 只有一个",
        steps: &[Step::Custom(steps::loops::loops_say_who_watches_and_who_gets_it)],
    },
    Migration {
        version: 135,
        name: "Agent 记下额度用完时换成谁（standIn，空为先问用户）和什么时候发现额度用完（outOfQuotaAt）：已有的都先问用户，都没有用完",
        steps: &[
            Step::Add { at: Target::Config("agent"), field: "standIn", default: || serde_json::json!("") },
            Step::Add { at: Target::Config("agent"), field: "outOfQuotaAt", default: || serde_json::Value::Null },
        ],
    },
    Migration {
        version: 136,
        name: "任务和对话加一条给侧栏用的索引（runs_heads、solos_heads：项目、创建时间、id、状态），排侧栏时不用打开每条记录的快照。已有的数据不变",
        steps: &[Step::Sql(steps::runs::RECORD_HEADS)],
    },
    Migration {
        version: 137,
        name: "几个开关去掉了，关掉过的也按打开算：管家始终能用资源库（library）、能运行命令（shell），不是它派出的任务的动静始终写进它的对话（otherRuns）；代码模式始终开着（设置种类 code_mode 删掉）。GitHub 来源的自动更新改为默认关，已有的数据没有存过这一项的写成开（library_settings），和原来一样",
        steps: &[
            Step::Drop { at: Target::Config("steward"), field: "library" },
            Step::Drop { at: Target::Config("steward"), field: "shell" },
            Step::Drop { at: Target::Config("steward"), field: "otherRuns" },
            Step::Custom(steps::library::code_mode_has_no_switch),
            Step::Existing(steps::library::sources_keep_updating_themselves),
        ],
    },
    Migration {
        version: 138,
        name: "去掉逐个项目「管家能不能在这里派活和推进」的开关（projects）：管家在每个项目里都能起草和推进，关掉过的也一样。每个项目改存「让管家直接开工」（autoDispatch，打开了的项目的 id），已有的项目都是关：派活仍先写成草稿，用户确认了才派出",
        steps: &[
            Step::Drop { at: Target::Config("steward"), field: "projects" },
            Step::Add { at: Target::Config("steward"), field: "autoDispatch", default: || serde_json::json!([]) },
        ],
    },
    Migration {
        version: 139,
        name: "不带给 Agent 的路径改存用户加的（added）和去掉的默认项（removed），不再存整份清单，以后新增的默认项改过清单的人也有。Janus 能用的 6 种 Agent 自己的目录全部补上；其余默认项里，原来清单没有的算用户去掉了；没有改过的不再存",
        steps: &[Step::Custom(steps::settings::hidden_paths_are_changes)],
    },
    Migration {
        version: 140,
        name: "交付前的挑错取代独立验证：已有的验证子任务（verifies）改为针对那个子任务的一轮挑错（critique），判定写在它的结果摘要开头；没有通过的判定改为一条问题（issue.raised），后来重新验证通过的记为已解决（issue.resolved），交付里没有得到确认的列在 issues。子任务的结果只剩一段话：以前记的逐条核对、依据、风险和交接写进结果的文字，验收核对不再单独记事件，没通过的原因写进那次尝试失败的原因；交付记下没有做成的子任务（notDone），其余写进交付报告；删掉只写不读的 verifications 表。去掉「验收」：已验收的任务改为已交付，最近一次交付在收件箱里记为看过；验收时合并了结果的记录改为一次合并（run.merged），其余改为用户要求过合并（run.merge_asked），都记下当时没解决的问题（acceptedIssues）；合并停下的记录不再写停在哪一步（at）",
        steps: &[
            Step::Custom(steps::verifications::verifications_become_critiques),
            Step::Custom(steps::results::results_say_it_in_words),
            Step::Custom(steps::acceptances::deliveries_are_not_accepted),
        ],
    },
    Migration {
        version: 141,
        name: "不带给 Agent 的路径默认只留 8 项（~/.agents、~/.claude、~/.claude.json、~/.codex、~/.config/opencode、~/.gemini、~/.grok、~/.pi），其他 Agent 的配置和敏感数据不再默认列入：去掉过的默认项（removed）里已经不是默认的删掉，自己加的（added）不变，没有改动的不再存",
        steps: &[Step::Custom(steps::settings::hidden_defaults_are_eight)],
    },
    Migration {
        version: 142,
        name: "重建按项目找记录的索引（runs_heads、solos_heads、runs_dispatch_key、solos_dispatch_key）：快照读不懂的记录算作不属于任何项目，不再让升级停下。只有装过测试版的数据里索引会变。Agent 开始调用一个 MCP 工具的记录（tool.started）写明是哪个服务的（mcp），取自同一次调用结束时的记录",
        steps: &[
            Step::Sql(steps::runs::NO_PROJECT_INDEXES),
            Step::Sql(steps::runs::RECORD_HEADS),
            Step::Sql(steps::runs::DISPATCH_KEYS_BY_PROJECT),
            Step::Custom(steps::runs::started_calls_name_their_server),
        ],
    },
    Migration {
        version: 143,
        name: "默认的产品经理「张小龙」改为「马化腾」，id 从 zhang-xiaolong 变成 ma-huateng：预设、项目、值班、任务和对话、管家的派活、招聘顾问的建议、历史版本和头像都跟着换；名字还是「张小龙」的换名，用户改过的名字不变。新 id 已经被占用时留在原来的 id 上",
        steps: &[Step::Defaults(steps::employees::xiaolong_becomes_ma_huateng)],
    },
    Migration {
        version: 144,
        name: "默认数字员工有了英文名，界面用哪种语言就叫哪个：还用着默认名字的记下来（defaultName），历史版本也记；用户改过的名字两种语言都不变",
        steps: &[Step::Defaults(steps::employees::defaults_go_by_their_names)],
    },
    Migration {
        version: 145,
        name: "数字员工不再有自己的颜色和头像上的字（color、initials）：员工、历史版本、任务和对话的成员快照、对话里提议过的数字员工都去掉这两项，颜色改为从头像得出",
        steps: &[Step::Custom(steps::employees::employees_have_no_color_or_initials)],
    },
    Migration {
        version: 146,
        name: "任务的问题清单分成错误和已知缺口（kind：fault、gap）：还没交付的这一轮里，做的人自己写明的算已知缺口，不再自动返工；其余的，以及已经交付过的，都算错误，显示不变",
        steps: &[Step::Custom(steps::issues::issues_have_a_kind)],
    },
    Migration {
        version: 147,
        name: "Artifact 页面可以从别的设备打开：新设置 other_devices，默认打开",
        steps: &[Step::Sql(
            "INSERT OR IGNORE INTO configs (kind, id, data, updated_at) VALUES ('other_devices', 'app', '{\"enabled\":true}', 0);",
        )],
    },
    Migration {
        version: 148,
        name: "Grok 的数字员工可以选权限（Ask、Auto-review、Always-approve）：检查过的 Grok Agent 的会话选项补上这一项，默认是 Always-approve，和以前一样不请求批准",
        steps: &[Step::Custom(steps::agents::grok_agents_offer_a_permission_mode)],
    },
    Migration {
        version: 149,
        name: "Antigravity 默认不请求批准（Skip permissions）：检查过的 Antigravity Agent 的会话选项补上这一项；没有选过权限的任务、对话和值班改用它，选过的（包括在会话里切换过的）不变",
        steps: &[Step::Custom(steps::agents::antigravity_skips_permissions_unless_chosen)],
    },
    Migration {
        version: 150,
        name: "登录没成的 Agent 都写明原因：以前失败的登录没有记原因，去掉它，Agent 回到还没有登录；登录程序的输出不再留下，删掉以前的（Janus home 里的 logs/agents/<id>/login.log）",
        steps: &[Step::Home(steps::agents::sign_ins_say_why_and_keep_no_log)],
    },
    Migration {
        version: 151,
        name: "删除项目时留下的补丁一直提醒到用户看过：没删完的项目多记要删的记录（records）和提醒过的（said），以前开始删的先是空的，接着删时补上",
        steps: &[
            Step::Add { at: Target::Config("project_deletion"), field: "records", default: || serde_json::json!([]) },
            Step::Add { at: Target::Config("project_deletion"), field: "said", default: || serde_json::json!([]) },
        ],
    },
    Migration {
        version: KEYS_LEAVE,
        name: "Codex、Grok 和 Antigravity 环境变量里的密钥单独存放：不是常用参数的值移进这个 Agent 的凭据文件（data/secrets/agents/<id>.json），数据库里只留变量名，和 Claude Code、Pi、OpenCode 一样",
        steps: &[Step::Home(steps::agents::every_agents_env_keeps_its_keys_out)],
    },
    Migration {
        version: 153,
        name: "管家对话里的每条消息有自己的编号：管家查原话时用它，删掉别的消息、重启之后都不变，也不再给别的消息；以前的消息按时间先后编上",
        steps: &[Step::Custom(steps::steward::messages_have_a_number)],
    },
    Migration {
        version: 154,
        name: "用户手动切换到的运行组件版本记在数据库里，清空缓存不会丢：原来写在 cache/runtimes/<id>/pinned，还有效的搬进来",
        steps: &[Step::Home(steps::agents::pins_leave_the_cache)],
    },
    Migration {
        version: 155,
        name: "Janus home 里几个文件夹按放的东西改名：data/library 和 tmp 下的 servers 改为 mcp-servers，data、work、logs 下的 consolidations 改为 memory-consolidations，cache/computer-use 改为 cache/codex-computer-use，记过的路径跟着改；删掉已经记进数据库的 cache/runtimes/<id>/pinned",
        steps: &[Step::Home(relocate::folders_say_what_they_hold)],
    },
    Migration {
        version: 156,
        name: "管家告诉用户 Janus 自身的问题：新表 steward_troubles 记下看到的每个问题（哪一类、是谁的、哪个额度窗口）、从什么时候开始、告诉过没有，同一件事只说一次，以前的都没有；Agent 多记两项，会话里登录被拒是什么时候（signedOutAt，以前的都没有）、最近一次检查是不是 Janus 自己做的（checkedByJanus，以前的都不是）",
        steps: &[
            Step::Sql(steps::steward::TROUBLES),
            Step::Add { at: Target::Config("agent"), field: "signedOutAt", default: || serde_json::Value::Null },
            Step::Add { at: Target::Config("agent"), field: "checkedByJanus", default: || serde_json::json!(false) },
        ],
    },
    Migration {
        version: 157,
        name: "「Agent 会话」改为整个会话都存下：升级前同意过管家、并且加着这个信息源（暂停着的也算）的用户，记下还没有告诉他（sessionsUntold），开始读之前在管家的对话里说一次；其余的不用说",
        steps: &[Step::Custom(steps::steward::who_agreed_is_told_sessions_are_kept)],
    },
    Migration {
        version: 158,
        name: "管家的例行：用户交代一次、以后一直有效的事（steward_routines），和每一次做的结果（steward_routine_runs）；以前没有，两张表是空的",
        steps: &[Step::Sql(steps::steward::ROUTINES_TABLES)],
    },
    Migration {
        version: 159,
        name: "新用户有一份「开始使用」清单：已经接入过 Agent、有项目，或者做过任务和对话的，不再显示它（get_started），从帮助里能打开",
        steps: &[Step::Sql(steps::settings::WHO_HAS_STARTED_IS_SHOWN_NO_FIRST_STEPS)],
    },
    Migration {
        version: 160,
        name: "任务开始时记下在哪里改文件、为什么（run.created 的 place）：以前 Git 仓库里的任务都在副本里做，记为团队；在文件夹里做的，按有没有 Git 起点记为没有提交过或不是 Git 仓库；做到一半的任务照旧在原来的地方做完",
        steps: &[Step::Sql(steps::runs::WHERE_RUNS_WORK)],
    },
    Migration {
        version: 161,
        name: "数字员工可以派活：记下谁可以（canDispatch），已有的数字员工、它们的每一版和做过的任务、对话里的成员都还不可以；任务和对话记下是哪个对话派出的（chat_id），以前都不是，侧栏的索引带上它",
        steps: &[
            Step::Add { at: Target::Config("employee"), field: "canDispatch", default: || serde_json::json!(false) },
            Step::Custom(steps::employees::nobody_dispatched_yet),
            Step::Custom(steps::runs::chats_dispatch),
        ],
    },
    Migration {
        version: 162,
        name: "加默认数字员工「接口人」：听用户说要什么，派给 Agent 或团队做，核对后汇报；已有的数字员工、团队和项目默认交给谁都不变",
        steps: &[Step::Defaults(steps::employees::add_liaison)],
    },
    Migration {
        version: 163,
        name: "直接改文件夹的任务交付之后又开始一轮时，记下那一轮开始时文件夹的样子（runs.folder_found），重启后据此认出被打断的那一轮改过没有；以前的都没有记",
        steps: &[Step::Custom(steps::runs::turns_keep_how_they_found_the_folder)],
    },
    Migration {
        version: 164,
        name: "提议数字员工只归招聘顾问，派活只归接口人：数字员工和它们的每一版去掉这两个开关（proposeEmployees、canDispatch），别人开过的不再有，这两位关掉过的也有；任务和对话里的成员改为记下是固定的哪一位（fixed）",
        steps: &[Step::Custom(steps::employees::abilities_go_with_who_they_are)],
    },
    Migration {
        version: 165,
        name: "项目默认只交给一个 Agent：原来交给数字员工的换成他用的 Agent，交给团队的换成负责人用的，正在克隆的项目也一样，人或 Agent 已经不在的换成用户上次对话用的；还没开始、没写交给谁的任务先记下项目原来的团队",
        steps: &[Step::Custom(steps::projects::work_goes_to_an_agent)],
    },
    Migration {
        version: 166,
        name: "管家能读任务和对话里的内容：升级前同意过管家的用户，记下还没有告诉他（chatsUntold），读之前在管家的对话里说一次；管家在项目里只把事交给接口人，还没派出的草稿跟着改：项目里的交给接口人，临时对话里不是 Agent 的交给那位数字员工用的 Agent",
        steps: &[
            Step::Custom(steps::steward::who_agreed_is_told_chats_are_read),
            Step::Custom(steps::steward::drafts_go_to_the_liaison),
        ],
    },
    Migration {
        version: 167,
        name: "提问、审批和表单在收到它的对话里各有一个编号 #N：新表 request_numbers 记下在哪个对话（place）、第几号（n）、是哪条记录（record_id）的哪一个（key）；以前的按提出的先后补上编号，管家自己的编号不变",
        steps: &[Step::Custom(steps::runs::requests_take_numbers)],
    },
    Migration {
        version: 168,
        name: "值班都由接口人来做：不再记谁来值班（by）和发现之后交给谁（to），原来只告诉你的在提示末尾写明「只告诉我，不派活」，时间表、历史和下次开工的时间不变；以前派出的结果（loop.dispatch_ended）改成和对话里交回来的一样的写法",
        steps: &[Step::Custom(steps::loops::the_liaison_does_them)],
    },
    Migration {
        version: 169,
        name: "管家点名派活，不经过接口人：派活 steward_dispatches 去掉 context，管家补充的背景接在目标后面、写明是推测；操作记录里起草、派出、转达、代答、停止和继续（drafted、dispatched、relayed、answered、stopped、retried）写明是交给接口人（to: liaison）、哪支团队（team），还是在哪个项目里和谁的对话（project，临时对话为空），停止的再记下为什么（reason，以前都没有记）、停的是不是交付后的返工（rework，以前停不了返工，都不是）",
        steps: &[
            Step::Custom(steps::steward::background_goes_in_the_goal),
            Step::Custom(steps::steward::activity_says_who_does_it),
        ],
    },
    Migration {
        version: 170,
        name: "管家的回答记下这一轮用过哪些协作工具、关于哪件活、做没做成（steward_messages.calls），回答下面据此写看了几次进展、什么没做成；以前的回答没有记",
        steps: &[Step::Custom(steps::steward::replies_keep_their_calls)],
    },
    Migration {
        version: 171,
        name: "Agent 自己上报的 Janus 工具调用都写明是哪个工具（data.mcp）：对话只按这一项把它们略去，Janus 自己另有一条记录；以前没写的，按各 Agent 上报的标题和参数认出来补上，参数当时没有存全的，和 Janus 自己那条记录里的参数对上了才补，认不准的不动。Janus 告诉协作者上游在返工或结论改了的话写明是哪个子任务、哪种（data.upstream），它的会话里据此写一行；以前的按原话认出来补上。值班派给团队的目标记下值班叫什么（run.queued 的 data.origin.name），值班删掉以后仍写得出来自哪个；以前的按现在的名字补上，已经删掉的补不了。先问了负责人、又转给用户的提问和审批（question.returned）写明是负责人没有答（data.lead），界面和日志都据此写「负责人」；以前的按那次提问或审批先问了谁（firstAsked）补上",
        steps: &[
            Step::Custom(steps::calls::reports_of_janus_calls_say_so),
            Step::Custom(steps::calls::told_of_upstream_says_which),
            Step::Custom(steps::loops::goals_name_their_loop),
            Step::Custom(steps::runs::returned_requests_say_it_was_the_lead),
        ],
    },
    Migration {
        version: 172,
        name: "管家替用户说的话写明是它说的（user.message 的 data.by），并把它写的和用户的原话分开记下（data.passed，派给团队的记在 run.queued 上），界面不再把写给 Agent 的说明画成用户的话；以前的按固定格式和派活记录补上，认不准的不动。管家对话里去掉「全文在电脑上的对话里」这类话：应用里直接打开",
        steps: &[Step::Custom(steps::steward_words::what_the_steward_passed_on)],
    },
    Migration {
        version: 173,
        name: "默认数字员工「接口人」改名「项目主控」，id 从 liaison 变成 project-hub：它自己和每一版、预设、项目、值班、任务和对话、管家的派活、招聘顾问的建议和头像都跟着换，成员里记的是哪一位（fixed）和操作记录里交给谁（to）也换；还叫「接口人」的换名，用户改过的名字不变，记录里写着谁说的、谁停的、先问了谁，和是谁写的记忆，也写新名字，说过的话不变。用户另有一位数字员工已经用着新 id 时，那一位让出来，换成 project-hub-2 这样没人用的 id，提到它的地方和头像都跟着换，名字和内容不变",
        steps: &[Step::Home(steps::project_hub::the_liaison_is_the_project_hub)],
    },
    Migration {
        version: 174,
        name: "管家定期写的都放在简报页：记下每日简报和另外让它写的草稿看过没有（seen），以前的都算看过；草稿记下是因为哪些条目写的（items），以前的没有记；每日简报的开关（briefOn）和时间（briefAt）分开存，关着的留着默认的时间；以前的简报开头只写「简报」和日期的标题去掉，页面上已经有了",
        steps: &[Step::Custom(steps::steward_briefs::all_on_the_briefs_page)],
    },
    Migration {
        version: 175,
        name: "项目可以排顺序：新设置 project_order 按 id 记下现在侧栏里的顺序，新建的在最上面；没有项目的不记",
        steps: &[Step::Existing(steps::projects::the_order_they_show_in)],
    },
    Migration {
        version: 176,
        name: "Grok 不能再担任负责人：绑着 Grok 的数字员工关掉「可以担任负责人」（lead），其余不变，历史里多一版，来源记为迁移；预设和任务里由它带队的队伍不动，用到时写明要换成谁",
        steps: &[Step::Custom(steps::employees::nobody_leads_on_grok)],
    },
    Migration {
        version: 177,
        name: "token 改用 Agent 自己上报的：会话用量（session.usage）只记比上一条多用了多少，同一轮的第二条起写明（sameTurn）；以前从 Claude Code 和 Codex 的会话记录里读出的累计数（source: records）逐条换算成多用的，这些会话的回复里重复报的那份去掉，总数、轮数和算在哪个子任务上都不变",
        steps: &[Step::Custom(steps::usage::readings_say_what_was_used)],
    },
    Migration {
        version: 178,
        name: "管家能连多个聊天渠道，微信是其中一个：连接、收过的消息和要发出去的消息都记下是哪个渠道（steward_channels、steward_channel_seen、steward_outbox，代替 steward_wechat 开头的三张表），已有的都是微信，没发完的接着发；简报发到微信的开关（briefWechat）改名 briefPush，发到主动提醒选的那个渠道（pushTo），没选过时是最先连上的；「微信连接失效」这类问题记为渠道的问题（channel）",
        steps: &[Step::Custom(steps::steward_channels::wechat_is_one_of_the_channels)],
    },
    Migration {
        version: 179,
        name: "对话可以用 Agent 自己的计划模式：检查过的 Agent 记下它的计划模式叫什么、排在第几个（options.plan），Claude Code、Codex、OpenCode 和 Antigravity 补上，别的和没列出模式的记为没有",
        steps: &[Step::Custom(steps::agents::agents_say_what_their_plan_mode_is)],
    },
    Migration {
        version: 180,
        name: "在别的设备上看 Artifact 不再有开关，做得到的系统上一直能看：删掉存着的那项设置（other_devices），以前关掉过的也变成能看",
        steps: &[Step::Sql("DELETE FROM configs WHERE kind = 'other_devices';")],
    },
    Migration {
        version: 181,
        name: "资源包里列出 Skill 的那一项从 janus-skills 改名 janus-skill-router：已有的任务、对话、值班和记忆整理的资源包里，文件夹和它的 SKILL.md 改成新名字，事件和 Agent 自己的记录里记下的路径、会话列出的命令跟着改",
        steps: &[Step::Home(relocate::skill_router::the_skill_catalog_is_a_router)],
    },
    Migration {
        version: 182,
        name: "聊天渠道收发文件：管家对话的消息列出用户一起发来的文件（steward_messages.files），转交出去的事带上它们（steward_dispatches.files），发给用户的文件一个一行，记下发到哪、发到哪一步（steward_sent_files）；升级前连着聊天渠道的用户，记下还没有告诉他文件也经过那里的服务器（filesUntold），说过才发；用户转发来的话（forwarded）和 Janus 注明没收下的图片（note）不再混在用户自己的话里",
        steps: &[
            Step::Sql(steps::steward_channels::FILES_GO_THROUGH_THEM),
            Step::Custom(steps::steward_channels::words_are_the_persons_own),
            Step::Custom(steps::steward_channels::who_is_connected_is_told_of_files),
        ],
    },
];

/// The version that takes the last credentials out of the database, after which it is written anew
/// (`leave_nothing_deleted`).
const KEYS_LEAVE: u32 = 152;

/// The data version this build reads and writes.
pub fn latest() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

/// The database a fresh Janus ends up with, written out as SQL (`janus_store::dump`): what
/// `testdata/schema.sql` holds, from which a test's database is made without migrating. The few
/// rows a migration writes on a fresh database carry the time it ran; they are written with one
/// fixed time instead (`fixed_times`), so the file changes only when the database does.
pub fn schema(defaults: &[EmployeeSeed]) -> Result<String> {
    let mut conn = Connection::open_in_memory()?;
    upgrade(&mut conn, None, defaults)?;
    Ok(fixed_times(&janus_store::dump::dump(&conn)?))
}

/// The time the rows of a written-out fresh database carry: 2026-01-01 00:00 UTC, in milliseconds.
const WRITTEN_AT: &str = "1767225600000";

/// `sql` with every time in milliseconds (a number of 13 digits) in its rows (`INSERT` lines)
/// written as `WRITTEN_AT`; the schema itself is left as it is.
pub fn fixed_times(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    for line in sql.split_inclusive('\n') {
        if !line.starts_with("INSERT INTO ") {
            out.push_str(line);
            continue;
        }
        let mut digits = String::new();
        for c in line.chars().chain(['\0']) {
            if c.is_ascii_digit() {
                digits.push(c);
                continue;
            }
            out.push_str(if digits.len() == WRITTEN_AT.len() { WRITTEN_AT } else { &digits });
            digits.clear();
            if c != '\0' {
                out.push(c);
            }
        }
    }
    out
}

/// The tables as data version 0 has them, the first release with migrations. Never edit this:
/// a schema change is a `Step::Sql` in a new migration, so old and new databases end up alike.
pub const BASELINE: &str = "
CREATE TABLE IF NOT EXISTS runs (
  id TEXT PRIMARY KEY,
  goal TEXT NOT NULL,
  cwd TEXT NOT NULL,
  config TEXT NOT NULL,
  status TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS events (
  run_id TEXT NOT NULL REFERENCES runs(id),
  seq INTEGER NOT NULL,
  ts INTEGER NOT NULL,
  type TEXT NOT NULL,
  actor TEXT NOT NULL,
  to_agent TEXT,
  task TEXT,
  attempt INTEGER,
  text TEXT NOT NULL,
  data TEXT,
  PRIMARY KEY (run_id, seq)
);
CREATE INDEX IF NOT EXISTS events_type_ts ON events (type, ts);
CREATE TABLE IF NOT EXISTS attempts (
  run_id TEXT NOT NULL REFERENCES runs(id),
  task TEXT NOT NULL,
  n INTEGER NOT NULL,
  agent TEXT NOT NULL,
  runtime TEXT NOT NULL,
  session TEXT,
  workspace TEXT,
  status TEXT NOT NULL,
  error TEXT,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  PRIMARY KEY (run_id, task, n)
);
CREATE TABLE IF NOT EXISTS artifacts (
  run_id TEXT NOT NULL REFERENCES runs(id),
  task TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  path TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
-- Setup objects: agent connections, roles and execution environments.
-- Secrets never go here; they stay in each connection's own directory.
CREATE TABLE IF NOT EXISTS configs (
  kind TEXT NOT NULL,
  id TEXT NOT NULL,
  data TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (kind, id)
);
CREATE TABLE IF NOT EXISTS verifications (
  run_id TEXT NOT NULL REFERENCES runs(id),
  task TEXT NOT NULL,
  attempt INTEGER NOT NULL,
  attempt_id TEXT NOT NULL,
  status TEXT NOT NULL,
  details TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (run_id, task, attempt, attempt_id)
);
CREATE TABLE IF NOT EXISTS commands (
  run_id TEXT NOT NULL REFERENCES runs(id),
  command_id TEXT NOT NULL,
  result TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (run_id, command_id)
);
CREATE TABLE IF NOT EXISTS leases (
  run_id TEXT NOT NULL REFERENCES runs(id),
  name TEXT NOT NULL,
  owner TEXT NOT NULL,
  fencing INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  PRIMARY KEY (run_id, name)
);
";

/// What opening the database did.
pub struct Report {
    pub from: u32,
    pub to: u32,
    pub backup: Option<PathBuf>,
    /// Version, name and number of objects changed, for each migration run.
    pub applied: Vec<(u32, &'static str, usize)>,
}

/// Backups kept in `<home>/backups`, the one from before the upgrade under way among them; older ones
/// are removed. What is not named like one is the person's.
const KEEP_BACKUPS: usize = 2;

/// Opens the database of `layout` and brings it up to this build's data version, saying what the
/// upgrade did: how the service opens its database, with the default digital employees built into
/// it (`Given`).
pub fn open(layout: &Layout, defaults: &[EmployeeSeed]) -> Result<(janus_store::Db, Report)> {
    janus_store::Db::open_with(layout, |conn, layout| upgrade(conn, Some(layout), defaults))
}

/// Bring a database to `latest()`. A database with data is copied to `backups/` of its home first;
/// each migration runs in its own transaction with its version. A database from a newer Janus is
/// refused: this build does not know what that data means and could damage it.
// @project-doc docs/architecture/20261031-data_model.md#migrations
pub fn upgrade(conn: &mut Connection, layout: Option<&Layout>, defaults: &[EmployeeSeed]) -> Result<Report> {
    let fresh =
        conn.query_row("SELECT count(*) = 0 FROM sqlite_master WHERE type = 'table'", [], |r| r.get::<_, bool>(0))?;
    let from: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    // Only a database at version 0 (new, or from before migrations) still needs the baseline:
    // later ones have it already, and running it again would bring back tables a migration dropped.
    if from == 0 {
        conn.execute_batch(BASELINE)?;
    }
    let to = latest();
    if from > to {
        let backups = layout.map(|l| l.backups().written()).unwrap_or_default();
        bail!(
            "这份数据来自更新的 Janus（数据版本 {from}，这个版本的 Janus 只支持到 {to}）。请升级 Janus；要退回这个版本，先从 {backups} 恢复升级前的备份。"
        );
    }
    let mut report = Report { from, to, backup: None, applied: vec![] };
    if from == to {
        upgrade_done(layout);
        write_anew_if_owed(conn, layout);
        return Ok(report);
    }
    if !fresh && let Some(layout) = layout {
        report.backup = Some(backup(conn, layout, from)?);
    }
    let given = Given { home: layout.map(Layout::home), defaults, fresh };
    for m in MIGRATIONS.iter().filter(|m| m.version > from) {
        let tx = conn.transaction()?;
        let mut changed = 0;
        for step in m.steps {
            changed += apply(&tx, step, &given).with_context(|| format!("数据升级 {}「{}」失败", m.version, m.name))?;
        }
        tx.pragma_update(None, "user_version", m.version)?;
        if m.version == KEYS_LEAVE
            && changed > 0
            && let Some(layout) = layout
        {
            // Before the commit: stopped right after it, Janus still knows.
            std::fs::write(layout.rewrite_owed(), "")?;
        }
        tx.commit()?;
        report.applied.push((m.version, m.name, changed));
    }
    upgrade_done(layout);
    write_anew_if_owed(conn, layout);
    Ok(report)
}

/// Write the database anew when an upgrade took values out of it that are to be nowhere
/// (`Layout::rewrite_owed`). The data is committed already, so a disk too full for this stops
/// nothing: the next start tries again.
fn write_anew_if_owed(conn: &Connection, layout: Option<&Layout>) {
    let Some(owed) = layout.map(Layout::rewrite_owed).filter(|p| p.exists()) else { return };
    let done = leave_nothing_deleted(conn).and_then(|()| Ok(janus_base::sys::remove_file(&owed)?));
    janus_base::config::logged(done, "writing the database anew without its old values");
}

/// SQLite leaves what was changed or deleted in its file, and in its log (WAL), until the space is
/// used again: both are written anew.
fn leave_nothing_deleted(conn: &Connection) -> Result<()> {
    conn.execute_batch("VACUUM")?;
    // Something else reading the log keeps it from being emptied, which is no error to SQLite.
    let busy: bool = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    if busy {
        bail!("something else has the database open");
    }
    Ok(())
}

/// The upgrade under way reached this build's version: the next one starts from there.
fn upgrade_done(layout: Option<&Layout>) {
    let Some(from) = layout.map(Layout::upgrade_from).filter(|p| p.exists()) else { return };
    janus_base::config::logged(janus_base::sys::remove_file(from).map_err(Into::into), "ending the upgrade's record");
}

/// Copy the database to `backups/janus-v<version>-<ms>.db` and keep the newest few, one a version:
/// an upgrade that fails halfway, tried again at every start, would otherwise push out the copy from
/// before it. An upgrade can also fail at a later version each time, a newer Janus getting further, so
/// the version it started from is on record (`Layout::upgrade_from`) until it is done, and that copy
/// stays: the only one the Janus that last worked can open.
fn backup(conn: &Connection, layout: &Layout, version: u32) -> Result<PathBuf> {
    let dir = layout.backups();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("janus-v{version}-{}.db", janus_base::util::now_ms()));
    conn.execute("VACUUM INTO ?1", params![path.written()]).context("升级前备份数据库失败")?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("janus-v") && n.ends_with(".db"))
        })
        .collect();
    old.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).and_then(|m| m.modified()).ok()));
    let version_of = |p: &Path| -> String {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.rsplit_once('-').map_or(&*name, |(version, _)| version).to_string()
    };
    let named = |version: u32| format!("janus-v{version}");
    // A record of a later version is from before the person put an older database back.
    let first = std::fs::read_to_string(layout.upgrade_from())
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|v| *v < version && old.iter().any(|p| version_of(p) == named(*v)))
        .unwrap_or(version);
    std::fs::write(layout.upgrade_from(), first.to_string()).context("记下升级从哪个数据版本开始失败")?;
    let first = named(first);
    let mut kept: Vec<String> = vec![];
    for p in old {
        let of = version_of(&p);
        let room = if of == first || kept.contains(&first) { KEEP_BACKUPS } else { KEEP_BACKUPS - 1 };
        if kept.len() < room && !kept.contains(&of) {
            kept.push(of);
        } else {
            let _ = janus_base::sys::remove_file(&p);
        }
    }
    Ok(path)
}

/// Run one step in `tx`, with what it is given (`Given`); how many objects it changed comes back.
/// The tests run a step again this way to see it changes nothing the second time.
pub fn apply(tx: &Transaction, step: &Step, given: &Given) -> Result<usize> {
    match step {
        Step::Sql(sql) => {
            tx.execute_batch(sql)?;
            Ok(0)
        }
        Step::Add { at, field, default } => edit(tx, *at, |o| {
            if o.contains_key(*field) {
                return false;
            }
            o.insert(field.to_string(), default());
            true
        }),
        Step::Drop { at, field } => edit(tx, *at, |o| o.remove(*field).is_some()),
        Step::Custom(f) => f(tx),
        Step::Home(f) => f(tx, given.home),
        Step::Defaults(f) => f(tx, given),
        Step::Existing(f) => {
            if given.fresh {
                Ok(0)
            } else {
                f(tx)
            }
        }
        Step::UndoneBy(_) => Ok(0),
    }
}

/// Apply `f` to every object at `at`, writing back the ones it changed. Returns how many changed.
pub(crate) fn edit(tx: &Transaction, at: Target, mut f: impl FnMut(&mut Map<String, Value>) -> bool) -> Result<usize> {
    match at {
        Target::Config(kind) => edit_configs(tx, kind, |_, o| f(o)),
        Target::RunMember => {
            let rows: Vec<(String, String)> = tx
                .prepare("SELECT id, config FROM runs")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut changed = 0;
            for (id, config) in rows {
                let Ok(mut config) = serde_json::from_str::<Value>(&config) else {
                    left_alone("run", &id);
                    continue;
                };
                let mut any = false;
                // The key the members had for every migration that edits them: they were renamed
                // `members` only at data version 81.
                for m in config["team"].as_array_mut().into_iter().flatten() {
                    if let Some(o) = m.as_object_mut()
                        && f(o)
                    {
                        any = true;
                        changed += 1;
                    }
                }
                if any {
                    tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![config.to_string(), id])?;
                }
            }
            Ok(changed)
        }
    }
}

/// A row a field step cannot read (not a JSON object) is left as it is and named in Janus's log:
/// failing the migration would stop the whole upgrade, and Janus with it, on one bad row
/// (AT-16 in LESSONS.md).
fn left_alone(what: &str, id: &str) {
    janus_base::config::log(format!("data upgrade: {what} {id} is not a JSON object, left as it is"));
}

/// Apply `f` (given the id) to every setup object of `kind`, writing back the ones it changed.
pub fn edit_configs(
    tx: &Transaction,
    kind: &str,
    mut f: impl FnMut(&str, &mut Map<String, Value>) -> bool,
) -> Result<usize> {
    try_edit_configs(tx, kind, |id, config| Ok(f(id, config)))
}

pub(crate) fn try_edit_configs(
    tx: &Transaction,
    kind: &str,
    mut f: impl FnMut(&str, &mut Map<String, Value>) -> Result<bool>,
) -> Result<usize> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = ?1")?
        .query_map(params![kind], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, data) in rows {
        let mut data = serde_json::from_str::<Value>(&data).unwrap_or_default();
        let Some(o) = data.as_object_mut() else {
            left_alone(kind, &id);
            continue;
        };
        if f(&id, o)? {
            tx.execute(
                "UPDATE configs SET data = ?1 WHERE kind = ?2 AND id = ?3",
                params![data.to_string(), kind, id],
            )?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// What upgrading the database at `db` would do, worked out on a copy: the migrations it would
/// run and anything still not in the latest shape afterwards (`problems`, what the registered
/// shapes say: `app::data_shape::problems`). The database itself is untouched.
pub fn dry_run(
    db: &Path,
    defaults: &[EmployeeSeed],
    problems: impl Fn(&Connection) -> Result<Vec<String>>,
) -> Result<String> {
    if !db.exists() {
        return Ok(format!("{} 不存在：第一次启动时直接建成数据版本 {}。\n", db.display(), latest()));
    }
    let copy = std::env::temp_dir().join(format!("janus-dry-run-{}.db", std::process::id()));
    let _ = janus_base::sys::remove_file(&copy);
    Connection::open(db)?.execute("VACUUM INTO ?1", params![copy.written()])?;
    let result = (|| {
        let mut conn = Connection::open(&copy)?;
        let report = upgrade(&mut conn, None, defaults)?;
        Ok::<_, anyhow::Error>((report, problems(&conn)?))
    })();
    let _ = janus_base::sys::remove_file(&copy);
    let (report, problems) = result?;
    let mut out = if report.applied.is_empty() {
        format!("数据版本 {}，已是最新。\n", report.from)
    } else {
        let mut out = format!("数据版本 {} → {}：\n", report.from, report.to);
        for (version, name, changed) in &report.applied {
            match undone_by(*version) {
                Some(later) => out.push_str(&format!("  {version}「{name}」：已被 {later} 撤销，不做改动\n")),
                None => out.push_str(&format!("  {version}「{name}」：改动 {changed} 处\n")),
            }
        }
        out
    };
    if problems.is_empty() {
        out.push_str("升级后所有数据都符合当前的数据结构。\n");
    } else {
        out.push_str(&format!("升级后仍有 {} 处不符合当前的数据结构：\n", problems.len()));
        for p in &problems {
            out.push_str(&format!("  {p}\n"));
        }
    }
    Ok(out)
}

/// The later version that undid `version` whole (`Step::UndoneBy`), if one did.
fn undone_by(version: u32) -> Option<u32> {
    MIGRATIONS.iter().find(|m| m.version == version)?.steps.iter().find_map(|s| match s {
        Step::UndoneBy(later) => Some(*later),
        _ => None,
    })
}

mod relocate;
pub mod steps;
#[cfg(test)]
mod steward_tests;
pub mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unreadable_rows;
