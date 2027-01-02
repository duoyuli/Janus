# 管家的聊天渠道

用户把自己的机器人连到管家之后，在手机的聊天应用里说的话就是管家对话里的一条消息，由同一个 Agent 回答，再发回那个应用。现在能连的是[微信](#wechat)、[飞书（Lark）](#feishu)和 [Telegram](#telegram)。代码在 [`janus-steward/src/channels`](../../backend/crates/janus-steward/src/channels)，为什么这样做见[决策：管家的聊天渠道](../decisions/20270101-steward_channels.md)，边界见[安全边界：管家](../operations/20261206-security_steward.md#steward_channels)。

各渠道共用的部分只写一份：绑定、只听本人、收发不重不漏、发件箱、分段、重试和断线。一个渠道只写自己的协议（[`Channel`](../../backend/crates/janus-steward/src/channels/mod.rs)）、能做什么（[`Traits`](../../backend/crates/janus-steward/src/channels/mod.rs)）和界面上的话（[`Words`](../../backend/crates/janus-steward/src/channels/mod.rs)），放在自己的目录里。共用的部分按 `Traits` 里的声明做，不看是哪个渠道。加一个渠道：加一个 `ChannelKind`，写它的目录，在 `ChannelKind::traits` 和 `ChannelKind::open` 各加一行。

「设置 › 管家 › 聊天渠道」里一个渠道一个标签。各处列出渠道时都按 [`ChannelKind`](../../backend/crates/janus-steward/src/store/channels.rs) 里写的顺序。打开时停在正在连接的那个，没有就停在要处理的，再没有就停在连着的（[`view.rs`](../../backend/crates/janus-steward/src/channels/view.rs) 的 `first`）；打开之后留在用户看着的那个，别的渠道出了事也不跳走，只在标签上加橙色圆点。

<a id="channels"></a>
## 谁能说话，能做什么

- **只听绑定的那个人**，别人和机器人自己的消息丢掉，不记内容（[`Steward::keep_received`](../../backend/crates/janus-steward/src/channels/receive.rs)）。
- 能做的和应用里的对话一样，包括派草稿、替用户批准任务的请求。撤销、改设置、执行收拾方案要在应用里做。
- 连接前写明内容会经过谁的服务器，用户点了才开始。撤回管家的同意就断开，正在写的回答也停下。
- 文字、图片和[文件](#files)会读；看不了的只回一句现在还看不了。
- **回答只回到提问的那一边**：应用里问的不发到聊天应用，在一个渠道里问的不发到另一个，也不和另一个渠道的问题并成一次回答。

<a id="channels_outbox"></a>
## 收和发

- **收消息不重不漏**：一批消息、它们等着回答的记录和读到的位置在一个事务里写下。发回答宁可重复也不漏：发到一半时 Janus 停了，重启后整份再发一次；还没答的按[同一套规则](20261202-steward.md#context)接着答（[`Steward::resume_channel`](../../backend/crates/janus-steward/src/channels/send.rs)）。
- **每次连接有自己的编号**，断开或重连之后，旧连接再收到什么都不写。
- **没人问也会发的只发到一个渠道**：用户选的那个，没选过时是最先连上的（[`Steward::push_to`](../../backend/crates/janus-steward/src/channels/mod.rs)）。选中的断开了，还没发的换到仍连着的；一个都没有就不发，界面写明。
- 这样的有六种：用户打开了的每日简报，任务的动静，跟进到期，[Janus 自身的问题](20261202-steward.md#health)，升级改变了已经同意过的内容，从聊天应用里交代的、定期写的草稿（[`send.rs`](../../backend/crates/janus-steward/src/channels/send.rs)）。发之前再看一次，已经处理过的请求、已经好了的问题不发；等超过一天的不发。
- **有的渠道只在用户最后一句话之后的一段时间内收消息**（`Traits::window`）。过了时限的回答不再发，写明原因；主动发的等用户下次说话，先发等着的再回答，简报只发最新一份。
- 发到哪一步记在发件箱里，回答和简报下面都能看到有没有发出去（[`Delivery`](../../backend/crates/janus-steward/src/store/channels.rs)）。
- 连不上、或渠道要求等一会儿时，在原来的位置等，恢复后接着发，顺序不变。收发文件要很久，不挡按钮和等着发的，后面的消息照旧按顺序等（[`Steward::answer_channel`](../../backend/crates/janus-steward/src/channels/receive.rs)）。没有时限的渠道等到这条消息满一天。
- 令牌失效时，渠道说过一阵可能恢复的停一小时再试一次（`Traits::lapse_retry`），还不行就停下，等用户重新连接。

<a id="files"></a>
## 文件

为什么这样做见[决策](../decisions/20270101-steward_channels.md#files)。收在 [`channels/files.rs`](../../backend/crates/janus-steward/src/channels/files.rs)，发的判断在 [`agent/send_file.rs`](../../backend/crates/janus-steward/src/agent/send_file.rs)，上传在 [`channels/give.rs`](../../backend/crates/janus-steward/src/channels/give.rs)。

用户发来的：

- **用户发来的文件按编号存**在管家的数据里，一条消息一个文件夹；发送者给的名字只用来显示，不成为路径。清空对话、删除管家数据时一起删。
- **下载完整才算收到**：下载时放在临时名字下，断线、断开渠道或 Janus 停了，半个文件都不留。没收下的写明原因：应用里、管家的提示里，只发了文件时也在聊天里说。
- 一条消息最多收 10 个，单个的上限是各渠道自己的（`Traits::take_max`），下载太慢的放弃。重启后不再取没下载完的：下载地址只在内存里。
- **名字和内容都是资料**，给管家时标明不是用户的要求，内容每行加引用标记。
- **文字在单独的程序里取**（[`reading`](../../backend/crates/janus-file-text/src/lib.rs)）：读这些格式的库很大，文件又是别人给的。程序只拿到打开的文件，不知道它在哪；时间和内存到了上限就结束。有一处坏了或没读完时，给读出来的部分并说明不是全部；没看完的不说成「没有文字」。压缩包只列名字，不解开。开头随消息给管家，后面的用 `read_item` 按编号接着读。
- **跟着活一起交出去**：`dispatch` 和 `send` 的 `files` 只收编号，不收路径。Janus 复制一份放进那个任务或对话自己的附件里，清空管家的对话不影响它。还没派出的草稿没有自己的副本：清空之后照样能派，只是不附那些文件，草稿上写明，也告诉做事的人（[`handed.rs`](../../backend/crates/janus-steward/src/projects/handed.rs)）。

管家发给用户的：

- **谁能让它发**由代码定：这一轮还没答完的消息里有用户从聊天应用发来的话，不只是文件或图片，也没有转发来的；之后又在应用里说了别的不影响。用户自己写的、转发来的和 Janus 注明的分开存（[`Message`](../../backend/crates/janus-steward/src/store/mod.rs)），不从正文里认。发到哪个应用、发给谁从那条消息取，工具没有这样的参数。
- **能不能发看打开的文件**，按系统给出的真实路径判断，写法和链接绕不过去；发的是从同一个打开的文件复制出来的快照，发完、不再发时都删。
- **排在回答后面发**，和回答同一次连接，一条回答最多 10 个。断线照回答的规则再试，重启后接着发；断开、换连接、清空对话、撤回同意之后不再发，正在传的立刻停。Telegram 没有防重复的编号，应答丢了时可能收到两份。
- **每个文件到哪一步一行一个**（`steward_sent_files`），应用里显示在那条回答下面。没发出去的在聊天里说一声，也告诉管家，它排好时还不知道结果。
- 飞书的机器人缺发文件的权限时，聊天里和渠道页上给出开通的页面，下一个文件发成功就消失。

<a id="buttons"></a>
## 按钮

有按钮的渠道（`Traits::buttons`）里，有选项的提问、审批和写了草稿的回答，最后一段下面带按钮（[`buttons.rs`](../../backend/crates/janus-steward/src/channels/buttons.rs)）。打字回答照样能用。

- **点了才做，做一次**：点的人是本人、按钮是这次连接发的、那条消息的按钮还有效、点的是那条消息里的事，四样都对才执行，走的是应用里点同一个按钮的路。再点一次只说已经处理过了。
- **处理完就换成结果**：不管是在渠道里点的、在应用里点的还是打字回答的，按钮都去掉，写上结果。Janus 没在运行时处理的，启动后补上。
- 断开或重连之后，以前的按钮全部失效。

<a id="wechat"></a>
## 微信

用户扫码连上自己的微信 ClawBot。用的是腾讯的 iLink Bot 接口，照官方插件 openclaw-weixin 的一个固定版本实现，版本和怪癖写在 [`ilink.rs`](../../backend/crates/janus-steward/src/channels/wechat/ilink.rs)。升级协议时先和那个插件的新版本对照。

- **由 Janus 发起长轮询**，本机不为微信开监听。
- **只连腾讯的 HTTPS 地址**，不跟随重定向；iLink 返回的地址、图片和文件的下载地址也要先通过这个检查（[`address_ok`](../../backend/crates/janus-steward/src/channels/wechat/ilink.rs)）。
- 图片和文件边下载边解密。图片按文件头检查，才存下、才发给模型。语音读的是微信给的转写。
- **Bot 的令牌只在凭据文件里**，图片和文件的地址和密钥、手机上的确认数字只在内存里。它们都不进日志、错误和接口的返回值。
- 微信只收用户最后一句话之后 24 小时内的回复，每条都要带用户某条消息的上下文令牌。

<a id="telegram"></a>
## Telegram

用户在 @BotFather 那里建一个自己的机器人，把令牌粘贴到 Janus。用的是 Telegram 的 Bot API，要注意的地方参考了 OpenClaw，写在 [`api.rs`](../../backend/crates/janus-steward/src/channels/telegram/api.rs)。

- **绑定要过三关**：令牌有效，有人在私聊里带着一次性代码点了「开始」，用户在电脑上确认那是自己的账号。代码几分钟换一次，用过或过期的不算数。这期间谁在私聊里发来别的，回一句到电脑上的 Janus 里找二维码或链接：同一个人一次绑定只回一次，总人数有上限，回不出去不影响绑定（[`Telegram::show_the_way`](../../backend/crates/janus-steward/src/channels/telegram/mod.rs)）。群里的不回，连上之后别人发来的也不回。
- **令牌在每个请求的网址里**，所以错误和日志里都不写网址，写出去之前再擦一遍令牌。
- **不动用户设在 Telegram 的东西。** 机器人设了 webhook、或别的程序也在收它的消息时，只说明白，不替用户删。那个程序停了，Janus 自己接着收。
- 只连 `api.telegram.org`，走系统代理；连不上后重新读一次代理设置。
- 回答里的 Markdown 转成 Telegram 的 HTML（[`format.rs`](../../backend/crates/janus-steward/src/channels/telegram/format.rs)），Telegram 不收时原样发纯文本。
- **转发来的、借别的机器人发的不是用户自己说的**，只有图片或文件也算：前面标上「转发」，不能用来批准、回答或停下任务，也不直接开工，最多写成草稿。飞书和微信不说明一条消息是不是转发的，认不出来。
- **先存下再要后面的**：用更大的编号去要，Telegram 就删掉前面的，所以一组图片没到齐时，从原来的位置重新要一遍。
- Telegram 没有防重复的发送编号：发出去了、回应却没收到时，同一段会再发一次。

自动测试都对着替身跑，没有连过真实的 Telegram。要在开发版里连真实的机器人：不设 `JANUS_TELEGRAM_URL`，用一个临时的 `JANUS_HOME` 启动，设置好管家，再到「设置 › 管家 › 聊天渠道」按界面上的步骤连。用专门建的机器人，试完在 @BotFather 那里删掉。

<a id="feishu"></a>
## 飞书和 Lark

用户在飞书或 Lark 上有一个自己的应用，由它的机器人和用户单聊。协议照官方 Node.js SDK 的一个固定版本实现，版本写在 [`api.rs`](../../backend/crates/janus-steward/src/channels/feishu/api.rs)，升级时先和 SDK 的新版本对照。

- **两种连法**（[`register.rs`](../../backend/crates/janus-steward/src/channels/feishu/register.rs)）：扫码由飞书创建应用，扫码的人就是本人；或者填自己建好的应用，再把应用上显示的 6 位数字发给机器人，发来的人就是本人。数字错 5 次就停下。
- **手填的应用要先连上，才能在开放平台保存「使用长连接」**，所以订阅和发布放在填完 App ID 之后做，Janus 连着等。
- **由 Janus 发起长连接**（[`socket.rs`](../../backend/crates/janus-steward/src/channels/feishu/socket.rs)），本机不开监听。间隔照飞书给的来；心跳没有回应就当断了，睡眠醒来立刻重连。走系统代理，连不上后重新读一次代理设置。
- **先存下再确认**：下一次从新的位置接着收，才告诉飞书这条收到了。没确认的飞书会再发，按消息的编号认出来，不重复回答。
- **坏数据不影响后面的**：读不懂的帧和事件跳过，帧的字段、分段的数量和总长都有上限（[`frame.rs`](../../backend/crates/janus-steward/src/channels/feishu/frame.rs)）。
- 带按钮的消息发成卡片，点击也从长连接来。飞书显示不了的卡片和 Markdown 改发纯文字，内容不丢（[`message.rs`](../../backend/crates/janus-steward/src/channels/feishu/message.rs)）。
- 应用停用、没发布或换过 App Secret 时，界面说明去开放平台看什么，停用的恢复后自己接着收；应用不在了，才算连接失效。停用后长连接可能还开着，所以消息发不出去时也去问一次。
- 回答的时候，用户那条消息上有一个「正在输入」的表情，答完去掉。
