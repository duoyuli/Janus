# ADR：代码模式的脚本由单独的程序 `janus-code-mode` 运行

- 状态：已采纳（accepted），记录于 2026-12-19。取代 [ADR：MCP 路由的代码模式](20261126-run_code.md)第 1 条中「运行它的是 Janus 自己的程序，以隐藏子命令 `janus code-mode-helper` 再启动一次」，以及后果中的集成测试 `backend/tests/code_mode.rs`；那份 ADR 的其余各条仍然有效。
- 相关文档：[安全边界：资源库](../operations/20261031-security.md#library)、[资源库：MCP 路由](../domains/20261116-resource_library.md#mcp_router_code)、[模块与启动顺序：包](../architecture/20261116-modules.md#packages)、[部署方案：macOS 应用](../operations/20261031-deployment.md#macos_app)。

## 背景

`run_code` 的脚本原来由 Janus 服务自己的程序以隐藏子命令 `janus code-mode-helper` 再启动一次来运行。这有两个问题：

- **测试多编一遍服务**：要测真实的辅助进程，`janus` 包就要有集成测试 `tests/code_mode.rs`，而 Cargo 为集成测试把整个服务再编一遍。改一行服务代码后 `cargo test --no-run` 写 1478 MiB，其中约 570 MiB 是这一遍（后端拆成 workspace 的第 1 步）。
- **跑不受信任的脚本的进程里有整个服务**：模型写的脚本在 QuickJS 里跑，辅助进程却是完整的 Janus，带着数据库、HTTP、Agent 驱动和凭据的读取代码。它们在辅助进程里不会被调用，但如果 QuickJS 被突破，进程里能用的代码就是整个服务。

## 决策

1. **单独的可执行文件**：代码模式拆成 workspace 里的包 `janus-code-mode`（`backend/crates/janus-code-mode/`），它的库是服务一侧（`run`：启动辅助进程、按 JSON 行转发工具调用、限制并发和时间；带代码的 Skill；结果的格式），它的程序 `janus-code-mode` 是辅助进程：只有 QuickJS 和这套协议，不依赖 `janus`。协议、限制、清空环境变量和其余做法不变。
2. **放在服务旁边**：服务从自己程序所在的目录找 `janus-code-mode`（`current_exe` 同目录），和 `janus-apple` 一样。安装包里是 `Janus.app/Contents/MacOS/janus-code-mode`，`just install` 装到 `~/.janus/bin/janus-code-mode`，从源码运行时是 Cargo 的 `target/<profile>/`（在 `backend/` 里的 `cargo build` 构建所有包）。找不到时 `run_code` 返回工具错误，说明要重新安装。没有配置项指向别的程序。
3. **测试和生产是同一个程序**：`janus-code-mode` 包的集成测试启动 Cargo 构建的这个程序；`janus` 里端到端跑脚本的测试用同一个（`janus_code_mode::testkit::helper`，在测试程序上面的目录里找）。`janus` 包不再有集成测试，`cargo test` 不再为测试另编服务。
4. **不留旧入口**：`janus code-mode-helper` 子命令删除，`janus` 的命令行不再在解析参数前识别它。

## 取舍

- **不算扩大信任边界**（合并前检查第 5 条）：没有新的下载来源、网络监听、第三方脚本或用户目录的读写，凭据的存放也不变；运行的还是 Janus 自己构建、和服务同一个签名的代码，只是换了一个更小的进程。辅助进程能碰到的东西比原来少：它的程序里没有服务的代码。
- **安装包多一个程序**：要和 `janus-server` 一样签名（同一张证书，`codesign --verify --deep --strict` 一起校验），Release 检查它是 arm64。应用内更新的部件包含整个 `Contents/MacOS`，不需要另做。
- **和服务版本不一致的风险**：两个程序总是一起构建、一起安装（安装包、`just install`、`cargo build`），协议在同一个包里定义，不做版本协商。只替换其中一个（例如只 `cargo build -p janus`）时协议可能对不上，脚本失败为工具错误，不影响服务。

## 后果

- `backend/src/library/mcp/code_mode/` 和 `src/assets/code_mode/prelude.js` 移到 `backend/crates/janus-code-mode/src/`；`backend/tests/code_mode.rs` 移到 `backend/crates/janus-code-mode/tests/helper.rs`。
- `frontend/macos/scripts/package.sh` 把它复制进 `Contents/MacOS/` 并签名；`release.yml` 检查它的架构；`just install`、`just uninstall` 安装和删除 `~/.janus/bin/janus-code-mode`；`just dev` 先构建全部包再运行 `janus`。
- 安全边界、部署方案、资源库、模块和测试的文档改为新的程序。
