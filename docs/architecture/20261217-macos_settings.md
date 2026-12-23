# macOS 应用的设置

本文记录 macOS 应用的设置：左边一栏和通用、关于、权限三页，Agent，数字员工和团队预设，资源库和 MCP 编辑器，服务端为设置页写好的文字和本机环境。「设置 › 管家」见 [macOS 应用的管家页](20261206-macos_steward_pages.md)，时间段用量见 [macOS 应用的会话页](20261206-macos_run_page.md#usage_summary)，其他页面见 [macOS 应用的页面](20261206-macos_screens.md)，各页面共用的约定见 [macOS 应用的界面约定](20261206-macos_ui_conventions.md)。

## 导航

- [设置](#screens_settings)：修改设置的分栏、通用、关于、权限页，或从别处打开某一节时阅读。
- [设置页的排版](#settings_layout)：修改设置页的标题、行、折叠或下拉列表，或在设置里加一节时阅读。
- [设置：Agent](#screens_settings_agents)：修改「Agent」页的列表、表单、配置检查和额度时阅读。
- [设置：数字员工和团队](#screens_settings_employees)：修改数字员工的名单、编辑页、历史版本、整理建议，或团队预设的列表时阅读。
- [数字员工权限编辑](#employee_permissions)：修改数字员工的权限和会话选项编辑时阅读。
- [设置：资源库](#screens_library)、[资源库的资源与推荐](#screens_library_resources)、[MCP 编辑器](#screens_mcp_editor)：修改资源库的页面、资源列表、推荐或 MCP 服务器的编辑时阅读。
- [设置页的文字](#setup_lines)：修改服务端为设置页写好的文字时阅读。
- [本机环境](#host_env)：修改「设置 › 权限」里不带给 Agent 的路径和试一条命令时阅读。

<a id="screens_settings"></a>
## 设置

设置（⌘,）铺满主窗口，不是浮层，也不另开窗口（`JanusSettings/SettingsView.swift`，`AppStore.showingSettings`）。左边一栏占侧栏的位置，和侧栏同宽、同样的行，最上面 52 高留给窗口按钮，下面是「返回」；点「返回」或按 Esc 回到打开设置前的页面，页面状态不变。右边是选中那一栏的标题栏和页面。去别的页面（试聊、点通知、新开始一件事）时设置自己关上。

左边的分组按服务的对象分：「应用」是通用、权限、关于；「谁来做」是 Agent、数字员工和团队、管家；「共用」是资源库、用量（`AppStore.SettingsTab`）。Agent 后面的数字是现在用不了的 Agent（服务端给的 `unavailable` 不为空），资源库后面的数字是有更新的来源。「管家」一栏的内容由 `JanusSteward` 画，组合根经 `steward` 参数传进来，见[设置 › 管家](20261206-macos_steward_pages.md#steward_settings)。首次打开时显示「通用」，之后回到上次的那一栏。

哪些设置放在这里：关于整个应用或一个对象整体的（语言、权限、管家的名字和模型、数字员工用哪个 Agent）放在某一栏；和某个功能连在一起的留在那个功能的页面上，挨着它影响的东西（例如管家的简报时间在简报页、整理间隔在 Wiki 上）。

- **通用**：语言、[时区](20261031-frontend.md#ui_time_zone)、外观、发送消息（[发送键](20261206-macos_ui_conventions.md#send_key)，说明写现在怎样换行）、[开机时打开](20261031-frontend.md#launch_at_login)和[在别的设备上看 Artifact](../domains/20261209-artifacts.md#other_devices)（`OtherDevicesRow`，开关和说明都来自 `GET /api/other-devices`，打开这一页和应用回到前台时重读），改了立即生效。
- **权限**（`PermissionsSettingsView`）：先是「macOS 权限」，见 [macOS 权限](20261031-frontend.md#macos_permissions)；再是「不带给 Agent 的路径」和「试一条命令」，见[本机环境](#host_env)。
- **用量**：按时间段汇总所有用量，见[时间段用量](20261206-macos_run_page.md#usage_summary)。
- **关于**（`AboutSettingsView`）：最上面是版本、更新现在怎样、弹出[更新内容](20261031-frontend.md#release_notes)的按钮和唯一的更新按钮，下面是自动更新和更新渠道（见[应用更新](20261031-frontend.md#updates)）；再下面隔开的是「帮助」（重新看一遍新手引导）和[反馈](20261031-frontend.md#feedback)。

别处要打开某一栏的某一节时用 `AppStore.openSettings(_: SettingsSection)`：它打开那一节所在的一栏并滚到那里（`AppStore.settingsSection`，滚完清掉），例如「检查更新…」打开关于页的更新，「帮助 › 反馈问题…」打开它的反馈。打开一位数字员工用 `AppStore.editEmployee`：已有的在它自己的页面上（`AppStore.settingsEmployee`），新的在表单里。

<a id="settings_layout"></a>
## 设置页的排版

设置的每一页，连同「设置 › 管家」，由同一组部件搭成（`JanusDesign/SettingsPage.swift`）：`SettingsPage` 是标题栏加页面，`SettingsBlock` 是带标题的一节，`Intro` 是一节或一页的说明，`SettingsRow` 和 `SwitchRow` 是一行设置。只有设置自己用的在 `JanusSettings/SettingsParts.swift`：`ChoiceField` 是从列表里挑一个的输入框，`Facts` 是「名目：内容」的几行，`MasterDetail` 是名单加详情，宽度不够时上下排。

- **左右各一条线。** 节标题、说明、行名、按钮、输入框和分隔线都从页面左边开始，不各自加左边距。有的页和有的节没有标题，靠缩进分层会让一页里出现两条左边线。对齐看的是画出来的边：关于页的应用图标自带透明边，往左移出这一段；行尾的图标按钮（`atRowEnd`）和能点的整行（`rowButton`、数字员工名单）把悬停的底色伸到线外，图标和文字留在线上。由 `SettingsAlignmentTests` 按画出来的内容检查。
- **标题靠字号和间距区分。** 节标题（`SettingsBlock`）用 `Font.paneTitle`，比行名大而重；离自己的内容近，离上一节 44 点。
- **有上下级才缩进。** 折叠组里的行、Agent 详情（和名字对齐）、用量里 Agent 下的模型往右缩一级，箭头和图标自己仍在左边的线上。
- **折叠。** 排查用的一节默认收起，`SettingsBlock` 传 `open`，箭头在节标题后面；节里的分组再折叠时，箭头在组名前面（`FoldButton`），组里的行缩进一级。
- **下拉列表**（`picker(isPresented:width:upTo:)`）按最长的一行变宽，最多到 `upTo`，选项完整显示，不因为选中的勾而截断。一组上下排列的输入框用同一个宽度，左边对齐。

设置以外的页面，一段内容用 `BlockTitle` 和 `Line`，见[界面的骨架](20261206-macos_ui_conventions.md#skeleton)。

<a id="screens_settings_agents"></a>
## 设置：Agent

「Agent」页（`AgentsSettingsView`）每个 Agent 一行：图标、名字、一行说明和状态，点开是详情。用不了的那个默认展开，写着原因和要做的事（登录、修改、重试）。详情里是能不能当负责人、运行组件、能不能操作电脑（Codex）、谁在用、额度，以及检查、编辑、删除。页面下方按服务端的类型列出「再加一个」；同一种 Agent 可以加多个，各用各的账号或密钥。

- **表单**（`AgentEditor`）：顶部写这种 Agent 的限制（类型的 `note`）。保存后表单关上，立即开始配置检查（要账号登录的先登录），进度写在它那一行里。
- **运行组件**（`JanusSettings/AgentRuntime.swift`，规则见[运行组件管理](20261031-runtimes.md)）：写当前版本；有两个或更多版本、或已固定版本时，旁边是「历史版本」菜单，固定时写「不会自动更新」。自动升级在后台进行，服务端发 `runtimes` 通知时应用重读，这里只写「更新中…」；失败时是一行提示和「查看原因」，点开是服务端措辞的原因、最近的步骤、重试和查看日志。没装时是「安装」。这里不写最新版本和检查时间，也没有手动升级。
- **操作电脑**（`JanusSettings/ComputerUseFact.swift`，规则见[操作电脑的程序](20261031-runtimes.md#computer_use)）：只有 Codex 的 Agent 有这一行，文字都由服务端给（`computerUse`）：现在怎样、要知道或要做的事；没成功时有「查看原因」和「重试」。没有开关。
- **额度**（`JanusSettings/QuotaFact.swift`）：上次用到时额度用完了（`outOfQuotaAt`）就写明，旁边的「已经恢复」（`POST /api/agents/{id}/quota/clear`）把这一条清掉。Claude Code 和 Codex 的账号报告了额度时，下面每个窗口一行（用了多少、什么时候重置），最后写是什么时候的数，见[剩余额度](../domains/20261031-run_lifecycle.md#quota_status)。两样都没有时不显示这一栏。「额度用完时」写现在的选择（`standIn`）：先问我，或者直接换成另一个 Agent。选择在表单里改，同类型的排在前面，因为它们能尽量接着原来的会话做。规则见[额度用完](../domains/20261031-run_lifecycle.md#quota)。

<a id="screens_settings_employees"></a>
## 设置：数字员工和团队

这一页（`PeopleSettingsView`）用 `Segmented` 切换数字员工和团队预设（`AppStore.settingsPeople`）。

两个列表的每一行行尾都有「…」，在行上双指按下（右键）是同一份菜单（`rowMenu`，菜单在 `PeopleMenus.swift`）。「…」平时颜色较浅，始终在那里，键盘和 VoiceOver 都用得到。

**数字员工。** 左边是名单，右边是选中的那一位。

- 名单按分组排，组里最近做得多的在前，已归档的收在最后；可以按名字或职责搜索，也可以只看闲着的、没编队的。每个人下面是服务端写的用量（`usage.line`）。分组标题的菜单里是重命名、整组改用一个 Agent、导出。
- 右边（`EmployeePage`）写用量、在哪些团队预设里，下面是表单（`EmployeeForm`）：头像、分组、名字、职责、指令、Agent 和模型，再是[权限和会话选项](#employee_permissions)、能不能当负责人、能不能在对话里提议数字员工。默认数字员工改过的职责或指令有新版默认文本（`seedUpdates`）时，在对应输入框下方提示，可以采用新版或保留自己的。表单不选资源：资源库里的 Skill 和 MCP 每个人都有。
- 改动要点「保存」（⌘S）才生效，因为每次保存都是历史里的一版。没保存的改动按人记在 `AgentsStore`（`EmployeeEdit`），看别人再回来还在，名单里标「没保存」；配置在别处变了时，没改过的字段跟着变，改过的留着。
- 新建走表单 `EmployeeEditor`，用同一个 `EmployeeForm`。名单里有职责相似的人时（`POST /api/employees/draft` 的 `similar`）提示出来，可以直接去看那一位。
- 「试聊」和这一位开一个对话。「归档」把人收起来，不再出现在选人的名单里，做过的事和历史都在，随时能恢复。
- 名单一行的菜单（`EmployeeMenu`）是试聊、归档（已归档的是「恢复」）、导出为文件、删除，不用先选中他；右边最上面头像和名字那一块的右键菜单也是它。删除先确认，还在预设、项目或值班里用着的不弹确认框，直接说明在哪里用、怎样处理，见[删除数字员工](../domains/20261031-agents_and_employees.md#employee_delete)。删的不是选中的那位时选中不变，是他时选到名单里的下一位；他有没保存的改动时先问要不要放弃。
- 「历史版本」（`EmployeeHistoryView`，状态在 `AgentsStore.employeeHistory`）在表单的位置显示：每一版一行，点开是和上一版的对比，不是当前版本的可以恢复。文字都是服务端写好的，见[历史版本](../domains/20261031-agents_and_employees.md#employee_history)。
- 招聘顾问给过整理建议时，名单上方写有几条（`GET /api/employees/tidy`），点开逐条接受或不用，接受合并前先说清谁换成谁、改哪些地方、职责改成什么，见[整理名单](../domains/20261031-agents_and_employees.md#tidy)。建议不会自己生效。「找招聘顾问」里是两件事：聊聊要做的事、设计一组人，或者请它看看名单。

**团队预设。** 每个预设一行：人的头像、名字、几个人谁负责、哪些项目默认用它，有问题时写明问题。点一行打开它的表单（`AppSheet.preset`，表单在 `JanusProjects`），「用它开始」带着这组人去开始页。一行的菜单（`PresetMenu`）是修改、用它开始、删除；表单左下角也能删，两处走同一个 `AppStore.remove(preset:)`，正被项目或值班用着的也能删，确认框写明删了以后交给谁。

数字员工在接口和数据里叫 `employee`，负责人叫 `lead`。

<a id="employee_permissions"></a>
## 数字员工权限编辑

表单里「权限」只显示 Agent 声明的权限类控制项，其余控制项放在它后面。选项按 Agent 原生的名字和说明显示，界面不标注「可写」「只读」。Plan 类控制项和取值不显示。没有选择时选中 Agent 数据中控制项的 `default`（Codex 是 Full access，Claude Code 是 Bypass permissions，Antigravity 是 Skip permissions，Grok 是 Always-approve），并标明是默认。只在打开会话时生效的权限（Grok 和 Antigravity），下面写明从新开的会话起生效（Agent 的 `permissionsHint`）。

「可以担任负责人」按 `POST /api/employees/draft` 的 `canLead` 决定能不能打开，`leadNote` 写在下面；已经打开的仍可以关掉。规则见 [Agent、数字员工与团队](../domains/20261031-agents_and_employees.md#permission_modes)。

<a id="screens_library"></a>
## 设置：资源库

资源库（`LibraryView`）用 `Segmented` 切换 Skill 和 MCP（`AppStore.libraryKind`，记住上次的那个），上面带数量，搜索只搜当前这一类。每类从上到下是：一句说明、添加的方式、已有的资源、推荐。

说明写明每个人都能用、用到时才读、改动从下一次开始生效。旁边的问号（`HowItWorks`）用三句话讲 Agent 怎样用到它们：只多看到一个入口，用得上时才读或才启动，值存在哪里，见 [Run 和会话怎样拿到资源](../domains/20261116-resource_library.md#delivery)。

资源库只有一项设置：Skill 的「自动更新 GitHub 来源」（`GET /api/library` 的 `autoUpdate`、`PUT /api/library/settings`，默认关）。它和「检查更新」在一行，放在这一类的最上面，下面全是选 Skill 的内容；有来源时才显示，见 [Git 来源](../domains/20261116-resource_library.md#sources)。

<a id="screens_library_resources"></a>
## 资源库的资源与推荐

Skill（`SkillTab`）的添加方式是粘贴 GitHub 链接（也可以把链接拖到页面上），还可以从文件夹导入、在 Janus 里新建。链接和文件夹都先列出里面有哪些 Skill，勾选后才导入（`OfferList`）。

已有的 Skill 按来源分组（`Library.skillGroups`）：每个 GitHub 来源一组，还没导入任何 Skill 的也列出；然后是每个本机文件夹；最后是在 Janus 里新建的。不超过 12 项的组默认展开，搜索时有匹配的组都展开。GitHub 来源的标题旁是「更新这个来源」（有更新时）和菜单（打开仓库、删除来源），组的最后是还没导入的几个；还有从它导入的 Skill 时不能删除来源。MCP 服务器不分组，一行一个。

每项资源一行（`LibraryRow`）：名字、一行说明、有问题时的提示（警示色）。点开是地址、来源、变量和其余的内容：

- Skill 写使用情况（见 [Skill 的使用记录](../domains/20261116-resource_library.md#skill_uses)）和[改进提示](../domains/20261116-resource_library.md#skill_hints)。在 Janus 里新建的可以编辑（`SkillEditor`）；导入的只能查看，在文档窗口里打开它的 `SKILL.md`；从文件夹导入的可以刷新。
- MCP 服务器写准备得怎样（`warmStatus`，`WarmLine`，会话的 `/janus:mcp` 用同一段）、可以重新准备，下面是它列出的工具（`McpToolList`）。准备完时服务端发 `library` 通知，应用重读资源库。

「推荐」（`RecommendedSection`，见[推荐](../domains/20261116-resource_library.md#recommended)）在最后，默认显示 6 项。要 API key 的 MCP 服务器点「添加」后打开填好其余内容的编辑器，顶部写明要填哪个值、去哪里拿。

<a id="screens_mcp_editor"></a>
## MCP 编辑器

添加和编辑 MCP 服务器都用 `McpEditor`，由 `LibraryStore.editingMcp` 打开，右上角切换表单和 JSON。

- 表单是名称、怎样连接（命令、HTTP、SSE）、命令或地址、环境变量或请求头，最后是什么时候用。命令和参数写成一行，由服务端按和运行时一样的规则拆开。
- JSON 是同一个服务器的 `.mcp.json` 写法。输入合法时立即同步回表单；不合法时标红，不能切回表单也不能保存。新建时可以一次粘贴多个服务器（`mcpServers` 或 VS Code 的 `servers`），保存时全部添加。
- 两种写法的转换由服务端做（`POST /api/library/mcp/draft`），应用里的草稿是 `McpDraft`（`JanusWire/McpDraft.swift`）。
- 打开已有服务器时读带着值的草稿（`GET /api/library/mcp/{id}/draft`），值能看能改，清空一个值保存后就删除它，见 [ADR：MCP 服务器的值在编辑器里能看能改](../decisions/20261119-mcp_values_visible.md)。编辑时底部左边是「从资源库删除…」。

<a id="setup_lines"></a>
## 设置页的文字

设置页的几行文字由服务端按界面语言写好（`backend/crates/janus-setup/src/view/mod.rs`，`GET /api/setup?lang=`、`GET /api/employees/stats?lang=`，字段见 [HTTP API：设置对象](../interfaces/20261031-http_api.md#setup)），应用只画：每个 Agent 那一行的副标题（`summary`）、展开后按阶段写的一句（`phaseNote`，应用按 `phase` 选旁边的按钮）、删除 Agent 和团队预设的确认里写的后果（`deleteNote`）、登录的几句（`loginLine`、`loginNote`）、数字员工编辑器里模型和权限模式还没读到时的说明和 Agent 编辑器检查步骤旁的一句（`modelsHint`、`permissionsHint`、`checkHint`，应用解码成 `CheckHint`）、配置检查的步骤（`checks`，英文界面下也能对上服务端记下的步骤）、环境变量的编辑文本（`envText`）和「填入模板」（`POST /api/agents/env-template`）、权限选项的图标和红色提示（`icon`、`widens`）；数字员工的一行说明、模型一行（权限选择和列表的分组是 `permLabel`、`employeeGroups`，分组由 `janus-library` 的 `employee/groups.rs` 排），编辑页上的用量和统计行，以及草稿能否当负责人、各控制项的取值、名单里和它相似的人（`POST /api/employees/draft`）；招聘顾问的整理建议（`GET /api/employees/tidy`）；资源库每个条目的来源、MCP 服务器的地址、值设了几个、准备得怎样（`warm_status`）和工具数、Skill 被几个会话读过、改进提示和行尾的一句警告，每个 GitHub 来源的名字、说明行和还没导入的 Skill（`setup_view/library.rs`，`GET /api/library?lang=`；上次读的时间由客户端按自己的方式写）；MCP 编辑器里拆开输入的命令行、读贴进来的 JSON（`mcpServers`、VS Code 的 `servers`、单个服务器，宽容结尾的逗号）、把表单写成 `.mcp.json` 和保存用的 body（`setup_view/mcp_draft.rs`，`POST /api/library/mcp/draft`，打开已有服务器读 `GET /api/library/mcp/{id}/draft`）；资源库的推荐和一键加入（`setup_view/picks.rs`）。数字员工的头像由服务端裁成正方形，客户端上传选中的图片文件，见[头像](../domains/20261031-agents_and_employees.md#avatars)。编辑中的草稿（名称、图片、选项）仍是客户端的界面状态。

<a id="host_env"></a>
## 本机环境

「设置 › 权限」的后两节（`HostEnvView`、`HostEnv.swift`、`HostEnvStore.swift`；`AppStore.openSettings(.hostEnv)` 滚到这里），规则见[安全边界：本机环境](../operations/20261031-security.md#host_env)。打开时读 `GET /api/host-env`，读不出来时写明原因并可以重试。

- **不带给 Agent 的路径**：用户目录的每一项都链接给 Agent 和 MCP 服务器，登录和工具直接能用，改动的也是用户的真实文件；列出的路径不带给它们，改了马上生效，正在运行的会话也一样。说明里写明云服务的凭据也能用、想排除可以自己添加，以及这不是安全隔离，用完整路径仍能读到。路径按来由分组（`HostEnv.groups`）：「Agent 自己的配置」默认收起，组名后面写有几项，「你加的」展开，空的组不显示。每个路径一行，行尾的 × 从清单移除。Janus 自己的数据不能改，在清单下面用一句话说明有哪些位置（`janus`）。只列本机有的路径，用户自己加的即使本机还没有也列出；本机有没有由服务端当场看，每次打开这一页都重新读，不定时检查。「添加」打开系统的选择窗口，显示隐藏文件、可以多选，路径由服务端换算成用户目录下的路径，用户目录以外的被拒。每次增删都 `PUT` 整份清单，以服务端返回的为准。
- **试一条命令**：排查用的，默认收起，有结果时展开。同一条命令在本机和 Agent 的环境里各跑一次（`POST /api/host-env/try`），两份结果并排，各写成功或退出码，输出可以选择复制。
