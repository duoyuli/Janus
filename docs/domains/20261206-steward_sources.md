# 管家的信息源

本文记录管家从哪里收集条目：信息源插件（文件夹、Agent 会话、系统通知）、通知怎样存成证据、连接器（GitHub、Gmail、Notion、用户自己的远程 MCP 和本机的日历、提醒事项、备忘录），以及「管家认得的你」。条目和证据存在哪些表见[管家的存储](20261206-steward_storage.md)，通知送达后怎样判断要不要告诉用户见[管家的主动判断与简报](20261206-steward_judging.md)。

## 导航

- [信息源](#sources)：新增或修改一种信息源时阅读。
- [系统通知](#notifications)：修改读通知数据库的方式、应用的分档时阅读。
- [通知的证据](#evidence)：修改通知怎样往后读、存成证据、保留多久时阅读。
- [连接器](#connectors)：修改连接 GitHub、Gmail、Notion 或用户自己的远程 MCP、登录、收什么、回答时查什么时阅读。
- [日历、提醒事项和备忘录](#apple_apps)：修改本机 Apple 应用的连接器时阅读。
- [管家认得的你](#privacy)：修改「管家认得的你」时阅读。

<a id="sources"></a>
## 信息源

每种信息源是一个插件（`sources.rs`），把读到的东西变成条目；收集时按 `source` 和 `key` 写进 `steward_items`，有变化才写。系统通知每分钟收一次（macOS 只留很少的通知，很快就清掉；读的是本机的数据库，不外发），文件夹和会话每 15 分钟一次；写简报和整理之前、用户在管家上下文页的信息源点「现在看一遍」时全部收一次。只收开着的信息源，一个接一个；同一个信息源同一时间只有一次收集（`collecting` 的锁），定时的和「现在看一遍」撞上时后来的等前一个。每个的结果（时间和错误）记在内存里给视图；有新条目或某个信息源的错误变了才告诉应用，每分钟的收集没收到东西时不通知。

| 种类 | 读什么 | 怎样增量 |
| --- | --- | --- |
| `folder` | 目录下每个文件（跳过 `.` 开头的和 `node_modules`，按名字的顺序，最多 5 层、3000 个）：相对路径、大小、修改时间，文本文件（按扩展名，256 KB 以内）再加开头 1500 个字 | 修改时间没变的文件不重读；目录里没有了的文件删掉它的条目，只在这次读完了整个目录时：超过上限没读到的不算没有了 |
| `sessions` | 先是 Janus 自己的会话（`janus`：对话 `chats`、团队 `teams`，`JanusRecords`），从 Janus 的记录里读（`Db::person_words`），不读 Agent 的会话记录（那里是 Janus 写给 Agent 的提示和说明）：每种最新的 300 个 Run 各一个条目，团队的写目标和用户之后发的消息，对话写用户发的消息，加上工作区的名字（没有时是目录）；不收用户撤回的消息，也不收以 `/` 开头的（团队的 `/goal` 是 Janus 对目标的包装）。然后是每个目录最新的 300 个记录文件：Claude Code 是 `projects/<项目>/<会话>.jsonl`（不读 `subagents/`），Codex 是 `sessions/<年>/<月>/<日>/rollout-*.jsonl`，Pi 是 `sessions/<项目>/<时间>_<会话>.jsonl`（位置和深度见 `Runtime::session_records`）。只取用户自己说的话：Claude 的 `user` 行里的文字（跳过 `isMeta`、工具结果、以 `<` 开头的系统包装），Codex 的 `event_msg` 里的 `user_message`，Pi 的 `message` 行里 `role` 为 `user` 的文字（同样跳过以 `<` 开头的）；加上项目路径（Claude 的 `cwd`，Codex 的 `session_meta`，Pi 第一行 `session` 的 `cwd`）。见 [ADR：管家也读 Pi 的会话记录](../decisions/20261202-steward_reads_pi_sessions.md) | Janus 的会话每次都读，整条比较，有变化才写；记录文件的修改时间没变就不重读 |
| `notifications` | 见[系统通知](#notifications) | 从上次读到的地方往后读，另外重扫最近 30 分钟，见[通知的证据](#evidence) |
| `connector` | 用户连接的账号，见[连接器](#connectors) | 第一次收最近 7 天，之后从最新的条目往前 30 分钟起 |

新建会话信息源时默认读 Janus 的对话和团队，以及用户家目录下的 `~/.claude/projects`、`~/.codex/sessions` 和 `~/.pi/agent/sessions` 里存在的那几个；用户再加目录时（另一个账号或 profile，`CLAUDE_CONFIG_DIR`、`CODEX_HOME`、`PI_CODING_AGENT_DIR` 指向的目录）只选目录，不用说是哪个 Agent 的，服务端认（`records_dir`）：目录要存在；按每种 Agent 看它可能存记录的位置（`Runtime::records_from`：目录里的 `projects` 或 `sessions`，Pi 还有 `agent/sessions`，或者选的就是这个目录），再看里面的样子（`Runtime::fits`）：Codex 按年份分目录，Claude Code 和 Pi 一个项目一个目录；只有文件的（Claude Code 自己的 `sessions`）不算，空目录哪个 Agent 都可能。有记录的优先于空目录；还认不出唯一一个时看路径里有没有 `.claude`、`.codex`、`.pi`，再认不出就拒绝，说要选哪几种 Agent 的目录。所以 `~/.claude`、`~/.codex`、`~/.pi`、profile 自己的目录和存记录的目录都能直接选。已经存下的目录带着 `of`，只在这一种 Agent 里找。重复的只留一个；不再读的目录或 Janus 会话，从它收进来的条目一起删。新建通知信息源时 `path` 是通知中心的数据库，`apps` 为空。删除信息源时它的条目一起删；通知信息源的证据只留版本的骨架，见[通知的证据](#evidence)。

信息源页和「添加」菜单按同样的四组排（`sources::parts`，`Part`）：「这台 Mac」是文件夹和会话，「Apple 应用」是系统通知、日历、提醒事项和备忘录，「账号」是 GitHub、Gmail、Notion 这几个预设，「服务」是用户自己加的 MCP 服务器。分组、哪一项置灰、提示什么都由服务端算好，应用照着画。会话、系统通知和每个 Apple 应用只能有一个：两个会把同一样东西读两遍，服务端拒绝再建（`SourceKind::only_one`，日历这几个在 `connect_begin` 和 `connect_finish` 里拦）。菜单里加过的系统通知和 Apple 应用置灰；会话不置灰，改成往已有的那个上加另一个账号的目录。

<a id="notifications"></a>
## 系统通知

通知中心把通知存在 `~/Library/Group Containers/group.com.apple.usernoted/db2/db`（SQLite），只有拥有完整磁盘访问的进程能打开。Janus 用只读方式打开它（`notifications.rs`）：

- `record` 表每行一条通知：`rec_id`、`app_id`、`uuid`（通知自己的 id）、`data`（二进制属性列表）、`delivered_date`（从 2001 年起的秒数）；`app` 表给出 `app_id` 对应的 bundle id（`identifier`）。
- `data` 由 `bplist.rs` 读出，标题、副标题和正文在 `req` 的 `titl`、`subt`、`body`，线程在 `thre`（只有部分应用有：实测只有「信息」和 Codex 带，微信不带）。读不出的单条通知跳过。
- 每个应用一档（`Tier`，存在信息源的 `apps` 里，带入档的时刻 `since`）：`off` 不读，`collect` 只收集（进简报和回答时的搜索，不会被主动判断），`judge` 主动判断（安静时段来的先留着，结束后列进摘要），见[主动判断](20261206-steward_judging.md#judging)。安静时段不分应用，主动判断的应用一律先留着。没列出的应用就是 `off`，所以 `apps` 只存别的档。一个应用都没选时不打开数据库。卡片上读 `GET /api/steward/sources/{id}/apps`，列出有通知的应用和条数，每个选一档；档位表上方写明打开主动判断时发哪些字段、发给哪个接口和模型。
- 只能有一个通知信息源（服务端拒绝第二个）：两个会读同一批通知，同一件事告诉两次。
- Janus 自己的通知（bundle id `io.github.duoyuli.janus`，`notifications::JANUS_APP`）不读，也不出现在应用列表里：否则管家告诉用户的事会作为新通知回到管家。
- 「信息」「通讯录」「照片」的通知也不读（`notifications::RED_LINES`，见 [ADR：管家不读通讯录、短信和照片](../decisions/20261206-steward_red_lines.md)）：不出现在应用列表里，查询里不取内容；给它们选 `collect` 或 `judge` 时服务端拒绝；以前存下的档，读、判断和视图都跳过（`Source::tiers`），改别的应用的档时去掉。
- 没选的应用、Janus 的和红线以内的行只取行号和送达时间（游标和缺口要用），它们的 `uuid` 和内容在查询里就不取出来。送达时间不是有限数字的行排不进顺序，跳过。
- 文件不存在（没有完整磁盘访问时连目录都列不出来）、打不开或没有这两张表时，信息源上显示原因，引导用户去「设置 › 权限」。

<a id="evidence"></a>
## 通知的证据

系统通知每分钟收一次（`notices.rs`）。macOS 保留的通知很少、随时清理，同一条通知还可能被应用原地改写，所以读到的每条通知先存成不可变的证据，再更新它的条目：

- **游标**：第一次读（还没有游标）时从这个信息源最新的条目和最近 30 分钟里较早的那个往后读，一条都没有就从头读。数据版本 42 收的条目以行号为键：数据版本 62 升级时只读地打开通知中心的数据库，同一行还在、送达时间和应用都对上的，条目改用现在的键、保留原来的 id，之后再读到这一行不会多出一份；对不上的（行没了、打不开数据库、新键已有条目）留着，30 天后照常删掉。读取和写入的代码只认现在的键。之后按「送达时间、行号」的顺序分页读（一页 500 行，一次最多 20 页，剩下的下一分钟接着读），游标存这一对值（`steward_notice_cursors`，跨重启）。游标是排序的下界，不是某一行：它指向的那行被 macOS 清掉了照样往后读。同一时刻送达的多行按行号分开，不漏不重。一页的证据、条目和游标在同一个事务里写，中途停下的下次从原游标重读，按版本去重，不会多出东西。
- **有界重扫**：每次另外重读最近 30 分钟送达、游标之前的行，捕捉应用原地改写的通知（新的版本）。更早的改写不再看。
- **数据库换了**：文件的 inode 和上次不同，说明 macOS 新建了数据库，它的送达时间可能比旧库读到的还早。这时从最近 30 分钟重建下界，只读这一段，并记一处 `replaced` 缺口；缺口和新的下界在读第一页之前一起写下，读到一半停了也不丢。打开前后 inode 变了（正在被换）时这一分钟不读。
- **缺口**：比读到过的最大行号大、却没读到的行号，记成一处 `rows` 缺口，和这一页的证据、游标在同一个事务里写；重扫读到的行也算读到过。它只是观察到的行号间隔，不说明 macOS 删了哪几条，也不折算成漏了几条通知；行号和送达顺序跨页不一致时，前一页记下的间隔可能在后面一页读到。
- **证据的版本**：一个版本是一条通知（`record`：通知的 `uuid`，`record_by` 为 `uuid`；没有 `uuid` 时是 `<数据库文件的 inode>:<行号>@<送达时间>`，`record_by` 为 `row`，换了库的同一行号不会被当成同一条，也不按标题归并）加它的文字摘要（`digest`：标题、副标题、正文的空白合成一个空格后的 SHA-256）。文字没变不出新版本，改了就是新版本，旧的留着。证据存应用、截短的标题（200 字）和副标题、正文（1500 字）、线程（`thre`，在信息源和应用的范围内）和送达时间。条目照旧一条通知一个，键是 `uuid:<record>` 或 `row:<record>`（两种永远不会撞上），存最新的文字，简报和搜索读它。
- **保留**：送达满 30 天的通知，证据的文字清空（版本的键、时间、应用留着，再读到也认得出不是新的），条目删掉。读到时已经满 30 天的只存骨架、不进条目；已存的每分钟清一次，不管信息源开没开、同没同意，有条目删掉时告诉应用。
- **删除**：删除信息源在一个事务里删掉它的设置和条目、清空证据的文字（只留骨架）、删掉游标和缺口；「删除管家的全部数据」在一个事务里删掉设置、信息源和三张表的整行。采集写库（证据、条目、游标、缺口、日志）时在同一个事务里核对信息源还在，排着队的采集轮到时重读信息源和同意，改信息源只改还在的那一行，所以删除返回之后不会再有东西写回来，也不留它的采集状态。正在跑的那一次采集按开始时的档位读完，改档从下一次起生效。

<a id="connectors"></a>
## 连接器

连接器是用户连接的一个账号或本机的应用（`connectors.rs`），种类为 `connector` 的信息源：GitHub、Notion 和用户自己加的是远程 MCP 服务器，Gmail 是 IMAP 服务器，日历、提醒事项和备忘录是本机的应用（见[日历、提醒事项和备忘录](#apple_apps)）。为什么这样连、取舍见 [ADR：走远程 MCP](../decisions/20261206-steward_connectors.md) 和 [ADR：GitHub 和 Gmail 怎样登录](../decisions/20261206-connector_sign_in.md)，凭据和回调的限制见[安全边界](../operations/20261206-security_steward.md#steward_connectors)。账号有四种（`Preset`）：

| 预设 | 服务器 | 登录 | 怎样用 |
| --- | --- | --- | --- |
| `github` | `https://api.githubcopilot.com/mcp/`，请求带 `X-MCP-Readonly: true` 和只读的工具集 | OAuth，用 Janus 自己的 OAuth 应用，只请求 `notifications`；服务器没给授权服务器时用 GitHub 的 | 每 5 分钟收一次通知 |
| `gmail` | `imaps://imap.gmail.com:993`（`mail.rs`） | 邮箱和应用专用密码（`password`） | 每 5 分钟收一次收件箱和已发送，没有可查的工具 |
| `notion` | `https://mcp.notion.com/mcp` | OAuth，Janus 向它注册自己的客户端（DCR） | 每 15 分钟收一次最近的页 |
| `custom` | 用户给的地址：HTTPS，或本机回环地址上的 HTTP；或者一段 MCP 配置（只认 http/sse，有 header 时用令牌登录） | 没有、令牌，或服务器说明了授权服务器时的 OAuth | 首期只在回答时查，不收 |

`connector` 存在信息源上（`Connector`）：预设、地址、传输（`http`，自己加的连不上时退到 `sse`；Gmail 是 `imap`，本机的应用是 `apple`）、登录方式（`none`、`token`、`oauth`、`password`，本机的应用是 `system`）和令牌用的 header、用法（`collect` 收或 `lookup` 只查）、打开的工具（`tools`）、上次见到的全部工具（`known`）和其中标了只读的（`readOnly`）、账号（Gmail 用它登录）、从账号认出的用户（`me`）、读什么（`reads`，`Read`）、只收发件人和标题（`titlesOnly`）、和别的连接器重复时两边都收（`both`）、登录的时刻。测试把 GitHub 和 Notion 的地址换成 `JANUS_CONNECTORS_URL` 下的 `/<预设>`，把 Gmail 的换成 `JANUS_MAIL_URL`（回环地址上可以是明文的 `imap://`）。

**连接**在内存里走一遍（`flow.rs`，30 分钟没完成就丢掉）：`POST /api/steward/connect` 开始，能连就先连；交令牌、或邮箱和应用专用密码（`PUT`，密码去掉 Google 显示时的空格）后再连，Gmail 的「连」是登录一次 IMAP 再退出；OAuth 的由应用打开 `login` 返回的地址，浏览器回到回环监听上的 `/oauth/steward/callback`，带着 Janus 给出的 `state`（10 分钟内有效，只用一次）和 PKCE 换令牌，再连。GitHub 的客户端是 Janus 自己的（`oauth::client`），别的 OAuth 服务器向它动态注册（DCR）。连上后列出工具（只有 `annotations.readOnlyHint` 为 `true` 的能打开，别的连名字一起说明不能用）、认出账号（GitHub 的 `get_me`、Notion 的 `notion-get-self`、Gmail 填的邮箱）。`preview` 按选的设置跑一遍配方，说最近 7 天收进几条、跳过几条和原因、举三条；`finish` 存下信息源和登录，预设的立刻在后台收第一遍。同一个信息源重新登录、改设置也走这一遍，带着它的 `source`。

一次连接所处的阶段是一个枚举（`flow::Stage`），每个阶段只带自己的数据，只经 `enter` 切换：要登录（`Needed`，带上一次没成的原因）、macOS 没允许（`Denied`）、等浏览器回来（`Browser`，带 OAuth 管理器、给出的 `state` 和时刻，`state` 只在这个阶段登记）、连上了（`Reached`，带服务器列出的工具、它对自己的说明和连上时用的 OAuth 管理器）。视图的 `signed` 由阶段得出：前两个是 `needed`，`Browser` 是 `waiting`，`Reached` 是 `done`。`preview` 和 `finish` 只认 `Reached`：浏览器里登录成功、但随后连不上服务器的，回到 `Needed` 并写明原因，再登录一次、连上了才能存，不会存下没有工具、账号和已知工具列表的连接器。

**收**（`recipes.rs`）：只调用预设自己的只读工具，按 `Read` 窄读，没收的写明原因（`Why`）：

- GitHub：`list_notifications`（含已读，最多 4 页），按通知的 `reason` 分到「提到我」「请我审」「指派给我」「我参与的」，`subscribed` 是「只是关注」，默认不收；机器人的依赖更新和成功的 CI 默认跳过。
- Gmail（`mail.rs`）：只读地打开「所有邮件」（`\All`，`EXAMINE`），用 `X-GM-RAW` 按「主要」和四个分类各查一次 `in:inbox category:<分类> after:`，再查 `in:sent after:`，每封邮件记在先找到它的那一类；取最新的 300 封的信头（`BODY.PEEK[HEADER]`），按 `References` 的第一项（没有时用 `In-Reply-To`、再没有用它自己的 `Message-ID`）归成会话，一个会话一条，键是这个编号，发件人和时间取最新一封，类别取最新一封不是已发送的。默认只收「主要」和已发送；连着 GitHub 或 Notion 时它们的通知邮件算重复（`duplicate`，先于分类判断），卡片上可以改成两边都收。新的或变了的会话读最新一封的正文（`BODY.PEEK[]` 的前 200 KB，每次最多 50 封），跳过的会话不读正文。原文链接是 Gmail 网页里按 `rfc822msgid` 搜这一封。
- Notion：`notion-list-recent-pages`（默认）和收藏的页，每页用 `notion-fetch` 读，已有的只重读最近的 10 页；空页和模板默认跳过。

没有跳过原因的写成条目（正文前 1500 字，`link` 是原处的地址），其余的只把标题、「谁、在哪」和原因写进 `steward_skipped`，和条目在同一个事务里写（`App::keep_found`），只给用户看、不发给模型，留 7 天。收集每分钟看一次（`work::CONNECTOR_SOURCES`），到了预设的间隔才收；「现在看一遍」、写简报和整理前到了一分钟就收。一个连接器同一时间只收一次（`busy`）。出错时按 `Fault` 分：401、令牌刷新失败和 IMAP 拒绝登录是要重新登录（`login`），403 是受限（`limited`），其他是连不上（`down`），卡片照此写状态；收过的条目留着。卡片上「以后收这类」（`POST /api/steward/sources/{id}/allow`）把那个原因对应的种类打开或取消跳过，从下一次收集起生效。

**查**（`lookup.rs`）：回答用户时，有连接器打开了工具就多两个工具：`source_tools` 列出各连接器打开的只读工具和参数，`use_source_tool` 调用其中一个。调用前再核对一次：信息源开着、工具是用户打开的、连接时标了只读；不满足的拒绝，提示词怎么说都一样。每次调用算一次查（`LOOKUPS_MAX`），返回的内容截到 8000 字，算外部的文字（`outside`），所以这次回答交给团队的只能是草稿；回答记下查了哪些连接器各几次（`looked`），对话里显示在回答下面。

**登出和移除**：`POST /api/steward/sources/{id}/signout` 删掉登录文件和内存里的访问令牌，卡片显示要重新登录，条目留着。删除信息源时一并删掉条目、跳过的记录和登录文件。登录文件删不掉时请求失败（`steward::remove_kept`），可以再做一次；服务那边的授权要用户自己撤销，卡片写明在哪里撤销。

<a id="apple_apps"></a>
## 日历、提醒事项和备忘录

本机的日历、提醒事项和备忘录是三个连接器预设（`calendar`、`reminders`、`notes`，`Preset::on_this_mac`），在「添加」菜单里和系统通知放在「Apple 应用」一组，各只能有一个。只走 macOS 的授权，不读应用的数据库或文件，为什么这样做见 [ADR：管家读本机的日历、提醒事项和备忘录](../decisions/20261206-steward_apple_apps.md)，安全上的限制见[安全边界](../operations/20261206-security_steward.md#steward_apple_apps)。

**谁去读**：服务运行 `janus-apple`（`apple.rs`；Swift 写的命令行程序，`frontend/macos/Sources/JanusApple`，打包在 `Janus.app/Contents/MacOS/`），它在标准输出回一个 JSON 对象，退出码 3 是 macOS 没有允许（`apple::Denied`，算要重新登录的 `Fault::Login`）。日历和提醒事项用 EventKit 的完全访问，备忘录用 Apple Events：先在后台打开「备忘录」应用（不切到前台），用 `AEDeterminePermissionToAutomateTarget` 问能不能发，再用 Scripting Bridge 一次取全部备忘录的编号、标题、修改时间和是否加密，只给最新改过的几条取文件夹和纯文本。程序的位置是 `JANUS_APPLE_HELPER`，空时是服务旁边的 `janus-apple`；源码运行的服务旁边没有它，要另设。

**允许**：连接的第二步是「允许访问」（`Step::Allow`）。用户点按钮，应用带 `{"allow": true}` 再连一次（`connect_allow`），服务运行 `janus-apple <预设> allow`：macOS 第一次弹框问用户，之后直接回答。允许了表单写「macOS 已允许」；被拒绝时 macOS 不再弹框，表单说去「系统设置 › 隐私与安全性」的哪一栏打开，给出打开系统设置的按钮（`allow.settings`）和「再检查一次」。重新打开已有的信息源时直接再问一次。不存登录文件；卡片没有「退出登录」，收回授权写在系统设置里。之后收集时 macOS 不再允许，卡片说「需要允许」（`signInAgain` 是「重新允许」），收进的条目留着。

**收**：日历和提醒事项每 5 分钟，备忘录每 15 分钟（每次要打开「备忘录」）。

| 预设 | 读什么 | 条目 |
| --- | --- | --- |
| `calendar` | 过去一天到之后两周的日程，重复的日程每次发生各一条；默认跳过拒绝了的邀请（`skip_declined`）、订阅的日历、生日和节假日（`skip_subscribed`） | 键是日程编号加开始时刻；正文写日期、星期、起止时刻、日历名、地点、参加人数和组织者、备注；时间取日程的修改时间 |
| `reminders` | 没完成的（`todo`），加上最近 7 天完成的（`done`） | 键是提醒的编号；正文写清单、截止时间或完成时间、优先级、备注 |
| `notes` | 上次收集以来改过的（第一次往前 7 天），最新的 50 条，预览 20 条；加了密码的和「最近删除」里的不读；默认跳过空的（`skip_blank`） | 键是备忘录的编号；正文是去掉开头标题的纯文本 |

正文都截到 1500 字。日历的参加人只取人数和日程里写的组织者名字，不去通讯录里查；管家不读通讯录、短信和照片。

<a id="privacy"></a>
## 管家认得的你

Janus 不按内容拦下信息源找到的东西：验证码、银行和账单、含证件号或银行卡号的内容，只要在信息源收的范围里，就和别的条目一样收进来（[ADR：管家去掉「永远不读」](../decisions/20261207-steward_no_never_read.md)）。只有连接器按自己的规则跳过（见[连接器](#connectors)），不读的应用见[系统通知](#notifications)。

「管家认得的你」（设置的 `me`）是用户加的名字和地址，加上各连接器认出的账号（`steward_me`），给系统提示认出谁是用户、谁在提到用户。用户加的在「设置 › 管家 › 隐私」里改（`PUT /api/steward/privacy`）。
