# Janus 工程文档

> 根索引，每个会话开始时读一遍。之后按「阅读时机」只读任务用得上的那篇，没有匹配的直接看代码。

Janus 是本地优先的多 Agent 协作工作空间：经 ACP（Agent Client Protocol）连接 Codex、Claude Code、Pi、OpenCode、Antigravity 和 Grok，由一个负责人带着协作者完成用户的目标，每一步都记成能回放的事件。它是单机、单用户的工具：Rust 编排器在本机运行，macOS 和 Windows 各有一个应用做界面。

## 常用的词

- **项目**（Project）：用户的一个文件夹，带着共享资料、项目记忆和值班。
- **数字员工**（Employee）：绑定一个 **Agent**，加上名字、职责和指令。**团队**（Team）是一起做事的几个人，有一名负责人。
- **任务**（Run）：交给团队的一个目标，从排队到交付；直接改用户的文件夹，或在自己的副本（worktree）里改，交付时把结果提交或合并到开始时的分支。对话按同一条规则选目录，用户说了才提交或合并。负责人在看板上派**子任务**（Subtask）给协作者。
- **对话、值班、整理**：一个人单独做的事，代码里都叫 **Solo**。
- **管家**（Steward）：用户自己的 Agent，和项目里的工作分开，能把事转交过去。

其余的词和代码里的名字见[词汇表](domains/20261213-glossary.md)，起名、改名先查它。

## 目录

| 位置 | 内容 |
| --- | --- |
| `backend/` | 编排器：`src/` 是组合根，`crates/` 是各部分的包，`e2e/` 和 `testdata/` 是测试工具和替身 |
| `frontend/macos/` | macOS 应用，`e2e/` 是它的端到端场景 |
| `frontend/windows/` | Windows 应用，`e2e/` 是它的端到端场景 |
| `docs/` | 本文档库；`assets/`、`changelog/` 和研究报告 `research/` 不属于它 |
| `justfile`、`.github/` | 开发命令和工作流 |
| `.agents/skills/`、`.claude/` | 给编码 Agent 的 skill、hook 和主会话说明 |
| `LESSONS.md` | `AGENTS.md` 各条规则的来由和未解决项 |

运行数据、配置和日志都在 Janus home（`~/.janus`），见[部署方案](operations/20261031-deployment.md#layout)。

## 分类

- [架构](architecture/index.md)：组件和数据流总览、分包、存储、运行组件、macOS 和 Windows 应用。阅读时机：改模块边界、启动、存储的数据、数据目录、运行组件，或 `frontend/` 的结构和界面。
- [领域](domains/index.md)：产品原则，任务、对话、值班、项目记忆、数字员工和项目、资源库、Artifact、管家的规则。阅读时机：加功能，改这些功能的行为、状态或权限。
- [接口](interfaces/index.md)：HTTP API、事件、ACP、用量、配置项和 `janus` 命令。阅读时机：加改路由、事件、ACP 行为、环境变量或命令，或新增一种 Agent。
- [运维](operations/index.md)：安装和排查、发布、测试、威胁模型和安全边界。阅读时机：安装或升级，发布版本，跑或写测试，评估凭据、网络和隔离的风险。
- [决策](decisions/index.md)：仍然有效的大权衡和放弃过的做法。阅读时机：想改变一种已有的做法，或想知道为什么不那样做。

第一次来：先读[词汇表](domains/20261213-glossary.md)，再读[架构总览](architecture/index.md#components)和[任务怎样运行](domains/20261223-runs.md)。

以前的研究和审查报告已移出仓库，在标签 `v2026.12.23.8` 的 `docs/research/`、`docs/review/` 里：`git show v2026.12.23.8:docs/review/index.md`。
