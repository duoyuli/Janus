# Janus 工程文档

> Project Doc 根索引。按「阅读时机」进入相关分类，只读任务用得上的章节。

## 项目

Janus 是本地优先的多 Agent 协作工作空间。它通过 ACP（Agent Client Protocol）连接 Codex、Claude Code 和 Pi，让一个负责人 Agent 带着一组协作者完成用户给出的目标，并把每一次会话、编排、审批、输出和交付都记录成可回放的事件。

Janus 是单机、单用户的工具：编排器只在本机运行。Git 仓库上的每个任务在自己的 worktree 中修改文件，每次交付时由 Janus 提交并合并回任务开始时的分支；非 Git 目录中任务直接修改用户选择的目录。

<a id="glossary"></a>
## 核心术语

| 术语 | 含义 | 代码中的名字 |
| --- | --- | --- |
| Agent / Provider 连接 | 一个可启动的编码 Agent，带独立配置目录和凭据 | `connection`（`configs.kind`）、`RuntimeSpec` |
| 基础运行时 | Agent 的底层类型：`codex`、`claude` 或 `pi`（Pi 只做协作者和对话） | 连接的 `base` 字段、`Runtime` |
| 数字员工 | 绑定一个 Agent，指定名字、职责、模型、推理强度、会话控制项和指令；资源库的 Skill 和 MCP 给所有数字员工，不按数字员工选择 | `employee`、`Employee`（`configs.kind` 为 `employee`，接口 `/api/employees`、`/api/setup/employees`，命令行 `janus employee`，Janus home 的 `data/employees/`） |
| 会话控制项 | Agent 在 ACP 会话中声明的可选项，例如 Codex 的沙箱预设、Claude Code 的权限模式 | `controls`、数字员工的 `session` |
| 权限模式 | 会话控制项中决定 Agent 能做什么的那些，数字员工编辑器的「权限」只显示它们 | `permission: true` 的控制项 |
| 工作区 | 一个本机目录加一组数字员工，其中一名是负责人；应用界面中叫「团队」，管家的代码和工具也按界面叫它 `team`（`list_teams`、`steward_follow_ups.team` 是工作区） | `workspace`、`Workspace` |
| 共享资料 | 工作区里用户写给每个任务的背景，创建 Run 时写进快照 | `Workspace.shared_context`（存储和接口里的键是 `sharedContext`） |
| 分身 | 一名协作者在一个工作区里能同时开的会话数 | 工作区成员的 `clones` |
| Run | `runs` 表中的一条记录，按类型（`kind`）分四种：在工作区中提交的一个目标（`goal`），从创建到验收的全过程，应用界面中叫「任务」；和一个 Agent 或一名数字员工的[对话](domains/20261120-chats.md)（`chat`），没有工作区和验收；[工作区值班](domains/20261121-loops.md)的会话（`loop`）；[团队记忆](domains/20261123-team_memory.md)的整理（`consolidation`，路由和事件也这样叫：`/api/memories/consolidations`、`memory.consolidated`）。各类型的差异集中在 `RunKind` | `Run`、`runs` 表、`RunKind` |
| 项目 | [对话](domains/20261120-chats.md)选的用户自己的文件夹：对话直接在里面改，不建副本，删除对话不影响它；不选时对话在自己的目录里 | `project`（`NewChat.project`、`/api/chats/projects`、快照的 `chat.dir` 为 `project`，即 `ChatDir::Project`） |
| 成员 | Run 创建时数字员工的快照；负责人的 id 固定为 `lead` | `Member`、`Run.members`、快照里的 `runs.config["members"]` |
| 说明 | Janus 在会话开始时注入的协作机制（团队名单、看板、工作目录），和数字员工自己的「指令」分开 | `*_collaboration` 函数（`goal_collaboration`、`task_collaboration`、`loop_collaboration` …）；指令是 `standing_instructions` |
| 负责人 | 用 `/goal` 推进目标的 Agent（Claude Code 或 Codex） | 成员的 `lead` |
| 协作者 | 负责人以外的成员 | |
| 编排 | 负责人提交的一组任务 | `orchestrate` 工具、`orchestration.*` 事件 |
| 共享看板 | 负责人和协作者交换任务、进展、阻塞、提问的通道，底层是事件日志 | `board_*` 函数 |
| 任务 / 尝试 | 任务是看板上的一项工作，应用界面中叫「子任务」；每次执行是一次尝试，对应一个新的 ACP 会话 | `TaskDef`、`attempts` 表 |
| 输出 | 尝试结束时保存的回复和 diff | `outputs` 表 |
| Artifact | Agent 用 `publish_artifact` 交给用户看的 HTML 页面，每次发布一个不可变的版本 | `artifact.published`、`RunDirs::artifacts` |
| 管家 | 用户自己的 Agent，和团队、对话分开，在 pi SDK 的 sidecar 中运行，见[管家](domains/20261202-steward.md) | `steward` |

## 仓库结构

- `backend/`：Rust 编排器（Cargo 包名 `janus`），各模块的职责见[模块与启动顺序](architecture/20261116-modules.md#modules)。`employees/` 是默认数字员工，一人一个 Markdown 文件，格式见[默认数字员工](domains/20261031-agents_and_employees.md#product_launch_employees)；`steward/` 是管家的 sidecar（Node.js，pi SDK），编译进 `janus`、用到时安装；`testdata/` 放替身 ACP Agent、用量用例、数据结构快照和旧版本的样本数据；`e2e/` 是各端共用的端到端测试工具，`all.py` 是 `just e2e` 的入口。
- `frontend/`：所有客户端，一个客户端一个目录，各自的端到端测试在自己的 `e2e/` 里，总体见[端到端验证](operations/20261031-testing.md#e2e)。
  - `frontend/macos/`：macOS 应用（SwiftUI），源码结构见 [macOS 应用](architecture/20261031-frontend.md#source_layout)。
  - `frontend/web/`：Web 客户端（TypeScript、Vite、Preact），在手机上跟进任务、回答让任务停下来的请求，构建后嵌进编排器，见 [Web 客户端](architecture/20261126-web.md)。
- `docs/`：本文档库。`docs/assets/` 放 README 和文档引用的图片：应用图标、界面截图（[怎样重拍](operations/20261206-e2e_tests.md#screenshots)），以及 `wechat/` 里 README 在微信中派活的示意图（仿微信的页面，不是应用截图，由同目录的 HTML 渲染，命令写在 `wechat.css` 开头）。`docs/assets/`、`docs/changelog/`（按月归档的更新记录），以及根目录的 `README.md`、`CHANGELOG.md`、`LESSONS.md`（`AGENTS.md` 各条规则的来由）都不是文档库的成员。
- `justfile`：开发、构建、安装和服务命令，见[部署方案](operations/20261031-deployment.md)。`.github/workflows/`：测试和发布工作流，见 [CI 与发布](operations/20261101-ci_release.md)。
- `examples/calc/`：最小示例项目，用作工作区前先复制到仓库之外。

仓库只放代码，数据库、ACP 适配器、输出、配置和日志都在 Janus home（默认 `~/.janus`），见[部署方案](operations/20261031-deployment.md#layout)。

## 文档范围

本库记录需要跨多个代码位置才能理解的 Janus 工程知识，只写当前的工程事实。怎样读章节、什么时候跟进锚点、文档怎样命名和维护，见 `project-doc` skill。

## 分类

- [架构](architecture/index.md)：设计原则、组件与一次 Run 的数据流（写在分类索引中），模块与启动顺序、存储布局、ACP 适配器管理、macOS 应用、Web 客户端。阅读时机：修改模块边界、启动流程、SQLite 表、数据目录、适配器安装与升级，新增内置运行时，或改动 `frontend/` 下客户端的页面结构。
- [领域](domains/index.md)：协作三方（负责人、协作者和编排器各能做什么）、Run 生命周期与工作目录、目标模式与共享看板、Agent / 数字员工 / 工作区与权限模式、对话、工作区值班、团队记忆、资源库、时区，以及管家（总览、存储、信息源、Wiki、微信、跟进与团队六篇）。阅读时机：涉及 Run 或任务状态、调度、重试、验证、交付、恢复、负责人行为、协作者提问、权限模式、数字员工配置、数字员工的 Skill 和 MCP 资源，或对话、值班、团队记忆、管家的规则。
- [接口](interfaces/index.md)：HTTP API（通用、Run、Run 的视图与用量、管家四篇）、事件、看板 MCP 工具、ACP 集成、`janus` 命令行和配置项。阅读时机：改动路由、Run 操作、事件类型或字段、MCP 工具、ACP 请求与 `_meta`、`janus` 命令、环境变量或 `config.toml`。
- [运维](operations/index.md)：部署方案（目录规范、安装、服务、升级）、CI 与发布、运行手册、测试、安全边界。阅读时机：安装、启动、升级或卸载 Janus，修改 `justfile`、CI 工作流或打包脚本，发布版本，排查失败的 Run，运行或编写测试，评估隔离与凭据风险。
- [决策](decisions/index.md)：架构决策记录（ADR）。阅读时机：想改变负责人模式、工作目录模型、权限设计、看板通道、事件存储、Agent 隔离方式、数据存放位置或适配器安装方式之前。
- [研究](research/index.md)：外部多 Agent 协作与 Agent Team 的定期观察报告，以及给本项目的借鉴建议。阅读时机：评估是否引入外部产品设计，或查找某次研究结论和来源。报告是判断，不是当前实现的说明。
- [审查](review/index.md)：代码审查和审计报告，记录审查当天的问题清单、证据和修复建议。阅读时机：查某个审查问题（如 J 编号）的来由，或安排新的审查。报告是时点快照，不代表当前实现。
