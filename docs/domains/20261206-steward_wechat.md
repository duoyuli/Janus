# 管家接入微信

用户扫码把自己的微信 ClawBot 连到管家之后，在手机微信里说的话就是管家对话里的一条消息，由同一个 Agent 回答，再发回微信。代码在 [`janus-steward/src/wechat`](../../backend/crates/janus-steward/src/wechat)。为什么直接接协议，见[决策：管家怎样运行](../decisions/20261223-steward_agent.md#wechat)；边界见[安全边界：管家](../operations/20261206-security_steward.md#steward_wechat)。

<a id="wechat"></a>
## 谁能说话，能做什么

- **只听扫码的那个人**，别人和 Bot 自己的消息丢掉，不记内容（[`Steward::keep_wechat`](../../backend/crates/janus-steward/src/wechat/receive.rs)）。
- 能做的和应用里的对话一样，包括派草稿、替用户批准任务的请求。撤销、改设置、执行收拾方案要在应用里做。
- 连接前写明内容会经过微信的服务器，用户点了才开始。撤回管家的同意就断开，正在写的回答也停下。
- 文字、语音的转写和图片会读；文件和视频只回一句现在还看不了。
- **回答只回到提问的那一边**：应用里问的不发到微信。

<a id="wechat_protocol"></a>
## 协议

腾讯的 iLink Bot 接口，照官方插件 openclaw-weixin 的一个固定版本实现，版本和怪癖写在 [`ilink.rs`](../../backend/crates/janus-steward/src/wechat/ilink.rs)。升级协议时先和那个插件的新版本对照。

- **由 Janus 发起长轮询**，本机不为微信开监听。
- **只连腾讯的 HTTPS 地址**，不跟随重定向；iLink 返回的地址和图片的下载地址也要先通过这个检查（[`address_ok`](../../backend/crates/janus-steward/src/wechat/ilink.rs)）。
- 图片下载后按文件头检查，才存下、才发给模型。
- **Bot 的令牌只在凭据文件里**，图片的地址和密钥、手机上的确认数字只在内存里。它们都不进日志、错误和接口的返回值。

<a id="wechat_outbox"></a>
## 收和发

- **收消息不重不漏**：一批消息、它们等着回答的记录和读到的位置在一个事务里写下。发回答宁可重复也不漏：发到一半时 Janus 停了，重启后整份再发一次（[`Steward::resume_wechat`](../../backend/crates/janus-steward/src/wechat/brief.rs)）。
- **每次连接有自己的编号**，断开或重连之后，旧连接再收到什么都不写。
- **微信只收用户最后一句话之后 24 小时内的回复**，每条都要带用户某条消息的上下文令牌。过了时限的回答不再发，写明原因。
- **没人问也会发的**有六种：用户打开了的每日简报，任务的动静，跟进到期，[Janus 自身的问题](20261202-steward.md#health)，升级改变了已经同意过的内容，从微信交代的、定期写的草稿（[`brief.rs`](../../backend/crates/janus-steward/src/wechat/brief.rs)）。过了 24 小时就等用户下次说话，先发等着的再回答，简报只发最新一份；等超过一天的不发。发之前再看一次，已经处理过的请求、已经好了的问题不发。
- 发到哪一步记在发件箱里，回答和简报下面都能看到有没有发出去（[`WechatDelivery`](../../backend/crates/janus-steward/src/store/wechat.rs)）。
- 令牌失效时停一小时再试一次，还不行就停下，等用户重新连接。
