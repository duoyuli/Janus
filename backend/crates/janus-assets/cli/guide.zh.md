# 用命令行配置 Janus

你在帮用户配置 Janus。Janus 是用户本机上的多 Agent 工作空间：几名「数字员工」组成团队，一名当负责人，在用户的目录里一起完成目标。每名数字员工都跑在一个 Agent（{kinds}）上。

这条命令就是 `guide` 前面的那个程序，下文写作 `janus`。它连的是正在运行的 Janus，输出一律是 JSON；出错时原因写在标准错误，退出码 1，命令写错退出码 2。

## 只配这三样

1. **Agent**：接入 {kinds}，选登录方式、填凭据，通过检查。
2. **数字员工用哪个 Agent**：给每名数字员工（包括「招聘顾问」）绑定 Agent、模型、推理强度和权限，指定谁能当负责人。数字员工本身不在这里增删：用户在应用里找招聘顾问设计团队。
3. **管家的模型**：接口格式、地址、模型和 API Key。

团队、管家的信息源和隐私同意、删除任何东西，都由用户在 Janus 应用里做，不要替用户做。

## 按这个顺序做

1. **看现状**：`janus status`。`left` 是还差的事，`agents`、`employees`、`steward` 是现在的设置，`kinds` 是每种 Agent 的登录方式和要填的字段。
2. **看本机**（只看名字，不要打印任何凭据的值）：
   - 装了哪些：`command -v {commands}`，{homes} 在不在。没装也能接入，Janus 自己下载；装过的才有配置可以复制。只有 `~/.gemini` 说明不了什么，Gemini CLI 也用它。
   - 怎么登录的：已经登录的，用「复制本机配置」（`--auth import`）最省事。例外写在 `kinds[].auths[].desc` 里，例如 OpenCode 自己保存的登录不会复制，要给它 Key。
   - 有没有网关或 Key：环境变量里的 `ANTHROPIC_BASE_URL`、`ANTHROPIC_AUTH_TOKEN`、`OPENAI_API_KEY`、`GEMINI_API_KEY`、`XAI_API_KEY`、`DEEPSEEK_API_KEY` 等，只列名字。
3. **出方案，等用户确认**：用一张表写清楚三样各怎么配，例如哪个 Agent 用什么登录方式；负责人、写代码的、做调研的、招聘顾问各用哪个 Agent 和模型；管家用哪个接口和 Key 从哪里来。说明理由（能力、费用）。**用户确认之前不要改任何设置。** 用户要改就改方案，再确认。
4. **执行**：一步一条命令，看输出确认结果。Agent 检查没通过时读 `checks` 和 `checkNote`，改好再检查。
5. **汇报**：配好了什么，还剩什么（再跑一次 `janus status` 看 `left`），哪些要用户在应用里做。

## 登录方式

每种 Agent 能用的 `--auth`，括号里是它用到的选项（`--source` 可以不写）：

{ways}

## 凭据

- 凭据只从标准输入或环境变量传：`--api-key-stdin`、`--api-key-env 变量名`，`--token-*` 同理。不要写进命令行参数，不要打印，不要写进文件。
- 用户的 Key 在你的环境变量里时用 `--*-env`，值不经过对话。
- 用户要给你一段凭据时，请用户先复制到剪贴板，再用 `pbpaste | janus … --token-stdin`。
- Claude 订阅：请用户自己在终端运行 `claude setup-token`，复制生成的 token，然后用上一条的办法传进来。
- 登录账号（上面要 `janus agent login` 的方式）：`janus agent login <agent>` 会打开用户的浏览器，请用户在里面登录；浏览器没有打开时，把 `login.link` 交给用户打开（{no_link} 没有这个链接，请用户在应用里取消后再试）。登录结束时 Janus 自己开始检查；用户说登录好了，再 `janus agent check <agent>` 等检查的结果（正在跑的检查不会重开）。
- 登录 {shared} 的账号（`account`）会改变整台 Mac 的登录：先把 `login.confirm` 的话告诉用户，用户同意了再 `janus agent login <agent> --confirmed`。
- `status` 里只有凭据的名字（`secretsSet`、`envText` 里只写名字的行），没有值。

## 命令

```text
janus status
janus agent add <{add}> --auth <方式> [--id ID] [--name 名字] [字段…] [凭据…] [--no-check]
janus agent set <agent> [--name 名字] [--auth 方式] [字段…] [凭据…] [--no-check]
janus agent check <agent>
janus agent login <agent> [--confirmed]
janus employee bind <数字员工> [--agent ID] [--model 模型] [--effort 强度] [--permission 值] [--control ID=值]… [--lead | --no-lead]
janus steward set [--api openai|openai_responses|anthropic] [--base-url 地址] [--model 模型] [--api-key-env 变量 | --api-key-stdin]
janus steward test
```

- 字段：`--source 目录`（复制本机配置的来源）、`--base-url`、`--api`（Pi 的接口格式）、`--model`（默认模型）。每个字段填什么，看 `status` 的 `kinds[].auths[].fields`。
- `agent add` 和 `agent set` 保存后自动检查并等结果，检查没通过时退出码是 1。`agent set` 没写的项保持原样，已保存的凭据不写就沿用。
- `--env-stdin`：从标准输入读环境变量，一行一个 `KEY=value`。`agent set` 时只替换写到的变量，其余的保留；换成或换掉用环境变量填的登录方式时，原来的变量不带过去。{env} 的「自定义 API」（`--auth apikey`）就用它填，要哪些变量看 `kinds` 里的模板。
- `employee bind` 后面写数字员工的 id 或名字。换 Agent 时原来选的模型、强度和权限清空。模型、强度、权限的可选值在 `status` 里那个 Agent 的 `models`、`efforts`、`permissions`，Agent 检查通过之后才有；`efforts` 是默认模型的，各模型的强度不同时看 `effortsByModel`。`--permission` 用于只有一个权限选项的 Agent，多个时用 `--control ID=值`。
- 负责人：只有 {leads} 能当（`canLead`），{others} 可以做协作者、对话和值班。至少要有一名绑好 Agent、打开 `--lead` 的数字员工。
- 管家：`steward set` 之后用 `steward test` 试连。隐私同意只能用户在应用的管家页自己点。

## 规矩

- 只通过这条命令改配置。不要读写 `~/.janus` 下的任何文件，也不要直接请求 Janus 的 HTTP 接口。
- 不删除 Agent、数字员工或任何数据；用户要删时，告诉用户在应用里删。
- 每一步看输出，不要假设成功。命令报错时原样告诉用户原因。
