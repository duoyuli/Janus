# 领域文档索引

> 上级索引：[工程文档](../index.md)

Janus 的业务规则和状态机。接口归入[接口](../interfaces/index.md)，组件和存储归入[架构](../architecture/index.md)。

## 通用

- [产品原则](20261224-product_principles.md)：为谁取舍，每一块管什么，什么交给用户，什么交给模型。阅读时机：加功能、改交互或给 Agent 加工具之前，判断一个需求做不做、归谁做，或审查这类改动。
- [词汇表](20261213-glossary.md)：每个概念的中英文叫法和代码里的名字，容易混的名字怎样区分。阅读时机：给概念起名、改名或删除，拿不准用哪个词，或查退役的旧名。
- [Agent、数字员工和项目](20261031-agents_and_employees.md)：在哪做、交给谁、用什么权限，谁能当负责人，删除项目和成员快照。阅读时机：修改 `janus-agents`，`janus-library` 的数字员工、项目和团队预设，或权限模式的默认值。
- [资源库](20261116-resource_library.md)：Skill 和 MCP 服务器从哪来、怎样固定、怎样经 Skill 目录和 MCP 路由给会话，代码模式能做什么。阅读时机：修改 `janus-library` 的资源、MCP 路由、代码模式，或会话拿到的资源。
- [Artifacts](20261209-artifacts.md)：Agent 交给用户的 HTML 页面，它的版本、外壳、评论和表单。阅读时机：修改发布工具、Artifact 的外壳，或评论怎样回到会话。
- [Janus 自己做的事](20261222-on_its_own.md)：没人当场要求的事一次做几件、没做成怎么补，和按哪个时区算钟点。阅读时机：新增一件到点就做的事或按钟点算时间的地方，或修改 `auto.rs`、`when.rs`。

## 任务

- [任务怎样运行](20261223-runs.md)：负责人、协作者和编排器各做什么，状态、排队、失败、额度、挑错、交付、等待和重启后的恢复。阅读时机：修改 `janus-runs`、`janus-model` 的 `run/`，或看板工具。
- [任务的工作目录](20261206-run_workdir.md)：worktree、交付时合并、合并不下去怎么办、清理和删除。阅读时机：修改 `worktrees`、`orchestrator/merge.rs`，或任务对用户仓库做的 Git 操作。

## 对话、值班与项目记忆

- [对话](20261120-chats.md)：和一个 Agent 或一名数字员工一对一工作。阅读时机：修改 `janus-solos` 的 `chat/`，或对话怎样进项目、怎样拉人变成任务。
- [值班](20261121-loops.md)：按时间表醒来、看、判断、派活的会话。阅读时机：修改 `janus-solos` 的 `loops/`、值班的工具，或应用的值班页。
- [项目记忆](20261123-project_memory.md)：Agent 记下、之后的会话按需检索的记忆，和它的整理。阅读时机：修改 `janus-solos` 的 `memory/`、记忆工具或整理。

## 管家

- [管家](20261202-steward.md)：由哪几部分组成，同意和数据，工具和自主等级，前台和后台，例行，对话的上下文，哪些能撤销。阅读时机：第一次修改 `janus-steward` 或 sidecar，或修改管家的设置、工具、例行、简报、对话上下文和操作记录。
- [管家的信息源](20261206-steward_sources.md)：从哪里收集、只读什么、永远不读什么，连接的账号和收集的 Agent，收拾文件夹。阅读时机：修改 `janus-steward` 的 `sources/`、`connectors/`、`tidy/` 或 `janus-apple`，新增一种信息源，或修改信息源的界面。
- [管家的 Wiki](20261206-steward_wiki.md)：页的格式，谁写的、谁能改，「关于你」带什么给别的 Agent，同步到用户的 Git 仓库。阅读时机：修改 `janus-steward` 的 `wiki/`、页的格式、归纳和回看的提示词，或应用的 Wiki 页。
- [管家接入微信](20261206-steward_wechat.md)：只听谁、能做什么，iLink 协议，24 小时内怎样收发。阅读时机：修改 `janus-steward` 的 `wechat/`、升级 iLink 协议，或修改微信的设置。
- [管家的跟进与转交](20261206-steward_projects.md)：跟进，把事派给项目里的团队或一个对话，草稿和直接开工，推进、批准和写回。阅读时机：修改 `follow_ups.rs`、`projects/`，或应用里的「交出去的」、草稿和跟进列表。
