---
name: project-doc
description: 与代码协同构建、阅读、维护和审计分层工程文档库，供人类与编码智能体使用。在仓库声明了 Project Doc Gate、阅读 docs/index.md、遇到 @project-doc 代码锚点、随代码变更同步文档、按文档核对代码，或创建、恢复、整理、迁移文档库时使用。
---

# Project Doc

文档库只写代码里看不出来的东西：这块是什么、必须守住什么、为什么这样选、去哪看。细节以源码的定义和注释为准，文档只指过去。

根 `index.md` 指向各分类的 `index.md`，分类索引列出该分类的全部文档。代码里的 `@project-doc <路径>#<章节 ID>` 注释（锚点）从子系统的入口指回文档。

<a id="reading_and_context_reuse"></a>
## 阅读

根索引每个会话读一遍（项目指令声明的路径，没有声明时是 `docs/index.md`），之后只进入「阅读时机」与任务匹配的文档，没有匹配的就直接看代码。读过的不重读，除非内容已不在上下文里，或文件变了。

一篇文档按一次读完来写。只要其中一节时：

```sh
python3 <skill_dir>/scripts/section.py --toc <路径>       # 列出章节
python3 <skill_dir>/scripts/section.py <路径>#<章节 ID>   # 只取一节
```

锚点在两种情况下跟进：要改它标注的代码的行为，或者代码回答不了为什么这样做。

文档库不存在时告诉用户，用户明确要求才创建。`<doc_root>/.project_doc_bootstrap.md` 存在，说明搭建还没完成，见[搭建和恢复](references/bootstrap_workflow.md)。

<a id="standard"></a>
## 一篇文档写什么

只写四样，每条一两句：

1. **这是什么**：几句话，加必要的概念、状态图或流程图。
2. **必须守住的规则**：要跨多处代码才看得出的不变量和边界。
3. **为什么这样**：大的权衡，选了什么、放弃了什么、代价是什么。
4. **去哪看**：细节指向代码，写成[代码引用](references/library_protocol.md#code_reference)，例如 `` [`Runs::enqueue`](../../backend/runs/queue.rs) ``，不写行号。

不写：

- 单个函数看得懂的行为，事件的先后逐条复述。
- 字段、参数、默认值、常量、事件类型、路由的全表，源码文件和测试的清单。
- 改动经过、「以前是……现在改为……」、还没做的事。
- 别的文档已经写过的事，链接过去。

想写细节时先看源码：注释里已经有的不写；没有、又值得留的「为什么」和踩过的坑，写成那个符号旁边一两句注释。

<a id="maintaining"></a>
## 随代码维护

目标是文档和代码在同一次变更里保持一致，而且不越写越长。只读任务只报告不一致。

- **大多数改动不用动文档。** 改变了文档写着的规则、边界或权衡才改正文，此外只修因移动、改名而失效的代码引用和锚点。受影响的地方从代码旁的锚点和旧名字的检索结果里找。
- **改写原句，不追加。** 加一条规则时，看看哪条可以删掉或合并。
- **新知识放进主题相同的现有文档。** 将来可能被重新讨论的大权衡写成决策；决策被推翻时改写或删掉原来那篇，经过留在提交历史里。
- **文档和代码不一致时，两边都可能是错的。** 从测试、调用方和提交历史弄清本意再改错的一方，弄不清的问用户。

提交前在仓库根目录运行 `python3 <skill_dir>/scripts/check_library.py --changed`（文档根目录不是 `docs/` 时加 `--doc-root <路径>`）。它只看工作区相对 HEAD 的改动，提交之后再跑查不到。回复里列出改了哪些文档。

审计整个文档库时运行不带 `--changed` 的，它查不出的是内容对不对：每条规则要对着代码核实。没有授权修改时只报告。

## 参考

| 情况 | 阅读 |
| --- | --- |
| 新建、合并、改名或删除文档，写索引条目、代码引用或决策，体量超限 | [references/library_protocol.md](references/library_protocol.md) |
| 新增、移动或删除锚点，改章节 ID | [references/anchor_protocol.md](references/anchor_protocol.md) |
| 用户要求创建、恢复或重建文档库，安装或修复 Project Doc Gate | [references/bootstrap_workflow.md](references/bootstrap_workflow.md) |
