# 源码文件：入口、基础机制与设置对象

本文按文件列出编排器（`backend/`）中入口、基础机制、Agent、设置对象、资源库、用量和存储的职责，以及测试替身。会话层、记录、Solo、视图、目标 Run 和各功能（对话、收件箱、项目记忆、值班、管家）的文件见[源码文件：会话、记录与各功能](20261213-module_files_records.md)。目录的划分、编排器各部分的分层、`App` 的方法分布和基础模块见[模块与启动顺序](20261116-modules.md#modules)，由架构测试守住的规则见[由测试守住的规则](20261116-modules.md#enforced_rules)，macOS 应用的源码结构见 [macOS 应用](20261031-frontend.md#source_layout)。

## 导航

- [入口、接口与组合根](#files_entry)：找 `main.rs`、`start.rs`、`cli/`、`api/`、`janus-assets`、`janus-kernel` 和 `app/` 下某项职责在哪个文件时阅读。
- [基础机制](#files_base)：找 `janus-base` 包里某项职责在哪个文件时阅读。
- [Agent、设置与鉴权](#files_agents)：找 `agents/`、`janus-session` 的 `checks.rs`、`launch.rs`，`janus-access` 和 `setup/` 下某项职责在哪个文件时阅读。
- [数字员工、项目、团队预设、资源库与存储](#files_resources)：找 `janus-library`、`janus-agents` 的 `usage/`、`janus-store` 和 `janus-model` 的 `attachments/`、`worktrees/` 下某项职责在哪个文件时阅读。
- [测试替身与 macOS 应用](#files_tests_app)：找 `backend/testdata/` 和 `frontend/macos/` 下某项职责在哪个文件时阅读。

<a id="files_entry"></a>
## 入口、接口与组合根

| 文件 | 职责 |
| --- | --- |
| `backend/src/main.rs` | 程序 `janus` 的入口，只调用 `start::main`；二进制不编测试（`[[bin]] test = false`） |
| `backend/src/lib.rs` | 组合根这个库：`app/`、`api/`、`cli/`、`start.rs` 和组合根的测试（`tests/`：跨几个叶子包的流程测试 `flow/`、数据升级测试 `upgrade/`） |
| `backend/src/start.rs` | 命令行参数、启动顺序、按固定间隔运行的后台任务（`periodic`），以及交给 `cli/` 的配置命令 |
| `backend/src/cli/mod.rs` | `janus guide`、`status`、`agent`、`employee`、`steward`：用户自己的 Agent 配置 Janus 的命令，带本机令牌请求正在运行的服务；给 Agent 的说明在 `backend/crates/janus-assets/cli/guide.*.md`，见[命令行](../interfaces/20261205-cli.md) |
| `backend/src/api/mod.rs` | HTTP API 和会话的 MCP 端点：合并各包的 `routes()`（`router`），把记录页挂在 `/api/runs`、`/api/solos` 两个前缀下并只回答各自的记录（`owned_by`），每个请求先过 `janus-access` 的鉴权（`janus_access::guard::guard`）。自己只留同时用到几个叶子包的路由：`setup`（服务的 meta 和 `janus status`）、`start`（开始一个对话或任务，和开始页显示的东西）、`artifacts`（Artifact 的外壳、页面和评论）、`other_devices`（别的设备能打开的路由、开关和链接）；没有路由的路径返回 404 |
| `backend/crates/janus-assets/src/lib.rs` | 编译进 `janus` 的非 Rust 文件：默认数字员工的文件和头像（`EMPLOYEE_FILES`）、Pi 的启动器和扩展（`PI_FILES`）、管家的 sidecar（`sidecar`）、Artifact 的外壳（`artifact_frame`）、没解决的问题那一页的模板（`issues_page`）、`janus guide` 的说明（`cli`）；只有 `janus` 依赖它，改了这些文件只重编它和 `janus`。除了 `janus guide` 的说明，组合根把它们装进 `Kernel::assets`（`app/mod.rs` 的 `ASSETS`，默认数字员工在这里由 `EmployeeSeed::all` 解析一次） |
| `backend/src/app/data_shape.rs` | 每类存储对象登记的字段和检查（`problems`，`janus migrate --dry-run` 由 `start.rs` 把它传给 `dry_run`），以及 `testdata/data_shape.json` 的快照。登记表引用各领域的类型，所以放在组合根，`janus-store` 和 `janus-kernel` 不认领域 |
| `backend/src/tests/upgrade/` | 用今天的代码读升级后的数据：升级完的库只有服务登记的对象（`data_shape::problems`），行读得成各领域的类型，见[数据升级测试](../operations/20261206-e2e_tests.md#upgrade_tests) |
| `backend/src/app/mod.rs` | `App`、编进 Janus 的文件（`ASSETS`，建 kernel 时交给它）和装配 `App` 用的 `Configs`（共享的 `Config` 加上各部分自己的时限和上限：`SessionsConfig`、`RunsConfig`、`AgentsConfig`、`StewardConfig`，各自定义在所属的模块里，`Configs::shorten` 让测试的设置调短等待）的定义；`App::new` 先建 `Kernel`，再自下而上建各服务对象、把端口的实现交给用的一方，最后按顺序登记监听者（`listeners`）：交汇处的服务对象 `Holding`（全局事件流、关掉最闲的会话）、目标 Run 的 `Runs`、资源库的 `Library`（Agent 删了时绑定它的数字员工改为未绑定）、`janus-solos` 的服务对象 `Solos`（派出的 Run 结束时唤醒值班，换了时区时重排下次开工，交付够数时开始整理，资源库的条目改了时停掉各 Solo 的服务器）、`janus-steward` 的服务对象 `Steward`（管家派出的 Run 变了或删了时，管家的视图跟着变）、视图的 `Views`（记录删了时放掉它的折叠）；服务对象都由总线弱持有（`told::weakly`）。`App` 只持有 kernel（`k`）和各部分服务对象的 `Arc`，各部分的状态在它自己的服务对象里，锁和表只有所属的包拿得到 |
| `backend/crates/janus-kernel/src/lib.rs` | 各部分共用、又不属于任何一部分的东西（`Kernel`，见 [Kernel](20261116-modules.md#kernel)）：数据库、共享的配置 `Config`（布局、监听地址、Node 路径、用户的主目录）、新事件的广播（`events`）、给应用全局事件流的变化（`Change`：Run 的状态、值班、项目记忆、没经应用改动的资源库、Agent、运行组件、收件箱标记、管家、时区，一条广播）、会话预览的广播（`live`）和监听者的总线 |
| `backend/crates/janus-kernel/src/assets.rs` | 编进 Janus、由服务交给 kernel 的文件（`Assets`）：今天的默认数字员工、Pi 的启动器和扩展（Pi 的 `Fixed::files` 从这里取）、管家的 sidecar（它的版本是这几个文件的哈希）、Artifact 的外壳 |
| `backend/crates/janus-kernel/src/told.rs` | 部分之间的事件：发生了什么（`Happened`：记录的状态变了、记录删了、在列表里变了样、对话变成了任务、对话有了回复或断开、整理撤销了、项目新建、保存或删除、Agent 删了、资源库条目改了、会话在等座位、用户换了时区），由 `Kernel::tell` 依次交给登记的每个监听者（`Listener`）。服务在启动时登记一次（`Kernel::listen`），之前说的没人听到；总线不认识任何监听者所在的模块。服务对象自己当监听者时经 `weakly` 登记，总线不让它多活。监听者当场处理，耗时的事放到后台 |
| `backend/crates/janus-kernel/src/http.rs` | 各部分的 HTTP 路由共用的东西：拒绝（`ApiError`）和最外层按请求的语言写出它的中间件（`word`），处理函数读请求用的提取器（`Wording` 经 `HasKernel` 读应用的语言，`Body`、`Params` 把读不了的请求体和查询参数说成文字），回复（`reply`、`ok`、`blocking`） |
| `backend/crates/janus-kernel/src/prefs.rs` | 用户的全局选择，各是 `configs` 里自己一类的一行：应用语言（`/api/language`，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language)）和 Janus 的时区（`/api/time-zone`，`Kernel::time_zone`、`Kernel::clock`，见 [Janus 的时区](../domains/20261202-time_zone.md)） |
| `backend/crates/janus-kernel/src/api.rs` | kernel 的路由（`routes()`）：读和改应用语言、时区 |
| `backend/crates/janus-kernel/src/records/mod.rs` | 每部分都读的记录（`RecordsDb`）：`runs`、`solos` 的一行是 `RecordRow`，记录的状态、事件日志和请求、删除一条记录连同它的索引，值班和管家派出的任务和对话（`dispatch_key`：`dispatched`、`dispatched_by`、`dispatched_counts`）；子模块 `solos.rs` 是 Solo 自己的列，`chats.rs` 是对话的查询（`ChatsDb`：用户最近和哪个 Agent 对话）。各部分自己的表和只有它问的查询跟着它放：目标 Run 的派发队列、尝试、输出和验证（`janus-runs` 的 `store/`，合并回分支的记录在 `merge_backs.rs`），命令（`janus-session` 的 `action/store.rs`），收件箱的推迟和忽略（`inbox/marks.rs`），用量（`usage/store.rs`），Skill 被读的次数（`janus-library` 的 `store.rs`），Agent 最近给的命令（`janus-view` 的 `store.rs`），项目记忆的 `memories` 表和记忆的类型（`MemoryKind`）在 `janus-solos` 的 `memory/store.rs`，管家的表在 `janus-steward` 的 `store/`。`Db` 在 `janus-store`，Rust 不让别的包给它加方法，所以每处的查询是一个 trait（`RecordsDb`、`MemoryDb`、`StewardDb` 这类），用的地方 `use` 它 |
| `backend/crates/janus-kernel/src/testkit.rs` | 一直编译、只有测试用：kernel 自己的测试用的 `kernel`、测试数据库 `temp_db`，以及只有测试才做的写入（`TestRecords`：直接插入一条记录、不按合法的状态变化改状态） |

<a id="files_base"></a>
## 基础机制

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-base/src/wire.rs` | `wire_enum!`：存储和传输时用固定字符串的枚举，每个值的字符串只写一次，`as_str`、`parse`、`ALL`、`Display` 和 serde 都由它生成 |
| `backend/crates/janus-base/src/config.rs` | Janus home、配置项（环境变量与 `config.toml`）、Janus 日志。配置只在启动时读一次，写进 `Configs`（共用的 home、监听地址、Node 路径，各部分的并发上限、时限等）；其余代码只读这些配置，所以指向另一个 home 的 `App`（例如测试的）不会碰到用户的 `~/.janus` |
| `backend/crates/janus-base/src/git/mod.rs` | Janus 运行的每个 `git` 的入口，都从 `command` 起步（不继承启动环境里指向别处的变量、不等终端输入、关掉文件系统监视程序）：只读查询（`read_only`、`output`、`scoped_output`、`read`、`query`）设置 `GIT_OPTIONAL_LOCKS=0`，不与同一工作目录中 Agent 的 git 操作抢 `index.lock`，和 HEAD 比较用 `git diff-index`，因为 `git diff` 不受这个变量控制，仍会刷新索引；写入（`write`）关掉仓库的钩子；`fetch` 给资源库的 Git 来源用，带超时；`state` 是一个目录的分支和未提交改动数（检查项目文件夹和开始前的提醒都用）；`repair_worktree` 和 `heal_worktree` 在 worktree 或原仓库搬过家后重新接上两边的链接（恢复和搬 Janus home 时用）；`git/new_files.rs` 把未跟踪的文件写成相对空文件的 diff，一次 `git hash-object` 算出全部对象 id，不为每个文件起一个 `git` |
| `backend/crates/janus-base/src/files.rs` | 一个文件夹里的文件现在是什么样，写成一行指纹（`print`、`print_of_commit`）和前后变了哪些（`Files`）：Git 里是 Git 会提交的那棵树，用临时的索引和对象目录算，不往仓库里写；不在 Git 里的看路径、大小和修改时间 |
| `backend/crates/janus-base/src/git/remote.rs` | 用户填的仓库地址：接受哪些（`address`），和它通信（`remote`，管家的 Wiki 用），把它完整克隆下来（`clone`，新建项目用） |
| `backend/crates/janus-base/src/text.rs` | 估算 token（`tokens`：中日韩文字一字一个，其他 3.5 个字符一个）；截断文字的唯一规则（按字符数，截掉时加 `…`）：`clip`、`one_line`、`squash`（并成一行，不截）、`cut_at_word`（在词边界截，给 Agent 读的说明用）、`tail`（输出的最后一段）、`first_line`、`short_sha`；时长的文字：粗略的 `span` 和到秒的 `duration`，都按语言写；按 Janus 的时区写日期和时刻的 `Clock`（由 `Kernel::clock` 给出）；写给人看的数字：带千分位的 `num`、三位有效数字的 `compact`、Agent 报来的金额 `money`；以及做文件名和 id 用的 `slug` |
| `backend/crates/janus-base/src/turn.rs` | 只管「轮到谁」、不保护数据的锁（`Turns`）：一种改动一次只做一件，各领域用它定义自己的锁（`WorktreeWrites`、`Settling` 等）并写明它隔开什么 |
| `backend/crates/janus-base/src/front_matter.rs` | Markdown 开头的 YAML 元数据：Skill 的 `SKILL.md` 和[数字员工文件](../domains/20261031-agents_and_employees.md#employee_files)共用的读法（`field`、`body`）和写法（`quote`） |
| `backend/crates/janus-base/src/util.rs` | 当前时间（`now_ms`）、由时间生成的唯一 id（`new_id`，同一毫秒内也不重复）、展开 `~`、整个写入一个文件（`write_whole`：先写旁边的临时文件再改名，文件只有自己能读写）、凭据文件（`write_private`：同样整个写入，所在目录也设成只有自己能进）、字节写成十六进制（`hex`，所有哈希和令牌的文字形式）、系统随机数（`random_bytes`，读不到时报错，由调用方说明做不成什么）、日志文件的最后几行（`file_tail`，给出错时看原因） |
| `backend/crates/janus-base/src/pill.rs` | 各端共用的状态写法：一两个字加颜色的 `Pill` 和颜色 `Tone`，任务、设置、资源库和管家的视图都用它 |
| `backend/crates/janus-base/src/lang.rs` | 给 Agent 的文字用的语言：`Lang`（中文或英文）和两版文字里选一版的 `tr!`，见[注入的语言](../domains/20261031-goal_mode.md#prompt_language)；用哪种语言是 `prefs.rs` 里的设置 |
| `backend/crates/janus-base/src/search.rs` | 项目记忆、Wiki 和信息源条目共用的检索：切词 `terms`、BM25 排序 `rank`（标题、摘要、正文的权重）、给 FTS5 的 `indexed` 和 `fts_query`，见[检索](20261214-search.md) |
| `backend/crates/janus-base/src/testkit/scratch.rs` | 只有测试用：测试的文件夹（`dir`），都在 `<系统临时目录>/janus-tests-<进程号>/` 下，下一次运行删掉已结束的进程留下的；同一个名字在一个进程里只能取一次 |
| `backend/crates/janus-base/src/testkit/mod.rs` | 一直编译、只有测试用（`testkit_is_used_only_by_tests`）：各包测试共用的小工具，解析过的测试文件夹（`resolved_dir`）、各包共用的测试数据（`testdata`，`backend/testdata/` 下的文件）、连同文件夹写文件（`write`）、以测试身份运行 `git`、等条件成立（`until`）；建 `App` 的 `test_app` 和带数据结构检查的测试数据库 `db` 在 `app/testkit.rs`，装好替身 sidecar 的管家（`stand_in_sidecar`、`set_up`）在 `janus-steward` 的 `testkit.rs` |
| `backend/crates/janus-base/src/process.rs` | 结束 Janus 启动的进程组（`stop_group`：先 TERM，`STOP_GRACE` 后 KILL，组长先退出也不放过它启动的进程）：ACP 运行组件和它启动的 Agent、命令方式的 MCP 服务器都用 |
| `backend/crates/janus-base/src/layout/mod.rs` | Janus home 中每个位置的唯一来源（`Layout`，由 `Kernel::cfg` 持有）：顶层分类 `TOP`、Agent / 资源 / Run 和对话各自的路径与删除时要删的全部路径、沙箱的 `HOME` 和 `TMPDIR`（`Sandbox`）；只认路径，不认记录的种类（种类到目录组的对应在 `janus-model` 的 `record`），见[目录规范](../operations/20261031-deployment.md#layout) |

<a id="files_agents"></a>
## Agent、设置与鉴权

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-access/src/lib.rs` | 谁能访问 Janus（叶子包 `janus-access`，服务对象 `Access`）：读出或生成本机令牌（`data/secrets/local-token`，本机应用要带它），见[本机令牌](../operations/20261206-security_network.md#local_token) |
| `backend/crates/janus-access/src/guard.rs` | 每个请求先过的鉴权（`guard`）：按路径分开看板 MCP、本机浏览器打开的地址和 `/api/`，本机应用的判断（`from_local_app`）和比较密钥（`same_secret`），见[网络暴露](../operations/20261206-security_network.md#network_exposure) |
| `backend/crates/janus-access/src/other_devices.rs` | 别的设备看 Artifact 的监听（服务对象 `OtherDevices`）：开关（设置种类 `other_devices`）、按开关绑定和关闭、没能监听的原因，以及请求从哪个监听进来、能不能评论（`CameFrom`），见[别的设备](../operations/20261206-security_network.md#other_devices) |
| `backend/crates/janus-access/src/addresses.rs` | 这台 Mac 给别的设备用的地址：列出网卡、分清局域网、Tailscale 和 VPN，查 Tailscale 上的机器名，以及 macOS 防火墙有没有拦下 Janus |
| `backend/crates/janus-agents/src/host_env.rs` | 本机环境：把用户目录的每一项链接进每个 Agent 和 MCP 服务器的 HOME，清单里的路径和这种 Agent 自己的数据除外，默认清单（取自各 Agent 的 Profile）、用户增删的保存和「试运行」，见[本机环境](20261217-macos_settings.md#host_env) |
| `backend/crates/janus-agents/src/runtimes/mod.rs` | `Agents` 的运行组件部分：清单、按需安装、自动升级、固定与回滚，以及 Pi 锁定版本的安装（`Fixed`，随它写入 `backend/crates/janus-assets/pi/` 中 Janus 的启动器和扩展，见[锁定版本的运行组件](20261031-runtimes.md#fixed_versions)）。进行中的安装、查到的最新版本和会话占用的版本（`RuntimeState`）由 `App` 持有，不是进程级的全局变量 |
| `backend/crates/janus-agents/src/runtimes/release.rs` | 从发布服务器下载的运行组件（Antigravity 的 `agy`）：读发布清单、下载、按 SHA-512 校验、从压缩包里取出程序，见[从发布服务器下载的运行组件](20261031-runtimes.md#release_runtimes) |
| `backend/crates/janus-agents/src/runtimes/packed.rs` | npm 包里压缩的程序（Grok 的 `grok`）：用 Janus 的 Node 解压到版本目录，核对发布方的签名，见 [npm 里压缩的程序](20261031-runtimes.md#packed_programs) |
| `backend/crates/janus-agents/src/runtimes/view.rs` | Agent 卡片上运行组件那一行的文字：版本后的状态、版本菜单、上次安装失败时 Janus 的说明和悬停提示（`GET /api/runtimes`） |
| `backend/crates/janus-setup/src/lib.rs` | 包 `janus-setup`：设置页读到的东西（`GET /api/setup` 和它下面的各页）：能不能开工（`readiness.rs`）和各页的文字（`view/`），以及这几页的 HTTP 路由（`api.rs`：设置页、项目文件夹的检查、数字员工编辑器的草稿）。设置对象本身归各自的模块：Agent、数字员工、项目、团队预设、资源库；语言和时区在 `janus-kernel` 的 `prefs.rs` |
| `backend/crates/janus-agents/src/api.rs` | Agent 这部分的路由（`routes()`）：保存 Agent、运行组件和它的安装日志、本机环境和试命令（只给本机应用）、Agent 的环境变量和编辑器的模板、复制本机配置的预览、新 Agent 的 id、跨 Run 的用量和价格同步。检查和登录 Agent 是会话层的路由（`janus-session` 的 `api.rs`）；删除 Agent 要先问有没有 Run 或 Solo 占着它，在服务的 `api/setup.rs` |
| `backend/crates/janus-agents/src/env_text.rs` | Agent 的环境变量在编辑器里的文本：一个变量一行（`env_text`，私有值只写名字），认证方式的模板只补上文本里还没有的变量（`with_template`） |
| `backend/crates/janus-agents/src/catalog.rs` | Agent 类型和登录方式 |
| `backend/crates/janus-agents/src/kinds/` | Agent 的类型（`AgentKind`）和每种的 Profile 与驱动（[ADR](../decisions/20261211-agent_profiles.md)）：`codex.rs`、`claude.rs`、`pi/`、`opencode.rs`、`antigravity.rs`、`grok.rs` 各写一个 `static PROFILE` 和一个 `Driver`，`AgentKind::profile()` 是唯一按类型分支的地方。`Profile`（`profile.rs`）是事实：「添加 Agent」里的条目、运行组件（Pi 锁定的版本和随它写入的启动器、扩展在 `pi/`）、本机配置目录、隔离目录的变量或启动参数、CLI 路径的变量、默认变量和固定变量、API Key 的变量、环境变量是否可能带凭据、Janus 替它登录的方式、自定义 API 要填什么、默认权限模式、各模式的设置和打开会话时才能给的模式（`OpeningMode`：`_meta` 或启动参数）、`/goal`（`Goal`：在哪里报告、是否在这一轮之后推进、怎样清除）、系统层的通道、启动时的开场、是否先信任工作区、何时连 HTTP MCP、Skill 包的目录和形式、会话记录（`Records`：布局、读一行、累计用量）和每个会话留下的目录。能否当负责人、哪些通知是会话更新、目标状态在哪里、启动时的变量和会话记录的位置都由 `Profile` 的方法推出。`Driver` 只有每种 Agent 自己的代码：登录方式带来的变量、启动前整理隔离配置、打开会话和加载资源包的 `_meta`、复制本机配置的四步。服务说出的 Agent 名单由 `kinds::names` 和 `AgentKind::leads` 拼出 |
| `backend/crates/janus-agents/src/lib.rs` | Agent 的记录（`Agent`，登录方式、配置检查和登录的状态都是枚举）、保存与删除（`remove_agent` 删掉记录和目录后说一声 `Happened::AgentGone`）、隔离目录和密钥 |
| `backend/crates/janus-session/src/launch.rs` | 怎样启动一个 Agent 的 ACP 进程（`spec_for`）：沙箱、运行组件、Agent 上配置的变量和凭据，按顺序叠加 |
| `backend/crates/janus-agents/src/sandbox.rs` | 每个 Agent、路由启动的每个 MCP 服务器各自的用户环境：自己的 HOME、XDG 目录和临时目录，从本机只带 `HOST_ENV` 里的几个变量（`sandbox_vars`、`sandbox_env`），以及只有 Janus 能设的变量（`is_sandbox_var`） |
| `backend/crates/janus-agents/src/environment.rs` | Agent 私有凭据文件的读写、Claude 环境变量的公开和私有值及升级 |
| `backend/crates/janus-session/src/checks.rs` | 配置检查（运行组件、启动命令、凭据、会话、试运行）和账号登录 |
| `backend/crates/janus-session/src/api.rs` | 会话层的路由（`routes()`）：开始一个 Agent 的配置检查、账号登录 |
| `backend/crates/janus-setup/src/readiness.rs` | 设置页读到的能不能开工：数字员工为什么不能运行、团队预设和项目默认谁来做按原因归组的阻碍、谁能当负责人和成员、「开始使用 Janus」的步骤、预设和项目页上的一行说明 |
| `backend/crates/janus-agents/src/session_options.rs` | 会话控制项的解析、数字员工保存的值、Plan 模式不运行的规则 |
| `backend/crates/janus-agents/src/local_config.rs` | 「复制本机配置」的流程：按驱动给出的清单把本机 Agent 的设置（默认从 `Profile::home`）复制到隔离目录，读 shell 里的凭据变量，再由驱动删减 |
| `backend/crates/janus-setup/src/view/mod.rs` | 设置页显示的文字，按客户端的语言写在设置对象上（`GET /api/setup`）：Agent 卡片的副标题、配置检查的步骤、登录输出、环境变量文本和「填入模板」、权限选项的图标，数字员工的一行说明、模型一行、权限选择、列表分组和统计行；`status.rs` 是 `janus status` 看到的设置和还差的事、「让 Agent 来配置」复制的那段话，见 [macOS 应用：设置页的文字](20261217-macos_settings.md#setup_lines)。其余设置对象的文字放在各自的模块里：资源库条目和来源在 `library/view/`（`recommended.rs` 是推荐和一键加入），MCP 编辑器的草稿（拆命令行、读写 `.mcp.json`）在 `library/mcp/view.rs`，Agent 卡片上运行组件那一行在 `agents/runtimes/view.rs`，时间段用量的摘要在 `usage/view.rs` |
| `backend/crates/janus-agents/src/agent_records.rs` | Agent 自己的会话记录（隔离配置目录里 Claude Code 的 `projects/`、Codex 的 `sessions/`；Pi 的不读，用量取运行组件报来的）：跟着会话的文件增量读，删除 Run 时删掉会话留下的东西（`forget`）。哪些文件属于会话、每行怎样累计成按模型的 token，由驱动的 `usage_records`（`UsageRecords`）回答 |

<a id="files_resources"></a>
## 数字员工、项目、团队预设、资源库与存储

| 文件 | 职责 |
| --- | --- |
| `backend/crates/janus-migrations/src/lib.rs` | 数据升级：数据版本 0 的表、迁移列表和执行、升级前备份、`janus migrate --dry-run` 的预览，见[数据升级](20261213-data_migrations.md#migrations)。子模块 `steps/` 是各数据版本的 `Sql`、`Custom` 和 `Home` 步骤（`Sql` 是 SQL 常量），按所改的部分分文件（`agents`、`employees`、`library`、`loops`、`memories`、`projects`、`projects_steward`、`runs`、`settings`、`steward`、`teams`），只为把旧数据带到当前的结构而存在；`relocate/` 是移动 Janus home 布局的机制（`Relocation`，数据版本 14 用它，启动时先把顶层的数据库移进 `data/` 的 `adopt_db` 也在这里） |
| `backend/crates/janus-code-mode/src/lib.rs`（包 `janus-code-mode`） | MCP 路由代码模式（`run_code`）的脚本运行器：服务一侧（`run`，启动服务旁边的 `janus-code-mode`、按 JSON 行转发工具调用、限制并发和时间）、带代码的 Skill（`skill_source`）、结果的格式和辅助进程的入口（`helper`）；`script.rs` 是辅助进程里的 QuickJS 事件循环，`prelude.js` 在脚本前运行，提供 `tools`、`skills`、`args`、`console`；`main.rs` 是程序 `janus-code-mode`。见 [ADR：MCP 路由的代码模式](../decisions/20261126-run_code.md)和 [ADR：单独的程序](../decisions/20261219-code_mode_helper.md) |
| `backend/crates/janus-model/src/worktrees/mod.rs` | 用户 Git 仓库上的 worktree，目标 Run 和值班都用：Run 各自的 worktree、值班的副本对齐到项目文件夹的提交（`move_to`）；创建、重建和移除，交付或用户要求合并时把结果带回开始时的分支（`bring_back`），读出目录在 Git 中的位置（`Checkout`），见[工作目录](../domains/20261206-run_workdir.md#workdir_model) |
| `backend/crates/janus-library/src/employee/mod.rs` | 数字员工（`Employee`，编辑器送来的是 `EmployeeInput`）、默认数字员工的写入和随版本更新（`sync_seeds`）；数字员工的头像（`set_employee_avatar`，没有图片的由 `give_face`、`give_faces` 分配）；听到 Agent 删了（`Library` 是 `Happened` 的监听者）时把绑定它的数字员工改为未绑定 |
| `backend/crates/janus-library/src/employee/names.rs` | 数字员工叫什么：按语言读数字员工（`employee`、`employee_in`、`everyone`、`person_in`），按名字或 id 找人（`employee_named`），以及保存时认出名字是不是默认的，见[中英文名字](../domains/20261031-agents_and_employees.md#employee_names) |
| `backend/crates/janus-library/src/employee/groups.rs` | 数字员工列在哪些分组下（`employee_groups`）：设置、选人的地方和对话里的提议都按它排，见[分组](../domains/20261031-agents_and_employees.md#employee_groups) |
| `backend/crates/janus-model/src/employee/file.rs` | 数字员工文件的格式（`EmployeeFile`）：读、核对和写出，分组名的规则；只用 `janus-base`，迁移也可以用 |
| `backend/crates/janus-model/src/employee/hue.rs`、`backend/crates/janus-library/src/employee/looks.rs` | 人的[颜色](../domains/20261031-agents_and_employees.md#employee_hue)：7 种色相、归到最近的一种、几个人不撞色（`Hue`），以及每个人现在的头像和从头像推出的颜色（`Looks`、`Library::looks`），各页面都问这里 |
| `backend/crates/janus-library/src/employee/employee_files.rs` | 由数字员工写出文件（`EmployeeFile::of`）、导出（`employee_file`），按核对过的内容新建和修改数字员工，全部写入或一个也不写（`new_employees`、`changed_employee`、`put_employees`，对话的提议用），以及整组改名和改用 Agent（`rename_employee_group`、`bind_employee_group`），见[分组](../domains/20261031-agents_and_employees.md#employee_groups) |
| `backend/crates/janus-library/src/project.rs` | 项目（`Project`，应用送来的是 `ProjectInput`）：保存，由谁整理记忆（`keeper`）和谁负责它的工作（`in_charge`），共享资料在提示里的一节（`shared_context_section`，`Wins` 说冲突时谁为准）；还有人用着的数字员工不能删（`delete_employee`，数字员工这边只管删掉自己的数据：`remove_employee`） |
| `backend/crates/janus-library/src/clone.rs` | 从 Git 仓库克隆来的项目（`ProjectClone`）：开始、结束后成为项目或写明原因、取消、启动时清理（`settle_clones`） |
| `backend/crates/janus-library/src/deletion.rs` | 正在删除的项目（`ProjectDeletion`）：删掉项目、留下标记，最后去掉标记，见[删除项目](../domains/20261031-agents_and_employees.md#project_delete) |
| `backend/crates/janus-library/src/preset.rs` | 团队预设（`Preset`），以及由 `Who` 找出人、核对和起名（`crew`、`checked_who`、`checked_team`、`cannot_lead`、`person`、`who_name`、`used_by`），见[谁来做](../domains/20261031-agents_and_employees.md#teams)。由团队展开任务的成员（`members_for`）在会话层（`janus-session` 的 `member.rs`） |
| `backend/crates/janus-library/src/lib.rs` | 服务对象 `Library` 和资源库：资源（Skill、MCP 服务器）的类型、新建、编辑、导入、删除和应用读到的列表。子模块 `offers` 扫描本机目录和 Git 来源可导入的资源，`store` 和 `skill` 管理 Skill 内容，`mcp` 管理服务器定义和值，`sources` 管理 Git 来源，`skill/list` 决定 Skill 页签的顺序和按来源的分组，`deliver` 生成资源包和会话参数，`skill/router` 生成唯一交给 Agent 的 `janus-skills` 和它的目录，`skill/quality` 给出 Skill 描述好不好找的提示。见[资源库](../domains/20261116-resource_library.md) |
| `backend/crates/janus-library/src/api.rs` | 资源库这部分的路由（`routes()`）：资源、Git 来源、推荐、MCP 编辑器，以及数字员工、项目和团队预设：保存和删除、头像、文件、分组、绑定、归档和恢复、整理名单的建议、历史版本（点名提议来自的对话时自己读记录）和恢复、统计、项目的共享资料草稿。设置页在服务的 `api/setup.rs` |
| `backend/crates/janus-library/src/store.rs` | 资源库在记录上的查询（`LibraryDb`）：每个 Skill 被多少个会话读过、最近一次是什么时候（`skill_uses`），每位数字员工做过多少件事、最近一次是什么时候（`employee_uses`） |
| `backend/crates/janus-library/src/mcp/rpc.rs` | Janus 的 MCP 服务（`janus` 服务和资源库路由）共用的 JSON-RPC 外壳：`initialize` 的回答、结果和错误 |
| `backend/crates/janus-library/src/mcp/client.rs` | 连到一个 MCP 服务器的连接（资源库路由和管家的连接器都用），不管传输方式（stdio 命令、Streamable HTTP、旧的 SSE）：回答服务器自己的请求，停止等待的请求在服务器上取消 |
| `backend/crates/janus-library/src/mcp/cards.rs` | 不经 Run 就知道的 MCP 服务器情况：它说的自己和列出的工具（名片 `Card`），按版本存在磁盘上；预先准备（`Library::warm_mcp`）写下第一张名片，资源库列出工具（`Library::mcp_tools_listed`）读它，各 Run 的路由读和更新同一张 |
| `backend/crates/janus-library/src/employee/archive.rs` | 归档和恢复数字员工（`archive_employee`、`unarchive_employee`），没归档的人（`employees_at_work`），见[归档](../domains/20261031-agents_and_employees.md#archived_employees) |
| `backend/crates/janus-library/src/employee/usage.rs`、`similar.rs` | 每位数字员工的[用量](../domains/20261031-agents_and_employees.md#employee_usage)和写好的文字（`employee_usages`），[职责相近的人](../domains/20261031-agents_and_employees.md#similar_duty)（`similar`） |
| `backend/crates/janus-library/src/employee/tidy/mod.rs` | [整理名单](../domains/20261031-agents_and_employees.md#tidy)的建议：核对并存下（`suggest_tidy`）、列给页面（`tidy`）、接受或不要（`decide_tidy`），合并时预设和项目怎样换人（`merged`） |
| `backend/crates/janus-library/src/employee/stats.rs` | 数字员工统计（`employee_stats`）：最近的 Run 里每个数字员工的子任务完成、一次做成、挑出问题的次数和用时，以及编辑器里名字下的那一行（`stat_line`） |
| `backend/crates/janus-model/src/attachments/mod.rs` | 用户随目标或消息粘贴的图片：按文件头识别类型并保存到 Run 或对话的 `attachments/`（`RecordDirs::attachments`），在文字中用 `[Image N] <路径>` 点名，发出提示时在 Agent 支持图片的情况下附上 ACP 图片块，见[图片附件](../domains/20261031-run_lifecycle.md#attachments) |
| `backend/crates/janus-agents/src/usage/mod.rs` | Run 级用量账本：从事件日志实时派生的只读汇总，覆盖 Run、子任务、成员、尝试和单个会话；有会话记录的会话按读数的增量计 token，其余每轮的 token 相加，都按模型归集，上下文快照不计入，缺失如实标注，不改调度和交付；`usage/words.rs` 写出任务页读到的用量文字，和看板给 Agent 的一个子任务的用量（`subtask_lines`） |
| `backend/crates/janus-agents/src/usage/store.rs` | 用量在记录上的查询（`UsageDb`）：一段时间里在干活的 Run 和 Solo（`runs_with_usage`） |
| `backend/crates/janus-agents/src/usage/period_usage.rs` | 按时间段的用量：跨 Run 按 Agent 和模型汇总区间里的 token 和上报的费用 |
| `backend/crates/janus-agents/src/usage/prices.rs` | 模型价格：每天从 models.dev 同步，每个模型取厂商的 API 价格，给时间段用量估算花费。正在用的价格表（`PriceBook`）由 `Agents` 持有 |
| `backend/crates/janus-store/src/lib.rs` | 不认识行的含义的数据库（`Db`）：用调用方给的升级打开（`open_with`，服务给的是迁移）、连接（`conn`，事务也从它开）、读行（`rows`）、存下的词（`sql_status`、`wire`），以及 `configs` 里的设置对象：按结构体存的设置实现 `Setting`，只有一行的实现 `AppSetting`，种类是 `ConfigKind`。测试的库带一个检查函数（`Check`），写设置对象时按它检查 |
| `backend/crates/janus-store/src/shape.rs` | 按普通 JSON 存的设置对象登记的字段（`SHAPES`）；按结构体存的种类和 Agent 种类多出的字段由 `app/data_shape.rs` 检查 |
| `backend/crates/janus-store/src/dump.rs` | 把一个数据库写成重建它的 SQL（`dump`）：`testdata/schema.sql` 就是这样写出的 |
| `backend/crates/janus-store/src/testkit.rs` | 一直编译、只有测试用：测试的数据库（`db`，从 `schema.sql` 建的模板复制，见[测试数据库](../operations/20261031-testing.md#test_db_template)），让一个库失效（`detach`） |

<a id="files_tests_app"></a>
## 测试替身与 macOS 应用

| 文件 | 职责 |
| --- | --- |
| `backend/testdata/fake_acp.py` | 测试用的脚本化 ACP Agent |
| `backend/testdata/fake_pi.py` | 测试用的管家 sidecar 替身：和 `backend/crates/janus-assets/sidecar/sidecar.mjs` 说同样的行，按提示里写的调用工具，不问模型 |
| `frontend/macos/` | macOS 应用（Swift Package），结构见 [macOS 应用](20261031-frontend.md#source_layout) |
