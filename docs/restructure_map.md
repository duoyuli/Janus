# 文档重构对照表

临时文件：给做第二步的会话用，全部改完后由收尾的会话删除。它不是文档库的成员，别从其他文档链接过来。

怎样写见 `project-doc` skill 的「一篇文档写什么」，样板是[任务怎样运行](domains/20261223-runs.md)、[任务的工作目录](domains/20261206-run_workdir.md)和两篇决策：[团队怎样协作](decisions/20261223-team_collaboration.md)、[任务的结果怎样回到用户的分支](decisions/20261223-result_to_branch.md)。字符数用 `wc -m` 量，基线是标签 `v2026.12.23.8`（`40fa4c79f`），旧文档都能从它读到：`git show v2026.12.23.8:docs/<路径>`。

## 改成什么样

| 部分 | 现在 | 改完 |
| --- | --- | --- |
| 现状文档（不含索引） | 58 篇，约 108 万字符 | 31 篇，单篇可见字符不超过 6000，合计 20 万以内 |
| 决策 | 166 篇，约 42 万字符 | 17 篇，单篇不超过 3000 |
| 研究、审查 | 42 篇，约 130 万字符 | 移出仓库，留在提交历史里 |
| `LESSONS.md` | 约 2.6 万字符 | 73 条，每条一两句 |

现状文档的文件名尽量不变，`README*` 直接链接的几篇（词汇表、部署、安全、管家的安全、决策索引、根索引）必须保留原名。新文件统一用日期 `20261223`，哪天写都不改，这样几批能同时写好互相的链接。

## 一批怎样做

1. 从基线的标签读旧文档，再读它指向的代码。以核实过的代码为准写新文档，不在旧文档上删字。
2. 旧文档里的「为什么」和踩过的坑：新文档写了，或源码注释里有，就不用管；两处都没有、丢了会让人改错代码的，在那个符号旁补一两句英文注释；价值不大的不留。最好另派一个只读的子 Agent 专查漏掉的，样板这样查出了十几处。
3. 决策按下表合成一篇：每个主题写选择、放弃、代价。被取代的删掉，仍有用的一句并进新文档。
4. 删旧文件，改掉所有指过来的地方：其他文档、`LESSONS.md`、索引、代码里的锚点和注释里的路径、`frontend/macos/e2e` 和 `backend/e2e` 的说明、`.github` 的注释。找法：`git grep -n '<旧文件名，不带 .md>' -- . ':!docs/research' ':!docs/review' ':!docs/changelog' ':!docs/blog'`。
5. 锚点：每篇只在子系统入口留 3 到 6 处，最多 10 处（注释里写出的路径也算），其余整行删掉。注释里的普通路径删掉路径、保留说明。
6. 从 `docs/.project_doc_pending` 移出改好和删掉的条目，只动自己这批的行。
7. 用几个具体问题自测：没读过旧文档的人只看新文档和它指向的代码能不能答对。
8. 跑 `check_library.py`、`cargo test -p janus-architecture`、`just lint`；动了 Rust 文件跑 `just test`，动了 Swift 文件跑应用的测试。只改了注释时不跑端到端测试。

几批同时改时，`docs/index.md`、各分类索引和放行名单只改自己这批的条目；根索引和分类索引的整体精简留给收尾。另一批还没写出来的新文件先不链接，写进提交说明，由收尾补上。

## 分批

| 批 | 范围 | 主要的代码 |
| --- | --- | --- |
| A 架构与接口 | 模块、数据、运行组件、HTTP、事件、ACP、配置 | `janus-kernel`、`janus-store`、`janus-migrations`、`janus-session`、`janus-view` |
| B Mac 应用 | `architecture/` 下的 `macos_*` 和 `frontend` | `frontend/macos` |
| C Agent 与资源 | Agent、数字员工、项目、资源库、用量 | `janus-agents`、`janus-library` |
| D 对话、值班、记忆、Artifacts | 见下表 | `janus-solos`、`janus-library` 的 `artifacts/` |
| E 管家 | 见下表 | `janus-steward` |
| F 运维与安全 | `operations/` 全部，发布的决策 | `backend/e2e`、`frontend/macos/e2e`、`.github`、`justfile` |
| G 收尾 | 索引、`LESSONS.md`、研究和审查、检查机制 | 前六批合并之后做 |

A 和 C 都会碰 `janus-agents`，A 只改运行组件的安装（`runtimes`），其余归 C。

## 现状文档

「去处」写同名的，是在原文件上重写。

### 架构

| 现在的文件 | 字符 | 去处 | 批 | 说明 |
| --- | --- | --- | --- | --- |
| `architecture/20261116-modules.md` | 24637 | 同名 | A | 写包的层次、依赖方向、启动顺序和由测试守住的规则。保留章节 ID `enforced_rules`（架构测试指向它） |
| `architecture/20261213-module_files_records.md` | 30310 | 删除 | A | 源码文件清单，看各模块开头的注释 |
| `architecture/20261213-module_files_setup.md` | 21741 | 删除 | A | 同上 |
| `architecture/20261031-data_model.md` | 14054 | 同名 | A | 事件是唯一事实来源、快照、几类数据各存哪、约束；不列表和字段 |
| `architecture/20261213-data_migrations.md` | 37796 | 并入 `data_model` | A | 只留升级的规则和迁移的写法；逐版本清单删掉，看 `janus-migrations` 每条迁移的注释。`architecture.rs` 的一条报错写着这篇的名字，一起改 |
| `architecture/20261031-runtimes.md` | 12305 | 同名 | A | 清单、安装、升级和回滚的规则 |
| `architecture/20261214-search.md` | 2111 | 删除 | D | 切词和排序看 `janus-base/src/search.rs` 的注释；「三处共用一套」写进 `project_memory` 一句 |
| `architecture/20261031-frontend.md` | 35103 | 同名 | B | 和服务的关系、分层、怎样同步、更新和权限。保留 `source_layers`（应用的测试指向它） |
| `architecture/20261206-macos_ui_conventions.md` | 21154 | 同名 | B | 界面约定，是改界面时必须守的规则。保留 `errors`、`constraints`、`design_tokens` |
| `architecture/20261206-macos_run_page.md` | 17035 | 并入 `frontend` | B | 只留跨页面的规则，例如哪些内容由服务端写好；各页长什么样看代码和截图 |
| `architecture/20261206-macos_screens.md` | 15951 | 并入 `frontend` | B | 同上 |
| `architecture/20261206-macos_steward_pages.md` | 6193 | 并入 `frontend` | B | 同上 |
| `architecture/20261213-macos_session_card.md` | 16911 | 并入 `macos_ui_conventions` | B | 只留「只建一段行」「跟随最新内容」的约束和原因 |
| `architecture/20261217-macos_onboarding.md` | 3209 | 删除 | B | 演示怎样录、怎样重放补进源码注释 |
| `architecture/20261217-macos_settings.md` | 11129 | 并入 `macos_ui_conventions` | B | 只留设置放在哪、怎样排版 |

### 领域

| 现在的文件 | 字符 | 去处 | 批 | 说明 |
| --- | --- | --- | --- | --- |
| `domains/20261031-run_lifecycle.md` | 48313 | `domains/20261223-runs.md` | 样板 | 已完成 |
| `domains/20261031-goal_mode.md` | 29560 | `domains/20261223-runs.md` | 样板 | 已完成 |
| `domains/20261206-run_workdir.md` | 9463 | 同名 | 样板 | 已完成 |
| `domains/20261213-glossary.md` | 19687 | 同名 | G | 命名的唯一来源，架构测试的 `RETIRED_NAMES` 指向它。只删解释性的长句和重复，词条一条不少。压到 6000 以内会丢词条时，给它单独放宽上限，写进 `check_library.py` 并注明理由 |
| `domains/20261031-agents_and_employees.md` | 38276 | 同名 | C | 四个概念和它们的关系、权限模式、成员快照、谁能当负责人（保留 `lead_capable`、`employee_names`）。接口和界面的细节不写 |
| `domains/20261116-resource_library.md` | 22066 | 同名 | C | 两个路由、资源只在启动时注入、代码模式的边界 |
| `domains/20261209-artifacts.md` | 9679 | 同名 | D | 谁能发布、版本不可变、评论怎样回到会话 |
| `domains/20261222-on_its_own.md` | 2775 | 同名 | D | 加上时区一节 |
| `domains/20261202-time_zone.md` | 1239 | 并入 `on_its_own` | D | 只有两条规则，都关于到点做的事 |
| `domains/20261120-chats.md` | 13381 | 同名 | D | |
| `domains/20261121-loops.md` | 15339 | 同名 | D | |
| `domains/20261123-project_memory.md` | 19060 | 同名 | D | |
| `domains/20261202-steward.md` | 31378 | 同名 | E | 组成、前台和后台、自主等级、上下文 |
| `domains/20261206-steward_storage.md` | 9318 | 并入 `steward` | E | 只留「哪些操作能撤销」的规则，表看 `store/` |
| `domains/20261206-steward_projects.md` | 15057 | 同名 | E | |
| `domains/20261206-steward_sources.md` | 16781 | 同名 | E | |
| `domains/20261206-steward_wiki.md` | 12376 | 同名 | E | 页的格式是用户能改的文件，格式约定要留 |
| `domains/20261206-steward_wechat.md` | 9039 | 同名 | E | iLink 是外部协议，实测到的怪癖没进注释的要补 |

### 接口

| 现在的文件 | 字符 | 去处 | 批 | 说明 |
| --- | --- | --- | --- | --- |
| `interfaces/20261031-board_mcp.md` | 32702 | `domains/20261223-runs.md` 的「工具和看板」 | 样板 | 已完成。工具的说明在各 `definition` 里，记忆、值班、对话和 Artifact 的工具归各自的领域文档 |
| `interfaces/20261031-http_api.md` | 21760 | 同名 | A | 通用约定：鉴权、错误、重复请求、全局事件流、视图由服务端推出、管家接口只回答本机 |
| `interfaces/20261213-http_api_routes.md` | 22464 | 删除 | A | 路由就在各包 `api.rs` 的 `.route(` 里。连同测试 `the_route_table_lists_every_route` 一起删，见下面「靠文档内容的测试」 |
| `interfaces/20261206-http_api_runs.md` | 18966 | 并入 `http_api` | A | |
| `interfaces/20261206-http_api_run_views.md` | 29256 | 并入 `http_api` | A | 字段看 `janus-view` 的类型 |
| `interfaces/20261216-http_api_solos.md` | 7970 | 并入 `http_api` | A | |
| `interfaces/20261206-http_api_steward.md` | 21679 | 并入 `http_api` | A | |
| `interfaces/20261031-events.md` | 34436 | 同名 | A | 结构、`data.key` 的约定、新增或修改事件时要守的规则。类型看 `EventKind` 和 `event_data` 的注释，缺的补进注释 |
| `interfaces/20261031-acp_integration.md` | 37549 | 同名 | A | 各 Agent 实测到的怪癖最多的一篇：先逐条核对驱动里有没有注释，再删 |
| `interfaces/20261031-configuration.md` | 7932 | 同名 | A | 加上命令行一节；默认值看 `config.rs` |
| `interfaces/20261205-cli.md` | 3827 | 并入 `configuration` | A | 命令看 `janus guide` 的说明 |
| `interfaces/20261213-usage.md` | 12767 | 同名 | C | 口径：以 Agent 自己的记录为准，加上「为什么」（由四篇小决策并来） |

### 运维

| 现在的文件 | 字符 | 去处 | 批 | 说明 |
| --- | --- | --- | --- | --- |
| `operations/20261031-deployment.md` | 16303 | 同名 | F | 目录规范、安装、升级；加上运行手册里的排查。README 链接它 |
| `operations/20261031-runbook.md` | 4696 | 并入 `deployment` | F | |
| `operations/20261101-ci_release.md` | 17566 | 同名 | F | 发布步骤是照着做的，保留。`.github` 指向 `rust_toolchain`、`dependency_updates`、`channels`，这三个 ID 不变 |
| `operations/20261031-testing.md` | 37245 | 同名 | F | 怎样跑、几层测试各测什么、必须守的约定、替身在哪 |
| `operations/20261206-test_layout.md` | 25515 | 删除 | F | 测试清单 |
| `operations/20261206-e2e_tests.md` | 13684 | 并入 `testing` | F | 重拍截图和重录演示的命令写到脚本开头 |
| `operations/20261213-e2e_scenarios.md` | 38491 | 删除 | F | 场景的说明在各场景文件开头；写场景的约定并入 `testing` |
| `operations/20261217-macos_tests.md` | 9181 | 并入 `testing` | F | `ModuleTests.swift` 指向 `seams`，改到新章节 |
| `operations/20261223-e2e_vm.md` | 5303 | 同名 | F | 虚拟机测试仍然有效。篇幅已在上限附近，按标准核对一遍即可 |
| `operations/20261031-security.md` | 29178 | 同名 | F | 边界和接受的风险是规则 5 的依据，一条都不能无声丢掉；机制的细节指向代码。README 链接它 |
| `operations/20261206-security_network.md` | 9233 | 同名 | F | 并进 `security` 会超出上限，单独成篇 |
| `operations/20261213-security_sources.md` | 14508 | 并入 `security` | F | 留每个下载来源、怎样校验；`security` 装不下时单独留这一篇 |
| `operations/20261206-security_steward.md` | 19619 | 同名 | F | README 链接它 |

### 索引

| 现在的文件 | 字符 | 去处 | 批 | 说明 |
| --- | --- | --- | --- | --- |
| `docs/index.md` | 6906 | 同名 | G | 仓库结构一节缩成一张短表，术语只留最常用的几个；每个会话都会注入它，越短越好 |
| `architecture/index.md` | 6155 | 同名 | G | 保留组件和一次任务的数据流 |
| `domains/index.md` | 9604 | 同名 | 样板 | 已完成，「协作三方」并入 `runs` |
| `interfaces/index.md` | 2392 | 同名 | G | |
| `operations/index.md` | 2550 | 同名 | G | |
| `decisions/index.md` | 20847 | 同名 | G | 17 条，一条一行，不再写取代关系；「历史决策」一节删掉 |

## 决策

只留仍有效、将来可能被重新讨论的大权衡。「删」指被取代或太小：有用的一句并进「去处」那篇，没有就直接删。

### `decisions/20261223-team_collaboration.md`：团队怎样协作（样板，已完成）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261031-goal_mode_lead` | 负责人以 /goal 推进目标 | 合并 |
| `20261031-plan_first_flow` | 先出计划、用户确认、再按 DAG 执行 | 删 |
| `20261031-board_over_mcp` | 通过 MCP 看板协作 | 合并 |
| `20261101-criteria_over_commands` | 按验收标准自行验证 | 合并 |
| `20261102-board_push` | 需要负责人处理的看板消息推送进负责人的会话 | 合并 |
| `20261113-claims_and_traces` | 协作者认领文件，Janus 读回工作目录里的痕迹 | 合并 |
| `20261118-role_slots_and_concurrency_cap` | 工作区角色并发槽位与 Run 级并发上限 | 合并 |
| `20261118-session_continuation` | 基于 `session/load` 复用前置任务会话 | 合并 |
| `20261119-lead_manages_after_delegating` | 多 Agent 协作的分工：负责人派出子任务后只做管理 | 合并 |
| `20261119-rework_in_original_session` | 返工由负责人用 `retry` 发回原任务，会话由负责人每次选择 | 合并 |
| `20261121-dispatch_queue` | 所有目标 Run 经过一个派发队列 | 合并 |
| `20261121-no_work_limits` | 工作没有时间和费用上限 | 合并 |
| `20261122-agent_seats` | Agent 进程按座位限量，闲着的会话关掉进程 | 合并 |
| `20261125-collaboration_only_injection` | Janus 只注入协作规则，做事方法写在数字员工的指令里 | 合并 |
| `20261125-continue_after_restart` | 服务重启后，进行中的目标 Run 自动从中断处继续 | 合并 |
| `20261125-fewer_agent_tools` | 精简 Agent 的协作工具 | 合并 |
| `20261125-hand_in_with_tools` | 协作者用工具交结果和提问 | 合并 |
| `20261125-prompt_language` | Janus 写给 Agent 的文字跟随应用语言 | 合并 |
| `20261125-resume_after_failure` | 断掉的会话回到原处继续 | 合并 |
| `20261126-lead_report_in_prose` | 负责人的交付报告和目标确认仍写在回复里 | 合并 |
| `20261209-lead_report_as_artifact` | 给人读的交付报告，负责人发布成 Artifact | 合并 |
| `20261217-pause_when_retry_makes_no_progress` | 重开一次仍没有进展就暂停任务 | 合并 |
| `20261217-tell_lead_unresolved_before_delivery` | 交付前把没处理的失败和否决告诉负责人一次 | 合并 |
| `20261219-lead_waits_natively` | 负责人把等待交给 Agent 自带的机制，由事件叫醒 | 合并 |
| `20261222-critique_until_sound` | 交付前有人挑错，最多两轮 | 合并 |
| `20261223-rework_only_what_is_asked` | 只返工挑错的人点名的，已知缺口告诉用户 | 合并 |
| `20261223-opencode_does_not_lead` | OpenCode 不当负责人 | 合并 |

### `decisions/20261223-result_to_branch.md`：任务的结果怎样回到用户的分支（样板，已完成）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261031-in_place_workspaces` | 任务直接在工作目录中运行 | 删 |
| `20261119-run_worktrees` | Git 仓库上的每个任务在自己的 worktree 中运行 | 合并 |
| `20261119-worktree_trust_boundary` | worktree 写入用户仓库的边界 | 合并 |
| `20261120-merge_back_on_accept` | 验收时把结果合并回任务开始时的分支 | 删 |
| `20261123-lead_resolves_accept_conflicts` | 验收冲突交给负责人解决 | 合并 |
| `20261123-merge_back_on_delivery` | 交付时把结果合并回分支 | 合并 |
| `20261123-commit_push_on_request` | 用户要求时 Agent 提交、推送和部署 | 合并 |
| `20261128-lead_handles_merge_back` | 合并不下去时由负责人处理 | 合并 |
| `20261128-start_with_uncommitted_changes` | 新建任务时可以带上未提交的改动 | 合并 |
| `20261128-merge_over_uncommitted_changes` | 合并时保留用户未提交的改动 | 合并 |
| `20261217-hold_unfinished_off_branch` | 交付里有没完成的事时，结果等用户验收再放进分支 | 合并 |
| `20261222-merge_when_asked` | 去掉验收，用户在对话里要求了才合并没放进分支的结果 | 合并 |
| `20261222-put_result_on_new_branch` | 结果没进分支时，用户可以先放到新分支 | 合并 |

### `decisions/20261223-code_structure.md`：后端的代码怎样分层（A 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261211-modules_by_feature` | 编排器的模块按功能分，各层只朝下引用 | 合并 |
| `20261220-workspace_layers` | 后端分成 workspace 的各层，常改的代码在叶子包 | 合并 |
| `20261219-ports_between_packages` | 功能包之间经端口调用 | 合并 |
| `20261210-solos_and_session_layer` | Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层 | 合并 |
| `20261120-chats_as_runs` | 和一名数字员工的对话是一种 Run | 删 |
| `20261211-agent_drivers` | 每种 Agent 是一个驱动，差异只写在它自己的目录里 | 合并 |
| `20261211-agent_profiles` | 每种 Agent 的事实写成 Profile，驱动只留自己的代码 | 合并 |

### `decisions/20261223-data_and_state.md`：数据存在哪、状态从哪来（A 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261031-events_as_source_of_truth` | 事件是唯一事实来源 | 合并 |
| `20261031-user_home_layout` | 用户数据、依赖和日志都放在 Janus home | 删 |
| `20261121-home_layout` | Janus home 按「丢了能不能再有」分类，路径只从 `Layout` 取 | 合并 |
| `20261118-data_migrations` | 数据随版本自动升级 | 合并 |
| `20261126-backend_owns_derived_state` | 由事件推导的状态只在服务端算 | 合并 |

### `decisions/20261223-agent_runtimes.md`：支持哪些 Agent，程序从哪来（A 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261031-on_demand_adapters` | ACP 适配器按需安装，按版本存放 | 合并 |
| `20261115-official_acp_adapters` | 使用官方 ACP 适配器 | 合并 |
| `20261116-codex_and_claude_only` | 内置运行时只保留 Codex 和 Claude Code | 删 |
| `20261120-codex_and_claude_code_only` | 去掉「自定义命令」，Agent 只有 Codex 和 Claude Code | 删 |
| `20261124-automatic_adapter_updates` | 自动接受并安装适配器的新版本 | 合并 |
| `20261202-pi_runtime` | 加入 Pi 作为第三种内置 Agent，只做协作者和对话 | 合并 |
| `20261204-pi_custom_api` | Pi 的自定义 API 填地址和密钥，模型列表由 Pi 进程拉取 | 合并 |
| `20261211-opencode_and_antigravity` | 加入 OpenCode 和 Antigravity，Antigravity 由 Janus 下载、只做协作者和对话 | 合并 |
| `20261211-grok` | 重新加入 Grok，原生程序由 Janus 解压并校验 xAI 的签名 | 合并 |
| `20261222-codex_computer_use` | Codex 的 Agent 默认能操作电脑，程序由 Janus 从 OpenAI 下载 | 合并 |
| `20261223-claude_and_grok_sign_in` | Claude 和 Grok 在应用里登录账号，每个 Agent 登录自己的 | 合并 |
| `20261223-antigravity_sign_in` | 在应用里登录 Antigravity 的 Google 账号，先确认会改变整台 Mac | 合并 |

### `decisions/20261223-mac_app.md`：Mac 应用（B 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261101-native_macos_app` | 用原生 macOS 应用做展示层 | 合并 |
| `20261220-macos_modules` | macOS 应用是按层分的 SwiftPM 模块 | 合并 |
| `20261127-run_page_as_group` | 任务页是一个群 | 删 |
| `20261128-run_page_as_lead_conversation` | 任务页是和负责人的对话，组员的工作记录各占一个标签 | 合并 |
| `20261117-macos_permission_guidance` | 集中引导 macOS 权限，升级后重新检查 | 合并 |

### `decisions/20261223-agent_environment.md`：Agent 的环境和权限（C 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261031-isolated_agent_homes` | 每个 Agent 使用独立的配置目录 | 合并 |
| `20261122-mirror_host_home` | Agent 的用户目录镜像用户自己的，只挡列出的路径 | 合并 |
| `20261122-share_host_env` | 用户自己选择共享给 Agent 的本机登录和工具配置 | 删 |
| `20261222-hidden_paths_eight_defaults` | 默认只有 8 个 Agent 配置的路径不带给 Agent，Agent 自己的数据始终隔离 | 合并 |
| `20261031-agent_native_permissions` | 权限交给 Agent 原生模式 | 合并 |
| `20261118-unrestricted_default_mode` | Codex 和 Claude Code 默认不受限运行 | 合并 |
| `20261223-antigravity_skips_permissions` | Antigravity 默认不请求批准，选了权限模式的照所选 | 合并 |
| `20261120-claude_env_auth` | Claude Code 的自定义 API 用环境变量设置 | 合并 |
| `20261121-agent_env_visible` | Agent 的环境变量在编辑器里全部显示，令牌也在 | 合并 |

### `decisions/20261223-projects_and_employees.md`：项目、数字员工和对话（C 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261222-projects` | 先有项目，再选一个人或几个人来做 | 合并 |
| `20261222-new_project_folders` | 新建项目时 Janus 可以建文件夹、克隆仓库 | 合并 |
| `20261222-delete_project_with_everything` | 删除项目就是彻底删除 | 合并 |
| `20261125-role_files` | 数字员工按分组管理，用文件导入导出，招聘顾问写文件交付 | 合并 |
| `20261126-no_role_import` | 不做从文件导入数字员工 | 合并 |
| `20261126-propose_employees_in_chat` | 招聘顾问在对话里用工具交出数字员工，用户确认后创建 | 合并 |
| `20261201-proposal_card_edits` | 提议的数字员工是对话里的一张卡片，创建前可以修改 | 合并 |
| `20261207-recruiter_changes_employees` | 招聘顾问也能提议修改已有的数字员工 | 合并 |
| `20261222-employee_color_from_picture` | 数字员工的颜色从头像推出来，不是一项设置 | 删 |
| `20261204-chats_with_agents_in_folders` | 对话可以直接用 Agent，在用户的项目文件夹里做 | 合并 |
| `20261202-chat_session_pool` | 打开对话就打开会话，同时开着的对话有上限 | 合并 |
| `20261121-workspace_loops` | 工作区值班派发独立的 Run | 合并 |

### `decisions/20261223-resource_library.md`：资源库只经两个路由提供（C 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261116-launch_time_resources` | 资源库统一管理 Skill 和 MCP，在会话启动时注入 | 合并 |
| `20261119-library_routing` | 资源库默认给所有数字员工，经 MCP 路由和 Skill 路由提供 | 删 |
| `20261120-library_routed_only` | 资源库的每项资源都给所有数字员工，只经两个路由提供 | 合并 |
| `20261120-skill_catalog` | Skill 路由是一份按需查找的目录 | 合并 |
| `20261119-library_catalog` | 资源库的精选库随应用发布，一键添加 | 合并 |
| `20261119-mcp_values_visible` | MCP 服务器的值在编辑器里能看能改 | 合并 |
| `20261126-mcp_router_three_tools` | MCP 路由照 magpie 只给三个工具，Janus 的 MCP 服务器都介绍自己 | 合并 |
| `20261126-run_code` | MCP 路由的代码模式 | 合并 |
| `20261219-code_mode_helper` | 代码模式的脚本由单独的程序 `janus-code-mode` 运行 | 合并 |
| `20261222-code_mode_always_on` | 代码模式不再有开关 | 合并 |

### `decisions/20261223-project_memory.md`：项目记忆和「关于你」（D 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261123-team_memory` | 工作区的团队记忆由 Agent 写、记来源、定期整理 | 合并 |
| `20261123-memory_on_demand` | 团队记忆按需检索，不放进会话的说明 | 合并 |
| `20261130-memory_sources_and_versions` | 团队记忆记下依据和每个版本，整理可以撤销 | 合并 |
| `20261216-memory_from_commits` | 团队记忆的整理读仓库的提交记录 | 合并 |
| `20261217-memory_commits_by_graph` | 整理按提交图读增量，按合并事件认出所有 Janus 的提交 | 合并 |
| `20261217-memory_commits_latest` | 老仓库的第一次整理读最近的提交 | 合并 |
| `20261217-consolidation_follow_ups` | 整理之后的跟进交给招聘顾问 | 合并 |
| `20261214-about_you` | 对话、团队和管家共用「关于你」 | 合并 |

### `decisions/20261223-artifacts.md`：Artifact 在浏览器里打开（D 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261209-agent_artifacts` | Agent 发布 Artifacts，Mac 应用在隔离的网页视图里打开 | 合并 |
| `20261209-artifacts_in_browser` | Artifact 默认在浏览器里打开，发布后自动打开 | 合并 |
| `20261209-artifact_page_comments` | 在浏览器的页面上评论 Artifact，一次发回 Agent | 合并 |
| `20261217-artifact_files_from_workdir` | Artifact 的文件可以从会话的工作目录读 | 合并 |
| `20261222-two_artifact_tools` | Artifact 的工具并成两个，只由负责人发布 | 合并 |
| `20261223-artifact_versions_in_the_frame` | 在 Artifact 的外壳里切换版本 | 合并 |
| `20261223-artifacts_on_other_devices` | Artifact 页面能从别的设备打开，只能看 | 合并 |

### `decisions/20261223-steward_scope.md`：管家能看什么、能做什么（E 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261202-personal_steward` | 管家读你的信息、用你配置的模型、改文件夹前先审批 | 合并 |
| `20261202-steward_reads_pi_sessions` | 管家也读 Pi 的会话记录 | 删 |
| `20261206-steward_red_lines` | 管家不读通讯录、短信和照片 | 合并 |
| `20261207-steward_no_never_read` | 管家去掉「永远不读」 | 删 |
| `20261206-steward_connectors` | 管家的连接器走远程 MCP | 合并 |
| `20261206-connector_sign_in` | GitHub 用 Janus 自己的 OAuth 应用，Gmail 用应用专用密码走 IMAP | 合并 |
| `20261206-steward_apple_apps` | 管家读本机的日历、提醒事项和备忘录，只走 macOS 的授权 | 合并 |
| `20261206-steward_no_folder_changes` | 管家不再整理文件夹 | 删 |
| `20261207-steward_tidies_folders` | 管家按用户的允许整理文件夹，用户确认后执行 | 合并 |
| `20261213-steward_library` | 管家用资源库的 Skill 和 MCP 服务器，工具调用就执行 | 合并 |
| `20261213-steward_shell` | 管家有 shell，命令以用户的账号直接运行 | 合并 |
| `20261222-steward_without_switches` | 管家的命令、资源库和其他任务的动静不再有开关 | 合并 |

### `decisions/20261223-steward_agent.md`：管家怎样运行（E 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261208-steward_conversation_context` | 管家的对话是一个常驻的 Agent，长了由 sidecar 整理成摘要 | 合并 |
| `20261208-steward_lanes_and_collector` | 管家的前台、后台和收集的 Agent | 合并 |
| `20261203-steward_proactive` | 管家主动判断，通知按应用分档、判断只交一个工具、横幅由应用投递 | 删 |
| `20261208-steward_no_judging` | 管家去掉主动判断 | 合并 |
| `20261215-steward_thinking_levels_sources` | 管家的思考级别先按模型服务的模型列表，再按 models.dev | 删 |
| `20261222-auto_work_pool` | Janus 自己做的事共用一个池子，错过和失败只补一次 | 合并 |
| `20261205-steward_wiki` | 管家对用户的了解写成用户能改的 Wiki，跟进一键派给团队 | 合并 |
| `20261207-wiki_git_remote` | 管家的 Wiki 同步到用户自己的 Git 仓库 | 合并 |
| `20261203-steward_weixin` | 管家接入微信 | 合并 |
| `20261203-steward_images` | 管家看图片 | 删 |
| `20261203-steward_brief_weixin` | 每日简报同时发到微信 | 删 |

### `decisions/20261223-steward_handoff.md`：管家把事转交出去（E 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261204-steward_teams` | 管家把用户的事交给团队 | 合并 |
| `20261208-steward_drafts_only` | 管家派活只起草 | 删 |
| `20261213-new_teams_open_to_steward` | 新建的团队默认对管家打开（先问我） | 删 |
| `20261222-steward_every_project_auto_dispatch` | 管家能动所有项目，每个项目可以设成派活不用确认 | 合并 |
| `20261215-steward_hands_off_to_chats` | 管家把事转交给对话 | 合并 |
| `20261217-follow_ups_hand_off_to_chats` | 跟进交给数字员工或 Agent | 合并 |
| `20261208-steward_answers_approvals` | 管家按用户的回复处理团队的批准和表单 | 合并 |
| `20261216-steward_hub` | 管家看所有团队，推进打开的团队的任务，主动告诉等你的事 | 合并 |

### `decisions/20261223-releases.md`：发布、更新和 CI（F 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261102-in_app_updates` | 应用内增量更新，用固定的自签名证书签名 | 合并 |
| `20261123-automatic_updates` | 自动更新 | 合并 |
| `20261126-release_channels` | 稳定版和测试版（RC）两个发布渠道 | 合并 |
| `20261223-isolated_update_channels` | 稳定版和测试版两个渠道互不更新 | 合并 |
| `20261124-local_runner_fallback` | GitHub 的 macOS 运行器排不到时改在本机运行器上跑 | 删 |
| `20261202-local_runner_first` | macOS 任务先在本机运行器上跑，GitHub 的机器兜底 | 删 |
| `20261203-release_hosted_on_demand` | Release 的托管打包只在本机运行器没接单时才排 | 删 |
| `20261217-ci_hosted_on_demand` | CI 的托管 Mac 也只在本机运行器离线时才排 | 删 |
| `20261219-local_runner_only` | CI 和 Release 只在本机运行器上跑，Pull Request 不跑 CI | 合并 |

### `decisions/20261223-local_only.md`：Janus 只给这台 Mac 用（F 批）

| 现在的文件 | 决策 | 去处 |
| --- | --- | --- |
| `20261205-local_token` | 本机程序带 Janus home 里的令牌才算本机应用 | 合并 |
| `20261222-remove_phone_access` | 去掉手机访问，Janus 只给这台 Mac 用 | 合并 |
| `20261126-web_client` | Web 客户端用 TypeScript、Vite 和 Preact，由 Janus 服务提供 | 删 |
| `20261129-minimal_web_client` | Web 客户端只做手机上的跟进和解卡 | 删 |
| `20261126-lan_access_pairing` | 手机在局域网里扫码配对后访问 Janus | 删 |
| `20261126-credentials_to_paired_devices` | MCP 的值和 Agent 的环境变量也给配对的设备 | 删 |

### 单独保留和并入现状文档的

| 现在的文件 | 决策 | 去处 | 批 |
| --- | --- | --- | --- |
| `20261223-e2e_in_vm` | 有页面操作的端到端测试都在一台 macOS 虚拟机里跑 | 同名，虚拟机测试仍然有效，精简到上限以内 | F |
| `20261126-tokens_from_agent_records` | token 用量以 Agent 自己的会话记录为准 | 并入 `interfaces/20261213-usage.md` 的「为什么」 | C |
| `20261115-model_prices` | 按 models.dev 的价格估算用量 | 同上 | C |
| `20261202-prices_over_reqwest` | 模型价格改用后端已有的 HTTP 客户端下载 | 删，`reqwest` 的用法看代码 | C |
| `20261223-quota_left` | 显示 Claude Code 和 Codex 报告的剩余额度和重置时间 | 并入 `interfaces/20261213-usage.md` | C |

## 研究和审查（G 批）

`docs/research/` 26 篇和 `docs/review/` 16 篇，连同两篇索引，整目录移出仓库。根索引留一句：「研究和审查报告在标签 `v2026.12.23.8` 的 `docs/research/`、`docs/review/`，用 `git show v2026.12.23.8:docs/research/<文件>` 看」。以后的报告放哪由用户定，定之前不新建这两个目录。

移走前要改的引用：

- 决策里引用报告的 9 篇（`launch_time_resources`、`library_routing`、`skill_catalog`、`mcp_router_three_tools`、`memory_sources_and_versions`、`agent_artifacts`、`about_you`、`memory_from_commits`、`e2e_in_vm`），合并时去掉链接。
- 代码：`backend/crates/janus-base/src/git/mod.rs` 开头，`janus-runs/src/flow_tests/board_rules.rs` 和 `backend/src/tests/flow/board_rules.rs` 各一处。
- `LESSONS.md` 的对应表和「清理记录」，`AGENTS.md` 规则 6 里「审查报告和 `LESSONS.md` 的未解决项」改成只写后者。
- 注释里约 60 处 `AT-10`、`CO-06` 这类审查编号：碰到时改成一句说明，不专门全库改。

### 报告里还没落实、也没记在别处的结论

两批报告逐篇核对过。没有高、中影响的遗留。下面这些移走后就找不到了，记到哪里由用户定：

审查报告，影响都低：

1. 每条事件单独提交，`synchronous=FULL`，事件密集时写盘多（`Db::open_with`）。
2. 拖动回放滑块时，每个位置都让服务端从头折叠一遍（`RunView.swift`、`folds.rs`）。
3. 审计页每次重绘都重新筛选全部事件（`AuditPane.swift`）。
4. `MarkdownDoc.swift` 有三处正则每行重新编译。
5. 没有编排模板。
6. 没有任务级的协作指标。
7. 子任务的依赖只支持「全部成功」，没有优先级。

研究报告：

1. 端到端测试覆盖了哪些接口，没有按路由统计。
2. 交付卡片没有单独列出会改变自动化的文件（工作流、`AGENTS.md`、`.gitattributes`）。
3. 2027 年 1 月中旬前要决定是否支持 MCP `2026-07-28`。
4. 会话里没有标出「压缩了上下文」，不显示子 Agent 的过程，停不下来时不能强制结束这一轮。
5. 负责人的长会话要不要分段，要先统计（issue #37）。
6. 没有用几个本地模型一起审阅变更的入口。
7. 目标用户和与同类产品的差别，仓库里没有一份摘要。
8. GitHub 入口的设计：不处理来自 fork 的 Pull Request、描述分四段、检查 CI 的间隔递增。

## 根目录的文件（G 批）

| 文件 | 去处 | 说明 |
| --- | --- | --- |
| `LESSONS.md` | 同名，精简 | 编号 L-01 到 L-73 和章节 ID 不变，每条压到一两句，只写下次用得上的事实；现状文档或决策里已经写了的，改成一个链接。「清理记录」一节删掉。对应表里「具体做法」一列的链接跟着新文件名改 |
| `REVIEW.md` | 不动 | 955 字符，不重复 |
| `AGENTS.md` | 只改失效的引用和说法 | 规则 6 见上；规则本身不改 |
| `README*`、`CHANGELOG.md`、`docs/changelog/`、`docs/blog/`、`docs/assets/` | 不动 | |

## 靠文档内容的测试

| 测试 | 建议 | 批 |
| --- | --- | --- |
| `the_route_table_lists_every_route`（核对 `http_api_routes.md`） | 连同路由表一起删。表是 `.route(` 的副本，没有外部读者：接口只给本机的应用和 `janus` 命令用 | A |
| `current_docs_name_source_paths_that_exist` | 旧文档都改完后删，`check_library.py` 的代码引用检查更严 | G |
| `every_doc_reference_names_a_section`、`a_file_anchors_a_section_once`、`no_doc_anchor_sits_in_a_file_header` | 保留。`DOC_CATEGORIES` 去掉 `research`、`review` | G |
| `RETIRED_NAMES` 和词汇表 | 保留，词汇表是命名的唯一来源 | 不动 |
| `every_place_names_one_node_floor` | 保留。它读文档里的 Node 版本，改写后只在部署文档写一处 | F |
| 应用的 `ModuleTests`、`ConventionTests`、`UITests` 注释里的章节 | 保留对应的章节 ID，改名时一起改 | B、F |

## 收尾（G 批）

1. 补上各批没写的互相链接，精简索引、词汇表和 `LESSONS.md`，移走研究和审查。
2. `docs/.project_doc_pending` 清空后删掉它，以及 `check_library.py` 里处理它的代码和 `library_protocol.md` 的 `#pending` 一节。
3. 锚点总数降到一两百处，现状文档合计不超过 20 万字符，用 `check_library.py --sizes` 核对。
4. 删掉本文件。
