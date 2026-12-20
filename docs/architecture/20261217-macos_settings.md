# macOS 应用的设置

本文记录 macOS 应用「设置」面板的各栏：面板本身和通用、关于、权限三页，Agent，数字员工和它的权限编辑，资源库和 MCP 编辑器，服务端为设置页写好的文字，本机环境和手机访问。「设置 › 管家」见 [macOS 应用的管家页](20261206-macos_steward_pages.md)，时间段用量见 [macOS 应用的任务页](20261206-macos_run_page.md#usage_summary)，其他页面见 [macOS 应用的页面](20261206-macos_screens.md)，各页面共用的约定见 [macOS 应用的界面约定](20261206-macos_ui_conventions.md)。

## 导航

- [设置面板](#screens_settings)：修改设置的分栏、通用、关于、权限页，或从别处打开某一节时阅读。
- [设置：Agent](#screens_settings_agents)：修改「Agent」页的卡片、表单和配置检查时阅读。
- [设置：数字员工](#screens_settings_employees)：修改数字员工的列表、编辑器和历史版本时阅读。
- [数字员工权限编辑](#employee_permissions)：修改数字员工的权限和会话选项编辑时阅读。
- [设置：资源库](#screens_library)、[资源库的资源与推荐](#screens_library_resources)、[MCP 编辑器](#screens_mcp_editor)：修改资源库的页面、资源列表、推荐或 MCP 服务器的编辑时阅读。
- [设置页的文字](#setup_lines)：修改服务端为设置页写好的文字时阅读。
- [本机环境](#host_env)、[手机访问](#phone_access)：修改「设置 › 权限」的本机环境一节或「手机访问」页时阅读。

<a id="screens_settings"></a>
## 设置面板

设置（⌘,）是浮在主界面中央的面板（`JanusSettings/SettingsView.swift`，`AppStore.showingSettings`），不另开窗口：后面是压暗的主界面，点面板左上角的红色关闭按钮、空白处或 Esc 关闭，关闭后回到打开设置前的页面，页面状态不变。关闭按钮（`WindowCloseButton`）照系统窗口的关闭按钮画：红色圆点、细描边，鼠标移上去才显示深色的 ×，按下时变深，浅色和深色外观下一样；它放在窗口红绿灯的位置，「设置」标题在它下面，和侧栏项对齐。面板只画这一个圆点，不画没有用处的黄、绿两个。按钮是画出来的，不用 AppKit 的系统按钮：系统按钮离开标题栏后，悬停显示 × 要靠私有接口，应用在后台时还会变灰。左侧分类和主窗口侧栏是同一种行（`SidebarItem`），打开的那一项同样是白色卡片；面板不再重复分类的名字作标题，直接从设置项开始，见[层级](20261206-macos_ui_conventions.md#hierarchy)。左侧的分类按服务的对象分组，组名用主窗口侧栏的灰色小标题（`SidebarHeading`）：「应用」是通用、权限、手机访问；「对话与团队」是 Agent、数字员工、资源库、用量；「管家」是管家；「关于」单独固定在最下面（`AppStore.SettingsTab` 按这个顺序列出九栏；管家见[设置 › 管家](20261206-macos_steward_pages.md#steward_settings)，手机访问见[手机访问](#phone_access)，反馈见[反馈](20261031-frontend.md#feedback)）。关于整个应用或一个对象整体的设置（语言、权限、管家的名字和模型、数字员工绑定的 Agent 等）放在这里的某一栏；和某个功能连在一起的设置留在那个功能的页面上，挨着它影响的东西（例如管家的简报时间在简报页、整理间隔在 Wiki 上）。

首次打开时显示「通用」，之后回到上次的面板。通用页只放应用的偏好，从上到下是语言、时区、外观、发送消息和开机时打开：用下拉菜单选择语言，时区见[时区](20261031-frontend.md#ui_time_zone)，用 `ChoiceBar` 选择系统、浅色或深色外观，用同样的 `ChoiceBar` 选择「⌘↩ 发送」或「↩ 发送」（默认 ↩，见[发送键](20261206-macos_ui_conventions.md#send_key)，说明写现在怎样换行），开机时打开是一个默认关闭的开关（见[开机时打开](20261031-frontend.md#launch_at_login)），改了立即生效。

「关于」页（`AboutSettingsView`）放应用本身的事，从上到下是更新、新手引导和反馈：「更新」一节（`UpdatesView`）显示当前版本、是否最新、上次检查时间、新版本的发布说明、下载大小和「更新到 <版本>」，都在这一节展示，不另弹面板，复用[应用内更新](20261031-frontend.md#updates)；「新手引导」一行的「重新看一遍」从第一页打开[新手引导](20261217-macos_onboarding.md#guide)；「反馈」一节见[反馈](20261031-frontend.md#feedback)。

「权限」页（`PermissionsSettingsView`）分两节：先是「macOS 权限」，完整磁盘访问、应用程序管理和屏幕录制的检查与逐项引导，见 [macOS 权限](20261031-frontend.md#macos_permissions)；再是「本机环境」，Agent 能用的本机登录和工具配置，见[本机环境](#host_env)。

别处要打开某一栏的某一节时用 `AppStore.openSettings(_: SettingsSection)`：它打开那一节所在的一栏并滚到那里（`AppStore.settingsSection`，滚完清掉），例如侧栏底部的「可以更新」和菜单中的「检查更新…」打开关于页的「更新」一节，「帮助 › 反馈问题…」打开它的「反馈」一节。

「用量」按时间段汇总所有 Run 的用量，见[时间段用量](20261206-macos_run_page.md#usage_summary)。主窗口中需要设置的地方（入门步骤、数字员工不能运行的提示）直接打开对应面板。

<a id="screens_settings_agents"></a>
## 设置：Agent

「Agent」页（`AgentsSettingsView`，`JanusSettings/AgentsSettingsView.swift`）列出对话和数字员工所用的 Agent：每个 Agent 一张卡片，有状态、登录、检查、编辑、删除；添加和编辑 Agent 的表单顶部写着这种 Agent 的限制（类型的 `note`，例如 Pi 不能担任负责人、没有权限模式），没有空状态的快捷添加按服务端的类型逐个列出；表单底部只有「取消」和「创建」（编辑时是「保存」），保存后表单关闭、立即开始配置检查（需要账号登录的先登录），进度显示在卡片上；卡片底部是它用的运行组件（`RuntimeLine`，见 [运行组件管理](20261031-runtimes.md)）：一行次要文字写当前版本，只有一个已安装版本时到此为止；有两个或更多版本、或当前版本已固定时，版本后是一个灰色的「切回历史版本」菜单，列出其他已安装版本（固定时首项是「恢复自动更新（<最新版本>）」），固定时行内写「不会自动更新」。自动升级在后台进行，服务端发 `runtimes` 通知时应用重读运行组件，行内只显示「更新中…」，完成不弹 Toast，设置页开着时最多 10 分钟显示「已自动更新」；失败时行内是警示色的「更新没成功」和「查看原因」，「查看原因」弹出服务端措辞的原因、Janus 自己记录的最近步骤（服务端给的 `line.notes`，收在「最近日志」里，不含安装工具的命令行和输出，完整日志经「查看日志」在独立窗口打开）、重试和查看日志；没装时写「运行组件还没装」和轻量的「安装」。这一行没有检查更新、升级、最新版本或检查时间，ACP 不再单独成页。

<a id="screens_settings_employees"></a>
## 设置：数字员工

「数字员工」页（`EmployeesSettingsView`，`JanusSettings/EmployeesSettingsView.swift`）是按分组列出的数字员工（编辑器从上到下是名称、职责、分组、「可以担任负责人」和「可以在对话里提议数字员工」两个开关、指令、由谁来做（Agent、模型、推理强度）、权限和会话选项；职责下方说明负责人按这段描述派子任务，指令下方用统一文案说明指令作为系统提示词交给 Agent、整个会话有效；默认数字员工改过的职责或指令有新版默认文本（`seedUpdates`）时，在对应输入框下方提示，可以展开查看新版，选「采用新版」或「保留我的」；[执行统计](../domains/20261031-agents_and_employees.md#employee_stats)显示在编辑器标题下）。

已有的数字员工在编辑器底部有「历史版本…」（`EmployeeHistoryView`，`JanusSettings/EmployeeHistoryView.swift`，状态在 `AgentsStore.employeeHistory`）：表单的位置换成每一版的列表，新的在前，每版一行写第几版、谁改的、时间、原因和改了哪些项，最新一版标「当前版本」；点一版打开它和上一版的对比，指令以外改了的项写改前改后，指令按行标出删除和新增，没变的行由服务端收成一句。打开的不是当前版本时，底部的主按钮是「恢复到这一版」：表单里有没保存的修改时先确认放弃，恢复后编辑器关上，提示「已恢复到第 N 版」。「返回编辑」回到表单，表单里写了一半的内容还在。文字都是服务端写好的，见[历史版本](../domains/20261031-agents_and_employees.md#employee_history)。

数字员工在接口和数据里叫 `employee`，负责人叫 `lead`。数字员工编辑器不选资源：资源库里的 Skill 和 MCP 每个员工都有。新建团队时，预设启用负责人所在分组里绑定了 Agent 的数字员工；负责人不在任何分组时，启用所有绑定了 Agent 的数字员工。

<a id="employee_permissions"></a>
## 数字员工权限编辑

数字员工编辑器的「权限」区域只显示 Agent 声明的权限类控制项，其余控制项放在「会话选项」。权限选项按 Agent 原生的名字和说明显示，界面不标注「可写」「只读」，数字员工列表和团队只显示 Agent 自己的权限模式名。Plan 类控制项和取值不显示。数字员工没有选择时选中 Agent 数据中控制项的 `default`（Codex 是 Full access，Claude Code 是 Bypass permissions），并在该选项旁标注「默认」。只有 Claude Code 和 Codex 的数字员工可以开启「可以担任负责人」：编辑器按 `POST /api/employees/draft` 的 `canLead` 关掉开关，`leadNote` 写在下面；已经开启的仍可以关掉。规则见 [Agent、数字员工与团队](../domains/20261031-agents_and_employees.md#permission_modes)。

<a id="screens_library"></a>
## 设置：资源库

资源库（`LibraryView`）分「Skill」和「MCP」两个标签（`AppStore.libraryKind`，记住上次打开的那个；侧栏的「N 个资源来源有更新」打开 Skill 标签），标签上带数量，搜索只搜当前标签。

页面顶部说明资源库里的每项资源都给所有数字员工、经两个路由按需取用，任务开始时固定资源，这里的改动从下一个任务起生效。每个标签从上到下分三块：路由说明、已添加的资源、推荐。

最上面是路由说明卡片（`RouterGuide`，`JanusSettings/RouterGuide.swift`），讲清楚这个标签的路由怎样工作，见 [Run 和会话怎样拿到资源](../domains/20261116-resource_library.md#delivery)：左边是一张示意图，每 2.6 秒换到下一步，每一步是一张定格的图，画的是这一步正在发生的那一刻（副本正滑进路由、描述正送往会话、`SKILL.md` 正读回来，第一次调用正到达刚启动的服务器），换步时用 `Motion.quick` 淡入淡出，不逐帧画（见[实现约束](20261206-macos_ui_conventions.md#constraints)）；右边是对应的几步文字，当前那一步高亮，点某一步跳到那一步；系统开了「减弱动态效果」时停在最后一步，步骤作为普通列表显示。Skill 路由的四步是收进路由（任务开始时放进资源包的隐藏目录）、只占一条描述（`janus-skills` 的描述写明开始任务时先读它，带上各 Skill 的名字和描述片段；Agent 按自己的 Skill 机制加载它，会话说明里不再写它）、先查目录（按服务端的 `skillRouter.catalog` 二选一：目录直接列出每个 Skill，或 Skill 较多时 Agent 按关键词搜 `catalog.txt`）、用到再读（Agent 读对应的 `SKILL.md`，每次读取都记下来）；MCP 路由的四步是只多一个入口（`janus-tools` 的说明列出各服务器和工具，Agent 用 `find_tools` 查、`call_tool` 调用，`run_code` 一步串起多次调用；示意图里 `janus-tools` 下写「三个工具」）、用到才启动（HTTP、SSE 服务器由 Janus 连接）、同一个任务共用（一个任务只运行一份）、闲置就停（闲置 10 分钟后停止、下次用到再启动，任务停止、取消或失败时全部停止）。示意图用资源库里真实的名字（Skill、MCP 服务器），Skill 按目录的顺序排（被读过的会话多的在前，`Library.catalogOrder`），没有时用示例名字并标出「示例」。卡片底部一行说明当前资源库在路由下的实际情况（例如 21 个 Skill 都经 `janus-skills`，目录直接列出还是按关键词搜索），说明可以收起，收起状态记在本机设置里。

Skill 标签「已添加」下面是「自动更新 GitHub 来源」一行（`autoUpdateRow`），读 `GET /api/library` 的 `autoUpdate`、写 `PUT /api/library/settings`（`LibraryStore.autoUpdateSources`、`setAutoUpdateSources`），默认开，见 [Git 来源](../domains/20261116-resource_library.md#sources)。MCP 标签的路由说明卡片下面是「代码模式」一行（`codeModeRow`）：一句说明（Agent 可以用 `run_code` 写一段调用这些工具的 JavaScript，一步完成多次调用）和开关，读 `GET /api/library` 的 `codeMode`、写 `PUT /api/library/code-mode`（`LibraryStore.codeMode`、`setCodeMode`），默认开，见 [MCP 路由](../domains/20261116-resource_library.md#mcp_router)。

资源来源有更新时，主窗口侧栏底部显示「N 个资源来源有更新」，点击打开资源库的 Skill 标签。

<a id="screens_library_resources"></a>
## 资源库的资源与推荐

资源库每个标签的第二块「已添加」，标题写着数量，下面先是添加方式，再是资源。Skill 标签的添加方式主要是把 GitHub 链接拖进或粘贴进链接框（Janus 拉取后勾选导入），也可以从文件夹复制或新建；标题行右边是「检查 GitHub 更新」，GitHub 来源有更新时在这一块顶部提示，可以全部更新。

最下面一块是「推荐」（`RecommendedSection`，`JanusSettings/RecommendedSection.swift`，见[推荐](../domains/20261116-resource_library.md#recommended)）：每项一张卡片，写名字、发布者、一句说明和标签（命令或 HTTP、是否需要 API key），右上角「添加」或「已添加」；没添加的排在前面，默认显示 6 张，可以显示全部，整块可以收起，搜索同时筛选精选。需要 API key 的 MCP 服务器点「添加」后打开预填好的 MCP 编辑器，编辑器顶部写明要填哪个值、去哪里获取。

Skill 按来源分组（`Library.skillGroups`）：每个 GitHub 来源一组（按添加顺序，还没导入任何 Skill 的来源也列出），然后是每个复制来源的本机文件夹，最后是在 Janus 中新建的。每组一张卡片：可折叠的标题前是折叠箭头和带底色的来源图标，写来源、提交和数量；展开后组里的 Skill 挂在从来源图标垂下的树形线上，每行的展开箭头在行尾，和组标题的箭头分开，一眼看出谁属于哪个来源。不超过 6 项的组默认展开，更多的默认折叠，搜索时有匹配的组自动展开、没有匹配的组隐藏。GitHub 来源的组里，仓库中尚未导入的 Skill 是树上的最后一项（「从这个仓库再导入」，勾选后导入），来源地址、检查更新失败的提示和「删除来源」在卡片底部的一条栏里；更新在组标题右侧，「检查 GitHub 更新」在「已添加」标题旁。

MCP 服务器没有来源，不分组：「已添加」下是一张卡片，每个服务器一行，前面的图标标出命令启动还是由 Janus 连接，展开箭头同样在行尾；标题行右边是「添加服务器」。添加和编辑见 [MCP 编辑器](#screens_mcp_editor)。

每项资源一行：名字、一行说明、缺少的值、来源中已删除或「描述可以改进」（警示色）；展开后是地址、来源以及编辑、刷新、删除。从文件夹或 GitHub 导入的 Skill 不能编辑，展开后有「查看」，在文档窗口里只读打开它的 `SKILL.md`（`DocSource.skill`，读 `GET /api/library/resources/{id}` 的 `content`）。Skill 展开后还写着使用情况（「被 N 个会话读过 · 最近一次：…」，见 [Skill 的使用记录](../domains/20261116-resource_library.md#skill_uses)），以及逐条的[改进提示](../domains/20261116-resource_library.md#skill_hints)（警示色）：服务端按类别返回提示，应用按界面语言写成文字（`Library.hint`）。命令启动的服务器展开后写明「同一任务共用一个进程，用到才启动」；MCP 服务器在行内标出「准备中…」或「启动失败」，展开后写明「已准备好 · N 个工具」或失败原因，可以「重新准备」，这些文字和颜色是服务端的 `warmStatus`（`WarmLine`，会话的 `/janus:mcp` 用同一段）；下面「N 个工具」点开列出它上次列出的工具和说明（`tools`、`toolsTitle`，`McpToolList`）。准备完时服务端发 `library` 通知，应用重读资源库。GitHub 链接框的提示写明导入的 Skill 给所有数字员工。

<a id="screens_mcp_editor"></a>
## MCP 编辑器

添加和编辑都在 MCP 编辑器（`McpEditor`，`JanusSettings/McpEditor.swift`，参考 magpie 的服务器编辑器）里：标题栏写服务器名，右边切换「表单」和「JSON」；表单左列是标签、右列是控件和说明：名称、运行方式（命令、HTTP、SSE）、命令（命令和参数写成一行，按和服务一样的规则拆分参数）或 URL、环境变量或请求头（名字和值一行一对，可以增删）。JSON 视图是同一个服务器的 Claude Code `.mcp.json` 写法，输入合法时立即同步回表单，不合法时标红、不能切回表单也不能保存；新建时可以一次粘贴多个服务器（`mcpServers` 或 VS Code 的 `servers`），保存时经粘贴导入全部添加。两种视图下面都是描述；HTTP、SSE 服务器的运行方式下写明由 Janus 连接、Agent 只看到 `janus-tools`。表单和 JSON 的互相转换在 `McpDraft`（`JanusWire/McpDraft.swift`）。打开已有服务器时读取带着它保存的值的草稿（`GET /api/library/mcp/{id}/draft`），表单和 JSON 里都显示、可以修改，清空一个值保存后就删除它，见 [ADR：MCP 服务器的值在编辑器里能看能改](../decisions/20261119-mcp_values_visible.md)。编辑时底部左边是「从资源库删除…」。编辑器由 `LibraryStore.editingMcp` 打开。

<a id="setup_lines"></a>
## 设置页的文字

设置页的几行文字由服务端按界面语言写好（`backend/crates/janus-setup/src/view/mod.rs`，`GET /api/setup?lang=`、`GET /api/employees/stats?lang=`，字段见 [HTTP API：设置对象](../interfaces/20261031-http_api.md#setup)），Mac 应用和 Web 客户端只画：Agent 卡片的副标题（`summary`）、卡片下方按阶段写的一句（`phaseNote`，应用按 `phase` 选旁边的按钮）、删除确认里受影响的数字员工（`deleteNote`）、登录的几句（`loginLine`）、数字员工编辑器里模型和权限模式还没读到时的说明和 Agent 编辑器检查步骤旁的一句（`modelsHint`、`permissionsHint`、`checkHint`，应用解码成 `CheckHint`）、配置检查的步骤（`checks`，英文界面下也能对上服务端记下的步骤）、登录的输出和链接、环境变量的编辑文本（`envText`）和「填入模板」（`POST /api/agents/env-template`）、权限选项的图标和红色提示（`icon`、`widens`）；数字员工的头像文字、一行说明、模型一行（权限选择和列表的分组是 `permLabel`、`employeeGroups`，分组由 `janus-library` 的 `employee/groups.rs` 排），编辑器标题下的统计行，以及编辑器里草稿能否当负责人和各控制项的取值（`POST /api/employees/draft`）；资源库每个条目的来源、MCP 服务器的地址、值设了几个、准备得怎样（`warm_status`）和工具数、Skill 被几个会话读过、改进提示和行尾的一句警告，每个 GitHub 来源的名字、说明行和还没导入的 Skill（`setup_view/library.rs`，`GET /api/library?lang=`；上次读的时间由客户端按自己的方式写）；MCP 编辑器里拆开输入的命令行、读贴进来的 JSON（`mcpServers`、VS Code 的 `servers`、单个服务器，宽容结尾的逗号）、把表单写成 `.mcp.json` 和保存用的 body（`setup_view/mcp_draft.rs`，`POST /api/library/mcp/draft`，打开已有服务器读 `GET /api/library/mcp/{id}/draft`）；资源库的推荐和一键加入（`setup_view/picks.rs`）。数字员工的头像由服务端裁成正方形，客户端上传选中的图片文件，见[头像](../domains/20261031-agents_and_employees.md#avatars)。编辑中的草稿（名称、颜色、选项）仍是客户端的界面状态。

<a id="host_env"></a>
## 本机环境

「设置 › 权限」的第二节「本机环境」（`HostEnvView`，`JanusSettings/HostEnvView.swift`；`JanusSettings/HostEnv.swift`、`JanusSettings/DevicesStore.swift`；`AppStore.openSettings(.hostEnv)` 打开权限页并滚到这里），见[安全边界：本机环境](../operations/20261031-security.md#host_env)。打开时读 `GET /api/host-env`（`DevicesStore.hostEnv`），读不出来时写明原因并可以重试。

- 顶部一句说明：Agent 和 MCP 服务器用的是你用户目录的镜像，登录、钥匙串、工具链直接能用，只有列出的路径被挡住，改动立即生效（正在运行的会话也一样）。
- 「挡住的路径」：标题旁是「恢复默认」（已是默认时不可用）和「+」（「添加要挡住的路径」）：「+」打开系统的选择窗口，从用户目录开始、显示隐藏的文件和文件夹、可以多选，选中的完整路径交给服务端换算成用户目录下的路径，用户目录以外的被拒；一段说明默认挡住常见 Agent 的配置和敏感数据，可以删也可以加，文件夹和单个文件都能挡（挡住深处的一个文件时，服务端把它上面的文件夹逐项镜像）。下面的列表只做展示，每个路径一行：等宽的路径、来由（「Agent 的配置」「敏感」「你加的」）和行尾的 × 按钮（点一下就不再挡住）；在用户目录里的 Janus home 排在最前，写「Janus 的数据」，不能移除。只列本机有的路径（`HostEnv.shown`）：默认清单里本机没有的不出现，你自己加的即使本机还没有也列出，标「本机没有」。每次增删都 `PUT` 整份清单，以服务端返回的为准，被拒时把原因显示在提示条里。
- 「试一条命令」：等宽输入框和「试一下」（`POST /api/host-env/try`，`DevicesStore.hostTry`），结果并排两块：「本机」和「Agent」，各有「成功」或「退出码 N」（没跑完时写「没有跑完」）和可以选择复制的输出。

<a id="phone_access"></a>
## 手机访问

设置的「手机访问」（`PhoneAccessView`，`JanusSettings/PhoneAccessView.swift`，`AppStore.SettingsTab.phoneAccess`；`JanusSettings/DevicesStore.swift`）让浏览器和局域网里的手机配对后使用 Web 版，规则见[安全边界：配对的设备](../operations/20261206-security_network.md#paired_devices)，接口见 [HTTP API](../interfaces/20261031-http_api.md#devices)。打开时读 `GET /api/phone-access` 和 `GET /api/devices`（`DevicesStore.phoneAccess`、`devices`）；之后全局事件流的 `devices` 通知（配对、取消配对、开关变化）让它重读。

- 最上面是「允许局域网里的手机访问」开关（`PUT /api/phone-access`，默认关），说明写明同一局域网或同一 Tailscale 里的手机能用，局域网明文传输、只在家里或公司这类可信的网络上打开，在外面经 Tailscale、不做端口转发。服务没能在局域网上监听时（端口在网络一侧被占用，或监听自己停了），原因显示在开关下。
- 开关打开、服务在局域网上监听时，显示配对二维码（`QRCode.image`，CoreImage 的 `CIQRCodeGenerator`，和微信页签共用）和它的链接：每次显示都取一个新的一次性配对码（`POST /api/devices/pairing`），过期前 20 秒换一个。有多个地址时，上面的下拉菜单选二维码用哪个地址，每段写「Tailscale · 地址」或「局域网 · 地址」，默认是第一个，即 tailnet 的（`links` 中 `network` 不是 `local` 的那些）；下面一行说明用哪个地址配对，手机以后就从那个地址打开，Tailscale 的地址在家里和外面都能用。
- 「在浏览器中打开」：取一个配对码，用默认浏览器打开 `http://127.0.0.1:<端口>/pair/<码>`，这个浏览器打开 Web 版时就配对好了；不需要打开开关。
- 「已配对的设备」：每台设备一行，写名字、配对于何时和最近使用时间，「取消配对」（`DELETE /api/devices/{id}`）后这台设备立即失效。
