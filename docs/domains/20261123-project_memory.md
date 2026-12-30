# 项目记忆

项目记忆是在项目里做事的 Agent 记下、留给之后会话的东西：仓库的约定、踩过的坑、为什么这样定、用户的要求。它在[共享资料](20261031-agents_and_employees.md)下面一层：共享资料由用户写，必须遵守；记忆由 Agent 写，可以被推翻，用之前先核对。为什么这样设计见[决策：项目记忆和「关于你」](../decisions/20261223-project_memory.md)，投毒的风险见[安全边界](../operations/20261031-security.md)，界面见 [macOS 应用](../architecture/20261031-frontend.md)。

<a id="memory_model"></a>
## 记忆是什么

一条记忆（[`Memory`](../../backend/crates/janus-model/src/memory/mod.rs)）有类型、标题、一行摘要和正文，还带着判断它可不可信要用的东西：

- **谁写的**：哪条记录里的哪位，或者用户。最初是谁写的、并进来几条从历史版本推出，不另存。
- **凭什么**：用户说的、写的人核对过的，还是推断的。
- **依据的文件**：记下写的时候文件内容的哈希，之后每次读都说明没变、变了还是没了。只表示要核对，不表示记忆错了。
- **写之前读过外部内容没有**（网页、资源库的 MCP 工具、别人的提交说明）。改写和合并时标记跟着走。用 `curl` 之类读的识别不出来，没有标记不等于可信。

记忆不跨项目，项目删掉时一起删。临时对话不属于项目，没有记忆。实现都在 [`Memories`](../../backend/crates/janus-solos/src/memory/mod.rs) 和它的子模块里。

<a id="native_memory"></a>
Agent 自带的记忆不用：它按工作目录分开存，而每个任务的目录都不同，下一个任务读不到。Janus 启动 Claude Code 时关掉它，不改用户的配置。

<a id="memory_write"></a>
## 写

负责人、协作者、值班和项目里的对话都能用 `remember` 写或更新（[`Memories::remember`](../../backend/crates/janus-solos/src/memory/tools.rs)），写完立即生效，不等用户批准。该记什么、不记什么写在工具说明里。

- **用户写过或改过的，谁都不能改写或删除**，整理也不行，代码里拦住。觉得不对时告诉用户，或者另记一条；整理写进总结。
- 只有整理的会话有 `forget`，其他会话删不了。
- 像凭据的内容直接拒绝。
- 主题相近的只提醒并进已有的那一条，不拦。
- `preference` 只记对这个项目的要求。对所有工作都适用的，由管家写进[关于你](20261206-steward_wiki.md)。

<a id="memory_read"></a>
## 读

- **记忆不放进会话的说明，由 Agent 用 `recall` 检索。** 系统层只说这个项目有多少条记忆，以及记忆不是规则（[`Memories::memory_section`](../../backend/crates/janus-solos/src/memory/mod.rs)）；什么时候该检索写在工具说明里。
- 被取消的任务写的记忆，工作的会话读不到。
- 交出去的记忆记成事件，被检索的次数从事件算出。次数只用来看哪些没人用，不影响排序，否则常被检索的会越排越前。
- `recall` 和管家的 `wiki_search`、`search_items` 共用一套切词和排序（[`search.rs`](../../backend/crates/janus-base/src/search.rs)），同一句话在一处找得到，在别处也找得到。

<a id="memory_attention"></a>
依据的文件没了或变了、很久没人用的记忆标成「需要核对」，每次读时从现有的状态算出，不存（[`MemoryAttention`](../../backend/crates/janus-solos/src/memory/mod.rs)）。整理先看它们，应用里也标出来。写记忆的任务还在做时不看文件：它的改动还没合并回项目的文件夹。

<a id="consolidation"></a>
## 整理

整理是一个人的一个会话，只做一轮：合并同一主题的、改正被推翻的、补上漏记的、删掉过时的（[`Solos::consolidation_collaboration`](../../backend/crates/janus-solos/src/memory/consolidation.rs)）。它也是一种 Solo，一个项目同时只有一次。

- **由谁做**：用户指定的人，没指定时是项目默认的 Agent（[`Project::kept_by`](../../backend/crates/janus-library/src/project.rs)）。指定的是数字员工时，用他的 Agent 和资源，不带他的指令：指令说的是他自己的活。
- **在自己的空目录里**，只有记忆的工具，所以不会改项目的文件。
- **告诉它什么**：全部记忆的索引；上次以来交付的任务，每个的目标、交付，和过程中用户说的话、返工、挑出的问题；[仓库的提交](#consolidation_commits)；用户删掉的标题，免得又写回来。
- **什么时候开始**（[`Solos::consolidation_due`](../../backend/crates/janus-solos/src/memory/consolidation.rs)）：上次以来交付了 5 个任务，而且离最近一次整理（做没做成都算）满一天。自动开始的在 [Janus 自己做的事的池子](20261222-on_its_own.md#pool)里排队；用户点的马上开始。
- **「上次」是上次做成的那次。** 失败、被打断或用户停下的不算，它读过的下次再告诉一遍，它已经改的留着。交付按交付的时间算，不按任务创建的时间，否则开始得早、交付得晚的任务会漏掉。
- Janus 自己开始的失败或被打断时，下次打开 Janus [补一次](20261222-on_its_own.md#made_up_once)。

<a id="consolidation_commits"></a>
### 读仓库的提交记录

项目文件夹在 Git 仓库里、开着「从提交记录里学」时，整理还会拿到上次以来的提交。还没有记忆的项目，保存时或下次打开 Janus 时就从提交记录开始第一次整理，不等交付（[`Solos::first_due`](../../backend/crates/janus-solos/src/memory/consolidation.rs)）。提交改了哪些文件从项目文件夹写，和记忆的依据写法相同；项目是仓库里的一个文件夹时，不列文件夹以外的文件。

- **由 Janus 读，只读说明、日期和改了哪些文件**，不读代码、作者和邮箱。提交说明是别人写的，当外部内容处理：写下的记忆都带标记，不能写成「核对过」。
- **从上次整理时检出的提交往后读**，不按提交时间（[`Start`](../../backend/crates/janus-solos/src/memory/commits.rs)）：从队友那拉来的提交时间可能更早，按时间读就漏了。那个提交已经不在当前历史里（rebase、换了分支）时只能退回按时间，这时会漏。90 天以前的一律不读。
- **先去掉这台电脑上的 Janus 任务产生的提交，再取最近的若干次**，反过来外部的提交会被挤掉。认法有三种：合并时记下的范围、说明里写的任务 id、和前者改动相同的副本（[`Solos::janus_commits`](../../backend/crates/janus-solos/src/memory/consolidation.rs)）。解决过冲突再 rebase 的认不出。
- 第一次整理时最近 90 天没有 Janus 之外的提交的老仓库，改读最近的，不限时间。

<a id="consolidation_follow_up"></a>
### 整理之后的跟进

用户的纠正记进了项目记忆，数字员工的指令却没变，换个项目还会犯。所以整理写下或改写了偏好、做法时，Janus 按模板记一条管家的[跟进](20261206-steward_projects.md)，建议交给招聘顾问看看要不要改指令（[`Steward::note_consolidation_follow_up`](../../backend/crates/janus-steward/src/corrections.rs)）。交不交由用户定。一次整理最多一条，撤销整理时，还没交出去的一并删掉。

<a id="memory_history"></a>
## 历史和撤销

- 每次改写都留下之前的版本，可以恢复其中任何一个（[`Memories::restore_memory`](../../backend/crates/janus-solos/src/memory/history.rs)）。整理删掉的 30 天内可以恢复。
- 用户能看到一次整理逐条改了什么，并整次撤销：还和整理留下的一样的恢复原样，之后又改过的不动，列给用户（[`Solos::undo_consolidation`](../../backend/crates/janus-solos/src/memory/consolidation.rs)）。只能撤销一次。
- **用户自己删的是彻底删除**，连同历史：常常是因为里面有不该留的东西。只留标题给下一次整理。
- 用户改过一条，它就成了用户的话：不再带「读过外部内容」，依据的文件以现在的为准。
