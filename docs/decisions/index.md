# 决策记录索引

> 上级索引：[工程文档](../index.md)

## 范围

ADR 记录决策当时的背景、取舍和后果，回答「为什么这样做」；现状以架构、领域、接口和运维文档为准。新增 ADR 至少写状态、背景、决策、取舍、后果和相关文档；取代旧决策时在新 ADR 中注明，并把旧 ADR 标为 `superseded`。

条目的标题就是决策，冒号后是阅读时机。没有标注的是已采纳；「部分被取代」写出失效的条目和取代它的 ADR，细节以 ADR 开头的状态行为准。历史决策已整篇被取代或撤回，不能作为开发依据。

## 当前决策

### 协作与 Run

- [事件是唯一事实来源](20261031-events_as_source_of_truth.md)：想加独立的状态表、改事件格式或恢复方式之前。
- [负责人以 /goal 推进目标](20261031-goal_mode_lead.md)（第 5 条的交付前核对见[交付前告诉负责人一次](20261217-tell_lead_unresolved_before_delivery.md)）：修改负责人的启动、交付条件或谁能当负责人之前。
- [交付前把没处理的失败和否决告诉负责人一次](20261217-tell_lead_unresolved_before_delivery.md)（第 2 条的消息内容见[先不放进分支](20261217-hold_unfinished_off_branch.md)，核对的范围见[挑错](20261222-critique_until_sound.md)）：修改交付前的核对、想硬拦截带风险的交付或加「接受风险」工具之前。
- [只返工挑错的人点名的，已知缺口告诉用户](20261223-rework_only_what_is_asked.md)：想让做的人写明的缺口自动返工或挡住合并、改返工发给谁和先后，或让负责人说明再要求检查类子任务之前。
- [交付前有人挑错，最多两轮](20261222-critique_until_sound.md)（部分被取代：第 6、7、11、12、15 条见[只返工点名的](20261223-rework_only_what_is_asked.md)）：修改挑错的时机、选人、轮数和停法、问题清单、`submit` 的字段或交付卡片的内容，或想恢复逐条证据和判定之前。
- [通过 MCP 看板协作](20261031-board_over_mcp.md)：修改看板工具、编排校验或两者间的信息流之前。
- [需要负责人处理的看板消息推送进负责人的会话](20261102-board_push.md)：修改看板推送、插话或负责人读看板的方式之前。
- [负责人把等待交给 Agent 自带的机制，由事件叫醒](20261219-lead_waits_natively.md)（部分被取代：OpenCode 的部分见[OpenCode 不当负责人](20261223-opencode_does_not_lead.md)）：修改负责人怎样等看板、`wait` 的上限，或给负责人进程单独的环境之前。
- [协作者认领文件，Janus 读回工作目录里的痕迹](20261113-claims_and_traces.md)（部分被取代：第 2 条认领见[精简工具](20261125-fewer_agent_tools.md)）：修改越界检测、对账或 diff 范围之前。
- [多 Agent 协作的分工：负责人派出子任务后只做管理](20261119-lead_manages_after_delegating.md)：修改负责人说明、交付的验证，或想让协作者直接沟通之前。
- [按验收标准自行验证](20261101-criteria_over_commands.md)（部分被取代：第 5 条见[只注入协作规则](20261125-collaboration_only_injection.md)，逐条回报证据见[挑错](20261222-critique_until_sound.md)）：想让 Janus 执行验证命令之前。
- [协作者用工具交结果和提问](20261125-hand_in_with_tools.md)（部分被取代：`submit` 的字段见[挑错](20261222-critique_until_sound.md)）：修改 `janus.submit`、`janus.ask` 或看板认出调用方之前。
- [负责人的交付报告和目标确认仍写在回复里](20261126-lead_report_in_prose.md)：想解析报告或给负责人加交付工具之前。
- [精简 Agent 的协作工具](20261125-fewer_agent_tools.md)：想加工具、拆开合并的工具或恢复认领之前。
- [Artifact 的工具并成两个，只由负责人发布](20261222-two_artifact_tools.md)：想给 Artifact 加工具、让协作者自己发布，或再合并负责人和协作者的看板工具之前。
- [Janus 只注入协作规则，做事方法写在数字员工的指令里](20261125-collaboration_only_injection.md)（部分被取代：第 5 条中 MCP 的 `instructions` 见[三个工具](20261126-mcp_router_three_tools.md)）：想往注入的说明里加做事方法之前。
- [Janus 写给 Agent 的文字跟随应用语言](20261125-prompt_language.md)：新增写给 Agent 的文字或改语言来源之前。
- [基于 `session/load` 复用前置任务会话](20261118-session_continuation.md)（部分被取代：第 2 条见[返工](20261119-rework_in_original_session.md)）：修改 `continues` 或任务会话的打开之前。
- [返工由负责人用 `retry` 发回原任务，会话由负责人每次选择](20261119-rework_in_original_session.md)（部分被取代：第 1、4、5 条见[挑错](20261222-critique_until_sound.md)）：修改 `retry` 或会话的选择之前。
- [断掉的会话回到原处继续](20261125-resume_after_failure.md)：修改失败后的重试或负责人会话异常结束后的处理之前。
- [重开一次仍没有进展就暂停任务](20261217-pause_when_retry_makes_no_progress.md)：修改自动重试没有进展时的处理、Janus 自己暂停任务的条件，或想按错误文本区分额度和限流之前。
- [服务重启后，进行中的目标 Run 自动从中断处继续](20261125-continue_after_restart.md)：修改 `recover`、`continue_after_restart` 或中断后的去向之前。
- [工作没有时间和费用上限](20261121-no_work_limits.md)：想加时间、token 或费用上限之前。
- [工作区角色并发槽位与 Run 级并发上限](20261118-role_slots_and_concurrency_cap.md)：修改成员展开或 `max_concurrent_attempts` 之前。
- [所有目标 Run 经过一个派发队列](20261121-dispatch_queue.md)：修改 Run 的并发数、排队或拍快照的时机之前。
- [Agent 进程按座位限量，闲着的会话关掉进程](20261122-agent_seats.md)：修改 ACP 进程的开关或座位数之前。
- [编排器的模块按功能分，各层只朝下引用](20261211-modules_by_feature.md)（部分被取代：第 4 条的文本检查见[workspace 的各层](20261220-workspace_layers.md)）：想知道各部分为什么这样分时。
- [后端分成 workspace 的各层，常改的代码在叶子包](20261220-workspace_layers.md)：新加一个包或一部分、让一个包依赖另一个、往组合根里加代码或测试，或想知道改一行为什么写这么多盘之前。
- [每种 Agent 是一个驱动，差异只写在它自己的目录里](20261211-agent_drivers.md)（部分被取代：第 1、3 条见[Profile](20261211-agent_profiles.md)）：想知道为什么按种类分模块时。
- [每种 Agent 的事实写成 Profile，驱动只留自己的代码](20261211-agent_profiles.md)：接入新 Agent 或为某种 Agent 特殊处理之前。
- [Run 只做团队编排，对话、值班和整理是 Solo，两者共用会话层](20261210-solos_and_session_layer.md)：修改会话层、Run 或 Solo 的结构和存储之前。
- [功能包之间经端口调用](20261219-ports_between_packages.md)：让一个功能用另一个功能、新加或修改 `janus-ports` 的端口，或把还在 `janus` 里的部分分成包之前。
- [工作区值班派发独立的 Run](20261121-workspace_loops.md)（部分被取代：第 5、9 条见[精简工具](20261125-fewer_agent_tools.md)，第 2 条见[Solo](20261210-solos_and_session_layer.md)）：想让值班带团队、改文件或等 Run 结束之前。
- [对话可以直接用 Agent，在用户的项目文件夹里做](20261204-chats_with_agents_in_folders.md)：修改对话的对象、目录或新对话页之前。
- [打开对话就打开会话，同时开着的对话有上限](20261202-chat_session_pool.md)：修改 `max_open_chats` 之前。
- [工作区的团队记忆由 Agent 写、记来源、定期整理](20261123-team_memory.md)（部分被取代：第 4 条见[按需检索](20261123-memory_on_demand.md)，第 5 条见[Solo](20261210-solos_and_session_layer.md)）：想让 Agent 改共享资料、记忆跨工作区或改整理时机之前。
- [团队记忆按需检索，不放进会话的说明](20261123-memory_on_demand.md)（部分被取代：第 2 条见[关于你](20261214-about_you.md)）：修改 `janus.recall` 或记忆进会话的方式之前。
- [团队记忆记下依据和每个版本，整理可以撤销](20261130-memory_sources_and_versions.md)：修改记忆的来源、历史、撤销或外部内容的标记之前。
- [团队记忆的整理读仓库的提交记录](20261216-memory_from_commits.md)（部分被取代：第 2–5 条的增量、范围和认法见[按提交图读增量](20261217-memory_commits_by_graph.md)）：修改整理读 Git 的范围、冷启动的时机之前。
- [整理按提交图读增量，按合并事件认出所有 Janus 的提交](20261217-memory_commits_by_graph.md)（部分被取代：第一次整理的 90 天下限见[老仓库读最近的提交](20261217-memory_commits_latest.md)）：修改整理从哪里读起、怎样认出 Janus 任务的提交、冷启动的排队之前。
- [老仓库的第一次整理读最近的提交](20261217-memory_commits_latest.md)：修改第一次整理读提交的范围之前。
- [token 用量以 Agent 自己的会话记录为准](20261126-tokens_from_agent_records.md)：修改 token 的来源或读记录的时机之前。
- [按 models.dev 的价格估算用量](20261115-model_prices.md)（部分被取代：第 2 条见[reqwest](20261202-prices_over_reqwest.md)）：修改价格来源或选取规则之前。
- [模型价格改用后端已有的 HTTP 客户端下载](20261202-prices_over_reqwest.md)：修改价格表的下载限制或代理之前。

### 工作目录与 Git

- [任务直接在工作目录中运行](20261031-in_place_workspaces.md)（部分被取代：Git 仓库见[worktree](20261119-run_worktrees.md)）：调整非 Git 目录的工作方式之前。
- [Git 仓库上的每个任务在自己的 worktree 中运行](20261119-run_worktrees.md)（部分被取代：第 6、7 条见[验收时合并](20261120-merge_back_on_accept.md)）：修改 worktree 的创建或并行任务的隔离之前。
- [worktree 写入用户仓库的边界](20261119-worktree_trust_boundary.md)（部分被取代：验收和重建见[验收时合并](20261120-merge_back_on_accept.md)）：对用户仓库加 Git 写操作之前。
- [验收时把结果合并回任务开始时的分支](20261120-merge_back_on_accept.md)（部分被取代：验收见[要求了才合并](20261222-merge_when_asked.md)，时机见[交付时合并](20261123-merge_back_on_delivery.md)，失败处理见[冲突](20261123-lead_resolves_accept_conflicts.md)、[合并不下去](20261128-lead_handles_merge_back.md)、[未提交](20261128-merge_over_uncommitted_changes.md)）：修改写用户分支的方式之前。
- [验收冲突交给负责人解决](20261123-lead_resolves_accept_conflicts.md)（部分被取代：第 4 条见[合并不下去](20261128-lead_handles_merge_back.md)）：修改变基冲突的处理之前。
- [交付时把结果合并回分支](20261123-merge_back_on_delivery.md)（部分被取代：第 2 条见[合并不下去](20261128-lead_handles_merge_back.md)，第 1 条在有没完成的事时见[先不放进分支](20261217-hold_unfinished_off_branch.md)，没带回的结果之后怎样合并见[要求了才合并](20261222-merge_when_asked.md)）：修改交付或写分支的时机之前。
- [去掉验收，用户在对话里要求了才合并没放进分支的结果](20261222-merge_when_asked.md)：修改负责人的 `merge`、合并依据的核对，或想恢复验收、加「合并」按钮、让管家代为要求之前。
- [结果没进分支时，用户可以先放到新分支](20261222-put_result_on_new_branch.md)（部分被取代：操作方式和「不是验收」见[要求了才合并](20261222-merge_when_asked.md)）：修改「先放到新分支」、新分支的名字，或想自动放到新分支之前。
- [交付里有没完成的事时，结果等用户验收再放进分支](20261217-hold_unfinished_off_branch.md)（部分被取代：第 4、5 条的验收见[要求了才合并](20261222-merge_when_asked.md)；「没完成」按问题清单判断，见[挑错](20261222-critique_until_sound.md)）：修改交付时合并的条件、想加「总是先不合并」的设置或另做「确认合并」「丢弃」按钮之前。
- [合并不下去时由负责人处理](20261128-lead_handles_merge_back.md)：修改合并失败的处理或 `janus/<run>` 之前。
- [新建任务时可以带上未提交的改动](20261128-start_with_uncommitted_changes.md)：修改任务从哪里开始或创建前的提醒之前。
- [合并时保留用户未提交的改动](20261128-merge_over_uncommitted_changes.md)：修改在用户目录里快进的方式之前。
- [用户要求时 Agent 提交、推送和部署](20261123-commit_push_on_request.md)：修改 Agent 提交、推送和部署的约定之前。

### Agent、权限与数字员工

- [每个 Agent 使用独立的配置目录](20261031-isolated_agent_homes.md)：修改运行环境、配置复制或凭据之前。
- [Agent 的用户目录镜像用户自己的，只挡列出的路径](20261122-mirror_host_home.md)（部分被取代：默认清单见[只有 8 个路径](20261222-hidden_paths_eight_defaults.md)）：修改 Agent 和 MCP 能用的本机内容之前。
- [默认只有 8 个 Agent 配置的路径不带给 Agent，Agent 自己的数据始终隔离](20261222-hidden_paths_eight_defaults.md)：想改默认清单、把云服务凭据等再默认排除，或接入新 Agent 决定哪些路径不链接之前。
- [权限交给 Agent 原生模式](20261031-agent_native_permissions.md)：想在 Janus 层加权限控制之前。
- [Codex 和 Claude Code 默认不受限运行](20261118-unrestricted_default_mode.md)：修改权限模式默认值之前。
- [Antigravity 默认不请求批准，选了权限模式的照所选](20261223-antigravity_skips_permissions.md)：修改 Antigravity 的权限默认值、启动参数，或想让打开着的会话切换到不请求批准之前。
- [Claude Code 的自定义 API 用环境变量设置](20261120-claude_env_auth.md)（部分被取代：私有变量见[全部显示](20261121-agent_env_visible.md)）：修改 Claude 的认证表单之前。
- [Agent 的环境变量在编辑器里全部显示，令牌也在](20261121-agent_env_visible.md)（部分被取代：第 2 条的条件见[本机令牌](20261205-local_token.md)）：修改环境变量的显示之前。
- [使用官方 ACP 适配器](20261115-official_acp_adapters.md)（部分被取代：Grok 和 Pi 见[两种运行时](20261116-codex_and_claude_only.md)）：修改适配器来源、插话或目标状态之前。
- [ACP 适配器按需安装，按版本存放](20261031-on_demand_adapters.md)（部分被取代：第 4 条的检查更新和手动升级见[自动升级](20261124-automatic_adapter_updates.md)）：修改适配器的安装方式之前。
- [自动接受并安装适配器的新版本](20261124-automatic_adapter_updates.md)：修改升级、固定或回滚之前。
- [内置运行时只保留 Codex 和 Claude Code](20261116-codex_and_claude_only.md)（部分被取代：第 1 条见[Pi](20261202-pi_runtime.md)、[Grok](20261211-grok.md)，第 3 条见[去掉自定义命令](20261120-codex_and_claude_code_only.md)）：想新增内置 Agent 之前。
- [去掉「自定义命令」，Agent 只有 Codex 和 Claude Code](20261120-codex_and_claude_code_only.md)（部分被取代：第 1、2 条见[Pi](20261202-pi_runtime.md)）：想恢复命令接入之前。
- [加入 Pi 作为第三种内置 Agent，只做协作者和对话](20261202-pi_runtime.md)（部分被取代：第 1 条见[Pi 自定义 API](20261204-pi_custom_api.md)，第 4 条见[OpenCode](20261211-opencode_and_antigravity.md)）：修改 Pi 的启动器或谁能当负责人之前。
- [加入 OpenCode 和 Antigravity，Antigravity 由 Janus 下载、只做协作者和对话](20261211-opencode_and_antigravity.md)（部分被取代：第 5 条见[OpenCode 不当负责人](20261223-opencode_does_not_lead.md)）：修改两者的下载或登录，或新增从发布服务器下载的组件之前。
- [显示 Claude Code 和 Codex 报告的剩余额度和重置时间](20261223-quota_left.md)：想显示别的 Agent 的额度、定时刷新、显示余额，或按读到的额度提前停人之前。
- [OpenCode 不当负责人](20261223-opencode_does_not_lead.md)：想让 OpenCode 或新接入的 Agent 当负责人之前。
- [重新加入 Grok，原生程序由 Janus 解压并校验 xAI 的签名](20261211-grok.md)：修改 Grok 的安装、登录或目标跟随，或新增 npm 里压缩的程序之前。
- [Claude 和 Grok 在应用里登录账号，每个 Agent 登录自己的](20261223-claude_and_grok_sign_in.md)：修改 Claude 或 Grok 的登录命令、是否已登录的判断、换认证方式时清掉什么，或想给别的 Agent 加应用内登录之前。
- [在应用里登录 Antigravity 的 Google 账号，先确认会改变整台 Mac](20261223-antigravity_sign_in.md)：修改 Antigravity 的登录、确认的条件、登录后让谁重新检查，或想给每个 Agent 单独的 Google 账号之前。
- [Codex 的 Agent 默认能操作电脑，程序由 Janus 从 OpenAI 下载](20261222-codex_computer_use.md)：修改操作电脑的程序从哪来、怎样核对和更新，想给它加开关或给其他 Agent 之前。
- [Pi 的自定义 API 填地址和密钥，模型列表由 Pi 进程拉取](20261204-pi_custom_api.md)：修改 Pi 的认证或模型列表之前。
- [数字员工按分组管理，用文件导入导出，招聘顾问写文件交付](20261125-role_files.md)（部分被取代：第 3 条见[不做导入](20261126-no_role_import.md)，第 5 条见[对话提议](20261126-propose_employees_in_chat.md)，文件里的 id 和颜色见[颜色](20261222-employee_color_from_picture.md)）：修改分组或导出格式之前。
- [不做从文件导入数字员工](20261126-no_role_import.md)：想恢复导入之前。
- [招聘顾问在对话里用工具交出数字员工，用户确认后创建](20261126-propose_employees_in_chat.md)（部分被取代：第 4、5 条见[不做导入](20261126-no_role_import.md)、[卡片](20261201-proposal_card_edits.md)）：修改 `propose_employees` 或提议的确认之前。
- [提议的数字员工是对话里的一张卡片，创建前可以修改](20261201-proposal_card_edits.md)：修改提议卡片或创建时的核对之前。
- [招聘顾问也能提议修改已有的数字员工](20261207-recruiter_changes_employees.md)：修改 `list_employees` 或修改提议之前。
- [数字员工的颜色从头像推出来，不是一项设置](20261222-employee_color_from_picture.md)：想给数字员工加回颜色、存下分到的颜色，或改同一个任务里怎样避免撞色之前。

### 资源库与 MCP

- [资源库统一管理 Skill 和 MCP，在会话启动时注入](20261116-launch_time_resources.md)：修改会话怎样拿到 Skill、MCP 和指令之前。
- [资源库默认给所有数字员工，经 MCP 路由和 Skill 路由提供](20261119-library_routing.md)（部分被取代：第 1–4 条见[两个路由](20261120-library_routed_only.md)、[三个工具](20261126-mcp_router_three_tools.md)）：修改 MCP 路由的运行之前。
- [资源库的每项资源都给所有数字员工，只经两个路由提供](20261120-library_routed_only.md)：想按数字员工划分资源之前。
- [Skill 路由是一份按需查找的目录](20261120-skill_catalog.md)（部分被取代：第 1 条见[只注入协作规则](20261125-collaboration_only_injection.md)）：修改 `janus-skills` 之前。
- [资源库的精选库随应用发布，一键添加](20261119-library_catalog.md)：增删精选或想接外部目录之前。
- [MCP 服务器的值在编辑器里能看能改](20261119-mcp_values_visible.md)（部分被取代：第 2 条的条件见[本机令牌](20261205-local_token.md)）：修改 MCP 值的读写之前。
- [MCP 路由照 magpie 只给三个工具，Janus 的 MCP 服务器都介绍自己](20261126-mcp_router_three_tools.md)：修改 `janus-tools` 的工具或 `instructions` 之前。
- [MCP 路由的代码模式](20261126-run_code.md)（部分被取代：运行脚本的程序见[janus-code-mode](20261219-code_mode_helper.md)，开关见[不再有开关](20261222-code_mode_always_on.md)）：`run_code` 在 QuickJS 里跑脚本。修改它或 `save_as` 之前。
- [代码模式的脚本由单独的程序 `janus-code-mode` 运行](20261219-code_mode_helper.md)：修改运行脚本的进程、它的安装位置或打包之前。
- [代码模式不再有开关](20261222-code_mode_always_on.md)：想让 `run_code` 能关掉，或给资源库加新的开关之前。

### 数据、凭据与访问

- [用户数据、依赖和日志都放在 Janus home](20261031-user_home_layout.md)（部分被取代：目录划分和第 5 条见[home 分类](20261121-home_layout.md)）：想在 `~/.janus` 外存东西之前。
- [Janus home 按「丢了能不能再有」分类，路径只从 `Layout` 取](20261121-home_layout.md)：新增写盘或改文件位置之前。
- [数据随版本自动升级](20261118-data_migrations.md)：改存储的数据或升级与备份之前。
- [先有项目，再选一个人或几个人来做](20261222-projects.md)（部分被取代：管家逐个项目的开关见[派活不用确认](20261222-steward_every_project_auto_dispatch.md)，移除项目见[彻底删除](20261222-delete_project_with_everything.md)，不显示恢复时间见[剩余额度](20261223-quota_left.md)）：想改项目、团队预设、临时队伍的关系，对话怎样变成团队任务，或额度用完怎么办之前。
- [删除项目就是彻底删除](20261222-delete_project_with_everything.md)：想改删除项目的范围、加回收站，或让做过的事留下之前。
- [新建项目时 Janus 可以建文件夹、克隆仓库](20261222-new_project_folders.md)：修改项目的来源、接受的仓库地址、克隆的方式或失败后的清理之前。
- [去掉手机访问，Janus 只给这台 Mac 用](20261222-remove_phone_access.md)（部分被取代：Artifact 页面见[别的设备能打开](20261223-artifacts_on_other_devices.md)）：想让手机、浏览器或别的设备连进来，加新的监听，或改 `/api/` 回答谁之前。
- [本机程序带 Janus home 里的令牌才算本机应用](20261205-local_token.md)（设备 cookie 的部分见[去掉手机访问](20261222-remove_phone_access.md)）：修改本机应用的判断或命令行进本机接口的方式之前。
- [Artifact 的文件可以从会话的工作目录读](20261217-artifact_files_from_workdir.md)：修改 `from` 能读哪些文件、怎样校验路径，或想读工作目录以外之前。
- [给人读的交付报告，负责人发布成 Artifact](20261209-lead_report_as_artifact.md)：修改交付说明或交付卡片的报告之前。
- [在浏览器的页面上评论 Artifact，一次发回 Agent](20261209-artifact_page_comments.md)（部分被取代：页面的状态怎样存见[切换版本](20261223-artifact_versions_in_the_frame.md)）：修改外壳、页面脚本、评论接口或 `window.janus` 之前。
- [在 Artifact 的外壳里切换版本](20261223-artifact_versions_in_the_frame.md)：修改版本的地址和钥匙、外壳能给出哪些地址，或 `janus.save` 的状态怎样存之前。
- [Artifact 页面能从别的设备打开，只能看](20261223-artifacts_on_other_devices.md)：想让别的设备能评论、能用别的接口，改监听的地址或端口、开关的默认值，或加上登录和加密之前。
- [Artifact 默认在浏览器里打开，发布后自动打开](20261209-artifacts_in_browser.md)（部分被取代：第 5 条见[页面评论](20261209-artifact_page_comments.md)，第 1、2 条里按版本的部分见[切换版本](20261223-artifact_versions_in_the_frame.md)，只在本机打得开见[别的设备能打开](20261223-artifacts_on_other_devices.md)）：修改 Artifact 的地址、响应头或自动打开之前。
- [Agent 发布 Artifacts，Mac 应用在隔离的网页视图里打开](20261209-agent_artifacts.md)（部分被取代：第 1 条的「不按路径读」见[从工作目录读](20261217-artifact_files_from_workdir.md)、有哪些工具、协作者能不能发布见[两个工具](20261222-two_artifact_tools.md)，第 3、4 条见[浏览器](20261209-artifacts_in_browser.md)，第 6 条见[页面评论](20261209-artifact_page_comments.md)）：修改 Artifact 的存储、读取接口或查看窗口的隔离之前。

### 客户端

- [用原生 macOS 应用做展示层](20261101-native_macos_app.md)（部分被取代：第 4 条见[服务端算](20261126-backend_owns_derived_state.md)）：想改变应用与服务的关系或打包签名之前。
- [由事件推导的状态只在服务端算](20261126-backend_owns_derived_state.md)：在客户端加状态或改 `janus-view` 之前。
- [macOS 应用是按层分的 SwiftPM 模块](20261220-macos_modules.md)：给应用加模块或功能、让一个模块用另一个模块、加 store 或进程级的状态，或想知道应用的驱动为什么在安装版里之前。
- [任务页是一个群](20261127-run_page_as_group.md)（部分被取代：群的说法见[和负责人对话](20261128-run_page_as_lead_conversation.md)）：修改插进对话的动态之前。
- [任务页是和负责人的对话，组员的工作记录各占一个标签](20261128-run_page_as_lead_conversation.md)：修改任务页的会话切换和标签之前。
- [集中引导 macOS 权限，升级后重新检查](20261117-macos_permission_guidance.md)：修改系统权限检查之前。
- [应用内增量更新，用固定的自签名证书签名](20261102-in_app_updates.md)：修改更新器、发布产物或签名之前。
- [自动更新](20261123-automatic_updates.md)：没有工作时自动替换重开。修改更新时机之前。

### 发布与 CI

- [稳定版和测试版（RC）两个发布渠道](20261126-release_channels.md)（部分被取代：RC 渠道不再收稳定版，见[两个渠道互不更新](20261223-isolated_update_channels.md)）：修改发布工作流、版本比较或 RC 的数据迁移之前。
- [稳定版和测试版两个渠道互不更新](20261223-isolated_update_channels.md)：修改应用按渠道找版本、换渠道时怎么处理下载好的版本之前。
- [GitHub 的 macOS 运行器排不到时改在本机运行器上跑](20261124-local_runner_fallback.md)（部分被取代：只剩第 1 条注册本机运行器、第 5 条外部贡献者先审批，其余见[只用本机运行器](20261219-local_runner_only.md)）：修改本机运行器的安装或外部 PR 的审批之前。
- [CI 和 Release 只在本机运行器上跑，Pull Request 不跑 CI](20261219-local_runner_only.md)：想加回托管运行器、给 Pull Request 跑检查，或修改 Release 怎样等 CI 之前。

### 管家

- [管家读你的信息、用你配置的模型、改文件夹前先审批](20261202-personal_steward.md)（部分被取代：第 7、8 条见[整理文件夹](20261207-steward_tidies_folders.md)）：修改管家读什么、发给谁或 sidecar 之前。
- [管家也读 Pi 的会话记录](20261202-steward_reads_pi_sessions.md)：修改读哪些会话记录之前。
- [管家接入微信](20261203-steward_weixin.md)：修改 iLink Bot 连接或收发之前。
- [管家看图片](20261203-steward_images.md)：修改图片的存放或发给模型之前。
- [每日简报同时发到微信](20261203-steward_brief_weixin.md)：修改简报去向或回复令牌之前。
- [管家把用户的事交给团队](20261204-steward_teams.md)（部分被取代：第 2、4 条见[只起草](20261208-steward_drafts_only.md)）：修改管家和团队的边界之前。
- [管家对用户的了解写成用户能改的 Wiki，跟进一键派给团队](20261205-steward_wiki.md)（部分被取代：第 6 条见[去掉判断](20261208-steward_no_judging.md)）：修改 Wiki 的格式、谁能改或跟进怎样派出之前。
- [管家按用户的允许整理文件夹，用户确认后执行](20261207-steward_tidies_folders.md)（部分被取代：第 2 条见[前台后台](20261208-steward_lanes_and_collector.md)，取舍里的只能起草见[只起草](20261208-steward_drafts_only.md)）：修改管家能对文件做什么、方案的确认和撤销之前。
- [管家不读通讯录、短信和照片](20261206-steward_red_lines.md)：修改读哪些应用的通知或加本机应用的信息源之前。
- [管家的连接器走远程 MCP](20261206-steward_connectors.md)（部分被取代：第 1 条见[登录](20261206-connector_sign_in.md)，第 4 条见[前台后台](20261208-steward_lanes_and_collector.md)，第 5 条见[永远不读](20261207-steward_no_never_read.md)）：修改连接器连到哪里、能做什么或收什么之前。
- [GitHub 用 Janus 自己的 OAuth 应用，Gmail 用应用专用密码走 IMAP](20261206-connector_sign_in.md)：修改 GitHub、Gmail 的登录或 Gmail 怎样读之前。
- [管家读本机的日历、提醒事项和备忘录，只走 macOS 的授权](20261206-steward_apple_apps.md)：修改读本机哪些应用或怎样请求授权之前。
- [管家的 Wiki 同步到用户自己的 Git 仓库](20261207-wiki_git_remote.md)：修改 Wiki 同步到哪里或怎样合并外来提交之前。
- [管家按用户的回复处理团队的批准和表单](20261208-steward_answers_approvals.md)（部分被取代：第 5 条见[只起草](20261208-steward_drafts_only.md)）：修改管家替用户处理团队请求（`answer_team`）之前。
- [管家的对话是一个常驻的 Agent，长了由 sidecar 整理成摘要](20261208-steward_conversation_context.md)：修改管家怎样回答消息、何时重起进程或怎样压缩上下文之前。
- [管家去掉「永远不读」](20261207-steward_no_never_read.md)：想按内容挡信息之前。
- [管家派活只起草](20261208-steward_drafts_only.md)（部分被取代：第 1 条见[派活不用确认](20261222-steward_every_project_auto_dispatch.md)）：修改派活的确认之前。
- [管家能动所有项目，每个项目可以设成派活不用确认](20261222-steward_every_project_auto_dispatch.md)：想再加逐个项目的限制、改哪些情况可以不经用户确认就派活，或改打开时的风险说明之前。
- [管家去掉主动判断](20261208-steward_no_judging.md)：想让管家在对话外主动说话之前。
- [对话、团队和管家共用「关于你」](20261214-about_you.md)：修改会话带上的用户了解、「我」页或 BM25 检索之前。
- [管家用资源库的 Skill 和 MCP 服务器，工具调用就执行](20261213-steward_library.md)（部分被取代：没有 shell 见[shell](20261213-steward_shell.md)，第 5 条的开关见[不再有开关](20261222-steward_without_switches.md)）：修改管家能用资源库的什么、要不要审批之前。
- [管家有 shell，命令以用户的账号直接运行](20261213-steward_shell.md)（部分被取代：第 6 条的开关见[不再有开关](20261222-steward_without_switches.md)）：修改命令的环境、停止或记录之前。
- [管家的命令、资源库和其他任务的动静不再有开关](20261222-steward_without_switches.md)：想给管家的某项能力加开关，或改同意之前告诉用户什么之前。
- [管家把事转交给对话](20261215-steward_hands_off_to_chats.md)（部分被取代：只起草和打开的团队见[派活不用确认](20261222-steward_every_project_auto_dispatch.md)）：修改转交的对话、目录或写回之前。
- [跟进交给数字员工或 Agent](20261217-follow_ups_hand_off_to_chats.md)：修改跟进交给谁、交给对话的方式或跟进的来源之前。
- [Janus 自己做的事共用一个池子，错过和失败只补一次](20261222-auto_work_pool.md)：改 Janus 自己做的事一次做几件、谁先谁后、失败后什么时候再试，或新增一件到点就做的事之前。
- [整理之后的跟进交给招聘顾问](20261217-consolidation_follow_ups.md)：修改整理之后记不记跟进、跟进的目标写什么或建议交给谁之前。
- [管家看所有团队，推进打开的团队的任务，主动告诉等你的事](20261216-steward_hub.md)（部分被取代：第 4 条的开关见[不再有开关](20261222-steward_without_switches.md)，「不能派」的团队见[派活不用确认](20261222-steward_every_project_auto_dispatch.md)）：修改管家能看到哪些团队、能推进哪些任务，或团队消息写哪些任务之前。
- [管家的思考级别先按模型服务的模型列表，再按 models.dev](20261215-steward_thinking_levels_sources.md)：修改思考级别的来源或服务端向模型服务发的请求之前。
- [管家的前台、后台和收集的 Agent](20261208-steward_lanes_and_collector.md)：修改何时用模型、每种唤醒的工具或外部账号怎样收之前。

## 历史决策

- [有页面操作的端到端测试都在一台 macOS 虚拟机里跑](20261223-e2e_in_vm.md)（已撤回：2026-12-23 用户决定撤回，测试恢复在本机跑）：想再把测试放进虚拟机之前。
- [Web 客户端用 TypeScript、Vite 和 Preact，由 Janus 服务提供](20261126-web_client.md)（已被取代：[去掉手机访问](20261222-remove_phone_access.md)）：想再做一个网页客户端之前。
- [Web 客户端只做手机上的跟进和解卡](20261129-minimal_web_client.md)（已被取代：[去掉手机访问](20261222-remove_phone_access.md)）：想知道第二个客户端的范围当时怎样定时。
- [手机在局域网里扫码配对后访问 Janus](20261126-lan_access_pairing.md)（已被取代：[去掉手机访问](20261222-remove_phone_access.md)）：想再对局域网开放之前，看威胁模型和当时接受的风险。
- [MCP 的值和 Agent 的环境变量也给配对的设备](20261126-credentials_to_paired_devices.md)（已被取代：[去掉手机访问](20261222-remove_phone_access.md)）：想让本机应用以外的客户端读凭据之前。
- [macOS 任务先在本机运行器上跑，GitHub 的机器兜底](20261202-local_runner_first.md)（已被取代：[托管打包按需](20261203-release_hosted_on_demand.md)、[CI 的托管 Mac 按需](20261217-ci_hosted_on_demand.md)，两者又被[只用本机运行器](20261219-local_runner_only.md)取代）：想知道本机为什么先跑时。
- [Release 的托管打包只在本机运行器没接单时才排](20261203-release_hosted_on_demand.md)（已被取代：[只用本机运行器](20261219-local_runner_only.md)）：想恢复托管打包兜底之前。
- [CI 的托管 Mac 也只在本机运行器离线时才排](20261217-ci_hosted_on_demand.md)（已被取代：[只用本机运行器](20261219-local_runner_only.md)）：想恢复 CI 的托管兜底之前。
- [和一名数字员工的对话是一种 Run](20261120-chats_as_runs.md)（已被取代：[Solo](20261210-solos_and_session_layer.md)）：想让对话再走 Run 之前。
- [管家主动判断，通知按应用分档、判断只交一个工具、横幅由应用投递](20261203-steward_proactive.md)（已被取代：[去掉判断](20261208-steward_no_judging.md)）：想恢复主动判断之前。
- [新建的团队默认对管家打开（先问我）](20261213-new_teams_open_to_steward.md)（已被取代：[先有项目](20261222-projects.md)，之后见[派活不用确认](20261222-steward_every_project_auto_dispatch.md)）：想改新项目对管家默认开还是关之前。
- [管家不再整理文件夹](20261206-steward_no_folder_changes.md)（已被取代：[整理文件夹](20261207-steward_tidies_folders.md)）：想让文件夹只读之前。
- [用户自己选择共享给 Agent 的本机登录和工具配置](20261122-share_host_env.md)（已被取代：[镜像](20261122-mirror_host_home.md)）：想换回逐项共享之前。
- [先出计划、用户确认、再按 DAG 执行](20261031-plan_first_flow.md)（已被取代：[/goal](20261031-goal_mode_lead.md)）：想恢复先规划后执行之前。
