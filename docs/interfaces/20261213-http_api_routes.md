# HTTP API：路由表

本文列出编排器注册的全部 HTTP 路由，按服务的对象分组，每条一行说明，并链接到详细的说明。鉴权、通用约定，以及设置对象、资源库、运行组件、读文件和时区的接口见 [HTTP API](20261031-http_api.md)，Run 的接口见 [HTTP API：Run](20261206-http_api_runs.md)，对话、值班和项目记忆的接口见 [HTTP API：Solo](20261216-http_api_solos.md)，Run 的视图和收件箱见 [HTTP API：Run 的视图与收件箱](20261206-http_api_run_views.md)，用量见[用量](20261213-usage.md)，管家的接口见 [HTTP API：管家](20261206-http_api_steward.md)。架构测试 `the_route_table_lists_every_route`（`backend/crates/janus-architecture/tests/architecture.rs`）核对这些表和服务注册的路由一致。

## 导航

- [应用、语言和时区](#routes_meta)
- [Agent、数字员工、项目和团队预设](#routes_setup)
- [运行组件和资源库](#routes_library)
- [本机环境和问题反馈](#routes_host)
- [Run 和 Solo](#routes_runs)
- [对话](#routes_chats)
- [值班和项目记忆](#routes_loops)
- [管家](#routes_steward)
- [Artifact 页面和看板 MCP](#routes_pages)

<a id="routes"></a>
## 路由

下面各表之外的路径都返回 404。

路由跟着功能注册：语言和时区在 `backend/crates/janus-kernel/src/api.rs`，Agent 这部分的（保存 Agent、运行组件、本机环境、Agent 的环境变量和模板、复制本机配置、新 Agent 的 id、用量和价格）在 `backend/crates/janus-agents/src/api.rs`，资源库这部分的（`/api/library/…`，保存和删除数字员工、项目、团队预设，数字员工的头像、文件、分组、绑定、历史版本和统计，项目的共享资料草稿）在 `backend/crates/janus-library/src/api.rs`，Agent 的配置检查和登录在 `backend/crates/janus-session/src/api.rs`，设置页、项目文件夹的检查和数字员工编辑器的草稿在 `backend/crates/janus-setup/src/api.rs`，目标 Run 的 MCP 服务在 `backend/crates/janus-runs/src/api.rs`，开始一件事和开始页在服务的 `backend/src/api/start.rs`，一条记录的视图、新打开的行、输入框的建议、会话的资源和用量账本、记录的事件流和文件在 `backend/crates/janus-view/src/api.rs`（由服务挂在 `/api/runs`、`/api/solos` 两个前缀下），侧栏、列表、收件箱、删除 Agent（要先问有没有 Run 或 Solo 还占着它）和记录页的读取、操作、删除、导出在 `backend/crates/janus-holding/src/api.rs`（记录页同样挂在两个前缀下），管家的在 `backend/crates/janus-steward/src/api.rs`，全局事件流在 `backend/crates/janus-kernel/src/api.rs`，反馈问题的日志在 `backend/crates/janus-agents/src/api.rs`；同时用到几个叶子包的（服务的 meta 和 `janus status`、对话的草稿、Artifact 的页面）在组合根的 `backend/src/api/`；`backend/src/api/mod.rs` 的 `router` 把它们合并起来。架构测试按这些文件核对下面的表。

一条记录在它的归属下读写：目标 Run 在 `/api/runs/{id}/…`，[Solo](../decisions/20261210-solos_and_session_layer.md)（对话、值班的会话、整理）在 `/api/solos/{id}/…`，两组共用一份实现，路由也只写一份（`record_pages`，分别挂在两个前缀下）；id 不属于这个前缀时返回 404，和不存在一样（`owned_by`）。MCP 服务和 Artifact 页面的路径里的 `{owner}` 是 `run` 或 `solo`，同样要和会话或记录的归属一致。

<a id="routes_meta"></a>
### 应用、语言和时区

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/meta` | Agent 类型定义（`kinds`）、服务的发布版本（`version`，打包时的 `JANUS_VERSION`，从源码构建时是 crate 版本）、数据版本（`dataVersion`，见[数据升级](../architecture/20261213-data_migrations.md#migrations)）、Janus home（`home`）、每个 Agent 自己的目录所在的位置（`agentsDir`，用 `~` 写的，Agent 编辑器显示 `<agentsDir>/<id>`），以及现在有 Agent 在干活的 Run（`atWork`，Run id 列表：还没交付的目标、正在执行或等着自动重试的子任务、一轮还没结束的会话；会话开着但在等人不算；另加正在克隆的项目的 id）和管家是不是正在做事（`stewardAtWork`）；应用自动更新等前一个为空、后一个为 `false` 再重开，见 [macOS 应用](../architecture/20261031-frontend.md#auto_update)。还有审计日志的筛选（`auditCategories`：每种事件类型显示在哪一类下，`subtasks`、`messages`、`outputs`、`decisions` 或 `progress`，`EventKind::audit_category`；客户端按它筛选，不自己按类型判断） |
| GET | `/api/language` | 应用当前的语言 `{"language": ...}`，取 `zh` 或 `en`：之后创建的 Run 给 Agent 的文字用这种语言，没有设置过时为 `zh`，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language) |
| GET | `/api/time-zone?lang=` | Janus 的时区和可选的时区，见[时区](20261031-http_api.md#time_zone) |
| PUT | `/api/time-zone` | 选时区 `{"zone": "Asia/Shanghai"}`，空字符串跟随系统，见[时区](20261031-http_api.md#time_zone) |
| GET / PUT | `/api/other-devices` | 读、改别的设备能不能看 Artifact 页面，见[别的设备](20261031-http_api.md#other_devices) |
| PUT | `/api/language` | 应用告诉服务端它的语言 `{"language": "zh"}` 或 `{"language": "en"}`，返回同 GET；其他值返回 400。只有 Mac 应用发它 |

<a id="routes_setup"></a>
### Agent、数字员工、项目和团队预设

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/projects/inspect?path=&lang=` | 检查一个文件夹：是否存在、是否 Git 仓库、当前分支、未提交改动数，以及按 `lang` 写好的一行 `text`（新建项目时显示的「✓ Git 仓库 · 当前分支 …」「目录不存在」等） |
| GET | `/api/agents/local-config?kind=&source=` | 预览 Agent 的「复制本机配置」会复制哪些文件和变量，不含值 |
| GET | `/api/agents/new-id?kind=&name=` | 根据类型和名字建议一个 Agent ID |
| GET | `/api/agents/{id}/env` | Agent 环境变量的全部值，私有值从凭据文件读出：`{"env": {"NAME": "value"}, "envText"}`，供编辑器显示 |
| POST | `/api/agents/env-template` | 把认证方式的模板里还没设置的变量加到环境变量末尾，见[设置对象](20261031-http_api.md#setup) |
| GET | `/api/setup?lang=` | 一次返回 `agents`、`employees`、`projects`、`presets` 和设置页的文字，见[设置对象](20261031-http_api.md#setup) |
| GET | `/api/setup-status?lang=` | 只有本机应用：`janus status` 打印的设置和还差的事，见[命令行：现状](20261205-cli.md#status) |
| POST | `/api/setup/agents`、`/api/setup/employees`、`/api/setup/projects`、`/api/setup/presets` | 新建或更新设置对象，见[设置对象](20261031-http_api.md#setup) |
| DELETE | `/api/setup/clones/{id}` | 取消一个进行中的克隆，或去掉一个没成功的；没有时返回 404，见[新项目的文件夹从哪里来](../domains/20261031-agents_and_employees.md#project_from) |
| DELETE | `/api/setup/agents/{id}`、`/api/setup/employees/{id}`、`/api/setup/presets/{id}` | 删除设置对象。还有 Run 或 Solo 占着的 Agent 不能删；预设、项目或值班还在用的数字员工和直接用着的 Agent 也不能删，提示里写明是哪个；预设总能删，用着它的改成[直接记下它的人](../domains/20261031-agents_and_employees.md#preset_delete) |
| GET | `/api/setup/projects/{id}/deletion?lang=` | 删除这个项目之前给用户确认的话：`{title, text, warnings}`，见[删除项目](../domains/20261031-agents_and_employees.md#project_delete)。没有这个项目时返回 404 |
| DELETE | `/api/setup/projects/{id}?lang=` | 删除项目和 Janus 为它存的一切，删完才返回：`{ok, note}`，`note` 写没合并的改动存到了哪里，没有时为 `null`。有的没删掉时返回错误，之后接着删；没有这个项目时返回 404 |
| GET | `/api/leftovers/deletion?lang=` | 同上，对以前移除的项目留下的全部记录；没有时返回 404 |
| DELETE | `/api/leftovers?lang=` | 一次删除以前移除的项目留下的全部记录，返回和删除项目相同 |
| POST | `/api/employees/{id}/archive`、`/api/employees/{id}/unarchive` | 归档、恢复数字员工，返回保存后的数字员工；预设、项目或值班还在用的不能归档，提示里写明是哪个；数字员工不存在返回 404。见[归档](../domains/20261031-agents_and_employees.md#archived_employees) |
| GET | `/api/employees/tidy?lang=` | 招聘顾问整理名单的建议，还没决定的：`{title, line, suggestions: [{n, title, why, action, merge 或 archive}]}`，`merge` 是 `{from: [人], into: 人, duty}`（`duty` 是 `into` 的新职责，不改为空），`archive` 是 `{who: 人}`，人是 `{id, name, hue, avatar}`；`title` 和 `line` 写在这块上面，没有建议时为空，`action` 是接受按钮的文字。见[整理名单](../domains/20261031-agents_and_employees.md#tidy) |
| POST | `/api/employees/tidy/{n}?lang=` | 决定一条建议：body 是 `{accept}`。返回 `{text}`，做了什么的一句话，不要时为 `null`；已经处理过、被新的一批替换或做不成时返回 400，什么都不改 |
| POST | `/api/employees/tidy/ask` | 请招聘顾问看看名单：开一个和它的临时对话，返回 `{id}`；没有能整理名单的数字员工时返回 400 |
| GET | `/api/employees/{id}/avatar` | 数字员工的头像，`image/png`；没有图片文件时 404。见[头像](../domains/20261031-agents_and_employees.md#avatars) |
| PUT | `/api/employees/{id}/avatar` | 换上头像：body 是 `{"data": "<图片文件的 base64>"}`（可以带 `data:image/…;base64,` 前缀），PNG、JPEG、GIF、WebP 或 BMP，最大 20 MB；服务端从中间裁成正方形、缩到 256 像素、存成 PNG（是默认头像时原样保存），返回保存后的数字员工（`avatar` 是图片的哈希） |
| GET | `/api/faces` | 可以挑的默认头像：`{"faces": [哈希]}` |
| GET | `/api/faces/{hash}` | 一张默认头像，`image/png`；没有这张时 404 |
| GET | `/api/employees/{id}/history?lang=` | 数字员工的历史版本，新的在前：`{versions: [{version, title, when, by, reason, changed, current}]}`，`title`（「第 N 版」）、`when`、`by`（谁改的）、`changed`（改了哪些项）按 `?lang=` 写好，`current` 标出最新一版；数字员工不存在返回 404。见[历史版本](../domains/20261031-agents_and_employees.md#employee_history) |
| GET | `/api/employees/{id}/history/{version}?lang=` | 一版和上一版的对比：列表里的字段加上 `fields`（`[{field, label, before, after}]`，指令以外改了的项，改前改后都写好）和 `prompt`（指令按行对比，`[{change, text}]`，`change` 是 `same`、`added`、`removed` 或 `skipped`）；没有这一版返回 404 |
| POST | `/api/employees/{id}/history/{version}/restore` | 恢复到这一版：保存成新的一版，谁改的记为恢复，返回保存后的数字员工；和现在一样时不另记一版；没有这一版返回 404 |
| GET | `/api/employees/{id}/file` | 数字员工的文件（`text/markdown`），导出用，见[数字员工文件](../domains/20261031-agents_and_employees.md#employee_files) |
| POST | `/api/employees/draft?lang=` | 数字员工编辑器的草稿算出的显示内容（`canLead`、权限模式、职责相近的人等），见[设置对象](20261031-http_api.md#setup) |
| POST | `/api/employee-groups/rename` | 整组改名：`{from, to}`，返回 `{moved}`。见[分组](../domains/20261031-agents_and_employees.md#employee_groups) |
| POST | `/api/employees/{id}/bind` | 改一个数字员工用的 Agent（`janus employee bind`）：`{agent?, model?, effort?, permission?, controls?, lead?}`，只改给出的项；换 Agent 时清空模型、强度和控制项；数字员工不存在返回 404，返回保存后的数字员工 |
| POST | `/api/employee-groups/bind` | 整组改用一个 Agent：`{group, agent}`（`group` 为空表示未分组的），返回保存后的数字员工 |
| POST | `/api/employees/{id}/seed` | 默认数字员工改过的职责或指令有新版默认文本时，采用或保留：body 是 `{field: "desc" 或 "prompt", adopt: true 或 false}`，返回保存后的数字员工。见[默认数字员工](../domains/20261031-agents_and_employees.md#product_launch_employees) |
| POST | `/api/agents/{id}/check` | 在后台启动配置检查，立即返回 Agent（检查的进度写在它上面） |
| POST | `/api/agents/{id}/quota/clear` | 额度已经好了：清掉 Agent 的 `outOfQuotaAt`，返回保存后的 Agent；Agent 不存在返回 404。见[额度用完](../domains/20261031-run_lifecycle.md#quota) |
| POST | `/api/agents/{id}/login` | 开始[登录账号](../domains/20261031-agents_and_employees.md#account_login)，立即返回；已经在登录时什么也不做，认证方式不用登录的返回 400。Antigravity 的账号整台 Mac 共用，请求体要有 `{"confirmed": true}`，没有时返回 400；另一个 Antigravity Agent 正在登录时也返回 400 |
| POST | `/api/agents/{id}/login/cancel` | 取消进行中的登录；没有在登录时什么也不做 |
| GET | `/api/employees/stats?lang=` | 最近的 Run 中各数字员工的子任务统计，见[数字员工的执行统计](../domains/20261031-agents_and_employees.md#employee_stats) |
| POST | `/api/projects/{id}/shared-context/draft` | 打开共享资料时的草稿：请求体 `{lines}`（负责人的建议或一条记忆），返回 `{text, limit}`，`text` 是保存的共享资料末尾加上这些行（每行一个 `- `），还没保存；`limit` 是共享资料的字数上限。采纳建议、把记忆加入共享资料时都用它 |

<a id="routes_library"></a>
### 运行组件和资源库

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/runtimes?lang=` | 运行组件的安装状态、版本和进行中的任务，每个带按 `lang` 写好的 `line`，见 [运行组件](20261031-http_api.md#adapters) |
| POST | `/api/runtimes/{id}/{action}?lang=` | 安装（`install`）或切换并固定版本（`use`），其他 `action` 返回 404 |
| GET | `/api/runtimes/{id}/log` | 这个运行组件的安装和升级记录（纯文本），`id` 为 `computer-use` 时是操作电脑的程序的，见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| POST | `/api/computer-use/prepare` | 在后台重新准备 Codex 操作电脑的程序，立即返回；结果在 `GET /api/setup` 每个 Agent 的 `computerUse` 里，见[操作电脑的程序](../architecture/20261031-runtimes.md#computer_use) |
| GET | `/api/library?lang=` | 资源库：全部资源和 Git 来源，带界面上的文字，见[资源库](20261031-http_api.md#library) |
| GET | `/api/library/resources/{id}?lang=` | 一项资源；Skill 带 `content`（`SKILL.md` 全文） |
| DELETE | `/api/library/resources/{id}` | 删除资源：选了它的数字员工一并去掉它，各 Run 里正在运行的这个服务器停掉 |
| POST | `/api/library/resources/{id}/refresh?lang=` | 从原目录重新复制一个从本机目录导入的 Skill，返回它，`text` 是按 `lang` 写好的结果（变了没有） |
| POST | `/api/library/skills` | 新建 Skill，body：`{"name", "description", "content"}` |
| PUT | `/api/library/skills/{id}` | 编辑在 Janus 中新建的 Skill，body 同上 |
| POST | `/api/library/skills/scan` | 预览本机目录中的 Skill，请求体为 `{"path": "..."}` |
| POST | `/api/library/skills/import` | 从本机目录复制 Skill，请求体见[本机目录导入](20261031-http_api.md#folder_skills) |
| POST | `/api/library/mcp` | 新建 MCP 服务器，body 见[资源库](20261031-http_api.md#library) |
| PUT | `/api/library/settings` | 资源库的设置，body：`{"autoUpdate": true \| false}`，打开或关掉 Git 来源的自动更新，返回同样的对象；打开时在后台更新已经有更新的来源，完成后全局事件流通知 `library`。当前值在 `GET /api/library` 的 `autoUpdate`，见 [Git 来源](../domains/20261116-resource_library.md#sources) |
| PUT | `/api/library/mcp/{id}` | 修改 MCP 服务器，body 同上 |
| POST | `/api/library/mcp/draft?lang=` | MCP 编辑器的一次编辑，由服务端算出草稿，见[资源库](20261031-http_api.md#library) |
| GET | `/api/library/mcp/{id}/draft?lang=` | 打开已有 MCP 服务器时编辑器的草稿，值也在里面，见 [ADR：MCP 服务器的值在编辑器里能看能改](../decisions/20261119-mcp_values_visible.md) |
| GET | `/api/library/recommended?lang=` | 资源库的推荐，见[资源库](20261031-http_api.md#library) |
| POST | `/api/library/recommended/add?lang=` | 加入一项推荐：body `{kind: "skill" \| "mcp", id}` |
| POST | `/api/library/mcp/import` | 导入粘贴的 MCP 配置，body：`{"text": "..."}`，返回 `{"resources", "warnings"}` |
| POST | `/api/library/mcp/{id}/warm` | 在后台重新准备一个 MCP 服务器，立即返回 |
| POST | `/api/library/sources` | 添加 Git 来源：拉取并列出可导入的内容，body：`{"url": "https://github.com/o/r"}` |
| POST | `/api/library/sources/check?lang=` | 立即检查所有来源的远端是否有新提交，返回 `{"sources", "autoUpdated", "text"}`，`text` 是按 `lang` 写好的结果（几个来源有更新、自动更新了哪些或都是最新的） |
| POST | `/api/library/sources/{id}/import` | 导入来源中的内容，body：`{"paths": [...]}` |
| POST | `/api/library/sources/{id}/update?lang=` | 重新拉取来源，更新从它导入的资源，返回 `{"source", "updated", "missing", "text"}`，`text` 是按 `lang` 写好的结果 |
| DELETE | `/api/library/sources/{id}` | 删除来源；资源库中还有来自它的资源时返回错误 |

<a id="routes_host"></a>
### 本机环境和问题反馈

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/host-env` | 本机环境：不带给 Agent 的路径（`hidden`：`path`、`why` 为 `agent`（默认的）/ `custom`（用户加的）、此刻本机有没有 `here`；在另一个路径里面的不列）、Janus 自己的数据在用户目录里的位置（`janus`，总不带给 Agent：默认位置 `.janus`，正在用的 Janus home 在用户目录的别处时也列出）、清单是否还是默认（`defaults`） |
| PUT | `/api/host-env` | 从此不带给 Agent 的是 `{"paths": [...]}`（用户目录下的路径，可带 `~/`，也可以是用户目录里的完整路径；`null` 回到默认清单），立即改动所有 Agent 和 MCP 服务器的隔离 HOME，返回同 GET；不在用户目录里的路径、Janus 自己的数据、用户加的路径在另一个路径里面时返回 400 |
| POST | `/api/host-env/try` | `{"command": "..."}` 用 `/bin/sh -c` 各跑一次（最多 20 秒）：以本机用户（Janus 的环境，`HOME` 为用户目录）和以 Agent 的方式（`tmp/host-probe/` 里和 Agent 一样链接到用户目录的沙箱），返回 `{"host": {"code", "output"}, "agent": {...}}`（输出最多 4000 个字符，没跑完时 `code` 为 `null`） |
| POST | `/api/feedback/logs?lang=` | 一个问题反馈时带上的日志，body `{"of": <Problem 的 logs>}`，返回 `{"text": "..."}`，见[问题的日志](20261031-http_api.md#feedback_logs) |

<a id="routes_runs"></a>
### Run 和 Solo

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| POST | `/api/start` | 开始一件事：一个人是对话，团队是任务，见[开始](20261206-http_api_runs.md#start) |
| POST | `/api/start/draft?lang=` | 开始页显示的东西：在哪做、会话选项、提醒和开始不了的原因，见[开始之前](20261206-http_api_runs.md#start_draft) |
| GET | `/api/sidebar?lang=` | 侧栏：每个项目最近做的和等用户的，临时对话，按状态分的组，和以前移除的项目留下的，见[侧栏](20261206-http_api_runs.md#sidebar) |
| GET | `/api/records?project=&loose=&leftovers=&loop=&cursor=&limit=&lang=` | 任务和对话合在一起的列表，从新到旧，一次一页，见[列表](20261206-http_api_runs.md#run_list) |
| GET | `/api/stream` | 全局事件流，见[全局事件流](20261206-http_api_runs.md#global_stream) |
| DELETE | `/api/runs/{id}`、`/api/solos/{id}` | 删除 Run 或 Solo 和它的全部数据，见[删除](20261206-http_api_runs.md#run_delete) |
| POST | `/api/prices/sync` | 立即从 models.dev 同步价格，见[模型价格](20261213-usage.md#prices) |
| GET | `/api/usage?period=&lang=` | 一段时间的用量和设置页显示的用量摘要，见[时间段用量](20261213-usage.md#period_usage) |
| GET | `/api/runs/{id}?after=&events=`、`/api/solos/{id}?after=&events=` | Run 详情；带 `after` 时只返回该 `seq` 之后的事件，`events=0` 时不带事件，见[详情](20261206-http_api_runs.md#run_detail) |
| GET | `/api/runs/{id}/stream?after=&lang=`、`/api/solos/{id}/stream?after=&lang=` | SSE 事件流，见[事件流](20261206-http_api_runs.md#sse) |
| POST | `/api/runs/{id}/actions`、`/api/solos/{id}/actions` | Run 操作 |
| GET | `/api/runs/{id}/export`、`/api/solos/{id}/export` | 导出事件为 NDJSON |
| GET | `/api/runs/{id}/usage?until=&lang=`、`/api/solos/{id}/usage?until=&lang=` | 这个 Run 的用量账本，见[用量账本](20261213-usage.md#run_usage) |
| GET | `/api/runs/{id}/view?until=&lang=&detail=&session=&events=&open=`、`/api/solos/{id}/view?until=&lang=&detail=&session=&events=&open=` | 这个 Run 由事件推出的状态、看板、审阅和每个会话，见[Run 的视图](20261206-http_api_run_views.md#run_view) |
| GET | `/api/runs/{id}/drawn?session=&open=&had=&until=&lang=&detail=`、`/api/solos/{id}/drawn?session=&open=&had=&until=&lang=&detail=` | 屏幕上那个会话里刚点开的行带来的事件和 `lines`，见[Run 的视图](20261206-http_api_run_views.md#run_view) |
| GET | `/api/runs/{id}/suggest?key=&draft=&lang=`、`/api/solos/{id}/suggest?key=&draft=&lang=` | 会话输入框对草稿的建议，见[输入框的建议](20261206-http_api_run_views.md#run_suggest) |
| GET | `/api/runs/{id}/resources?key=&lang=`、`/api/solos/{id}/resources?key=&lang=` | 会话从资源库拿到的 MCP 服务器和 Skill（`/janus:mcp`、`/janus:skills`），见[会话的资源](20261206-http_api_run_views.md#run_resources) |
| GET | `/api/runs/{id}/doc?path=`、`/api/solos/{id}/doc?path=` | 这个 Run 的 Markdown 文档或输出（纯文本），见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| GET | `/api/runs/{id}/doc/asset?doc=&path=`、`/api/solos/{id}/doc/asset?doc=&path=` | 文档链到的图片或 Markdown 文件，见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| GET | `/api/runs/{id}/image?path=`、`/api/solos/{id}/image?path=` | 随目标或消息贴进这个 Run 的图片，见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| GET | `/api/runs/{id}/diff?path=&q=&file=`、`/api/solos/{id}/diff?path=&q=&file=` | 这个 Run 的 diff 输出，按文件、代码块和行解析好，见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| POST | `/api/runs/{id}/diff/message`、`/api/solos/{id}/diff/message` | 把对一个 diff 的审阅意见写成一条消息，见[读 Run 的文件](20261031-http_api.md#run_files_read) |
| GET | `/api/inbox?lang=` | 所有 Run 等用户处理的事，见[收件箱](20261206-http_api_run_views.md#inbox) |
| POST | `/api/inbox/marks` | 推迟、拿回或忽略收件箱的一条，见[收件箱](20261206-http_api_run_views.md#inbox) |
| GET | `/api/runs/{id}/artifacts/{artifact}/link`、`/api/solos/{id}/artifacts/{artifact}/link` | 只给本机应用：一个 Artifact 最新一版的页面地址，见 [Artifacts](20261031-http_api.md#artifacts) |
| GET | `/api/runs/{id}/artifacts/{artifact}/devices`、`/api/solos/{id}/artifacts/{artifact}/devices` | 在别的设备上打开这个 Artifact 的链接，见 [Artifacts](20261031-http_api.md#artifacts) |

<a id="routes_chats"></a>
### 对话

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/chats/{id}/proposal?lang=` | <a id="proposed_employees"></a>对话里还没处理的数字员工提议，见[对话里提议的数字员工](../domains/20261120-chats.md#proposed_employees)：`{proposal, employees}`，`proposal` 是 `employees.proposed` 事件的 `seq`，`employees` 是 `[{n, id, name, duty, group, hue, lead, prompt, existing, change}]`，`n` 是从 1 开始的编号，`hue` 是没有图片时剪影的颜色，`existing` 是新的人同名的已有数字员工的 id；`change` 只有修改已有的人时才有：`{id, was, fields, summary}`，`id` 是要修改的数字员工，`was` 是它现在的样子（已经删除时为 `null`），`fields` 是这次改了的项（`name`、`duty`、`group`、`avatar`、`lead`、`instructions`），`summary` 是按 `?lang=` 写好的说明；`groups` 是 `[{group, title, employees}]`：这一批按设置里列数字员工的分组排好（有名字的分组按名字、未分组的在最后，`janus_library::employee::groups::employee_groups`），`title` 按 `?lang=` 写好，`employees` 是这一组的编号 `n`；没有时返回 `null` |
| POST | `/api/chats/{id}/proposal` | 保存提议里勾选的人：body 是 `{proposal, picks, edits, agent}`，`picks` 是勾选的编号，`edits` 可选，是用户改过的人（`{"<编号>": {name, duty, group, lead, prompt}}`，每位整份给出），服务端按提议的规则核对，`agent` 是新的人用的 Agent，可以为空；新的人创建，修改写到所指的数字员工身上（不动它的 Agent、模型和会话控制项）；返回新建和修改了的数字员工，并在对话里记 `employees.created`。`picks` 为空、提议已经处理过、被新的替换，编号不在这一批里，改过的人（包括没有勾选的）不合格，或勾选的修改所指的人已经删除（写明第几位）时返回 400，一个也不保存 |
| POST | `/api/chats/{id}/proposal/decline` | 不要这一批：body 是 `{proposal}`，在对话里记 `employees.declined`；已经处理过或被替换时返回 400 |

<a id="routes_loops"></a>
### 值班和项目记忆

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/loops?project=&lang=` | 所有项目（或一个项目）的值班和它们现在在做什么，见 [值班](20261216-http_api_solos.md#loops) |
| POST | `/api/projects/{id}/loops` | 在项目里新建值班 |
| GET | `/api/loops/schedule?cron=&lang=` | 检查一个时间表，返回接下来三次到点的时刻，见[值班](20261216-http_api_solos.md#loops) |
| PUT / DELETE | `/api/loops/{id}` | 修改（名字、谁来值班、提示、时间表、发现之后交给谁）、删除一个值班 |
| GET | `/api/loops/{id}/log?limit=&lang=` | 值班的日志：每次开工为什么、结果怎样、派出了什么，见[值班](20261216-http_api_solos.md#loops) |
| POST | `/api/loops/{id}/{action}` | `action` 是 `wake`（现在唤醒）、`pause`（暂停）或 `resume`（继续），其他的 404 |
| GET | `/api/projects/{id}/memories?lang=` | 项目记忆和它的整理，见[项目记忆](20261216-http_api_solos.md#memories) |
| POST | `/api/projects/{id}/memories/consolidate` | 现在整理项目记忆 |
| PUT / DELETE | `/api/memories/{id}` | 修改、删除一条记忆 |
| GET | `/api/memories/{id}/history?lang=` | 一条记忆的历史版本 |
| POST | `/api/memories/{id}/restore` | 恢复一条记忆的某个版本，或恢复整理删掉的记忆 |
| GET | `/api/memories/consolidations/{solo}?lang=` | 一次整理逐条改了哪些记忆 |
| POST | `/api/memories/consolidations/{solo}/undo` | 撤销一次整理 |

<a id="routes_steward"></a>
### 管家

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET / DELETE | `/api/steward?lang=&brief=` | 管家的视图；删除管家的全部数据，见[管家](20261206-http_api_steward.md#steward) |
| PUT | `/api/steward/settings` | 管家的设置：模型、简报和归纳的时间、哪些项目里派活不用确认等，只改带上的几项 |
| GET | `/api/steward/images/{message}/{n}` | 对话里一条消息的第 n 张图片 |
| POST | `/api/steward/consent`、`/api/steward/test`、`/api/steward/collect`、`/api/steward/brief`、`/api/steward/organize`、`/api/steward/messages` | 同意或撤回、试连模型、现在收集（「现在收一遍」）、现在写简报、现在归纳、发消息 |
| DELETE | `/api/steward/messages`、`/api/steward/briefs/{id}` | 清空对话；删掉一份简报 |
| POST / PUT / DELETE | `/api/steward/sources`、`/api/steward/sources/{id}` | 加、改、删信息源 |
| GET | `/api/steward/sources/{id}/apps` | 列出有通知的应用 |
| POST | `/api/steward/sources/{id}/collect-kind`、`/api/steward/sources/{id}/sign-out` | 连接的账号以后收某一类跳过的、退出登录 |
| POST | `/api/steward/sources/{id}/tidy` | 现在收拾这个文件夹：归纳一次，为它提收拾方案 |
| POST | `/api/steward/tidy-plans/{id}/run`、`/api/steward/tidy-plans/{id}/dismiss` | 执行一份收拾方案（可以去掉几项）、不用它 |
| PUT | `/api/steward/privacy` | 「管家认得的你」 |
| POST | `/api/steward/connect` | 开始连接一个账号或远程 MCP 服务器，或给已有的连接器重新登录、改设置 |
| GET / PUT / DELETE | `/api/steward/connect/{flow}` | 连接进行到哪一步；交令牌、或邮箱和应用专用密码后再连；放弃 |
| POST | `/api/steward/connect/{flow}/login`、`/api/steward/connect/{flow}/preview`、`/api/steward/connect/{flow}/finish` | 打开 OAuth 登录页的地址、按选的设置预览最近 7 天、保存 |
| GET | `/oauth/steward/callback?code=&state=&iss=` | 连接器的 OAuth 回到 Janus：只对回环地址开放，不要令牌，凭 Janus 给出的 `state` |
| POST | `/api/steward/activity/{id}/undo` | 撤销操作记录里的一步 |
| POST | `/api/steward/dispatches/{id}/send`、`/api/steward/dispatches/{id}/decline` | 派出管家起草的目标（可带改过的 `goal`、`project`、`who`）、不派 |
| GET / PUT / DELETE | `/api/steward/wiki/page` | 读、保存或新建、删除 Wiki 的一页（读和删带 `?name=`） |
| POST | `/api/steward/wiki/page/restore` | 撤销 Wiki 一页的一次修改 |
| POST / DELETE | `/api/steward/wiki/remote` | 测试一个 Git 仓库地址、通过就同步过去；断开 |
| POST | `/api/steward/wiki/remote/sync`、`/api/steward/wiki/remote/answer` | 立即同步 Wiki；回答同步时要用户决定的事 |
| POST | `/api/steward/suggestions/{id}/adopt`、`/api/steward/suggestions/{id}/dismiss` | 采纳、不用管家的一条建议 |
| PUT / DELETE | `/api/steward/follow-ups/{id}` | 完成、撤销、重新打开或删除一条跟进 |
| POST | `/api/steward/follow-ups/{id}/send` | 把一条跟进交出去：在哪个项目做（或临时对话）、谁来做 |
| POST | `/api/steward/wechat/connect`、`/api/steward/wechat/pin`、`/api/steward/wechat/cancel` | 开始连接微信、交手机上显示的数字、取消连接 |
| DELETE | `/api/steward/wechat` | 断开微信 |

<a id="routes_pages"></a>
### Artifact 页面和看板 MCP

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET、POST | `/artifact/{owner}/{id}/{artifact}/{version}/{token}/` | Agent 发布的页面外面 Janus 的外壳，在浏览器里打开；`POST` 是外壳发出的评论和表单：不要令牌，凭地址里的 `token`，`POST` 还要外壳自己的 `Origin`。别的设备在另一个监听上能 `GET`，`POST` 返回 403，见 [Artifacts](20261031-http_api.md#artifacts) |
| GET | `/artifact/{owner}/{id}/{artifact}/{version}/{token}/.versions` | 外壳读这个 Artifact 有哪些版本和各自的地址：限制同上，见 [Artifacts](20261031-http_api.md#artifacts) |
| GET | `/artifact/{owner}/{id}/{artifact}/{version}/{token}/.devices` | 外壳读这一版给别的设备用的链接：限制同上，只在这台 Mac 上有，见 [Artifacts](20261031-http_api.md#artifacts) |
| GET | `/artifact/{owner}/{id}/{artifact}/{version}/{token}/{*path}` | Agent 发布的页面的文件，在外壳的 `<iframe>` 里：不要令牌，凭地址里的 `token`，见 [Artifacts](20261031-http_api.md#artifacts) |
| POST | `/mcp/run/{id}/{token}/lead`、`/mcp/run/{id}/{token}/subtask/{subtask}`、`/mcp/solo/{id}/{token}/lead`、`/mcp/solo/{id}/{token}/subtask/{subtask}` | 看板 MCP 服务：目标 Run 和 Solo 各自服务自己会话的 `janus` 工具，路径末尾是会话的席位；响应都在 POST 上返回，`GET` 返回 405 |
| POST | `/mcp/run/{id}/{token}/lead/tools`、`/mcp/run/{id}/{token}/subtask/{subtask}/tools`、`/mcp/solo/{id}/{token}/lead/tools`、`/mcp/solo/{id}/{token}/subtask/{subtask}/tools` | 资源库的 MCP 路由（`janus-tools`），席位和令牌同上，见 [MCP 路由](../domains/20261116-resource_library.md#mcp_router) |
