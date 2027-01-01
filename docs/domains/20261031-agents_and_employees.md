# Agent、数字员工和项目

在哪里做、交给谁、以什么身份和权限去做。名字的含义见[词汇表](20261213-glossary.md)，为什么这样分见[决策：项目、数字员工和对话](../decisions/20261223-projects_and_employees.md)和[决策：Agent 的环境和权限](../decisions/20261223-agent_environment.md)。

```mermaid
flowchart LR
  Agent["Agent：可启动的程序和账号"] -->|绑定| 数字员工["数字员工：名字、职责、指令"]
  数字员工 --> 一个人
  Agent -->|直接用| 一个人
  一个人 -->|几个人加一名负责人| 团队
  项目["项目：文件夹、共享资料、默认交给哪个 Agent"] -->|交给一个人| 对话
  项目 -->|交给团队| 任务
  一个人 -.-> 项目
  团队 -.-> 项目
```

开始一件事时，把项目和人的设置拍成快照；之后改设置不影响已经开始的事，见[成员快照](#member_snapshot)。

<a id="agents"></a>
## Agent

一个 [`Agent`](../../backend/crates/janus-agents/src/lib.rs) 是一种编码 Agent 加上一份自己的登录、配置和环境变量。同一种可以建几个，各用各的账号。

- 只有 [`AgentKind`](../../backend/crates/janus-agents/src/kinds/mod.rs) 里的几种，创建后不能换种类。各种的差异只写在自己的模块里：能填成数据的在 [`Profile`](../../backend/crates/janus-agents/src/kinds/profile.rs)，要做事的在 `Driver`。接入新的一种时逐项填 `Profile`，每个字段的注释写着要回答什么。
- id 也是 Janus home 里的目录名，所以限定字符（[`check_id`](../../backend/crates/janus-base/src/util.rs)），数字员工、项目和预设的 id 也一样。
- **检查**（[`Sessions::start_check`](../../backend/crates/janus-session/src/checks.rs)）真的打开一次会话、收到一句回复才算通过。能选的模型、推理强度和权限模式都来自这次会话，不写死（只在启动时生效的权限模式除外，见[权限模式](#permission_modes)）；Agent 升级后重新检查才会刷新。
- 改代码让检查多读一样东西时，加一条迁移把旧结果标成 `outdated`，启动时在后台重查，不按「缺不缺某个键」来认。
- 保存 Agent、开始新检查之后，旧检查跑完也不写结果，不会用旧配置的结论盖住新的。
- 还有人直接用它（项目、预设），或有会话开着时，不能删。数字员工绑着它不挡删除，删了变成没有绑定。

<a id="lead_capable"></a>
### 谁能当负责人

负责人只有 Codex 和 Claude Code 能当，别的 Agent 做协作者、对话和值班。负责人用 Agent 自己的 `/goal` 推进目标，Janus 要跟得上，所以这种 Agent 至少做到两点：经 ACP 报告 `/goal` 的状态；工具调用里写明是哪个 MCP 工具，Janus 才认得出它在调看板。做得到的也不一定放开：Grok 两点都做得到，仍然不让它当，这是产品上的决定。放开的在 `Profile` 里填 `goal`（[`Profile::can_lead`](../../backend/crates/janus-agents/src/kinds/profile.rs)），代码只看填没填。

数字员工还要打开「可以担任负责人」（[`Library::cannot_lead`](../../backend/crates/janus-library/src/preset.rs)）。对话和值班不要求能当负责人。

队伍的负责人后来不能当了，谁也不替用户换：预设照样存着，用到时写明谁不能当、能换成谁，用户点「设为负责人」才换。已经开始的任务换不了负责人，见 [Janus 重启之后](20261223-runs.md#recovery)。

<a id="account_login"></a>
### 登录和认证方式

- 登录厂商账号由运行组件自带的程序做，Janus 只启动它、停下它、记下结果（[`Sessions::start_login`](../../backend/crates/janus-session/src/login.rs)）。它打印的内容里只取登录页地址，其余不留。
- 没成功的登录不影响原来的登录；取消、超时和 Janus 退出时，登录程序一起结束。
- 换认证方式时，会抢在新方式前面的旧登录、从本机复制来的接入设置都去掉；保存失败就全部还原（[`Agents::save_agent`](../../backend/crates/janus-agents/src/lib.rs)）。不去掉的话，请求还会发到旧地址、用旧账号。
- Antigravity 的 Google 登录整台 Mac 只有一份。登录会改变所有 Antigravity Agent 的账号，服务端要求用户先确认，不只靠应用弹框。

传给 Agent 的环境变量见[配置](../interfaces/20261031-configuration.md#agent_env)，隔离和凭据见[安全边界](../operations/20261031-security.md#agent_isolation)。

<a id="permission_modes"></a>
## 权限模式

Janus 没有自己的权限模型：能选什么由 Agent 在会话里声明（只能在启动时给的写在 `Profile` 里），Janus 只把用户的选择设上去、原样转交审批，不加读写开关，也不检查 Agent 有没有遵守（[`session_options`](../../backend/crates/janus-agents/src/session_options.rs)）。

- **没选时用不询问的那种**（`Profile::default_mode`）。默认值不写进数字员工，界面上标「默认」，以后改默认值对没选过的人都生效。
- **选过的模式后来 Agent 不提供了**：Antigravity 改用它当前的模式，不会变成不询问；其他 Agent 改用 Janus 的默认模式，**可能就不再询问**，也不会提示用户（[`member_session`](../../backend/crates/janus-agents/src/session_options.rs)）。
- 有的模式只在打开会话时生效（`Profile::opening_modes`）：Grok 的全部，和 Antigravity 的不请求批准。这样打开的会话中途不能切换，改了数字员工从下一个会话起生效。
- Codex 的模式还要在启动时写进它的配置（`Profile::mode_settings`）：`/goal` 自己续推的各轮不看会话的模式，漏了就会在 Full access 下照样弹审批。
- **计划模式不存进数字员工**，编辑页也不列：它只在[对话](20261120-chats.md#chat_plan)里用，团队和值班没有人等着同意计划，[原因](../interfaces/20261031-acp_integration.md#settings)。以前存下的在会话打开时换成默认模式。

<a id="employees"></a>
## 数字员工

[`Employee`](../../backend/crates/janus-library/src/employee/mod.rs) 是绑定了 Agent 的人：名字、职责、指令、模型、权限模式。职责给负责人看，用来决定派给谁；指令只给它自己。

- 指令里写做事方法，协作机制由 Janus 说明，两者不重复。
- 换 Agent 时清掉模型、强度和权限模式：另一种 Agent 的选项不一样。
- 分组、头像和颜色只给人看，不告诉任何会话。颜色由头像推出，不另存（[`looks.rs`](../../backend/crates/janus-library/src/employee/looks.rs)）。

<a id="employee_history"></a>
### 版本和归档

- 每次改动留一个版本，记下谁改的、为什么，可以恢复。所以写数字员工只经 [`Library::put_employee`](../../backend/crates/janus-library/src/employee/mod.rs)。归档不算改动，不留版本。
- 不想再用的人归档，[固定的三位](#fixed_employees)除外：选人的地方不再出现，正在做的事照常做完。还在预设或项目里的不能归档，也不能删，要先换人（[`used_in`](../../backend/crates/janus-library/src/preset.rs)）。

<a id="proposals"></a>
### Agent 只能提议

- 只有招聘顾问能提议：它在对话里用工具交出新人和改动，用户点了才保存。改已有的人只碰名字、职责、分组、指令和能不能带队，不碰 Agent、模型和权限。
- 它也能建议合并或归档谁。接受一条合并时，预设和项目里的人一起换，在一个事务里做完，有一处做不成就都不改（[`Library::decide_tidy`](../../backend/crates/janus-library/src/employee/tidy/mod.rs)）。

<a id="product_launch_employees"></a>
### 默认数字员工

编在程序里（[`EMPLOYEE_FILES`](../../backend/crates/janus-assets/src/lib.rs)），第一次启动时创建，删掉的不再回来。所以新增一个还要加一条迁移，否则老用户拿不到。升级时，用户没改过的职责和指令换成新的，改过的不动，只提示有新版（[`Library::sync_seeds`](../../backend/crates/janus-library/src/employee/mod.rs)）。

<a id="fixed_employees"></a>
### 固定的三位

老友、招聘顾问和项目主控总在，产品别处会直接带用户去找他们（侧栏项目旁的「+」、开始页、管家的跟进）。

- 不能删除、归档、并给别人，也不能换分组；名字、头像、指令和 Agent 照常能改。设置接口和招聘顾问的提议走的是同一处拒绝（[`Employee::stays`](../../backend/crates/janus-library/src/employee/fixed.rs)），应用按服务端给的 `fixed` 不显示做不到的操作。
- **提议数字员工只归招聘顾问，派活只归主控**，由是哪一位推出，不是设置：谁都不能打开或关掉，文件、提议和旧版本也带不来（[`Fixed`](../../backend/crates/janus-model/src/employee/fixed.rs)）。任务和对话的成员记下是哪一位，之后删掉了也认得出。
- 按来自哪一位默认数字员工认，不按名字、分组和 id：改了名的还是，用户自己建的同名的不是。
- 他们的组「对话」排最前，不能改名；用户把自己的人放进来或移出去不受限，在组里的[不能进队伍](#teams)。分组在读取时定，记录里写着别的组也归到这里，所以没有迁移。
- 以前归档的保持归档，能恢复；以前删掉的不补回来。项目主控不在时，直接找它的入口也不出现（[`project_hub`](../../backend/crates/janus-library/src/employee/fixed.rs)）。

<a id="employee_names"></a>
### 名字

默认数字员工有中英文两个名字，按语言显示，记录里存中文的；用户改过名就只有一个。所以别的包不直接从库里读数字员工，只经 `Library` 读，它给出对的名字（[`Library::called`](../../backend/crates/janus-library/src/employee/names.rs)，架构测试守着）。

<a id="projects"></a>
## 项目

[`Project`](../../backend/crates/janus-library/src/project.rs) 就是一个文件夹，连同跟着它走的东西：默认交给哪个 Agent、共享资料、谁整理记忆。默认的只能是一个 Agent，数字员工和团队每次开始前再选：漏选时，一件小事不会落到一整支队伍手里。任务没有默认的团队，建任务时必须写明交给谁。值班和[项目记忆](20261123-project_memory.md)按项目 id 各存各的。一个文件夹只有一个项目。

<a id="project_from"></a>
### 文件夹从哪来

选已有的、新建空的，或从 Git 仓库克隆（[`ProjectFrom`](../../backend/crates/janus-library/src/project.rs)）。克隆在后台做，先放进旁边的暂存文件夹，成功了才改名过去，不会留下半个仓库；克隆完才有项目（[`Library::clone_project`](../../backend/crates/janus-library/src/clone.rs)）。

<a id="shared_context"></a>
### 共享资料

用户维护的长期背景，放进项目里每个会话的说明，并写明冲突时以这次的要求为准。只有用户能改：一条错的结论会被之后每个会话当成事实。负责人可以在 `remember` 里建议加一条，用户在交付结果里点了才加。Agent 自己摸清的事记在项目记忆里。

<a id="project_order"></a>
### 项目的顺序

用户在侧栏里排，由服务保存，凡是给用户看的项目列表都用它（[`Library::in_order`](../../backend/crates/janus-library/src/order.rs)）；只影响显示，文件夹和任务不变。没有排过的项目在最上面，新的在前，新建和克隆来的也是这样。

- 移动时说「放到谁和谁之间」，不说第几个：列表随时会因为新建、删除而变，按位置移会放错地方（[`Between`](../../backend/crates/janus-library/src/order.rs)）。
- 顺序单独存，不写在项目里：改项目不会动到顺序，移动一个也不用改写其余的。
- 新开始一件事时默认选哪个项目由服务另外给出（`defaultProject`），排序不会改变它。

<a id="project_delete"></a>
### 删除项目

把 Janus 为它存的全部删掉，用户的文件夹、分支和合进去的提交不动。先在一个事务里删掉项目、留下标记，从这时起什么都不能再在里面开始；再逐条删记录，还在进行的先停下，没合并回去的改动先存成补丁；最后去掉标记。中途失败或重启，靠标记接着删，已经删掉的跳过（[`Holding::delete_all_of`](../../backend/crates/janus-holding/src/projects.rs)）。补丁存在哪由侧栏一直写着，一次删完、只删了一部分或重启后才删完都一样，用户关掉为止（[`KeptPatches`](../../backend/crates/janus-library/src/deletion.rs)）。

新加一种按项目存的东西时，也要接进这个流程。

<a id="teams"></a>
## 交给谁

[`Who`](../../backend/crates/janus-model/src/who.rs) 有四种：数字员工、Agent 本身、团队预设、临时队伍。前两种是一个人，开始后是[对话](20261120-chats.md)；后两种是团队，开始后是[任务](20261223-runs.md)。

- 团队要有一名能当负责人的人，外加至少一个别人；同一个人只占一个席位，想同时开几个会话就加分身。
- **「对话」分组里的人不能被拉进队伍**，用户自己放进去的也算，挪到别的组就可以：他们是用来单独聊的。存预设、临时组队、给任务或对话加人、合并数字员工都走同一处检查（[`Library::checked_team`](../../backend/crates/janus-library/src/preset.rs)）。已经在里面的不算被拉进来：和他们的对话能拉别人进来，以前的预设和任务照旧能用，只有再次保存预设时要先移掉。
- 预设只有人，哪个项目都能用，用的时候按当时保存的展开。删预设总能删：用着它的排队任务，在同一次写入里改成直接记下那几个人（[`Library::delete_preset`](../../backend/crates/janus-library/src/preset.rs)）。
- Agent 本身没有指令，模型和权限用默认的，负责什么写在席位上。

<a id="member_snapshot"></a>
## 成员快照

开始时每个人变成一个 [`Member`](../../backend/crates/janus-session/src/member.rs)：当时的指令、Agent、模型、权限模式和资源。Agent 的凭据和环境变量不进快照，每次打开会话时现读，修好的登录对已经开始的事也有效。用户在对话里自己换的模型和权限另外记，不改快照。

- 成员 id 不能和日志里指用户、Janus、管家、负责人的词相同（[`Actor::RESERVED`](../../backend/crates/janus-model/src/record/actor.rs)），否则它做的事会记到别人名下。
- 之后只有三件事会改成员：[额度用完](20261223-runs.md#quota)换 Agent；用户改队伍，离开的人留着、标为已离开；值班在下次开工时按现在的设置重做它的成员。
