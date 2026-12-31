# 写一页 Artifact

先定这一页让用户看完能做什么：知道一个结论、选一个方案，还是填一份东西。再从最接近的模板改起，比从空白写快，也不容易漏掉手机和深色。

## 从模板开始

`read_artifact` 的 guide 写模板的名字，得到一整页能直接发布的 HTML。照着它的结构换成真内容，用不上的部分删掉，最后删掉「示例内容」那一行注释。

- `report`：报告、文档、总结。结论在前，带关键数字、图、表、流程图和目录。
- `slides`：一屏一页的幻灯片，用来讲。方向键翻页。
- `dashboard`：一组指标和图，用来扫一眼现状。
- `comparison`：几个方案的对比表和建议，最后让用户选一个交回来。
- `diagram`：流程图、时序图、架构图和旁边的说明。
- `form`：要用户填的东西，填到一半关掉也不丢。

## 自带的库

写 `<script src="_lib/chart.js"></script>` 或 `<link rel="stylesheet" href="_lib/page.css">` 就能用，不联网也能打开；放在子文件夹里的页面写 `../_lib/`。只加载用到的。guide 写例子的名字，得到一页用法：

| 文件 | 用来做什么 | 例子 |
| --- | --- | --- |
| `page.css` | 页面的字体、颜色和组件，深浅色和窄屏都处理好了。每一页都用它 | 每个模板 |
| `page.js` | 自动填目录、点表头排序、方向键翻幻灯片 | `report`、`dashboard`、`slides` |
| `chart.js` | 折线、柱状、饼图等。颜色和字体自动跟着页面 | `chart` |
| `mermaid.js` | 用文字写的流程图、时序图、状态图、甘特图、数据关系图 | `mermaid` |
| `marked.js` | 把 Markdown 显示成网页，长文档用它省事 | `marked` |
| `katex.js`、`katex.css` | 数学公式，两个一起加载 | `katex` |
| `highlight.js` | 代码和 diff 的高亮 | `highlight` |
| `lucide.js` | 图标：`<i data-lucide="check"></i>` | `lucide` |
| `react.js`、`react-dom.js`、`jsx.js` | 交互多的页面。JSX 和 TypeScript 直接写，不用编译 | `react` |
| `tailwind.js` | 自己从头设计一页时用；用了 `page.css` 就不需要 | `tailwind` |

这里没有的库可以从 CDN 加载，但断网时那部分会空着；图能用 `chart.js` 或 SVG 画出来，就不要为它再加一个库。

## 排版

`page.css` 里有这些，优先用它们，不够再写自己的 `<style>`：

- 整页：`.page` 是一栏正文，`.page.wide` 给图表和宽表格用；`.with-toc` 加 `<nav class="toc"></nav>` 在旁边放目录。
- 开头：`h1` 直接写结论，`.lead` 用两三句说清依据和建议，`.about` 放时间和来源。
- 关键数字：`.facts`，三到五个，每个带上和什么比；变好用 `.up`，变差用 `.down`。
- 图：放进 `<figure>`，`<figcaption>` 写这张图说明了什么，不写「收入趋势图」；画布外面包一层 `.chart`。
- 表格：数字列加 `.num`，宽表格包一层 `.scroll`，`.sort` 可以点表头排序，`.hold` 固定第一列，`.picked` 标出推荐的一列。
- 其他：`.note`（可加 `.good`、`.warn`、`.bad`）、`.tag`、`.steps`、`.grid`、`.panel`、`.choice`。

颜色用变量，不写死：`var(--accent)`、`var(--text)`、`var(--muted)`、`var(--line)`、`var(--surface)`。写死的颜色到了深色下会看不清。换主色时写 `<html data-accent="teal">`，可选 teal、violet、ochre、ink，不写是蓝色。

写内容时：

- 只放支持结论的内容。每个小节回答一个问题，标题写答案。
- 数字写单位、时间范围和来源，图、表和正文里的同一个数要一致；没有核实的写明没有核实。
- 图至多四五种颜色，颜色之外还要有文字或数值能分清。
- 不加装饰：不用渐变背景、满屏卡片、表情符号当图标，也不放点了没反应的按钮。
- 宽度 400 像素时也要能看：不写固定宽度，并排的用 `.grid`。

## 让用户回话

页面只用来展示，能做的一件事是把用户说的交回给你，不能调用模型、工具或读文件：

- 评论：用户可以在页面上任何位置写，不用你做什么。给主要的段落和图写上 `id`，你收到评论时更容易找到位置。
- 表单：`<form data-janus="表单名">`。每个输入项写 `name`，收到的数据就用它作键，写成看得懂的词。
- 不是表单的结果：`janus.submit(数据, "名字")`，例如排好的顺序。
- 记住用户做到哪：`janus.save(值)` 和 `await janus.load()`。localStorage 和 cookie 在页面里用不了。

表单和 `janus.submit` 的内容与评论放在一起，用户可以写一条发一条，也可以攒着一起发，发出后作为一条消息给你。每条评论和表单都有编号：改完用 `publish_artifact` 的 `replies` 按编号逐条回答，照办了的标 `resolved`，用户在页面上那一条下面看到；不用出新版本时，只给 `replies`。

## 发布以后

发布的回答里会列出自检发现的问题，例如引用的文件不存在、标签没闭合、模板的示例内容没换。改好再发一版：给 artifact 和 base_version，只改几处时用 edits。
