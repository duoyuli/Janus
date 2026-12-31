# 架构文档索引

> 上级索引：[工程文档](../index.md)

Janus 由哪些进程和包组成，数据存在哪，两个应用怎样搭。业务规则归入[领域](../domains/index.md)，接口和事件归入[接口](../interfaces/index.md)。条目之后是一页总览，第一次改编排器时读。

## 编排器

- [模块与启动顺序](20261116-modules.md)：后端怎样分包、各部分怎样互相调用、由测试守住的规则，以及启动时不能调换的先后。阅读时机：第一次修改编排器，加包或模块，改启动流程，或新定一条能由测试核对的约定。
- [数据模型与存储](20261031-data_model.md)：Janus 存哪几类数据、谁说了算、快照固定了什么，以及数据怎样升级。阅读时机：改存储的数据或目录、加迁移，或拿不准某样东西该不该进快照。
- [运行组件](20261031-runtimes.md)：启动每种 Agent 的程序从哪来、怎样核对和安装、自动更新和切回旧版本，以及操作电脑的程序。阅读时机：改 Agent 程序的来源、安装和更新，或排查装不上、更新不了。

## macOS 应用

- [macOS 应用](20261031-frontend.md)：应用和 Janus 服务的关系、分层和 store、哪些内容由服务端写好、怎样同步，以及应用内更新、系统权限和反馈。阅读时机：第一次改 `frontend/macos/`，加模块、store 或要展示的内容，改同步、更新或权限，排查应用连不上服务、界面状态不对。
- [Windows 应用](20261227-windows_app.md)：C# 和 WinUI 3 的客户端，只写和 Mac 应用不同的：分层、服务进程、界面的做法和查明过的坑。阅读时机：改 `frontend/windows/`，加项目或页面，或在 Mac 上编译和测试它。
- [macOS 应用的界面约定](20261206-macos_ui_conventions.md)：界面文案和用词、弹出层的分工、跳转、颜色和字体、出错怎样显示、设置放在哪、会话的滚动，以及 SwiftUI 的约束。阅读时机：写或改界面文字，加页面、表单、弹出层、控件或快捷键，加设置项或改设置页，改会话的滚动或视图结构。

<a id="principles"></a>
## 设计原则

- **负责人决定做什么，编排器决定什么时候做、谁来做，Agent 决定怎么做。** Janus 只做机械的部分，不评判成果，也不改写 Agent 的行为和权限，见[任务怎样运行](../domains/20261223-runs.md#roles)。
- **事实先落库再广播。** 状态都由事件推出，重启后从事件重建，见[决策：数据存在哪、状态从哪来](../decisions/20261223-data_and_state.md#events)。

<a id="components"></a>
## 组件

```mermaid
flowchart TB
  app["macOS 应用（SwiftUI）<br/>Windows 应用（WinUI 3）"] -->|REST 和 SSE| janus
  cli["janus 命令"] -->|REST| janus
  janus["编排器 janus（Rust，默认 127.0.0.1:7878）"] --> db[("SQLite")]
  janus -->|ACP，stdio| agent["Agent 进程：每个会话一个"]
  agent -->|MCP，HTTP| janus
  janus -->|stdio| sidecar["管家的 sidecar（Node.js，pi SDK）"]
  agent --> dir["任务的副本，或项目的文件夹"]
```

- **编排器**是一个程序，管 HTTP 接口、调度、会话、记录和合并，也向 Agent 提供 MCP：看板一类的工具，和通往资源库的[路由](../domains/20261116-resource_library.md#delivery)。
- **Agent 进程**由[运行组件](20261031-runtimes.md)启动，环境由 Janus 拼出；总数有上限，闲着的会回收，见[排队和并发](../domains/20261223-runs.md#queue)。
- **管家**不走 ACP，它的 Agent 在[自己的 sidecar](../domains/20261202-steward.md#sidecar) 里。
- **应用**只展示，安装包里带着编排器；没有服务在运行时由它启动，见[和服务的关系](20261031-frontend.md#server_process)。

<a id="run_data_flow"></a>
## 一次任务的数据流

1. 用户在项目里把目标交给团队，任务先[排队](../domains/20261223-runs.md#queue)等名额。
2. 轮到时把成员、模型、权限模式和资源拍成[快照](20261031-data_model.md#snapshots)，定下[在哪里改](../domains/20261206-run_workdir.md)，要用副本就建好，打开负责人的会话，给它协作说明，再发 `/goal <目标>`。
3. 负责人在看板上派子任务，编排器按依赖给每个子任务开新的会话；协作者用工具交结果，提问由负责人回答。
4. 负责人这一轮结束后，先[挑错](../domains/20261223-runs.md#critique)再[交付](../domains/20261223-runs.md#delivery)：直接改的只提交，副本里的合并回开始时的分支。

期间每一步都是事件，应用跟着事件流更新；审批先由派活的一方定，没定的和表单转给用户。
