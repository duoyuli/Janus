# 运维文档索引

> 上级索引：[工程文档](../index.md)

## 范围

本分类记录怎样部署、运行、重启、排查和测试 Janus，以及它的安全边界。接口参数和环境变量的定义归入[接口](../interfaces/index.md)。

## 文档列表

- [部署方案](20261031-deployment.md)：目录规范（Janus home 的分类、新增文件放在哪里）、macOS 应用的安装与构建、前置条件、安装、以服务方式启动、日常操作、升级、备份与卸载，以及 `justfile` 中的命令。阅读时机：安装或升级 Janus，修改 `justfile` 或 launchd 配置，或新增要写盘的功能需要确定放在哪个目录。
- [CI 与发布](20261101-ci_release.md)：GitHub Actions 的测试工作流、编排器写定的 Rust 版本、Dependabot 的依赖更新、推送版本标签时构建并发布 DMG、稳定版和测试版（RC）两个发布渠道、发布步骤、版本号、签名，以及所有任务都只排在上面的本机运行器。阅读时机：修改 `.github/workflows/`、`.github/dependabot.yml`、`backend/rust-toolchain.toml`、`frontend/macos/scripts/package.sh`，或用户让你发布新版本、发测试版（RC）、把测试版转正（照「发布步骤」一节做，没说渠道时先问用户发稳定版还是测试版）。
- [运行手册](20261031-runbook.md)：第一次运行、重启与恢复、按现象排查、数据清理。阅读时机：日常使用中重启服务，或排查 Agent 检查失败、运行组件安装失败、Run 卡住、界面不更新。
- [测试](20261031-testing.md)：怎样运行测试、按改动大小选的验证和端到端验证（`just e2e`）、脚本化 ACP Agent、流程测试的夹具和编写测试的约定。阅读时机：运行或编写测试，完成一个需求准备合并，修改 `backend/testdata/fake_acp.py`，或测试随机失败。
- [端到端测试](20261206-e2e_tests.md)：产品端到端测试怎样构建、运行和出报告，Artifact 页面测试、数据升级测试、重拍界面截图（`just screenshots`）和重录演示视频（`just video`）。阅读时机：修改 `frontend/macos/e2e/product.py`、`backend/e2e/`，改了存储的数据，或重拍截图、重录演示视频。
- [端到端测试的虚拟机](20261223-e2e_vm.md)：有页面操作的测试在哪里跑、怎样准备和更新虚拟机、它的一生、大小和同时跑几样，以及出问题时怎么查。阅读时机：第一次在一台 Mac 上跑端到端测试，修改 `backend/e2e/vm*.py`，更新 Tart、镜像、Node.js 或 Chrome 的版本，或测试报告虚拟机启动不了、连接断了。
- [端到端测试的场景](20261213-e2e_scenarios.md)：产品端到端测试每个场景覆盖什么、怎样编写场景，以及场景的预算与等待。阅读时机：新增或修改 `frontend/macos/e2e/scenarios/` 的场景，找某个行为由哪个场景覆盖，或场景超出预算。
- [编排器的测试分布](20261206-test_layout.md)：编排器的单元测试与流程测试各在哪里、测什么，按领域分组。阅读时机：找编排器某类行为的测试在哪里，或在 `backend/src/` 里新增一组测试。
- [macOS 应用的测试](20261217-macos_tests.md)：应用的 Swift 测试、查看界面用的快照命令（`JANUS_SNAPSHOT_DIR`），以及测试时不打扰人的做法。阅读时机：写应用测试，修改应用的快照命令或 `QuietWindows`。
- [安全边界](20261031-security.md)：安全边界的入口。Agent 运行环境隔离、本机环境、复制本机配置的范围、凭据保存、工作目录访问、值班和项目记忆、资源库、数字员工文件、数据升级、macOS 权限引导和适用范围。阅读时机：修改 `spec_for`、`sandbox_env`、配置复制或凭据保存，修改系统权限申请与检查，修改资源库的拉取和 MCP 运行，或评估 Janus 能否用于某个项目。
- [安全边界：运行组件与外部来源](20261213-security_sources.md)：运行组件的安装和自动升级，Pi、OpenCode、Antigravity、Grok 的启动方式，Codex 操作电脑的程序，测试用的 npm 包和虚拟机、应用更新、本机运行器和模型价格的来源。阅读时机：新增下载来源或执行第三方代码，修改运行组件的下载、签名校验或启动器，修改 `backend/e2e/browser/` 的 npm 依赖、测试用的虚拟机和它里面的工具、应用更新的来源和签名、工作流的本机运行器或 `backend/crates/janus-agents/src/usage/prices.rs`。
- [安全边界：网络](20261206-security_network.md)：监听地址和看板令牌、别的设备能打开什么、请求的鉴权和本机令牌、Artifact 页面，以及客户端经 HTTP 读 Run 的文件。阅读时机：改变监听地址、新增监听或读文件的接口，修改 `backend/crates/janus-access/` 的鉴权或本机令牌。
- [安全边界：管家](20261206-security_steward.md)：管家读哪些信息、发给哪里、能改什么、sidecar 的安装，以及接入微信、把事交给团队或对话、连接外部账号和读本机应用的边界。阅读时机：修改管家的信息源、连接器、微信、派活或 sidecar 的安装，或评估管家扩大的信任边界。
