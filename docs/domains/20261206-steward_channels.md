# 管家的聊天渠道

用户把自己的机器人连到管家之后，在手机的聊天应用里说的话就是管家对话里的一条消息，由同一个 Agent 回答，再发回那个应用。现在能连的是微信。代码在 [`janus-steward/src/channels`](../../backend/crates/janus-steward/src/channels)，为什么这样做见[决策：管家的聊天渠道](../decisions/20270101-steward_channels.md)，边界见[安全边界：管家](../operations/20261206-security_steward.md#steward_channels)。

各渠道共用的部分只写一份：绑定、只听本人、收发不重不漏、发件箱、分段、重试和断线。一个渠道只写自己的协议（[`Channel`](../../backend/crates/janus-steward/src/channels/mod.rs)）、能做什么（[`Traits`](../../backend/crates/janus-steward/src/channels/mod.rs)）和界面上的话（[`Words`](../../backend/crates/janus-steward/src/channels/mod.rs)），放在自己的目录里。共用的部分按 `Traits` 里的声明做，不看是哪个渠道。加一个渠道：加一个 `ChannelKind`，写它的目录，在 `ChannelKind::traits` 和 `ChannelKind::open` 各加一行。

<a id="channels"></a>
## 谁能说话，能做什么

- **只听绑定的那个人**，别人和机器人自己的消息丢掉，不记内容（[`Steward::keep_received`](../../backend/crates/janus-steward/src/channels/receive.rs)）。
- 能做的和应用里的对话一样，包括派草稿、替用户批准任务的请求。撤销、改设置、执行收拾方案要在应用里做。
- 连接前写明内容会经过谁的服务器，用户点了才开始。撤回管家的同意就断开，正在写的回答也停下。
- 文字和图片会读；看不了的只回一句现在还看不了。
- **回答只回到提问的那一边**：应用里问的不发到聊天应用，在一个渠道里问的不发到另一个，也不和另一个渠道的问题并成一次回答。

<a id="channels_outbox"></a>
## 收和发

- **收消息不重不漏**：一批消息、它们等着回答的记录和读到的位置在一个事务里写下。发回答宁可重复也不漏：发到一半时 Janus 停了，重启后整份再发一次（[`Steward::resume_channel`](../../backend/crates/janus-steward/src/channels/send.rs)）。
- **每次连接有自己的编号**，断开或重连之后，旧连接再收到什么都不写。
- **没人问也会发的只发到一个渠道**：用户选的那个，没选过时是最先连上的（[`Steward::push_to`](../../backend/crates/janus-steward/src/channels/mod.rs)）。选中的断开了，还没发的换到仍连着的；一个都没有就不发，界面写明。
- 这样的有六种：用户打开了的每日简报，任务的动静，跟进到期，[Janus 自身的问题](20261202-steward.md#health)，升级改变了已经同意过的内容，从聊天应用里交代的、定期写的草稿（[`send.rs`](../../backend/crates/janus-steward/src/channels/send.rs)）。发之前再看一次，已经处理过的请求、已经好了的问题不发；等超过一天的不发。
- **有的渠道只在用户最后一句话之后的一段时间内收消息**（`Traits::window`）。过了时限的回答不再发，写明原因；主动发的等用户下次说话，先发等着的再回答，简报只发最新一份。
- 发到哪一步记在发件箱里，回答和简报下面都能看到有没有发出去（[`Delivery`](../../backend/crates/janus-steward/src/store/channels.rs)）。
- 连不上、或渠道要求等一会儿时，在原来的位置等，恢复后接着发，顺序不变。没有时限的渠道等到这条消息满一天。
- 令牌失效时，渠道说过一阵可能恢复的停一小时再试一次（`Traits::lapse_retry`），还不行就停下，等用户重新连接。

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
- **只连腾讯的 HTTPS 地址**，不跟随重定向；iLink 返回的地址和图片的下载地址也要先通过这个检查（[`address_ok`](../../backend/crates/janus-steward/src/channels/wechat/ilink.rs)）。
- 图片下载后按文件头检查，才存下、才发给模型。语音读的是微信给的转写。
- **Bot 的令牌只在凭据文件里**，图片的地址和密钥、手机上的确认数字只在内存里。它们都不进日志、错误和接口的返回值。
- 微信只收用户最后一句话之后 24 小时内的回复，每条都要带用户某条消息的上下文令牌。
