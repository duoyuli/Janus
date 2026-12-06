//! Data upgrades. Everything Janus keeps in `janus.db` has a data version (`PRAGMA user_version`).
//! A release that changes what is stored (a table, a field of a setup object or of a run's
//! snapshot, the default roles) adds one `Migration` to the end of `MIGRATIONS`; the service runs
//! the missing ones when it opens the database, after copying it to `backups/`. Readers only ever
//! see the latest shape, so no code keeps reading old shapes. The events of a run are history and
//! are never rewritten, except for where a file now is when a migration moves Janus home's folders
//! (`layout::Relocation`).
// @project-doc docs/architecture/20261031-data_model.md#migrations

use crate::db::ConfigKind;
use crate::layout::Layout;
use anyhow::{Context, Result, bail};
pub(crate) use relocate::{adopt_db, current_db};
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
    /// the home as that data version laid it out; the dry run passes none and changes no file.
    Home(fn(&Transaction, Option<&Path>) -> Result<usize>),
    /// Nothing any more: what the version did was undone whole by the later version named here,
    /// and nothing in between read it. The version keeps its number and name.
    UndoneBy(u32),
}

/// Where a field step applies.
#[derive(Clone, Copy)]
pub enum Target {
    /// Setup objects of one kind in `configs`, by the kind's name as it was stored when the
    /// migration was written (`role`, `assistant`, ...): a migration is history, and a kind may be
    /// renamed by a later one.
    Config(&'static str),
    /// Each member in a run's snapshot (`runs.config.team`), read back when a run resumes.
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
        steps: &[Step::Custom(steps::roles::record_seed_origins)],
    },
    Migration {
        version: 3,
        name: "操作的 commandId 记录执行状态，服务重启时还在执行的标为中断",
        // Commands recorded before this version are ones whose action finished (a failed one
        // released its id); one a crash left behind could not be told apart and counts as done.
        steps: &[Step::Sql("ALTER TABLE commands ADD COLUMN state TEXT NOT NULL DEFAULT 'done';")],
    },
    Migration {
        version: 4,
        name: "去掉 Run 租约：一个 Janus home 只有一个服务，由目录锁保证",
        steps: &[Step::Sql("DROP TABLE IF EXISTS leases;")],
    },
    Migration {
        version: 5,
        name: "资源记录给谁用：Skill 给所有数字员工，MCP 只给选中它的数字员工",
        steps: &[Step::UndoneBy(11)],
    },
    Migration {
        version: 6, name: "新增默认的通用数字员工", steps: &[Step::UndoneBy(28)]
    },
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
        steps: &[Step::Sql("ALTER TABLE runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'goal';")],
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
        steps: &[Step::Custom(steps::roles::add_old_friend)],
    },
    Migration {
        version: 16,
        name: "数字员工可以有自己的头像：已有的数字员工没有头像，显示文字",
        steps: &[Step::Add { at: Target::Config("role"), field: "avatar", default: || serde_json::json!("") }],
    },
    Migration {
        version: 17,
        name: "默认数字员工的 id 改为它的职能：pmo、marketing、developer、qa、friend",
        steps: &[Step::Home(steps::roles::rename_default_roles)],
    },
    Migration {
        version: 18,
        name: "去掉任务的时间和费用上限：等你追加预算的任务改为已中断，快照去掉费用上限",
        steps: &[Step::Sql(
            "INSERT INTO events (run_id, seq, ts, type, actor, text)
               SELECT id, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE run_id = runs.id),
                      CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'run.interrupted', 'janus',
                      '任务不再有时间和费用上限：等你追加预算的任务改为已中断，可以从中断处继续'
               FROM runs WHERE status = 'waiting_input';
             UPDATE runs SET status = 'interrupted' WHERE status = 'waiting_input';
             UPDATE runs SET config = json_remove(config, '$.costLimitUsd') WHERE json_type(config, '$.costLimitUsd') IS NOT NULL;",
        )],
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
        steps: &[Step::Sql(
            "CREATE TABLE IF NOT EXISTS memories (
               id TEXT PRIMARY KEY,
               workspace TEXT NOT NULL,
               kind TEXT NOT NULL,
               title TEXT NOT NULL,
               hook TEXT NOT NULL,
               body TEXT NOT NULL,
               run_id TEXT,
               who TEXT NOT NULL,
               author TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS memories_workspace ON memories (workspace, updated_at);",
        )],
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
        steps: &[Step::Custom(steps::roles::add_role_groups)],
    },
    Migration {
        version: 26,
        name: "默认数字员工加上招聘顾问：在对话里为你设计一组数字员工，写成可以导入的文件",
        steps: &[Step::Custom(steps::roles::add_recruiter)],
    },
    Migration {
        version: 27,
        name: "数字员工多一个「可以在对话里提议数字员工」（hires）：只有招聘顾问打开，Run 快照的成员记下它",
        steps: &[
            Step::Add { at: Target::Config("role"), field: "hires", default: || serde_json::json!(false) },
            Step::Custom(steps::roles::recruiter_hires),
            Step::Add { at: Target::RunMember, field: "hires", default: || serde_json::json!(false) },
        ],
    },
    Migration {
        version: 28,
        name: "默认数字员工只留两个组：「产品上线」改名「产品研发」，去掉通用数字员工和「通用」组（工作区在用或改过的留给用户）",
        steps: &[Step::Home(steps::roles::retire_generalist)],
    },
    Migration {
        version: 29,
        name: "MCP 路由一个任务只运行每个服务器一次：命令启动的服务器去掉「每个会话单独运行」（process）",
        steps: &[Step::Custom(steps::library::drop_mcp_process)],
    },
    Migration {
        version: 30,
        name: "Run 的 loop_id 只表示派出它的值班：值班自己的会话 Run 不再记 loop_id，由值班的 run 找到",
        steps: &[Step::Sql("UPDATE runs SET loop_id = NULL WHERE kind = 'loop';")],
    },
    Migration {
        version: 31,
        name: "收件箱的「稍后」和「忽略」记在服务端（inbox_marks），每个客户端看到同一个收件箱",
        steps: &[Step::Sql(
            "CREATE TABLE IF NOT EXISTS inbox_marks (key TEXT PRIMARY KEY, snoozed_until INTEGER, ignored INTEGER NOT NULL DEFAULT 0);",
        )],
    },
    Migration {
        version: 32,
        name: "默认数字员工按中国企业家命名：产品研发组的 5 位换成新名字和拼音 id，没改过名字的跟着换",
        steps: &[Step::Home(steps::roles::name_default_roles_after_people)],
    },
    Migration {
        version: 33,
        name: "默认的质量工程师改名雷军：id 换成 lei-jun，名字还是张瑞敏的跟着换",
        steps: &[Step::Home(steps::roles::rename_people)],
    },
    Migration {
        version: 34,
        name: "团队记忆：笔记记下依据的文件和写的时候读没读过外部内容，改写和整理删掉的旧版本留在修订历史里（memory_revisions）",
        steps: &[Step::Custom(steps::memories::add_note_history)],
    },
    Migration {
        version: 35,
        name: "Run 表加索引：列表按类型和创建时间读，排队名次按状态和创建时间数，不再每次扫整张表",
        steps: &[Step::Sql(
            "CREATE INDEX IF NOT EXISTS runs_listed ON runs (kind, created_at, id);
             CREATE INDEX IF NOT EXISTS runs_queue ON runs (status, created_at, id);",
        )],
    },
    Migration {
        version: 36,
        name: "个人助理：信息源收集的条目、它对用户的记忆、整理文件夹的方案、待办、对话和简报、它做过的事",
        steps: &[Step::Sql(
            "CREATE TABLE IF NOT EXISTS assistant_items (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, UNIQUE (source, key));
             CREATE INDEX IF NOT EXISTS assistant_items_at ON assistant_items (at);
             CREATE TABLE IF NOT EXISTS assistant_memory (
                 id TEXT PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, basis TEXT NOT NULL,
                 created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_proposals (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, title TEXT NOT NULL, why TEXT NOT NULL, ops TEXT NOT NULL,
                 status TEXT NOT NULL, created_at INTEGER NOT NULL, decided_at INTEGER);
             CREATE TABLE IF NOT EXISTS assistant_todos (
                 id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_messages (
                 id TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS assistant_messages_at ON assistant_messages (at);
             CREATE TABLE IF NOT EXISTS assistant_log (
                 id TEXT PRIMARY KEY, kind TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, undone_at INTEGER);
             CREATE INDEX IF NOT EXISTS assistant_log_at ON assistant_log (at);",
        )],
    },
    Migration {
        version: 37,
        name: "助理可以改名字：设置加 name，已有的为空（叫 Janus）",
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_set(data, '$.name', '') WHERE kind = 'assistant' AND json_extract(data, '$.name') IS NULL;",
        )],
    },
    Migration {
        version: 38,
        name: "值班的时间表不再各存时区，都按 Janus 的时区（通用设置里选，默认跟随系统）到点",
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_remove(data, '$.schedule.tz') WHERE kind = 'loop' AND json_type(data, '$.schedule') = 'object';",
        )],
    },
    Migration {
        version: 39,
        name: "助理写的每份简报在「它做过的事」里各记一行，删掉简报后这一行还在，当天也不再重写",
        steps: &[Step::Sql(
            "INSERT OR IGNORE INTO assistant_log (id, kind, data, at, undone_at)
             SELECT 'l' || id, 'brief', json_object('brief', id), at, NULL FROM assistant_messages WHERE kind = 'brief';",
        )],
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
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_remove(json_set(data, '$.organizeMinutes',
               CASE CAST(json_extract(data, '$.organizeEvery') AS INTEGER) WHEN 0 THEN 1440 WHEN 12 THEN 480
               ELSE CAST(json_extract(data, '$.organizeEvery') AS INTEGER) * 60 END), '$.organizeEvery')
             WHERE kind = 'assistant';",
        )],
    },
    Migration {
        version: 42,
        name: "助理的 Agent 会话也读 Janus 自己的对话和团队里用户说的话：信息源加 janus，已有的会话信息源两个都读，其他种类为空",
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_set(data, '$.janus',
               CASE json_extract(data, '$.kind') WHEN 'sessions' THEN json('[\"chats\",\"teams\"]') ELSE json('[]') END)
             WHERE kind = 'assistant_source';",
        )],
    },
    Migration {
        version: 43,
        name: "助理的系统通知每分钟读一次：读到的每个版本存成证据，记下读到了哪里和看到的缺口；读哪些应用改成每个应用一档，原来勾上的都是「只收集」；以前收进来的 Janus 自己的通知删掉",
        steps: &[Step::Sql(
            "CREATE TABLE IF NOT EXISTS assistant_evidence (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, record TEXT NOT NULL, record_by TEXT NOT NULL,
                 digest TEXT NOT NULL, title TEXT, subtitle TEXT, body TEXT, thread TEXT,
                 delivered_at INTEGER NOT NULL, observed_at INTEGER NOT NULL, UNIQUE (source, record_by, record, digest));
             CREATE INDEX IF NOT EXISTS assistant_evidence_delivered ON assistant_evidence (source, delivered_at);
             CREATE TABLE IF NOT EXISTS assistant_notice_cursors (
                 source TEXT PRIMARY KEY, delivered REAL NOT NULL, rec_id INTEGER NOT NULL, file INTEGER NOT NULL,
                 high_rec INTEGER, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_gaps (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, kind TEXT NOT NULL, first INTEGER, last INTEGER, at INTEGER NOT NULL);
             UPDATE configs SET data = json_set(data, '$.apps', json((
                 SELECT json_group_array(json_object('app', value, 'tier', 'collect',
                     'since', CAST(strftime('%s', 'now') AS INTEGER) * 1000))
                 FROM json_each(configs.data, '$.apps'))))
             WHERE kind = 'assistant_source' AND json_type(data, '$.apps') = 'array';
             DELETE FROM assistant_items WHERE title LIKE 'io.github.duoyuli.janus · %' AND source IN (
                 SELECT id FROM configs WHERE kind = 'assistant_source' AND json_extract(data, '$.kind') = 'notifications');",
        )],
    },
    Migration {
        version: 44,
        name: "助理接微信：对话的消息记来源（已有的都是应用里的），新增微信的连接、收过的微信消息和每条微信消息的回答发回去没有",
        steps: &[
            Step::Custom(steps::steward::messages_say_where),
            Step::Sql(
                "CREATE TABLE IF NOT EXISTS assistant_weixin (
                     id TEXT PRIMARY KEY, bot_id TEXT NOT NULL, user_id TEXT NOT NULL, base_url TEXT NOT NULL,
                     protocol TEXT NOT NULL, consented_at INTEGER NOT NULL, connected_at INTEGER NOT NULL,
                     cursor TEXT NOT NULL, last_in INTEGER, lapse TEXT, lapsed_at INTEGER);
                 CREATE TABLE IF NOT EXISTS assistant_weixin_seen (id TEXT PRIMARY KEY, at INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_weixin_replies (
                     said TEXT PRIMARY KEY, reply TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);",
            ),
        ],
    },
    Migration {
        version: 45,
        name: "助理会主动判断：应用可以设成「主动判断」，新通知成为事件，空闲时一批批判断，要告诉你的写进对话，安静时段和没处理成的列进「留下的事」；设置加主动提醒开关（开）和安静时段（22:00–08:00）",
        steps: &[
            Step::Sql(
                "CREATE TABLE IF NOT EXISTS assistant_grant (id INTEGER PRIMARY KEY CHECK (id = 1), n INTEGER NOT NULL);
                 INSERT OR IGNORE INTO assistant_grant (id, n) VALUES (1, 0);
                 CREATE TABLE IF NOT EXISTS assistant_events (
                     id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, evidence TEXT NOT NULL UNIQUE,
                     delivered_at INTEGER NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
                     held TEXT, dropped TEXT);
                 CREATE INDEX IF NOT EXISTS assistant_events_created ON assistant_events (created_at);
                 CREATE TABLE IF NOT EXISTS assistant_batches (
                     id TEXT PRIMARY KEY, state TEXT NOT NULL, created_at INTEGER NOT NULL, receipt TEXT);
                 CREATE TABLE IF NOT EXISTS assistant_batch_members (
                     batch TEXT NOT NULL, event TEXT NOT NULL, PRIMARY KEY (batch, event));
                 CREATE INDEX IF NOT EXISTS assistant_batch_members_event ON assistant_batch_members (event);
                 CREATE TABLE IF NOT EXISTS assistant_attempts (
                     id TEXT PRIMARY KEY, batch TEXT NOT NULL, grant_n INTEGER NOT NULL, api TEXT NOT NULL,
                     base_url TEXT NOT NULL, model TEXT NOT NULL, requests INTEGER NOT NULL,
                     started_at INTEGER NOT NULL, ended_at INTEGER, outcome TEXT, error TEXT);
                 CREATE INDEX IF NOT EXISTS assistant_attempts_batch ON assistant_attempts (batch);
                 CREATE TABLE IF NOT EXISTS assistant_decisions (
                     event TEXT PRIMARY KEY, batch TEXT NOT NULL, attempt TEXT NOT NULL, kind TEXT NOT NULL,
                     why TEXT, note TEXT, grp INTEGER, message TEXT, at INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_digests (
                     id TEXT PRIMARY KEY, at INTEGER NOT NULL, message TEXT, more INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_digest_members (digest TEXT NOT NULL, event TEXT NOT NULL UNIQUE);
                 CREATE TABLE IF NOT EXISTS assistant_tells (
                     message TEXT PRIMARY KEY, title TEXT NOT NULL, next TEXT, evidence TEXT NOT NULL);",
            ),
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
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_set(data, '$.apps', json((
                 SELECT json_group_array(CASE WHEN json_extract(value, '$.tier') = 'judge_always'
                     THEN json_set(value, '$.tier', 'judge') ELSE json(value) END)
                 FROM json_each(configs.data, '$.apps'))))
             WHERE kind = 'assistant_source' AND json_type(data, '$.apps') = 'array'
               AND EXISTS (SELECT 1 FROM json_each(configs.data, '$.apps') WHERE json_extract(value, '$.tier') = 'judge_always');",
        )],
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
            Step::Sql(
                "CREATE TABLE IF NOT EXISTS assistant_weixin_briefs (
                     brief TEXT PRIMARY KEY, outcome TEXT NOT NULL, at INTEGER NOT NULL);",
            ),
            Step::Add { at: Target::Config("assistant"), field: "briefWeixin", default: || serde_json::json!(false) },
        ],
    },
    Migration {
        version: 49,
        name: "助理能把事交给团队：设置加上每个工作区让不让它派（已有的都不让），记下它起草和派出的任务、团队那边的动态",
        steps: &[
            Step::Sql(
                "CREATE TABLE IF NOT EXISTS assistant_delegations (
                     id TEXT PRIMARY KEY, said TEXT NOT NULL, via TEXT NOT NULL, said_at INTEGER NOT NULL,
                     words TEXT NOT NULL, workspace TEXT NOT NULL, goal TEXT NOT NULL, context TEXT NOT NULL,
                     state TEXT NOT NULL, why TEXT, code INTEGER, run TEXT,
                     created_at INTEGER NOT NULL, decided_at INTEGER);
                 CREATE INDEX IF NOT EXISTS assistant_delegations_run ON assistant_delegations (run);
                 CREATE TABLE IF NOT EXISTS assistant_team_notes (
                     message TEXT PRIMARY KEY, run TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
                     n INTEGER NOT NULL, key TEXT, weixin TEXT, weixin_at INTEGER, UNIQUE (run, seq));",
            ),
            Step::Add { at: Target::Config("assistant"), field: "teams", default: || serde_json::json!({}) },
        ],
    },
    Migration {
        version: 50,
        name: "对话可以直接和 Agent 聊、在用户的项目文件夹里做：对话的快照记下和谁、在哪（已有的都是和数字员工、在自己的目录里）",
        steps: &[Step::Sql(
            "UPDATE runs SET config = json_set(config, '$.chat', json('{\"with\":\"role\",\"dir\":\"own\"}'))
             WHERE kind = 'chat' AND json_type(config, '$.chat') IS NULL;",
        )],
    },
    Migration {
        version: 51,
        name: "Pi 的 API Key 改为和 Codex 一样的自定义 API（接口格式、Base URL、API Key、默认模型）：环境变量里只有 DeepSeek、Anthropic 或 OpenAI 一个 Key 的换成对应的地址和格式，其余的变量留在环境变量里、等用户补上 Base URL",
        steps: &[Step::Home(steps::agents::pi_custom_api)],
    },
    Migration {
        version: 52,
        name: "助理对你的了解改成 Wiki（文件在 Janus home 的 data/assistant/wiki，Git 记历史）：「关于我」的记忆和它的记录删掉；待办改成跟进，可以记下是哪个团队的事、派出去的任务；新增 Wiki 引用的证据和给你写的内容提的建议",
        steps: &[
            Step::Sql(
            "DROP TABLE IF EXISTS assistant_memory;
             DELETE FROM assistant_log WHERE kind = 'memory';
             CREATE TABLE IF NOT EXISTS assistant_follow_ups (
                 id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL,
                 team TEXT, page TEXT, run TEXT);
             UPDATE assistant_log SET kind = 'follow_up',
                 data = json_set(json_remove(data, '$.todo'), '$.followUp', json_extract(data, '$.todo'))
             WHERE kind = 'todo';
             CREATE TABLE IF NOT EXISTS assistant_citations (
                 id TEXT PRIMARY KEY, item TEXT NOT NULL, source TEXT NOT NULL, title TEXT NOT NULL, quote TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_suggestions (
                 id TEXT PRIMARY KEY, page TEXT NOT NULL, item TEXT, action TEXT NOT NULL, was TEXT NOT NULL,
                 text TEXT NOT NULL, why TEXT NOT NULL, refs TEXT NOT NULL, state TEXT NOT NULL,
                 created_at INTEGER NOT NULL, decided_at INTEGER);
             CREATE INDEX IF NOT EXISTS assistant_suggestions_open ON assistant_suggestions (state, created_at);",
            ),
            Step::Custom(steps::steward::todos_become_follow_ups),
        ],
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
        steps: &[Step::Sql(
            "UPDATE configs SET data = json_set(data, '$.organizeMinutes',
               CASE WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 20 THEN 15
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 45 THEN 30
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 90 THEN 60
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 180 THEN 120
                    ELSE 240 END)
             WHERE kind = 'steward' AND json_extract(data, '$.organizeMinutes') IS NOT NULL;",
        )],
    },
    Migration {
        version: 56,
        name: "管家给你写的内容提的建议按页的路径记（同名的两页分得开）；每份简报记下当时收进了多少条，删掉每次收集的记录；记下整理读到了哪里（Wiki 已经写过的，从升级时接着读）；整理文件夹的记录记下当时的文件夹",
        steps: &[
            Step::Home(steps::steward::suggestions_name_pages_by_path),
            Step::Custom(steps::steward::briefs_keep_what_came_in),
            Step::Sql(
                "INSERT INTO steward_log (id, kind, data, at)
                 SELECT 'l-organized-56', 'organized',
                        json_object('since', CAST(strftime('%s', 'now') AS INTEGER) * 1000,
                                    'until', CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'count', 0),
                        CAST(strftime('%s', 'now') AS INTEGER) * 1000
                 WHERE EXISTS (SELECT 1 FROM steward_log WHERE kind = 'wiki')
                   AND NOT EXISTS (SELECT 1 FROM steward_log WHERE kind = 'organized');",
            ),
            Step::Sql(
                "UPDATE steward_log SET data = json_set(data, '$.path',
                        (SELECT json_extract(c.data, '$.path') FROM configs c
                         WHERE c.kind = 'steward_source' AND c.id = json_extract(steward_log.data, '$.source')))
                 WHERE kind = 'applied' AND json_type(data, '$.path') IS NULL;",
            ),
        ],
    },
    Migration {
        version: 57,
        name: "管家不再整理文件夹：删掉整理方案（steward_proposals）和操作记录里提方案、按方案整理的行，文件夹信息源去掉「允许提整理方案」（organize），只读",
        steps: &[Step::Sql(
            "DROP TABLE IF EXISTS steward_proposals;
             DELETE FROM steward_log WHERE kind IN ('proposed', 'applied');
             UPDATE configs SET data = json_remove(data, '$.organize') WHERE kind = 'steward_source';",
        )],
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
            Step::Sql(
                "CREATE TABLE IF NOT EXISTS steward_skipped (
                   source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, who TEXT NOT NULL,
                   why TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, PRIMARY KEY (source, key));
                 CREATE INDEX IF NOT EXISTS steward_skipped_seen ON steward_skipped (seen_at);",
            ),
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
];

/// The data version this build reads and writes.
pub fn latest() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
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

/// Backups kept in `<home>/backups`; older ones are removed.
const KEEP_BACKUPS: usize = 5;

/// Bring a database to `latest()`. A database with data is copied to `backups/` of its home first;
/// each migration runs in its own transaction with its version. A database from a newer Janus is
/// refused: this build does not know what that data means and could damage it.
pub fn upgrade(conn: &mut Connection, layout: Option<&Layout>) -> Result<Report> {
    let fresh: i64 = conn.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table'", [], |r| r.get(0))?;
    let from: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    // Only a database at version 0 (new, or from before migrations) still needs the baseline:
    // later ones have it already, and running it again would bring back tables a migration dropped.
    if from == 0 {
        conn.execute_batch(BASELINE)?;
    }
    let to = latest();
    if from > to {
        let backups = layout.map(|l| l.backups().display().to_string()).unwrap_or_default();
        bail!(
            "这份数据来自更新的 Janus（数据版本 {from}，这个版本的 Janus 只支持到 {to}）。请升级 Janus；要退回这个版本，先从 {backups} 恢复升级前的备份。"
        );
    }
    let mut report = Report { from, to, backup: None, applied: vec![] };
    if from == to {
        return Ok(report);
    }
    if fresh > 0
        && let Some(layout) = layout
    {
        report.backup = Some(backup(conn, layout, from)?);
    }
    for m in MIGRATIONS.iter().filter(|m| m.version > from) {
        let tx = conn.transaction()?;
        let mut changed = 0;
        for step in m.steps {
            changed += apply(&tx, step, layout.map(Layout::home))
                .with_context(|| format!("数据升级 {}「{}」失败", m.version, m.name))?;
        }
        tx.pragma_update(None, "user_version", m.version)?;
        tx.commit()?;
        report.applied.push((m.version, m.name, changed));
    }
    Ok(report)
}

/// Copy the database to `backups/janus-v<version>-<ms>.db` and keep the newest few.
fn backup(conn: &Connection, layout: &Layout, version: u32) -> Result<PathBuf> {
    let dir = layout.backups();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("janus-v{version}-{}.db", crate::util::now_ms()));
    conn.execute("VACUUM INTO ?1", params![path.to_string_lossy()]).context("升级前备份数据库失败")?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("janus-v") && n.ends_with(".db"))
        })
        .collect();
    old.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let excess = old.len().saturating_sub(KEEP_BACKUPS);
    for p in old.into_iter().take(excess) {
        let _ = std::fs::remove_file(p);
    }
    Ok(path)
}

fn apply(tx: &Transaction, step: &Step, home: Option<&Path>) -> Result<usize> {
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
        Step::Home(f) => f(tx, home),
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
                let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
                let mut any = false;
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
        let Ok(mut data) = serde_json::from_str::<Value>(&data) else { continue };
        let Some(o) = data.as_object_mut() else { continue };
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
/// run and anything still not in the latest shape afterwards. The database itself is untouched.
pub fn dry_run(db: &Path) -> Result<String> {
    if !db.exists() {
        return Ok(format!("{} 不存在：第一次启动时直接建成数据版本 {}。\n", db.display(), latest()));
    }
    let copy = std::env::temp_dir().join(format!("janus-dry-run-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&copy);
    Connection::open(db)?.execute("VACUUM INTO ?1", params![copy.to_string_lossy()])?;
    let result = (|| {
        let mut conn = Connection::open(&copy)?;
        let report = upgrade(&mut conn, None)?;
        Ok::<_, anyhow::Error>((report, problems(&conn)?))
    })();
    let _ = std::fs::remove_file(&copy);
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

/// Every stored setup object and run member that does not have the latest shape, as
/// `kind id: problem`.
pub fn problems(conn: &Connection) -> Result<Vec<String>> {
    let mut out = vec![];
    let configs: Vec<(String, String, String)> = conn
        .prepare("SELECT kind, id, data FROM configs ORDER BY kind, id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (kind, id, data) in configs {
        let data: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
        let problems = match ConfigKind::parse(&kind) {
            Some(k) => crate::data_shape::check(k, &data),
            None => vec![format!("没有登记的设置类型 {kind}")],
        };
        out.extend(problems.into_iter().map(|p| format!("{kind} {id}: {p}")));
    }
    let runs: Vec<(String, String)> = conn
        .prepare("SELECT id, config FROM runs ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in runs {
        let config: Value = serde_json::from_str(&config).unwrap_or(Value::Null);
        for m in config["team"].as_array().into_iter().flatten() {
            out.extend(
                crate::data_shape::check_member(m)
                    .into_iter()
                    .map(|p| format!("run {id} 成员 {}: {p}", m["id"].as_str().unwrap_or("?"))),
            );
        }
    }
    Ok(out)
}

mod relocate;
mod steps;
#[cfg(test)]
mod tests;
