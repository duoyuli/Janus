# 编排器的测试分布

本文列出编排器的单元测试与流程测试各在哪里、测什么。它们都在各包的 `src/` 里，和被测的代码放在一起；Cargo 的集成测试只有从程序外面看的两个，各在自己的包里：架构测试 `backend/crates/janus-architecture/tests/architecture.rs` 读源码文本，`backend/crates/janus-code-mode/tests/helper.rs` 启动编好的 `janus-code-mode`；各端测试共用的替身和数据在 `backend/testdata/`。macOS 应用的测试见 [macOS 应用的测试](20261217-macos_tests.md)，怎样运行、按改动大小选哪些验证、测试夹具和编写约定见[测试](20261031-testing.md)，端到端测试见[端到端测试](20261206-e2e_tests.md)。

## 导航

- [测试分布](#test_layout)：找编排器某类行为的测试在哪里时阅读。按领域分成[基础机制](#tests_foundation)、[存储与数据升级](#tests_storage)、[设置、Agent、数字员工与资源库](#tests_setup)、[HTTP 接口与鉴权](#tests_http)、[会话层与记录](#tests_session)、[目标 Run、视图、收件箱与用量](#tests_goal_run)、[值班、项目记忆与管家](#tests_team_steward)和[编排器与流程测试](#tests_orchestrator_flows)。

<a id="test_layout"></a>
## 测试分布

编排器的单元测试和流程测试按领域分成下面几组，每组一张表，写明测试的位置和内容。

<a id="tests_foundation"></a>
### 基础机制

| 位置 | 内容 |
| --- | --- |
| `backend/src/start.rs` 的 `lock_tests` | 同一个 Janus home 的第二个实例被拒绝且不改写 `janus.pid`；持有者一结束锁就放开，它启动的进程还拿着锁的描述符也不影响（持有者是在另一个进程里运行的 `hold_the_lock`） |
| `backend/crates/janus-base/src/wire.rs` 的 `tests` | 每个值的字符串在 `as_str`、`parse`、`Display` 和 serde 中一致，不认识的字符串解析不出值 |
| `backend/crates/janus-base/src/util.rs` 的 `tests` | 同时生成的 id 互不相同；`write_whole`、`write_private` 写出的文件只有所有者能读写（`0600`，`write_private` 的目录是 `0700`） |
| `backend/crates/janus-model/src/attachments/tests.rs` | 图片保存、在文字中点名，并且只从 Run 或对话的附件目录读取后发送 |
| `backend/crates/janus-base/src/layout/mod.rs` 的 `tests` | 顶层不是 Janus 的东西被认出 |
| `backend/crates/janus-model/src/record/tests.rs` | 认得出 Run 的输出、只有存下的附件能发出 |
| `backend/crates/janus-model/src/worktrees/mod.rs` 的 `tests` | worktree 只有跟踪的文件和 `.worktreeinclude` 列出的被忽略文件、从 `HEAD` 开始不带未提交的改动；带回时把结果作为一个提交快进到用户检出的分支和目录，用户其他文件的改动保留，仓库的钩子一个都不运行；再带回只带回新提交，从带回的提交重建 worktree；源分支有新提交时变基到上面（没有合并提交），冲突时分支、用户目录都不变、结果留在 worktree，停止点（`Stop`）带上分支现在的提交和冲突的文件；未提交的改动和结果冲突时停下并列出文件、什么都不暂存，干净时暂存、快进、放回（两边的改动都在、暂存区原样、stash 列表里不留东西），内容相同的未纳入版本的同名文件随结果合并；分支没有检出时只移动分支；不存在的分支（任务自己的 `janus/<run>`）建在结果上，没有改动时不建，用户的检出不动；删除时把未提交的改动存成补丁；没有改动时什么都不带回；目录被手动删掉的 worktree（仓库里还留着加锁的记录）能重建、能删干净、同一路径能再建，用户自己的过期 worktree 记录不动；建 worktree 中途失败（`.worktreeinclude` 的文件读不了）不留目录和记录；分支被回退到任务开始之前时停下，删掉的历史不回来，任务的提交接到分支现在的提交上之后才快进；用户目录里有被忽略的同名文件时不带回，文件不被覆盖；结果已经在分支上时记下结果所在的提交、从它重建；另一个检出这个分支的 worktree 目录被手动删掉时只移动分支；原仓库被移走时删除 Run 把 worktree 目录原样留下、重建说明仓库不在了；`.worktreeinclude` 里非 ASCII 的文件名照常复制，改名算两个文件都改了 |
| `backend/crates/janus-base/src/git/mod.rs`、`git/new_files.rs` 的 `tests` | 只读 Git 探测不刷新索引，输出与普通 `git status` 一致；记录 diff 用的 `diff-index` 不改写索引、输出与 `git diff HEAD` 一致，而 `git diff` 即使经过只读入口也会改写索引；`git` 不继承 Janus 启动环境里指向别处的变量；新文件的 diff 和 `git` 打印的一样（有无结尾换行、空文件、二进制、可执行、名字带空格、引号、制表符或中文、符号链接） |
| `backend/crates/janus-base/src/git/remote.rs` 的 `tests` | 接受和拒绝哪些仓库地址；完整克隆、没放开的传输被拒绝；没有回应的服务器到时间或被叫停时结束；Git 的报错里去掉用户名和密码 |
| `backend/crates/janus-base/src/config.rs` 的 `tests` | 日志时间格式；并发和 token 的设置按范围收紧，忽略非正数 |
| `backend/crates/janus-base/src/process.rs` 的 `tests` | 结束 Agent 的进程组时，组长先退出、它启动的忽略 TERM 的进程也被结束 |
| `backend/crates/janus-base/src/search.rs` 的 `tests` | 切词（中日韩切相邻两字、全角折成半角、数字自成一词）、少见的词和标题命中排前面、FTS5 查询给每个词加引号；评测集 `testdata/search_eval.json` 的每条查询要找的记录都在前 3 |
| `backend/crates/janus-base/src/text.rs`、`lang.rs`、`front_matter.rs` 的 `tests` | 中日韩文字一字算一个 token，写给人看的数字只有一种写法，斜杠命令是斜杠加名字，摘录取第一段正文，截断按字符计并标出；`tr` 按语言挑出版本并取出名字；front matter 的字段读回和写出的一样 |
| `backend/crates/janus-kernel/src/told.rs`、`prefs.rs` 的 `tests` | 登记的监听者按登记的顺序听到发生的事，登记之前说的没人听到，监听者只登记一次；时区偏移写成 GMT |
| `backend/crates/janus-architecture/tests/architecture.rs`，文档库那几条在它的子模块 `architecture/doc_library.rs` | 能对着源码核对的约定，一条一个测试，列表见[由测试守住的规则](../architecture/20261116-modules.md#enforced_rules) |

<a id="tests_storage"></a>
### 存储与数据升级

| 位置 | 内容 |
| --- | --- |
| `backend/crates/janus-kernel/src/records/mod.rs` 的 `tests` | Run 列表分页时每个 Run 只出现一次、最新 50 个以外的 Run 仍找得到；事件日志读到某个位置或按种类读 |
| `backend/crates/janus-runs/src/store/mod.rs` 的 `tests` | Run 的状态只按合法的转移写入、在干活的 Run 和 Solo 正是 `is_active` 说的那些；删除 Run 的行，其他 Run 不受影响 |
| `backend/crates/janus-session/src/action/store.rs` 的 `tests` | `commandId` 在释放前只能领一次 |
| `backend/crates/janus-session/src/action/mod.rs` 的 `tests` | Run 操作和删除的拒绝保持各自的状态码和信息（不存在 404、状态不允许 409、其余 400） |
| `backend/crates/janus-migrations/src/relocate/tests.rs` | 数据版本 14 把一个旧布局的 home（任务在真实的 worktree 中、对话、Agent、资源库各一个）整理进新布局：每个文件到了新位置，数据库、事件、Agent 的会话记录和设置、它在 HOME 里装的工具（文本和符号链接）里的旧路径改成新路径（只替换完整的名字），Claude Code 的项目目录跟着改名，原仓库知道 worktree 的新位置，再执行一次什么都不改 |
| `backend/crates/janus-migrations/src/tests/mod.rs` 和 `tests/` 下按领域分的文件（`agents`、`employees`、`runs`、`steward`），`steward_tests.rs`；`backend/src/tests/upgrade/` 下同样按领域分的文件 | 见[数据升级测试](20261206-e2e_tests.md#upgrade_tests)；新迁移的测试放进对应领域的文件或新建一个，只看数据库的放迁移包，要用今天的代码读的放 `janus`；另外检查版本 11 从资源和 Run 快照中的资源删掉 `reach`、数字员工不再有 `resources`、版本 28 移出通用数字员工（没用也没改的删除连同头像，改过或团队在用的留给用户）并把「产品上线」改名「产品研发」、版本 15 加上「老友」（用户自己的同 id 数字员工保留，文本完全一样时才认作默认数字员工）、版本 7 把预设类型的 Agent 改为 Claude Code 并保留用户改过的变量、版本 10 给 worktree 中的旧 Run 记下检出的分支（分支的历史不含 Run 的起点时为 `null`） |

<a id="tests_setup"></a>
### 设置、Agent、数字员工与资源库

| 位置 | 内容 |
| --- | --- |
| `backend/crates/janus-agents/src/session_options.rs` 的 `session_option_tests` | 各 Agent 声明的会话控制项如何解析为权限模式 |
| `backend/crates/janus-setup/src/view/tests.rs`、`setup_view/library.rs`、`mcp_draft.rs`、`recommended.rs`、`runtimes.rs`、`usage.rs` 的 `tests` | 设置页的文字按语言写好：Agent 卡片的副标题、配置检查的步骤（检查进行中列出还没到的）、环境变量文本和「填入模板」只加缺的变量、权限选项的图标、登录输出去掉颜色并取出链接、数字员工的一行说明和模型一行（不写的权限取默认值）、分组按名字（数字按大小）排、统计行；资源库条目的来源、地址、值设了几个、改进提示（英文的数字带千位分隔）和行尾警告，来源的名字和还没导入的 Skill；MCP 编辑器的表单和 JSON 来回是同一个服务器、命令行按输入拆开（没闭合的引号保留已输入的）、贴进来的 JSON（多个服务器、结尾逗号、VS Code 的 `servers`、命令写成数组）、读进 JSON 时保留表单的变量顺序；推荐每项各不相同、资源库已有的标出并排在后面、需要 key 的服务器交回编辑器草稿；运行组件一行的状态、菜单、失败弹层的最近日志只取 Janus 自己写的步骤；用量账单的金额写法、时间段按 Janus 时区的整天划分、账单先写估算再列出谁付的 |
| `backend/crates/janus-agents/src/lib.rs` 的 `tests` | 改成结构体之前写下的 Agent（`backend/testdata/agents.json`）经 `Agent` 读回再写出不变；设置接口返回的 Agent 带着原来的每个字段、`phase`、没检查过时 `options.controls` 为空；目录里每种登录方式的字段在编辑器的输入和 Agent 记录里都有位置 |
| `backend/crates/janus-session/src/checks.rs` 的 `tests` | 重启后留下的检查和登录不再卡在进行中；检查进行中再次发起返回正在跑的这一次，不在跑的重新开始；被保存或新检查取代的旧检查不写结果 |
| `backend/crates/janus-session/src/member.rs` 的 `members_for_tests` | 只有开启了「可以担任负责人」的数字员工能做团队的负责人；协作者的分身各自成为成员、id 不相撞；成员的 id 不用日志里指别人的词 |
| `backend/crates/janus-library/src/project.rs` 的 `project_tests` | 建议的共享资料加在末尾；带 `~` 的文件夹在用户的主目录下；一个文件夹只有一个项目，没写的字段保持原值；项目还在用的数字员工不能删；新建空文件夹时名字不对、已有文件、被别的项目占用都拒绝，被拒绝时什么都不建 |
| `backend/crates/janus-library/src/clone.rs` 的 `tests` | 克隆完成为项目；地址、文件夹、接手的人不对时开始之前就拒绝，带密码的地址不出现在原因里；失败、取消、重启后不留文件夹，也不碰别人的；位置被占时不覆盖 |
| `backend/crates/janus-library/src/preset.rs`、`backend/crates/janus-model/src/who.rs` 的 `tests` | `Who` 的四种写法；团队的核对（负责人、每人一次、分身数、至少两人）；预设的名字和「（改过）」、删掉还在用的预设时项目、值班和克隆改成直接记下它的人 |
| `backend/crates/janus-assets/src/lib.rs` 的 `tests` | `employees/` 中每个文件都加进了 `EMPLOYEE_FILES`；Pi 的启动器和它运行的脚本说明了 Janus 怎样启动 Pi（不要求批准、带 MCP 服务器和自定义 API 的网关）；管家 sidecar 的 `context.mjs` 通过它自己的测试（`node --test context.test.mjs`） |
| `backend/crates/janus-library/src/employee/mod.rs` 的 `seed_tests`、`id_tests` | 每个默认数字员工的文件格式正确、`id` 与文件名一致、头像是 PNG，格式错的文件说明缺什么；头像只收大小合适的 PNG，编辑数字员工不丢图片，删除数字员工时图片一起删；没有图片的数字员工新建时和启动时都分到用得最少的默认头像；默认数字员工的头像首次启动写入，升级时没换过的跟着更新，自己换的保持不变；首次启动写入默认数字员工并记录来源；删掉的默认数字员工不会恢复；新版本只替换用户没改过的默认职责和指令，改过的保留并提示新版，可以采用或保留；编辑器不能改写来源；会离开自己目录的数字员工和团队 id 在保存时被拒，按这样的 id 删除数字员工碰不到目录以外的东西 |
| `backend/crates/janus-library/src/employee/groups.rs` 的 `tests` | 数字员工按设置里的分组列出：有名字的分组按名字（数字按大小），未分组的在最后 |
| `backend/crates/janus-library/src/` 的测试 | 内容哈希与去重、只存目录自己的文件（不跟随指向外部的链接，跳过隐藏文件和 `node_modules`）、清理不用的内容；`SKILL.md` 的名字转换和 front matter 改写；粘贴配置的三种写法、SSE、保留名 `janus`；服务器只拿到声明过的非空值；每个 MCP 服务器不论传输方式都经 MCP 路由，会话只拿到路由的一项，Agent 不支持 HTTP MCP 时拿不到服务器；每个 Skill 不论多少都由 `janus-skills` 列出并放进隐藏目录；`skill_router.rs`：目录不大时逐行写完整描述和 `when_to_use`（不用资源上截短的描述）、点名才用的 Skill 带标注、按名字排，太大时只列名字并让 Agent 用 grep 搜 `catalog.txt`，`janus-skills` 的描述不超过 1000 个字节、先缩短片段再只留名字，读过的会话多的排在前面，英文的 Run 拿到英文的描述、正文和目录，从 Claude Code 和 Codex 的工具调用里认出读了哪个 Skill 的 `SKILL.md`（读目录、搜目录、读其他文件不算）；`quality.rs`：太短（汉字算两个）、没写什么时候用、超过 1536 个字符、和另一个 Skill 的描述很像（中文按相邻两字比较）各自给出提示，写清楚的不提示；资源包按运行时摆放，Agent 改资源包不影响存储；Claude Code 走插件、Codex 走 `additionalRoots`；GitHub 链接的写法和 `ls-remote` 的分支、标签选择 |
| `backend/crates/janus-library/src/tests.rs` | 编辑器新建与编辑、名字唯一和导入时自动加后缀；本机目录的单个 Skill 复制与刷新、批量勾选、拒绝未扫描到的路径、部分失败后重试不重复导入；MCP 的值只在 `0600` 的值文件中，资源、列表、数据库都没有，留空保留旧值；删除资源时一并删除值；从本地 `file://` 仓库添加来源（隐藏目录、`node_modules`、符号链接、Skill 子目录，不扫描 `mcp.json`）、按选择导入、检测到更新、更新后内容跟随仓库而保存的值不变、仓库删掉的资源保留并标出、有资源时不能删除来源。不访问网络 |
| `backend/crates/janus-agents/src/runtimes/mod.rs` 的 `tests` | 版本切换与旧版本清理、固定版本不被清理、自动升级的判定（有更新的已安装运行组件才自动装，相同/更旧/固定/有任务在跑时不装）、手动切回固定、`install {}` 解除固定并切到已安装的新版本、固定跨重启保留、失败原因和日志步骤不含 npm、包名或 `node_modules`、从 `package.json` 的 `bin` 读取入口 |
| `backend/crates/janus-agents/src/agent_records.rs` 的 `tests` | 读 Agent 自己的会话记录：Claude Code 一个响应只按最后一行计一次、只读新增的部分、文件变短时从头重读，Codex 的缓存从输入中分出并跟随模型，会话 id 只能是普通的名字 |
| `backend/crates/janus-session/src/launch.rs` 的 `tests` | 保存的 Agent 怎样启动：Claude Code 导出的变量传到运行时、私有变量按名字来回不变；任何 Agent 都不能被指到它自己挑的配置目录；Pi 的自定义 API 作为一个变量交给启动器；Claude Code 的模型请求两分钟没有回应就放弃，除非 Agent 自己另有设置 |
| `backend/crates/janus-agents/src/catalog.rs` 的 `tests` | 添加 Agent 时显示的文字，以及「复制本机配置」列出的内容，在应用的英文表里都有 |
| `backend/crates/janus-agents/src/local_config.rs` 的 `tests` | 复制 Pi 的本机配置只带登录、自定义模型和默认模型，不带包、扩展和 Skill |
| `backend/crates/janus-setup/src/readiness.rs` 的 `tests` | 首页的第一步和团队一行按列表的样子写；数字员工的权限一行用它的 Agent 的说法；团队的问题按原因归在一起；新建团队预设负责人所在的分组 |
| `backend/crates/janus-library/src/employee/employee_files.rs` 的 `tests` | 数字员工文件读回和写出的一样；整组改名并一起改用同一个 Agent |
| `backend/crates/janus-agents/src/host_env.rs` 的 `tests` | 本机环境：路径不出用户目录；沙箱照用户目录摆放、不带的路径除外，用户的那份不带时沙箱自己的那份回来，指向不存在或不带的路径的链接收回；清单从默认值开始、同时改变所有沙箱，互相包含的路径被拒；默认清单正好是 8 项，每种 Agent 始终不链接的路径逐个点名；每种 Agent 自己的数据不管清单怎样改都不指向用户的，换一种 Agent 和 MCP 服务器照常链接；改过清单的人得到新增的默认项，去掉的不回来，包含默认项的文件夹移除后默认项照旧；去掉过 OpenCode 三个目录的人，链接在启动时收回，用户的文件不动、Agent 自己的登录放回；`~/.janus` 和正在用的 Janus home 总不带；试的命令以用户和 Agent 两种身份运行，各自给出输出 |

<a id="tests_http"></a>
### HTTP 接口与鉴权

| 位置 | 内容 |
| --- | --- |
| `backend/src/api/access_tests.rs`、`backend/crates/janus-access/src/guard.rs` 的 `tests` | 经 HTTP、按真实客户端的方式拿凭据：带本机令牌的程序能用接口，没带、带错令牌的程序和浏览器里的网页（带 `Origin`、改绑的域名）一律 401，逐个请求设置、凭据、管家和本机环境的接口；登录回来的地址和 Artifact 页面在 Janus 自己的监听上只对回环地址开放（别的设备的监听由 `backend/src/tests/flow/artifacts.rs` 测）；没有路由的路径 404 |
| `backend/crates/janus-agents/src/api.rs`、`backend/crates/janus-library/src/api.rs` 的 `tests` | 包的路由只靠自己的服务对象就能回答（`janus_kernel::testkit::serve`），拒绝的文字和服务写的一样 |
| `backend/src/api/mod.rs` 的 `tests` | 本机应用和网页、重新绑定到回环地址的域名分得开；每条路由用同一种方式读语言；不是可选值的词按名字拒绝，读不了的请求体或查询参数用文字说明拒绝原因 |

<a id="tests_session"></a>
### 会话层与记录

| 位置 | 内容 |
| --- | --- |
| `backend/crates/janus-model/src/record/status.rs` 的 `tests` | 每个记录状态的线上名字不变，只按生命周期允许的方向转移；失败按原因写成文字 |
| `backend/crates/janus-model/src/record/events.rs` 的 `tests` | 每种事件在审计日志里仍归在原来的筛选类别下 |
| `backend/crates/janus-model/src/seats.rs` 的 `tests` | Agent 进程的座位满时，空出的座位依次给用户、时间表、团队，不再等的跳过，交出的座位不重复计数 |
| `backend/crates/janus-model/src/solo/ops.rs` 的 `tests` | Solo 能做的操作和原因：只有目标 Run 能暂停；值班的会话在值班页停止；对话停止后不能继续，整理只有一轮；对话在说话时也能删 |
| `backend/crates/janus-model/src/record/ops.rs` 的 `tests` | 回放的位置什么都不能做，并用客户端的语言写明原因；拒绝的原因说出被拒的操作。两种规则的每条原因说法互不相同在 `backend/crates/janus-model/src/record/facts.rs` 的 `tests` |
| `backend/crates/janus-session/src/watch.rs` 的 `loop_tests` | 原地打转的检测：单个和交替的循环算，同一个文件不同内容的编辑、编辑和测试交替且输出在变不算，调用和结果完全相同仍算，输出里的耗时和时刻不让调用变成新的，超过窗口后每五次报告一次 |
| `backend/src/tests/flow/deleting.rs` | 还在工作的 Run 不能删除，删除已结束的 Run 删掉它的行和目录，没能删掉目录时可以再删一次 |
| `backend/crates/janus-session/src/live.rs` 的 `tests` | 工具调用的实时预览保留最后几行，一帧要等到间隔才发出 |
| `backend/crates/janus-session/src/acp/updates.rs` 的 `tests` | 会话更新转成事件（计划和命令相同时不重复记录、思考累积、模式切换）、一轮的用量（缺的计数写 `null`，Claude Code 和 Codex 的 `_meta.quota.model_usage` 按 ACP 字段名记为 `models`）、工具调用的 diff、`@路径` 只引用团队内存在的文件 |

<a id="tests_goal_run"></a>
### 目标 Run、视图、收件箱与用量

| 位置 | 内容 |
| --- | --- |
| `backend/crates/janus-model/src/run/status.rs` 的 `tests` | 子任务状态的线上名字不变，只按调度器允许的方向转移 |
| `backend/crates/janus-model/src/run/ops.rs` 的 `tests` | 各状态下目标 Run 能做的操作和原因：排队的 Run 只能马上开始、取消或删除；不在运行的已结束目标按服务允许的方式继续；在运行的 Run 只在第一次交付前能停止；暂停的只能继续；在做的目标先停再删 |
| `backend/crates/janus-model/src/run/subtasks.rs` 的 `tests` | `owns` 的路径规则、可能同时执行的子任务不能负责同一批文件、谁负责某个文件（上下游和已结束的子任务不算）、子任务提示中的段落 |
| `backend/crates/janus-model/src/run/critique.rs` 的 `tests` | 挑错的下一步：成果没变不再挑、发回后挑第二轮、最多两轮、第二轮的问题也发回、哪些算改过没人确认、子任务重新做过时先核对再发回、用户提前结束、没交算一轮、什么时候请负责人重写结论、旧版本里超过两轮的怎样收尾 |
| `backend/crates/janus-runs/src/flow_tests/critique.rs`、`backend/crates/janus-runs/src/flow_tests/gaps.rs`、`backend/crates/janus-runs/src/flow_tests/unresolved.rs` | 交付前挑错的整个流程：谁来挑、看到什么、问题发回给谁、几种停法、第二轮的问题改一次就交付、负责人改到一半断了或额度用完、交付后的一轮只有一个调度、非 Git 目录里只在构建产物目录的成果、重启后接着走，负责人不能删问题；做的人写明的缺口只有挑错的人点名才发回去、谁跟着谁改、只剩缺口时照常合并（`gaps.rs`，照一次真实任务的结构重放）；交付前没处理的失败、写明理由取消的子任务，和有没解决的问题时先不合并 |
| `backend/crates/janus-model/src/session/goal_settle.rs` 的 `tests` | 以 `GOAL_DONE` 开头、或有一行只写了它的回复算负责人确认目标完成，夹在句子里的不算，摘要去掉标记 |
| `backend/crates/janus-model/src/run/traces.rs` 的 `tests` | 结果与痕迹对账（只改负责的文件、用命令改的、负责的文件没有改动、改了范围以外的文件、不是 Git 仓库、没有 `owns`）、工作目录之外的文件另记（不进 diff 范围、不算冲突，单独记成一条提醒、不进对账）、完成后又被别人改过的文件、diff 的范围 |
| `backend/crates/janus-agents/src/usage/tests.rs`、`usage/words.rs` 的 `tests` | 用量账本：用例（`backend/testdata/usage_cases.json`）、每一轮都相加（单轮数字上涨时也不当成累计）、按模型的上报替换主循环用量、没有 total 时按各部分相加、重复的上下文快照不进 token、缺失与 0 区分、费用取会话最新读数且重置前的保留、出错的 0 读数忽略、不跨币种相加、负责人单列、失败与过期尝试的用量计入、取消 Run 或子任务后尝试的结局和备注、等待时间与墙钟分开、回放前缀与全量一致、提醒只读且不完整时带前缀、数字与时长的写法和应用一致、大日志线性；Run 卡片按上报的顺序列出数字、不写没上报的，空账本写明缺什么并仍有用时 |
| `backend/crates/janus-agents/src/usage/period_usage.rs` 的 `tests` | 按时间段的用量：只计区间里的轮次、按 Agent 和模型归集、费用取区间结束与开始时累计之差、没有上报 token 的会话计数、缓存命中率、按时区算活跃天数、区间里没有用量的 Run 不读取、有价格时按模型估算并列出没有价格的部分 |
| `backend/crates/janus-agents/src/usage/prices.rs` 的 `tests` | 按 models.dev 的列表选价：模型系列的厂商优先、主机商的免费列表不算、厂商没有时取多数提供方的价格、无效价格跳过、模型名的查找规则；按百万 token 计价、缓存价格缺失时按输入价、只有总量时不计价、没有价格的轮数和模型。不访问网络 |
| `backend/crates/janus-view/src/tests/mod.rs` 及 `tests/` 下的 `board.rs`、`review.rs`、`sessions.rs`、`turns.rs`、`aside.rs`、`card.rs`、`feed.rs`、`inbox.rs`、`lines.rs`、`page.rs`、`audit.rs` | 给客户端的记录视图（`Pages::record_view`）：子任务、尝试、Agent 阶段、请求进出待处理、消息送达、交付和合并、返工清掉修订、恢复后的状态、对话和值班的状态；逐条增量折叠和一次折叠全部得出同一份视图；看板事实（可能卡住、负责人可能卡住、冲突与越界和覆盖、结果对不上、拆分提议、值班改了文件或没能开工、待处理事项的 key 不重复、排序）；交付审阅的各个阶段、这一轮的要求、中英文的信号；每个会话的事件、开着与否、接管、对话和输入框模式（回放、托管、接管、从中断处继续、对话、留言）；会话按轮排行（结束的一轮收到回复、进行中保持展开、收起时仍显示的内容、只有调用时不另起组头、消息下面的提示归这一轮、状态行不算工作、两个档位在进行中一轮的差别和点开拆出的那一组、间距、看板工具回显和插进来的消息只显示一次）；会话旁边的计划、控制项（中英文标签）、命令、用量（标签、圆环和提示）、尝试的说明和 Git 信息、待发送的消息和等你处理的请求；输入框建议的六档排序、分组、补全和参数提示；实时预览让位给记录；文档清单的三个来源、存在的才列出、worktree 移除后到仓库里找、从文字里找路径；Run 卡片（目标按第一行起标题、去掉 Markdown，写第一个适用的状态，每个成员在做什么、做得怎样，负责人一行的 Janus 说明按读者的语言，子任务、尝试和成员带状态标签，`card.rs`）；会话页的团队动态（负责人的会话里按位置放进帖子，提问留在话题里直到负责人转出，审批、结果、交接、返工、冲突和每次交付都是帖子，结果还没合并的那次 @你，只看一个会话时只排这个会话，`feed.rs`）；会话行的文字（工具调用写成动词加对象、消息怎样送进去、等你处理的请求卡片和表单字段、输入框能做什么、值班每次开工和收工的标记、Janus 的状态和会话切换按读者的语言，`lines.rs`）；会话页面板的内容（子任务的痕迹、下游和设置，每个子任务最新的 diff 和整个 Run 的 diff 在前，只在 Git 以外列出写出的文档，用户写过之后交付收成一行、能复制成文字，原地工作的 Run 没有自己的分支，团队页写代码从哪里来、合到哪里，`page.rs`）；审计（干净的日志保留每条规则并写明数了什么，每条被违反的规则都报出来，`audit.rs`） |
| `backend/crates/janus-view/src/tests/inbox.rs` | 收件箱条目（进行中、已结束、休息中的值班和对话、每次交付一条、选择题的快捷回答和中英文按钮、项目记忆的整理、停了的 Run 写明原因、排队太久），收件箱只读的那一部分和 Run 页的「待处理」逐项一致 |
| `backend/src/tests/flow/inbox.rs` | 收件箱的服务（`Holding::inbox` 和 `Holding::mark_inbox`）：推迟后进「稍后」并给出 `nextWake`、到时回来、忽略后消失、条目消失时记录一并删掉、不能等的审批推迟了也仍在「待处理」；值得通知的事（开着的条目，加上对话里等你接话的回复，接上之后撤下）；读不了的记录只把自己漏掉 |
| `backend/crates/janus-model/src/run/diff/mod.rs` 的 `tests.rs` | diff 输出的解析（行号、未跟踪的新文件、删掉的文件）、一次编辑的改动行和前后 3 行、增删行数、审阅意见按文件和行合成中英文消息 |

<a id="tests_team_steward"></a>
### 值班、项目记忆与管家

| 位置 | 内容 |
| --- | --- |
| `backend/crates/janus-model/src/schedule.rs` 的 `tests` | 时间表按所在时区的钟点到点，夏令时前后钟点不变，不是时间表的写法被拒 |
| `backend/crates/janus-solos/src/loops/mod.rs`、`loops/words.rs` 的 `tests` | 值班自己约的醒来时刻只在时间表的下一次之前才算；醒来的提示用 Run 的语言；值班列表把需要用户处理的排在前面；时间表按表单的样子读出，值班写明自己的状态和下次醒来的时刻 |
| `backend/crates/janus-solos/src/memory/mod.rs`、`memory/consolidation.rs`、`memory/refs.rs` 的 `tests` | 项目记忆：查询标题命中的排前面，每种记忆类型有自己的颜色，像凭据的内容不存，和旧记忆相近的新记忆被指向旧的那条，Janus 在记忆旁写的说明；整理时告诉它上次整理以来的 Run，只给最新的几个；记忆依据工作目录里的文件，并能看出它们变了 |
| `backend/crates/janus-steward/src/tests.rs` | [管家](../domains/20261202-steward.md)：设置先选模型、再同意读取，密钥不外露；同意之前什么都不读、不发；文件夹逐个文件收集并跟随变化，会话只留用户说的话，会话目录可以是别的配置，选的目录认得出是哪种 Agent 的会话，移除后它的条目一起删；消息唤醒 Agent，只带模型、历史和它自己的工具；跟进和每次改动都能撤回；文件夹的改动等批准、只做批准的，不出文件夹、不删除、不覆盖；简报每天到点写一次，按选的间隔归纳新内容；清空对话保留记下的、不再发历史；忘掉管家时删掉它存的一切；试连写明用时；没起名字时叫 Janus；Janus 自己的对话和任务从 Janus 的记录读；撤回同意后保存设置不会恢复它，之后的工具调用什么都不留；图片只随它自己的消息发出，清空对话前一直保留 |
| `backend/crates/janus-steward/src/wiki/about_you.rs` 的 `tests` | [关于你](../domains/20261206-steward_wiki.md#about_you)：只带「做事的方式」「偏好」两节、按页面顺序分节，开头写明不是规则；放不下时用户写的先放、管家写的按最近修改，记下放不下几条；没有条目时不带 |
| `backend/crates/janus-steward/src/wiki/tests.rs` | [管家：Wiki](../domains/20261206-steward_wiki.md#wiki)：「关于你」的两节只收用户说的（文件的条目被拒、Agent 会话的可以、挪不进去、用户在对话里说的照写），只收原则（带日期、太长的被拒，满 8 条先合并才能再加），放不下、不像原则、超过 8 条时回看的检查都写着；页的解析和逐行修改（没动的行一字不变），页名的检查；归纳时写的要有这次读到的出处、摘录要在原文里；用户写的（包括在别处改了、提交的作者不是 Janus 的）管家改不了，只成建议，采纳后才改；在别的编辑器里改的 30 秒后按用户的提交，5 分钟内还在改的页管家不碰；私有页哪里都读不到；用户改页、新建、删除、撤销；第一次归纳看最近 30 天 |
| `backend/crates/janus-steward/src/sources/notification_tests.rs` | 系统通知的收集：只读选了的应用、从不读 Janus 自己，从标记处分页读、同时投递的行不漏，原地改的通知换成新的文字，没有 id 或在不同会话里的同名通知各算一条，macOS 丢掉的行之后照样往下读，数据库被替换时从最近半小时读起，被打断的收集重读不重复，送达满 30 天的删掉，移除的信息源不留状态；信息、通讯录和照片从不读 |
| `backend/crates/janus-steward/src/wechat/tests.rs`、`wechat/ilink.rs`、`wechat/receive.rs` 的 `tests` | 管家接微信：绑定先给二维码、再保存令牌并开始接收，手机要的数字随下一次轮询发出、错了重问，二维码最多续三次；只回答扫码的人，重新取到的消息只答一次并从游标继续，文件不读，来晚的回答留在 Mac 上，微信收不了的回答重试几次后写明；令牌失效后暂停一小时，再试一次后停止；断开、撤回同意或忘掉时停止并删除令牌；微信里说的话不能批准任何东西；陌生人的消息不唤醒管家；只连腾讯的 HTTPS（只对替身用明文 HTTP），失败信息不带令牌和地址；图片从 CDN 取来、解密后随消息显示；简报只在选了时、24 小时内发到微信，否则等用户下次说话时发最新的一份；长回答按行切成几段 |

<a id="tests_orchestrator_flows"></a>
### 编排器与流程测试

编排器（`backend/crates/janus-runs/src/orchestrator/`）的测试文件，以及流程测试覆盖的流程。

<a id="flow_test_files"></a>
#### 测试文件

| 位置 | 内容 |
| --- | --- |
| `backend/src/tests/flow/files.rs` | 替身 Agent 跑完一个子任务后：视图里的会话行、计划、命令和改动行，输入框建议的接口；`/diff`、`/doc`、`/doc/asset`、`/image` 只给这个 Run 点名或为它存的文件（工作目录里没被提到的文件、数据库、别处的文件都是 403，文档只能读到它链到的图片和 Markdown）；审阅消息的接口；事件流把实时帧合成每个会话的预览 |
| `backend/crates/janus-runs/src/orchestrator/tests.rs` | 负责人的交付摘要把它最后一次回复的几段拼回原文、Claude Code 会话只放行看板工具、英文系统层说明与用户指令原文（Janus 的规则在前、用户指令在后，规则里没有工具清单和 Skill 的说明）、负责人说明中的协作者名单、子任务提示中的共享资料、从负责人回复中拆出中英文标题下的共享资料建议、从 `_meta.jetbrains.air` 读取目标状态、完成消息的删节、从工具调用识别改过的文件 |
| `backend/crates/janus-runs/src/flow_tests/`、`backend/crates/janus-solos/src/flow_tests/`、`backend/src/tests/flow/` | 端到端流程：用脚本化 Agent 跑完整 Run。只靠目标 Run 自己就能跑的在 `janus-runs` 包里，背后只有 `Runs`；只靠 Solo 自己就能跑的（对话的每一轮、开对话要的东西、不派活的值班、用户改项目记忆和记忆的版本）在 `janus-solos` 包里，背后只有 `Solos`；跨几个叶子包（视图、收件箱、列表、全局事件流、要派目标 Run 或开对话的管家，以及对话、值班、项目记忆里要用到目标 Run 的部分）的在组合根的 `backend/src/tests/flow/`，背后是 `App`；只靠管家自己的测试在 `janus-steward` 包里，背后只有 `Steward`（`janus_steward::testkit`，端口给空实现）。三处按同样的主题分文件（同名的文件各放自己那一份），共用的夹具在 `janus_session::testkit::flow`，各自的 `harness` 在所在目录的 `harness.rs`，见[测试夹具](20261031-testing.md#harness)。按主题分出的流程在 `backend/src/tests/flow/` 下（`lead.rs`、`delivery.rs`、`messages.rs`、`subtasks.rs`、`board_rules.rs`：下一段所列的负责人、交付与合并、消息、团队协作和看板规则的流程，`project_deletion.rs`：删除项目带走为它存的一切、别的一条不少，进行中的先停下、没合并的存成补丁，删到一半重启后接着删，以前移除的项目留下的一次删完，`sidebar.rs`：侧栏按项目、临时对话和状态分组，进行中的一轮怎样算，任务和对话合在一起翻页，`chats.rs`：和一名数字员工的对话（在自己的目录里、碰不到看板、招聘顾问提议数字员工、下一条消息重新打开、加载不了会话时带着历史新开一个、删除时连同目录且等正在写的日志写完、被拒的消息不当标题、切换控制项后照常收消息、停下的一轮等下一条消息、排队的斜杠命令单独作为一轮、没等到回答的插话不再重发而被拒的插话排到这一轮之后、长回复存全文、没做完就停下的一轮记下原因、Agent 的提示记下来），`project_chats.rs`：和 Agent 本身在项目文件夹里对话（工作目录就是项目文件夹、不建自己的目录，成员没有指令但有资源库和 MCP 路由，第一条消息随创建发出，选项目的菜单先列最近的项目，选了项目的说明写分支和没提交的文件数、同一文件夹里开着的对话写成提醒，删除对话不碰项目文件夹）、和数字员工的对话仍在自己的目录里、只能选一个聊天对象、项目文件夹必须存在，`retract.rs`：撤回消息（撤回正在做的那条停下这一轮、撤回排队的不动这一轮、只能撤回最新一条、关着的对话也记下撤回、目标 Run 撤回排队的消息和留言、撤回插话时停下为用户做的子任务），`seats.rs`：座位和对话池（闲着的对话留着、超过上限时关掉最久没用的、忙的对话不关、只开能继续的对话、满座时停掉最闲的会话、在做的负责人不占满所有座位、目标的负责人交付后才会被停掉），`live.rs`：会话预览正在做的事，`memory_history.rs`：一次整理逐条列出、整体撤销，记忆保留各个版本、能放回其中一个，`usage.rs`、`actions.rs`：同一个 `commandId` 只执行一次、两条消息同时发给不在运行的 Run 只恢复一次、删除后不再写入事件，`owners.rs`：子任务 id 互为前缀时提问各归各的、名为 `lead` 的子任务不是负责人，`loops.rs`：值班开工一次是 Janus 的一轮提示、摸鱼时记下时间表的下一个整点、系统层写明值班的工作方式而不带用户的提示、也不讲工具怎么用、名字由用户起、没起时用提示的第一行（会话标题不当名字）、会话里没有看板工具、按 key 只派一次、派出的 Run 带来源、回答问题唤醒它、开工提示列出还在进行和刚结束的派出 Run、派出的 Run 进行中时同一个 key 再派把补充转给它的负责人（别的值班同一个 key 转不过去）、用户的消息不改下次醒来的时刻、删除值班保留派出的 Run、删除项目时它的值班和项目记忆一起删、项目已经不在的值班下次启动时删掉；干活时再来的唤醒合并成一次、它约的再看一次挺过合并的开工、值班在自己的副本里干活（会话的目录是副本，你的目录不变，改的文件记 `loop.touched`，下次开工前副本清掉并对齐到你新的提交，删除值班时副本和仓库里的记录一起删）、暂停后时钟不唤醒但手动可以；重启后错过时间的值班只醒一次；应用是英文时新建的值班，系统层、工具说明和返回都是英文，`memory.rs`：负责人和协作者写的记忆记着成员和 Run、按 id 更新不新增、按 id 和按词读、空记忆和未知类型和像凭据的内容被拒、别的项目的记忆读不到也改不了、只有整理能删、负责人和子任务的系统层有项目记忆一节（只写有几条记忆、记忆不是规则，用法在工具说明里）、被取消的 Run 写的记忆不进索引；英文的 Run 里这一节、工具说明和返回、整理的说明和提示都是英文；整理是一个只有记忆工具的单独会话，同时只有一次，一轮结束记 `memory.consolidated` 并交付、不能继续；交付 5 个 Run 自动开始整理而 4 个不会，24 小时内不再开始；用户改过的记忆算用户的、删除后不存在，`pi.rs`：Pi 的协作者从启动时交来的资源包读 Skill、经启动时交来的看板交结果、系统层是协作约定，对话的第一句回复没有启动横幅（去掉丢弃横幅的处理时两个测试都失败），`queue.rs`：名额满了时目标按先后排队、排队的 Run 没有 worktree 和成员快照、离开队列先记 `run.starting`、只能立即开始或取消（已经离队时返回冲突）、暂停让出名额、删除排队的 Run、重启后队列原样保留，领走后没准备完的 Run 重启时回到队列、没能开始的「从中断处继续」时重新排队，`skill_router.rs`：系统层不写 `janus-skills` 的位置，替身 Agent 从 `session/new` 交给它的资源包加载目录，在目录里找到 Skill 再读，Janus 记一条 `skill.used`（读目录不算），资源库数出读过它的会话、给描述太短的 Skill 加提示，下一个 Run 的目录把读过的排在前面，英文的 Run 拿到英文的目录，`library_router.rs`：命令启动的服务器不交给会话本身，由 Run 的 MCP 路由提供；会话打开时不启动任何服务器，`initialize` 时没有名片的启动一次说明自己；`instructions` 写服务器的用途（取它 `instructions` 的第一行）和工具，`tools/list` 只有 `find_tools`、`call_tool`、`run_code`，`find_tools` 按关键词给出带参数的工具、`call_tool` 接受 JSON 字符串的参数、写错的名字列出相近的；同一个 Run 的会话共用一个进程（负责人的调用用协作者启动的那个，服务器说工具变了大家都看到新的），会话关闭时服务器照常；工作目录是 Run 的 worktree、回答服务器的 `roots/list`、服务器在自己的隔离环境里（看不到 Janus 进程的变量，资源的值不能改 `HOME`）、退出后下次用到时重新启动、修改资源后带着新值重启、另一个 Run 从记下的名片找工具不启动、列表读完分页、不列只能以 task 方式调用的工具、`initialize` 用 Agent 请求的版本或 Janus 最新的版本、未知工具返回 `-32602`、Agent 取消调用后路由停止等待并通知服务器、每次调用记 `mcp.routed` 不记参数、协作者的令牌不能冒充负责人、负责人派出后每个工具第一次调用记 `lead.routed`、取消 Run 时服务器和它派生的子进程一起结束且之后不再启动、删除资源时删掉隔离目录和记下的名片，路由的工具名不超过 46 个字符且不会同名，服务器名含 `__` 或以 `_` 结尾时也不会（`routed_names_fit_and_stay_apart`），新建的服务器预先启动一次、数出能调用的工具、停掉，HTTP 服务器预先连接一次、数出工具，命令写错的、只用 Janus 不支持的协议版本的写明原因，修改后旧结果作废（`servers_are_prepared_when_added`）；HTTP 和 SSE 服务器不交给会话，路由用保存的 header 经 Streamable HTTP（回应是事件流时也能读）和 SSE 调用，header 值错的服务器（返回 401）找不到工具、调用时报未知工具（`-32602`），服务器忘掉会话后下一次调用重新连接，取消 Run 时用 DELETE 结束服务器上的会话（`url_servers_are_reached_by_the_router_with_their_values`）；代码模式：`run_code` 的脚本用 `Promise.all` 调用工具、打印和返回都交回、每次调用记 `mcp.routed`、写错的工具名列出相近的，`save_as` 存成带 `code.js` 的 Skill，下一个 Run 的 `run_code` 描述列出它并能用 `skills.<名字>` 调用，关掉代码模式后只给两个工具、`instructions` 不再提它（`code_mode_runs_scripts_and_keeps_them_as_skills`）；`janus-library` 的 `mcp/client.rs` 自己的测试：事件流按空行分成事件，跳过注释，多行 `data` 合并；`janus-session` 的 `router/mod.rs` 自己的测试：闲置 10 分钟的服务器被清理停掉、在用的不停（`idle_servers_stop`），`janus-session` 的 `router/say.rs` 的自我介绍放进 2000 个字符、放不下时只留名字和数量，`janus-session` 的 `router/find.rs` 的匹配（中文查询、近名不算、按名字查找），包 `janus-code-mode` 的 `lib.rs` 和 `script.rs` 的脚本运行（工具调用、限制、超时、内存、带代码的 Skill），`backend/crates/janus-code-mode/tests/helper.rs` 启动真实的 `janus-code-mode`（逐行的协议、没给脚本时退出码 2、`run` 端到端、`testkit` 找到同一个程序），`worktrees.rs`：同一个仓库上的两个 Run 各在自己的 worktree 里、`.worktreeinclude`、交付把结果合并回项目文件夹当前的分支而对话继续在 worktree 里、用户目录里没纳入版本管理的同名文件挡住时交给负责人（它那一轮之后仍是这样时不再重复交，用户移走文件、告诉负责人后它的一轮结束时自动合并）、重启后移除结果已经合并、7 天没有动静的 worktree 并在继续时从带回的提交重建、删除 Run 时存补丁、创建前的两种提醒和选择带上未提交的改动（副本里有、用户目录不变、不选时不带），`critique.rs`：交付前和 `critique: true` 的挑错（没改成果的不挑、按三种顺序选人、每轮新会话、挑错的人看得到和看不到的、问题要有依据、负责人不能删改问题、发回原执行者、三种停法、重启后接着走、改过成果的重写结论、下游等它），`unresolved.rs`：交付里还有没完成的事时不合并和怎样解除、没解决的问题由 Janus 列成一页且不算成果，`results.rs`：交结果只有那段话和没解决的、格式不对当场退回、写明没做到的照样算完成并记成问题、下游和负责人读到那段话，`rework.rs`：`continues` 和 `retry` 的 `session: "continue"` 热会话续接与回退、返工回到原会话（`session` 必填、不新建子任务）、返工时列出基于旧结果完成和正在执行的下游并通知正在执行的、要接着从没开过会话的子任务时回复中说明并记下回退原因，以及 `collaboration.rs`：事件驱动 `wait` 与实时心跳、多步交替死循环检测、负责人改文件冲突与过期提醒、负责人派出子任务前改文件不报而派出后每个文件报一次（「[失败]」不再建议负责人自己做）、用户直接介入协作者会话时负责人在下一次 `wait` 中读到「[用户介入]」且不被提前唤醒（包括在人工接管时以当前结果结束，这一步同样记为 `session.interrupted`）、分身（`clones`）与全局并发上限、超过 Token 参考值后继续调度和交付、协作者用 `janus.ask` 带上拆分提议、崩溃的尝试仍按 Agent 的会话记录计 token），作为组合根流程测试的子模块共用它的夹具 |

<a id="flow_test_coverage"></a>
#### 流程测试覆盖的流程

流程测试覆盖的流程包括：通过看板编排（先校验后执行、进展、提问与回答、交付）、负责人结束后提问转给用户、重启后恢复看板并继续编排、审批和表单请求到达用户、Git 仓库上的子任务在这个 Run 自己的 worktree 中运行并产生 diff（用户的目录不受影响）、负责人重试失败子任务后下游恢复、暂停、重启后恢复失败和阻塞的子任务、没交结果的提醒一次、仍没交就交给负责人、负责人处理失败子任务（重试、取消、交给用户决定）、负责人回复不等长回合、修订上游结论后下游以修订为准、停滞检测（没有动静只报告一次、原地打转、同一个文件连续编辑或编辑与测试交替但内容和输出在变时不算原地打转、反复跑同一个失败测试时输出中的耗时和时刻不影响判断、等审批和用户打断后掌握会话的时间不算）、`wait` 只因子任务开始等告知消息不提前返回，这些消息随下一条完成或提问一起带上、项目的共享资料进入负责人说明，负责人的建议条目与交付摘要分开、资源库中 stdio 和 HTTP 的 MCP 和 Skill 只经路由到达会话：`session/new` 只有 `janus-tools` 和看板，没有值，资源记为 `mcpRouter` 和 `skillRouter`，Skill 在资源包的 `janus-skills` 下，Run 记录和事件中没有值、看板推送进支持插话的负责人（推送过的消息不再由 `wait` 返回）、插话被 Agent 读到后记为送达、两个子任务同时改同一个文件（报告给负责人、提醒双方、负责人和协作者的 `board` 中可见）、交付审的是这一轮（再次交付只含这一轮的子任务和改的文件、负责人自己改的文件单独列出、不是 Git 目录时负责人改了文件也再次交付、交付后只问不改的一轮记一条这一轮已结束、交付后打断负责人不交付改了一半的东西直到用户交还或以当前结果完成、交付过的 Run 不能停止）、Run 状态跟随看板（暂停时负责人结束不交付、交付后继续下指令会重新打开、多个依赖失败时逐个处理、没有执行的子任务列在没做完里、重试恢复连带取消的下游）、编排的团队结构（可能同时执行的子任务负责的文件不能重叠、挑错的结果不能用 `amend` 改）、工作目录里的痕迹（改了别的子任务负责的文件立即报告、结果和改动对不上时标出、diff 只含子任务自己的文件、上游完成后文件又被改过时告诉下游、重启后痕迹仍在）、负责人没有动静时报告给用户、会话中能看到 Agent 的思考、计划、斜杠命令、进行中的工具调用和它的 diff、用量和模式，用户能在会话中切换控制项（空的控制项被拒绝）、用 `@路径` 引用工作目录里的文件（不存在的不引用）、负责人的目标一直不自己结束时 Janus 问负责人、负责人确认后清除目标并交付（摘要不带标记）、交付后负责人会话继续接受普通指令和新的 `/goal`、只有事件记录的历史 Run 发消息会重新打开负责人会话、Claude Code 会话只放行看板工具、用量账本（按模型上报的子 Agent 用量、只报上下文的会话、两轮上涨的单轮用量都正确计入，`board` 的子任务详情、交付与重启后重算的数字一致，不带 `subtask` 的 `board` 不含用量；取消 Run 时进行中的尝试记「已取消」且已上报的用量保留）。停滞检测的测试把 `Config.stall_after` 改成 1 秒。

测试里的服务重启和真实服务一样：真实服务的 home 锁只允许一个进程使用同一个数据库，所以测试先用 `stop` 停掉旧的 `App`（杀掉它的 Agent 进程，断开它的数据库），再在同一个 home 上起新的，不让两个 `App` 同时写同一个 Run。
