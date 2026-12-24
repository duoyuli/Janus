# Janus 工程文档

> Project Doc 根索引。按「阅读时机」进入相关分类，只读任务用得上的章节。

## 项目

Janus 是本地优先的多 Agent 协作工作空间。它通过 ACP（Agent Client Protocol）连接 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，让一个负责人 Agent 带着一组协作者完成用户给出的目标，并把每一次会话、编排、审批、输出和交付都记录成可回放的事件。

Janus 是单机、单用户的工具：编排器只在本机运行。Git 仓库上的每个任务在自己的 worktree 中修改文件，每次交付时由 Janus 提交并合并回任务开始时的分支（交付里还有没完成的事时先不合并，用户在对话里要求了才合并）；非 Git 目录中任务直接修改用户选择的目录。

## 核心术语

Janus 领域名字的唯一来源是[词汇表](domains/20261213-glossary.md)：中英文界面、代码、存储和路由用的名字一一对应，字面相近、容易混的名字也在那里分开。新的代码、存储、路由、文档和界面文字都用它的名字；要改名时先改词汇表，再全仓库跟着改。最常用的几个：

- **项目（Project）**：用户电脑上的一个文件夹，带默认交给谁、共享资料和项目记忆；对话、任务和值班都在项目里做，不属于项目的对话是临时对话。
- **任务（Run）**：在项目里交给团队的一个目标，从创建到交付；对话、值班、项目记忆的整理是另一种记录 Solo，界面上分别叫对话、值班、整理。
- **负责人 / 协作者 / 成员**：负责人用 `/goal` 推进目标、在看板上派子任务（Subtask）；协作者做子任务；成员是 Run 开始时数字员工或 Agent 的快照。
- **Agent / 数字员工 / 团队**（交给谁）：Agent 是可启动的编码 Agent；数字员工绑定一个 Agent，带名字、职责和指令；团队是一起做事的几个人，有一名负责人，没有自己的目录，存下来、起了名字的是团队预设。交给一个人（数字员工或 Agent）是对话，交给团队是任务。
- **管家（Steward）**：用户自己的 Agent，和项目里的工作分开，能把用户的事转交给它们。

## 仓库结构

- `backend/`：Rust 编排器。`backend/` 是 Cargo workspace 的根，各部分是 `crates/` 下的包，见[包](architecture/20261116-modules.md#packages)；根上的包 `janus` 是组合根（`src/`）：库把各包装在一起（`App`、合并各包的路由、`janus` 命令、启动顺序），带着跨几个叶子包的流程测试，程序 `janus`（`src/main.rs`）只调用它的 `start::main`，见[模块与启动顺序](architecture/20261116-modules.md#modules)。`crates/` 里：`crates/janus-base/` 是各部分共用的通用机制；`crates/janus-model/` 是记录、目标 Run、会话对外的数据这些数据类型和规则；`crates/janus-store/` 是不认识行的含义的数据库（连接、读行、设置对象、测试数据库）；`crates/janus-kernel/` 是各部分共用、又不属于任何一部分的东西（数据库和记录的查询、共享配置、广播、`Happened` 的总线、用户的语言和时区、编进 Janus 的文件）；`crates/janus-agents/` 是 Agent 本身和用量：记录、类型、密钥、本机环境、沙箱、运行组件、用量和价格，服务对象 `Agents`；`crates/janus-library/` 是资源库、数字员工、项目、团队预设和存下的值班这些设置，服务对象 `Library`；`crates/janus-setup/` 是设置页读到的东西（能不能开工、各页的文字）和这几页的路由；`crates/janus-access/` 是谁能访问 Janus：本机令牌和每个请求先过的鉴权，服务对象 `Access`；`crates/janus-holding/` 是目标 Run 和 Solo 交汇的地方：列表、侧栏、收件箱、对记录的操作和删除、删除 Agent、关掉最闲的会话，服务对象 `Holding`；`crates/janus-view/` 是由事件推出的视图：一条记录的事件日志折叠出的状态、收件箱里的那一份、记录页和它的事件流与文件，服务对象 `Views` 和 `Pages`；`crates/janus-solos/` 是 Solo：对话、值班、项目记忆和它的整理，服务对象 `Solos` 和 `Memories`；`crates/janus-steward/` 是管家：它的对话和 Agent、信息源和连接器、Wiki、跟进、转交、简报、微信和整理文件夹，服务对象 `Steward`；`crates/janus-migrations/` 是数据升级：每条迁移、升级前的备份和 `janus migrate` 的预览；`crates/janus-ports/` 是功能之间的端口：一个功能要用另一个它不在其上的功能时用的 trait；`crates/janus-session/` 是会话层：ACP、启动 Agent、一名 Agent 的会话、资源库的 MCP 路由、配置检查和用户对一条记录做的事，服务对象 `Sessions`；`crates/janus-runs/` 是目标 Run：编排、派发队列、负责人、看板和子任务的尝试，服务对象 `Runs`；`crates/janus-assets/` 是编译进 `janus` 的非 Rust 文件：`employees/` 是默认数字员工，一人一个 Markdown 文件和头像，格式见[默认数字员工](domains/20261031-agents_and_employees.md#product_launch_employees)，`faces/` 是分给其他数字员工的默认头像，`pi/` 是 Pi 运行组件的启动器和扩展（安装 Pi 时写进它的版本目录），`sidecar/` 是管家的 sidecar（pi SDK，用到时安装），`artifact_frame/` 是 Artifact 的外壳，`issues_page/` 是交付时没解决的问题那一页的模板，`cli/` 是 `janus guide` 的说明；`crates/janus-code-mode/` 是 MCP 路由的代码模式，带运行脚本的程序 `janus-code-mode`；`crates/janus-architecture/` 是架构测试，把源码当文本核对约定。从程序外面看的集成测试放在 `janus-code-mode` 和 `janus-architecture` 的 `tests/` 里，`janus` 包没有集成测试，它的程序也不编测试；单元测试和流程测试都在各包的 `src/` 里，只靠一个叶子包的跟着那个包，跨几个叶子包的在 `janus` 的 `src/tests/flow/`。`testdata/` 放单元测试、流程测试和端到端测试共用的替身 MCP 服务器和连接器、替身 ACP Agent、用量用例、管家归纳时建页的回放用例、数据结构快照、测试数据库的模板 `schema.sql` 和旧版本的样本数据；`e2e/` 是各端共用的端到端测试工具，`all.py` 是 `just e2e` 的入口，`vm.py` 和 `vm_setup.py` 是有页面操作的测试用的[虚拟机](operations/20261223-e2e_vm.md)，`browser/` 是 [Artifact 页面测试](operations/20261206-e2e_tests.md#browser_e2e)（Playwright）。
- `frontend/`：客户端，现在只有 macOS 应用；一个客户端一个目录，端到端测试在它自己的 `e2e/` 里，总体见[端到端验证](operations/20261031-testing.md#e2e)。
  - `frontend/macos/`：macOS 应用（SwiftUI），源码结构见 [macOS 应用](architecture/20261031-frontend.md#source_layout)。
- `docs/`：本文档库。`docs/assets/` 放 README 和文档引用的图片：应用图标、界面截图（[怎样重拍](operations/20261206-e2e_tests.md#screenshots)），`demo/` 里 README 顶部的演示视频（GIF，[怎样重录](operations/20261206-e2e_tests.md#demo_video)），`wechat/` 里 README 在微信中派活的示意图（仿微信的页面，不是应用截图，由同目录的 HTML 渲染，命令写在 `wechat.css` 开头），以及 `architecture/` 里 README 的中英文架构图（由同目录的 HTML 渲染，命令写在 HTML 开头）。`docs/blog/` 放对外推广文章（如招募种子用户的公众号稿，文章自己用的图在 `docs/blog/assets/`）。`docs/assets/`、`docs/blog/`、`docs/changelog/`（按月归档的更新记录），以及根目录的 `README.md`、`CHANGELOG.md`、`LESSONS.md`（`AGENTS.md` 各条规则的来由）、`REVIEW.md`（发布前 `/code-review` 的审查说明）都不是文档库的成员。
- `justfile`：开发、构建、安装和服务命令，见[部署方案](operations/20261031-deployment.md)。`.github/workflows/`：测试和发布工作流，见 [CI 与发布](operations/20261101-ci_release.md)。
- `.claude/`：给在本仓库里工作的 Claude Code 用的配置。`settings.json` 挂上 `hooks/` 里的脚本：`pre_bash.py` 在 Bash 命令执行前拦下 `git add -A`、`-u`、`.` 和 `git commit -a`（按路径添加自己的文件，见 `LESSONS.md` 的 L-20），并在 `git commit` 之前跑 `cargo fmt --check` 和文档库的 `check_library.py --changed`，没通过就不提交，原因交回给 Agent。Clippy 和测试太慢，不放在这里，仍由 `just lint`、`just e2e` 和 CI 检查。`session_start.sh` 在会话开始时、`/clear` 和压缩上下文之后，把 `project-doc` skill 的说明和本索引放进会话的上下文，替代 `AGENTS.md` 门禁要求的先加载 skill、再读索引。`main-sessions/` 是 `just cc-hub`、`just cc-fix` 启动的两个主会话的说明，经 `--append-system-prompt-file` 接在默认系统提示后面；它们不是子 Agent，所以不放在 `agents/` 里。同目录的 `watch_agents.py` 是 cc-hub 和 cc-fix 用 Monitor 盯后台会话的脚本。`skills` 是指向 `.agents/skills/` 的符号链接。
- `examples/calc/`：最小示例项目，用作项目的文件夹前先复制到仓库之外。

仓库只放代码，数据库、运行组件、输出、配置和日志都在 Janus home（默认 `~/.janus`），见[部署方案](operations/20261031-deployment.md#layout)。

## 第一次读

给第一次来的人的路线：先读[词汇表](domains/20261213-glossary.md)认识名字，再读架构索引里的[组件](architecture/index.md#components)和[一次 Run 的数据流](architecture/index.md#run_data_flow)。接着读[项目](domains/20261031-agents_and_employees.md#projects)和[谁来做](domains/20261031-agents_and_employees.md#teams)：工作在哪里做、交给谁。之后按要做的事进入：任务从 [Run 生命周期](domains/20261031-run_lifecycle.md)开始，对话读[对话](domains/20261120-chats.md)，值班读[值班](domains/20261121-loops.md)，管家读[管家](domains/20261202-steward.md)，Mac 应用读 [macOS 应用](architecture/20261031-frontend.md)。Agent 不必按这条路线读，按下面各分类的阅读时机进入即可。

## 文档范围

本库记录需要跨多个代码位置才能理解的 Janus 工程知识，只写当前的工程事实。怎样读章节、什么时候跟进锚点、文档怎样命名和维护，见 `project-doc` skill。

## 分类

- [架构](architecture/index.md)：设计原则、组件与一次 Run 的数据流（写在分类索引中），模块与启动顺序、存储布局、运行组件管理、macOS 应用。阅读时机：修改模块边界、启动流程、SQLite 表、数据目录、运行组件的安装与升级，新增一种 Agent，或改动 `frontend/` 下客户端的页面结构。
- [领域](domains/index.md)：词汇表、协作三方（负责人、协作者和编排器各能做什么，写在分类索引中）、Run 生命周期与工作目录、目标模式与共享看板、Agent / 数字员工 / 项目 / 团队与权限模式、对话、值班、项目记忆、资源库、时区，以及管家（总览、存储、信息源、Wiki、微信、跟进与转交六篇）。阅读时机：涉及 Run 或子任务状态、调度、重试、验证、交付、恢复、负责人行为、协作者提问、权限模式、项目和团队预设、数字员工配置、数字员工的 Skill 和 MCP 资源，或对话、值班、项目记忆、管家的规则。
- [接口](interfaces/index.md)：HTTP API（通用、路由表、Run、Solo、Run 的视图与收件箱、管家六篇）、用量、事件、看板 MCP 工具、ACP 集成、`janus` 命令行和配置项。阅读时机：改动路由、Run 操作、事件类型或字段、MCP 工具、ACP 请求与 `_meta`、`janus` 命令、环境变量或 `config.toml`。
- [运维](operations/index.md)：部署方案（目录规范、安装、服务、升级）、CI 与发布、运行手册、测试、安全边界。阅读时机：安装、启动、升级或卸载 Janus，修改 `justfile`、CI 工作流或打包脚本，发布版本，排查失败的 Run，运行或编写测试，评估隔离与凭据风险。
- [决策](decisions/index.md)：架构决策记录（ADR）。阅读时机：想改变负责人模式、工作目录模型、权限设计、看板通道、事件存储、Agent 隔离方式、数据存放位置或运行组件的安装方式之前。
- [研究](research/index.md)：外部多 Agent 协作与 Agent Team 的定期观察报告，以及给本项目的借鉴建议。阅读时机：评估是否引入外部产品设计，或查找某次研究结论和来源。报告是判断，不是当前实现的说明。
- [审查](review/index.md)：代码审查和审计报告，记录审查当天的问题清单、证据和修复建议。阅读时机：查某个审查问题（如 J 编号）的来由，或安排新的审查。报告是时点快照，不代表当前实现。
