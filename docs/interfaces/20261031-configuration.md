# 配置与命令行

本文写 Janus 自己的配置项从哪来、传给 Agent 的环境变量怎样拼，以及 `janus` 命令能做什么。Janus home 里放了什么见[数据模型与存储](../architecture/20261031-data_model.md#locations)。

<a id="settings"></a>
## 配置项

每一项先读环境变量，没有就读 Janus home 下 `config.toml` 的同名键，再没有就用默认值。全部配置项、默认值和范围都在 [`Settings`](../../backend/crates/janus-base/src/config.rs)。

- 配置只在启动时读一次，之后传给各部分；别处不再读 `JANUS_` 开头的变量。改了要重启服务。
- 用户不需要碰这些。安装版的界面和提示里不出现环境变量，要让用户改的做成应用里的设置。
- **`JANUS_ADDR` 只用回环地址。** 看板的 MCP 地址只靠令牌认人，不看请求从哪来，绑到别的地址就暴露在网络上，见[网络边界](../operations/20261206-security_network.md#network_exposure)。
- 有几项只给测试用：把外部服务换成替身（`JANUS_WECHAT_URL`、`JANUS_TELEGRAM_URL` 等），或缩短等待（[`Timers`](../../backend/crates/janus-base/src/config.rs)），场景不用实时等几分钟。产品代码不依赖它们被设置。

<a id="agent_env"></a>
## 传给 Agent 的变量

Agent 的环境完全由 [`Sessions::spec_for`](../../backend/crates/janus-session/src/launch.rs) 拼出，每次打开会话时重新读，不继承 Janus 自己的。后面的压过前面的：

1. 沙箱：隔离的 `HOME`、XDG 目录和临时目录，加上从本机带来的少数几个变量（[`sandbox_vars`](../../backend/crates/janus-agents/src/sandbox.rs)）。
2. 这种 Agent 的默认值（`Profile::default_env`），用户可以改或去掉。
3. 用户在 Agent 上填的变量，和从本机复制来的。
4. Janus 控制的：配置目录、凭据、固定的开关和运行组件要的变量。

目录和 `JANUS_` 开头的变量，用户填了也不算数，会被忽略（[`is_sandbox_var`](../../backend/crates/janus-agents/src/sandbox.rs)）。不然一行设置就能让 Agent 用回用户自己的配置和登录，隔离就没有了。

<a id="cli"></a>
## `janus` 命令

用户把应用里「让 Agent 来配置」的一句话贴给自己终端里的 Agent（Claude Code、Codex），由它运行 `janus` 命令来配置 Janus。命令和规矩写在 `janus guide` 打印的说明里（[`cli/guide.zh.md`](../../backend/crates/janus-assets/cli/guide.zh.md)），实现在 [`cli/mod.rs`](../../backend/src/cli/mod.rs)。

- **它只是又一个客户端。** 带本机令牌请求正在运行的服务，原样打印回答，自己不读写配置文件；服务没开就报错，不离线修改。规则和文字都在服务端，和应用用同一份。
- **只能配三样**：Agent、数字员工用哪个 Agent、管家的模型。新建数字员工、项目、管家的信息源，以及一切删除都留在应用里；管家的隐私同意只能由用户自己点。
- **凭据不写在参数里。** 参数会留在 shell 历史里，本机别的程序也看得到，所以只从标准输入或环境变量读；输出里只有凭据的名字。
- **只改给出的项。** 其余的沿用现在的值，换了登录方式或 Agent 时，不再适用的旧值清掉。
- **命令不装进 `PATH`。** 那句话里带着正在运行的服务程序的完整路径（[`by_agent`](../../backend/crates/janus-setup/src/view/status.rs)），安装版和源码运行的版本不会指错。
- `janus status` 一次给全现状、每项能选什么和还差什么（[`status`](../../backend/crates/janus-setup/src/view/status.rs)），Agent 不用自己推断。
