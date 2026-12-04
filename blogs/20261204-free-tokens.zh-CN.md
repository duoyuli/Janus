# 用免费额度跑起 Janus：Claude Code、Pi 和个人助理的配置

<img src="../docs/assets/icon.png" width="96" alt="Janus 应用图标">

种子用户可以免费使用我们提供的 DeepSeek 4.1 Flash 模型额度，总量 100 亿 token。没有自己的模型接口也能把 Janus 的三种用法都跑起来：Claude Code 和 Pi 用于对话和团队，个人助理用于简报和待办。

本文说明怎样拿到 Key，以及怎样把它填进 Claude Code、Pi 和个人助理。每一步都附有真实应用的截图，截图中的 Key 已替换成 `xxxx`。

还没装 Janus 的，先看[招募种子用户](20261204-seed-users.zh-CN.md)的「怎么加入」一节。

---

## 一、拿到 Key

| 项 | 值 |
| --- | --- |
| 接口地址 | `https://magpie.liduoyu.site` |
| API Key | 私聊作者获取，形如 `sk-magpie-key-…` |
| 模型 | `auto/deepseek-v4.1-flash`（DeepSeek V4.1 Flash，上下文 1M，支持工具调用和图片输入） |

这个地址同时兼容 Anthropic Messages、OpenAI Chat Completions 和 OpenAI Responses 三种格式。不同的地方填法略有不同，主要是地址末尾带不带 `/v1`：

| 用在哪 | 选什么 | 地址 | 模型 |
| --- | --- | --- | --- |
| Claude Code | 自定义 API（环境变量） | `https://magpie.liduoyu.site`，**不带** `/v1` | `auto/deepseek-v4.1-flash` |
| Pi | 自定义 API，接口格式选 OpenAI Chat Completions | `https://magpie.liduoyu.site/v1` | 留空，自动读取 |
| 个人助理 | 接口类型选 OpenAI Chat Completions | `https://magpie.liduoyu.site/v1` | `auto/deepseek-v4.1-flash` |

拿到 Key 后，可以先在终端确认它可用：

```sh
curl https://magpie.liduoyu.site/v1/models -H "Authorization: Bearer <你的 Key>"
```

返回的列表中有 `auto/deepseek-v4.1-flash`，就说明 Key 有效。

> Key 只在你的 Mac 上保存：Janus 把它存进本机 `~/.janus` 下的凭据文件，不写进设置。你发给 Agent 和助理的内容会经过这个地址发给模型。

---

## 二、配置 Claude Code

1. 打开「设置 › 数字员工」，点 Agent 一栏右上角的「添加 Agent」。
2. 左侧选「Claude」，「认证」选「自定义 API」。
3. 在「环境变量」框里粘贴下面这段，把 `<你的 Key>` 换成你拿到的 Key：

   ```sh
   export ANTHROPIC_BASE_URL=https://magpie.liduoyu.site
   export ANTHROPIC_AUTH_TOKEN=<你的 Key>
   export ANTHROPIC_DEFAULT_HAIKU_MODEL=auto/deepseek-v4.1-flash
   export ANTHROPIC_DEFAULT_SONNET_MODEL=auto/deepseek-v4.1-flash
   export ANTHROPIC_DEFAULT_OPUS_MODEL=auto/deepseek-v4.1-flash
   export ANTHROPIC_DEFAULT_FABLE_MODEL=auto/deepseek-v4.1-flash
   export ANTHROPIC_MODEL=auto/deepseek-v4.1-flash
   export CLAUDE_CODE_SUBAGENT_MODEL=auto/deepseek-v4.1-flash
   export CLAUDE_CODE_AUTO_COMPACT_WINDOW=786432
   export CLAUDE_CODE_EFFORT_LEVEL=max
   ```

   这几行把 Claude Code 的每一档模型（包括子 Agent 用的）都指向 DeepSeek 4.1 Flash。`export` 可写可不写，保存后编辑器里按变量名排列。也可以点「填入模板」，再把地址、令牌和模型名改成上面的值。
4. 点「创建」。

![Claude Code 的编辑器：认证选「自定义 API」，环境变量里填好地址、令牌和模型](assets/free-tokens-claude.png)

只在 Janus 里用这个额度，不影响你本机的 Claude Code：Janus 给每个 Agent 一个独立的配置目录，不改你的 `~/.claude`。

---

## 三、配置 Pi

1. 在「设置 › 数字员工」点「添加 Agent」，左侧选「Pi」，「认证」选「自定义 API」。
2. 按下面填写：
   - 接口格式：`OpenAI Chat Completions`
   - Base URL：`https://magpie.liduoyu.site/v1`
   - API Key：你拿到的 Key
   - 默认模型：留空
3. 点「创建」。

![Pi 的编辑器：接口格式选 OpenAI Chat Completions，Base URL 带 /v1，默认模型留空](assets/free-tokens-pi.png)

Pi 每次启动时从这个地址读取模型列表，默认模型留空就用列表里的第一个，也就是 DeepSeek V4.1 Flash。Pi 不能担任负责人，只做协作者和对话。

---

## 四、确认 Agent 可用

保存后，Janus 自动做一次配置检查：第一次可能要先安装这个 Agent 的运行组件，需要等一会儿；然后打开一个会话，让模型回一句话。检查通过后，卡片右侧显示「可用」。

![设置里的 Agent 列表：Claude Code 和 Pi 都是自定义 API，状态「可用」](assets/free-tokens-agents.png)

检查没通过时，卡片上会写明哪一步失败。常见原因：

- Key 抄错或多了空格。
- Claude Code 的地址多写了 `/v1`：Claude Code 会自己在地址后面加 `/v1/messages`。

改好后点卡片上的「重新检查」。

### 开一个对话试试

点侧栏「对话」旁的「+」（或按 ⌥⌘N），点标题上的名字，选 Claude Code 或 Pi，发一句话。

Claude Code 的输入框下方能看到当前模型是 `auto/deepseek-v4.1-flash`：

![和 Claude Code 对话：它回答当前模型是 auto/deepseek-v4.1-flash，输入框下方显示同一个模型](assets/free-tokens-claude-chat.png)

Pi 的推理强度可以在输入框下方选 low、high 或 max：

![和 Pi 对话：它写出一个判断闰年的 Python 函数](assets/free-tokens-pi-chat.png)

### 给数字员工用

想让团队用上这份额度，在同一页的「数字员工」里，给每名数字员工选 Claude Code 或 Pi 作为 Agent。负责人只能选 Claude Code（或 Codex），协作者两种都可以。

---

## 五、配置个人助理

助理不使用上面的 Agent，有自己的模型设置。

1. 在侧栏「助理」下点开它（默认名字是 Janus），进入第 1 步「选模型」。
2. 按下面填写，点「保存」：
   - 接口类型：`OpenAI Chat Completions (/chat/completions)`
   - 接口地址：`https://magpie.liduoyu.site/v1`
   - 模型：`auto/deepseek-v4.1-flash`
   - 密钥：你拿到的 Key
3. 第 2 步「同意读取」：读完隐私说明，点「我知道了，同意」。
4. 第 3 步「加信息源」：选一两个文件夹、Agent 会话或应用通知。

设置好以后，可以点助理页右上角的齿轮，在「助理设置 › 模型与隐私」里点「试连」，看模型能不能回话、用了多久：

![助理设置：模型一栏填好接口地址和模型，「试连」显示模型回了「好的」，用时 3.4 秒](assets/free-tokens-assistant.png)

然后就可以直接和它说话。页面顶部会显示它用的模型：

![和助理对话：页面顶部显示模型 auto/deepseek-v4.1-flash，它用三条说明自己能做什么](assets/free-tokens-assistant-chat.png)

---

## Codex 暂时用不上这份额度

Codex 的「自定义 API」目前只能填 Base URL 和 API Key，没有填模型名的地方。Codex 会用它自带的 OpenAI 模型名发请求，这个地址不认识这些模型名，所以会报错。这一点修好之前，请用 Claude Code 当负责人，用 Claude Code 或 Pi 当协作者。

---

遇到卡住、看不懂、不顺手的地方，在应用里点左下角的反馈按钮，或者直接告诉作者。截个图、说一句就够。
