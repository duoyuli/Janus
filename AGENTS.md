# Janus 仓库说明

本地优先的多 Agent 协作工作空间：Rust 编排器在 `backend/`，客户端都在 `frontend/` 下：macOS 应用（SwiftUI）在 `frontend/macos/`，Web 客户端在 `frontend/web/`。仓库只放代码，运行数据、适配器、配置和日志都在 Janus home（`~/.janus`）。

本文件只写每个任务都要遵守的规则。术语、仓库结构、架构、接口和运维等项目上下文通过 `project-doc` skill 从 `docs/index.md` 按需读取。

## Project Doc gate

- 执行任何仓库任务之前，先确认当前 agent 会话能够调用名为 `project-doc` 的 skill。
- 如果该 skill 不可用，立即停止。唯一允许的下一步是回复：「当前环境未安装或未加载 `project-doc` skill，仓库规则不允许继续工作。请安装或启用该 skill 后，在新会话中重试。」
- skill 可用时先加载它，在本仓库的第一个任务中完整阅读 `docs/index.md`，再按其中的路由处理任务。
- 同一会话中已读过的 skill 说明、索引和章节，按 skill 的「阅读与上下文复用」规则复用，不重复阅读。

## 常用命令

在仓库根目录用 `just` 执行，`just` 列出全部命令。

- `just dev` 从源码启动服务，`just mac` 从源码运行应用并连接这个服务。改了 Rust 代码要重启服务，改了 Swift 代码重新 `just mac`。
- `just test` 运行后端测试，不访问网络、不调用真实 Agent；`just test-mac` 运行应用测试（需要 Xcode）；`just test-web` 运行 Web 客户端的检查和单元测试，`just web` 构建它（服务编译时嵌进去）。
- `just fmt` 格式化，`just lint` 执行与 CI 相同的格式和 Clippy 检查。
- `just e2e` 是每个需求完成后的端到端验证（合并前检查第 12 条），`just e2e-product --only <场景>` 只跑产品端到端测试中的某些场景。

打包、发布、安装、服务管理和排障见 `docs/operations/index.md`。

## 约定

- 不修改用户自己的 Agent 配置（`~/.codex`、`~/.claude`）。Janus 为 Agent 写入的设置只放在 `~/.janus/data/agents/<id>/` 的隔离配置里。
- 角色的 Skill、MCP 和指令只在会话启动时注入，不写任何 Agent 的配置文件（隔离目录中的也不写），也不在提示词、负责人说明或协作者名单中暴露角色的 Skill 和 MCP，见 `docs/decisions/20261116-launch_time_resources.md`。
- 权限完全由各 Agent 的原生模式决定，Janus 不另加读写开关或校验，见 `docs/decisions/20261031-agent_native_permissions.md`。
- Janus 注入会话的说明只写协作机制（看板、编排、提问、交付）；怎样做事、怎样验证写在数字员工的指令里。两者都保持精简，一个机制只说一次，见 `docs/decisions/20261125-collaboration_only_injection.md`。需要 Agent 交回结构化的东西（结果、提问）时给工具，不在提示词里约定格式、从回复正文里解析，见 `docs/decisions/20261125-hand_in_with_tools.md`；负责人写给用户的交付报告不在此列，见 `docs/decisions/20261126-lead_report_in_prose.md`。
- 凭据不写进代码、日志、文档、SQLite 或设置接口的返回值。例外只有两个，都只返回给本机应用和已配对的设备：资源库 MCP 服务器的值（`GET /api/library/mcp/{id}/values`，见 `docs/decisions/20261119-mcp_values_visible.md`）和 Agent 的环境变量（`GET /api/connections/{id}/env`，见 `docs/decisions/20261121-agent_env_visible.md`），配对见 `docs/decisions/20261126-credentials_to_paired_devices.md`。
- 运行时不向仓库写任何文件。新的数据、依赖、配置或日志按 `docs/operations/20261031-deployment.md#new_files` 选位置，路径只经后端的 `Layout` 和应用的 `JanusHome` 取得，并更新同一文档的目录规范。
- 改代码时同步更新相关文档。改名、删除功能或改变行为时，用旧名字全仓库检索，一并改掉界面文案、中英文 README、`docs/`、注释和脚本。中文文档遵循 tech-doc-style-chinese：中文与英文、数字之间加空格，引号用「」，一段一行。
- 指令内容只写在本文件，`CLAUDE.md` 是指向它的符号链接；项目 skill 放在 `.agents/skills/`，`.claude/skills` 是指向它的符号链接。
- 应用跟进服务端的变化用全局事件流（`/api/stream`）：收到「谁变了」再只读那一个，不新增按固定间隔、随对象数量增长的轮询，见 `LESSONS.md` 的 L-28。
- 客户端只展示：由事件推出的状态、业务规则和这些条目的文字都在服务端（Rust）算，应用只解码和画；新功能先在服务端算出再给客户端读，不在 Swift 里新增计算。Web 客户端只做手机上的跟进和解卡，新功能只做在 Mac 应用里，Web 缺字段时在服务端补成通用的，见 `docs/decisions/20261126-backend_owns_derived_state.md`、`docs/decisions/20261129-minimal_web_client.md` 和 `LESSONS.md` 的 L-48。
- 不批准外部贡献者 Pull Request 的工作流运行，也不放松这项仓库设置：它是挡在维护者本机运行器前面的唯一一道闸，见 `docs/operations/20261031-security.md#local_runner`。
- 不替用户 commit 或 push；需要时先确认。

## 合并前检查

本仓库的改动由 Agent 编写和合并。提交或合并前逐项核对下面的规则；不满足的项写进提交说明并说明原因，不能静默跳过。每条规则都来自已经发生过的问题，来由见 `LESSONS.md`。编号在其他文档中被引用，调整时保持稳定。第 2、4、7 条和模块的分层、唯一入口由 `backend/tests/architecture.rs` 检查（`just test` 和 CI 都跑），见 `docs/architecture/20261116-modules.md#enforced_rules`；新定下能对着源码核对的约定时，在那里加一个测试。

1. **测试**：`just test` 通过，新行为有测试。鉴权、校验类测试至少要有一个反例：用低权限凭据请求高权限操作，断言被拒绝；测试用和真实客户端相同的方式拿凭据，不直接读内部状态绕过。（教训：看板 MCP 测试直接读 Run 令牌，掩盖了协作者改 `who` 冒充负责人的漏洞。）
2. **格式与静态检查**：`cargo fmt --check` 和 `cargo clippy --all-targets -- -D warnings` 没有诊断（CI 中执行，本地用 `just lint`）。新代码不新增 `#[allow(...)]`，确有必要时在旁边写明理由。（教训：门禁不在 CI 中，失败一直无人处理。）
3. **提交范围**：一个提交只做一件事。提交说明超过三项或涉及互不相关的功能时拆开。（教训：`ceee92a` 一次塞进七个功能，安全相关的改动混在其中无人察觉。）
4. **文件大小**：源文件不超过 2000 行。新功能放进对应职责的模块；一个文件接近上限时先按职责拆成子模块（例如 `orchestrator/`、`agents/`），再加功能。
5. **信任边界**：扩大信任边界的改动要单独提交、先写 ADR、更新 `docs/operations/20261031-security.md`，包括新的下载来源、执行第三方脚本、新的网络监听、读写用户目录和改变凭据存放。下载来源优先锁定到具体版本或提交。（教训：适配器改为从 GitHub 默认分支最新提交构建，不锁定提交，混在功能提交里合并。）
6. **已知问题**：已知的高影响审查问题（`docs/review/` 和 `LESSONS.md` 的未解决项）要么先修复，要么在 `20261031-security.md` 中写成明确接受的风险；新功能不能排在它们前面，审查报告必须从文档索引可达。（教训：10-31 审查的 J-01 在之后 17 个提交中一直未修。）
7. **死代码**：不用的代码直接删除，不用 `let _ = x;`、`#[allow(dead_code)]` 或注释掉来「保留」。
8. **复用**：新功能和已有功能的流程相同时，提取共用函数，不复制代码。（教训：MCP 资源库复制了 Skill 资源库约 100 行的拉取和检查逻辑。）
9. **仓库不被修改**：Run 和测试不得修改仓库内的文件，工作目录不指向仓库内部。（教训：默认工作目录 `examples/calc` 在仓库内，其中的文件被 Run 删除。）
10. **类型化状态**：多选一的状态用枚举，不用字符串；属于谁、是哪一类写成字段，不从键或 id 的形状（前缀、分隔符）读出；能由已有状态推出的值不另存。运行状态由 `App` 持有，不用进程级全局变量，代码读 `App.cfg` 而不是进程配置。（教训：待处理决定按键的前缀判断归属，任务 `api` 结束时撤回了任务 `api-1` 的提问；名为 `lead` 的任务关掉了负责人的会话。）
11. **数据升级**：改了存储的数据（表结构，设置对象或 Run 快照成员的字段，默认数字员工的职责和指令），就在 `backend/src/migrations.rs` 的 `MIGRATIONS` 末尾加一条迁移，在 `data_shape.rs` 登记新的字段，运行 `just data-shape` 更新快照；加字段时给出旧数据取的默认值，不在读取代码里兼容旧结构。发布前运行 `just e2e-upgrade`，从最近的发布版本写入数据再升级。（教训：删除数字员工的「定位」、改进默认指令后，老用户的数据库里仍是旧字段和旧文本，新版应用还连上了没有升级的旧服务。）
12. **端到端验证**：每个需求完成后 `just e2e` 通过：静态检查、后端测试、应用测试、在真实构建的服务和应用上跑的产品端到端测试、数据升级测试、Web 客户端的检查和浏览器端到端测试。改了用户可见的行为，就在 `frontend/macos/e2e/scenarios/` 新增或修改场景：页面上应当出现的数据由应用状态（`state`）核对，和服务端结果逐项比较，不以「截图画出来了」代替；再亲自看一遍报告中新功能涉及页面的截图，逐块对照该有的内容。改了 Web 客户端，就在 `frontend/web/e2e/` 里按用户真实的打开方式测：手机视口、明文 HTTP 的非本机地址（`plain-http` 项目），在页面里真的输入和点击，见 `LESSONS.md` 的 L-49。发布前运行 `just e2e --packaged --real`；改了 ACP 集成、适配器、Agent 启动环境或负责人提示时也要加 `--real`。见 `docs/operations/20261031-testing.md#e2e`。（教训：进程内测试放开了自定义命令做负责人，正式构建的启动路径、配置检查和并发创建 Run 从没被自动验证过，第一次跑端到端测试就找出两个真实缺陷；工作区页的任务记录从没显示过，检查只看截图存在，两个版本都没发现。）
13. **测试版的迁移**：测试版（RC，见 `docs/operations/20261101-ci_release.md#channels`）改了数据迁移时，先 rebase 到最新的 main 再打标签，迁移的版本号接在 main 的后面；它合并回 main 时版本号不能变，main 上要先有别的迁移时，先把这个测试版的迁移合进 main。（来由：RC 用户的数据库已经按 RC 的含义升到某个版本号，main 上同一个版本号是别的迁移时，升到稳定版会把它当成已经跑过而跳过，数据就坏了。）

## 经验教训

仓库根目录的 `LESSONS.md` 记录本文件每条规则和约定的来由、未解决项和清理记录。它不默认加载，以下情况读它：

- 提交或合并前，读其中的「未解决项」（规则 6）。
- 想偏离或修改某条规则、约定，或拿不准它的边界时，按文件开头的对照表读对应的那一条。
- 用户纠正了做法，或清理中发现新问题时，把教训追加进去；每个任务都要遵守的，再写成本文件的规则或约定。
