# 领域文档索引

> 上级索引：[工程文档](../index.md)

Janus 的业务规则和状态机。接口归入[接口](../interfaces/index.md)，组件和存储归入[架构](../architecture/index.md)。

## 通用

- [词汇表](20261213-glossary.md)：每个概念的中英文叫法和代码里的名字，容易混的名字怎样区分。阅读时机：给概念起名、改名或删除，拿不准用哪个词，或查退役的旧名。
- [Agent、数字员工和项目](20261031-agents_and_employees.md)：在哪做、交给谁、用什么权限，谁能当负责人，删除项目和成员快照。阅读时机：修改 `janus-agents`、`janus-library` 的数字员工、项目和团队预设、权限模式的默认值，或新增一种 Agent。
- [资源库](20261116-resource_library.md)：Skill 和 MCP 服务器从哪来、怎样固定、怎样经 Skill 目录和 MCP 路由给会话，代码模式能做什么。阅读时机：修改 `janus-library` 的资源、MCP 路由、代码模式，或会话拿到的资源。
- [Artifacts](20261209-artifacts.md)：Agent 交给用户的 HTML 页面，它的版本、外壳、评论和表单。阅读时机：修改发布工具、Artifact 的外壳，或评论怎样回到会话。
- [Janus 的时区](20261202-time_zone.md)：按哪个时区算钟点，换时区时重排什么。阅读时机：新增或修改按钟点算时间的地方。
- [Janus 自己做的事](20261222-on_its_own.md)：没人当场要求、会用模型的事共用的池子和补做规则。阅读时机：新增一件到点就做的事，或修改 `auto.rs`、`when.rs`。

## 任务

- [任务怎样运行](20261223-runs.md)：负责人、协作者和编排器各做什么，状态、排队、失败、额度、挑错、交付、等待和重启后的恢复。阅读时机：修改 `janus-runs`、`janus-model` 的 `run/`，或看板工具。
- [任务的工作目录](20261206-run_workdir.md)：worktree、交付时合并、合并不下去怎么办、清理和删除。阅读时机：修改 `worktrees`、`orchestrator/merge.rs`，或任务对用户仓库做的 Git 操作。

## 对话、值班与项目记忆

- [对话](20261120-chats.md)：和一个 Agent 或一名数字员工一对一工作。阅读时机：修改 `janus-solos` 的 `chat/`，或对话怎样进项目、怎样拉人变成任务。
- [值班](20261121-loops.md)：按时间表醒来、看、判断、派活的会话。阅读时机：修改 `janus-solos` 的 `loops/`、值班的工具，或应用的值班页。
- [项目记忆](20261123-project_memory.md)：Agent 记下、之后的会话按需检索的记忆，和它的整理。阅读时机：修改 `janus-solos` 的 `memory/`、记忆工具或整理。

## 管家

- [管家](20261202-steward.md)：由哪几部分组成，前台和后台各做什么，工具和自主等级。阅读时机：第一次修改 `janus-steward` 或 sidecar，或修改管家的设置、简报、对话上下文。
- [管家的存储](20261206-steward_storage.md)：各张表存什么，哪些操作能撤销。阅读时机：修改 `janus-steward` 的 `store/`，或新增一种操作记录。
- [管家的信息源](20261206-steward_sources.md)：本机信息源、外部账号和收拾文件夹。阅读时机：修改 `sources.rs`、`connectors/`、`tidy.rs`，或信息源的界面。
- [管家的 Wiki](20261206-steward_wiki.md)：对用户的了解怎样写成用户能改的文件。阅读时机：修改 `janus-steward` 的 `wiki/`，或应用的 Wiki 页。
- [管家接入微信](20261206-steward_wechat.md)：连接、收发和失效。阅读时机：修改 `janus-steward` 的 `wechat/`，或微信的设置。
- [管家的跟进与转交](20261206-steward_projects.md)：跟进、到期提醒，和把事转交给团队或对话。阅读时机：修改 `follow_ups.rs`、`projects/`，或应用里的「交出去的」和跟进列表。
