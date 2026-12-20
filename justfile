# Janus 的构建、部署和服务管理。`just` 列出全部命令，说明见 docs/operations/20261031-deployment.md。
# Janus 保存的一切都在 JANUS_HOME（默认 ~/.janus），仓库只放代码。

set shell := ["bash", "-euo", "pipefail", "-c"]

janus_home := env("JANUS_HOME", home_directory() / ".janus")
bin := janus_home / "bin" / "janus"
label := "local.janus"
plist := home_directory() / "Library" / "LaunchAgents" / label + ".plist"

# 列出全部命令
default:
    @just --list --unsorted

# Claude Code 开发：启动 cc-hub 会话，只负责澄清需求、派后台会话去做、跟进和汇报
cc-hub:
    claude -n cc-hub --dangerously-skip-permissions --append-system-prompt-file .claude/main-sessions/cc-hub.md

# Claude Code 开发：启动 cc-fix 会话，用 /loop 定期扫描 GitHub issue：判断、回复，把复现、修复和发版派给后台会话，验收后回复
cc-fix:
    claude -n cc-fix --dangerously-skip-permissions --append-system-prompt-file .claude/main-sessions/cc-fix.md "/loop 扫描 GitHub issue 并跟进"

# 开发：从源码启动 Janus 服务（配合 just mac 查看界面）；先构建全部，代码模式的 janus-code-mode 要在 janus 旁边
dev:
    cd backend && cargo build && cargo run --bin janus

# @project-doc docs/operations/20261031-testing.md#test_lock
# 运行后端测试（参数交给 cargo test）：改代码的中途用 --changed 只跑改到的包，或 -p <包> 只跑指定的包；提交前跑不带它们的完整运行，它在这台 Mac 上同一时间只跑一份，别的在排队
test *args:
    python3 -I backend/e2e/cargo_test.py {{args}}

# @project-doc docs/operations/20261031-testing.md#disk_writes
# 量一条命令连同它启动的所有进程写了多少磁盘，在当前目录运行它（--json FILE 把结果追加进文件，--label NAME 起名）；--top 列出开机以来各程序写了多少
[no-cd]
[positional-arguments]
diskio *args:
    @python3 -I "{{justfile_directory()}}/backend/e2e/diskio.py" "$@"

# @project-doc docs/operations/20261031-testing.md#e2e
# 参数交给产品端到端测试：--packaged 测打包的 Janus.app（发布前），--real 加跑真实 Agent（发布前、改了 ACP 或适配器时）
# --jobs N 是同时跑几样（默认 4，也可以设 JANUS_E2E_JOBS 或写进仓库根目录的 .env），各步和场景都按它限制，并以低优先级运行
# 端到端验证，大改动做完后和发布前运行（合并前检查第 12 条）：先把 Web 版、服务和应用各构建一次，再跑静态检查和后端测试、应用测试、产品端到端测试、数据升级测试、Web 端到端测试五步，都跑完再汇总
e2e *args:
    python3 -I backend/e2e/all.py {{args}}

# 产品端到端测试：真实的服务和应用，替身 Agent 跑完每条用户旅程（--only <场景>、--list、--no-app、--keep、--jobs N）
e2e-product *args:
    python3 -I frontend/macos/e2e/product.py {{args}}

# 数据升级的端到端测试：从最近 3 个发布版本写入数据，再用当前版本升级并逐项核对（可加 --from <标签>）
e2e-upgrade *args:
    python3 -I backend/e2e/upgrade.py {{args}}

# @project-doc docs/operations/20261206-e2e_tests.md#screenshots
# 重拍 docs/assets/screenshots 里的界面截图：演示数据，中英文、浅色和深色各一套（--lang en|zh、--out <目录>、--keep）；需要 ImageMagick
screenshots *args:
    python3 -I frontend/macos/e2e/screenshots.py {{args}}

# @project-doc docs/operations/20261206-e2e_tests.md#demo_video
# 重录 docs/assets/demo 里 README 的演示视频（GIF）：同一套演示数据走完一个任务，中英文、浅色和深色各一个（--lang en|zh、--out <目录>、--keep）；需要 ImageMagick
video *args:
    python3 -I frontend/macos/e2e/video.py {{args}}

# @project-doc docs/operations/20261206-e2e_tests.md#tour
# 重录应用里「观看演示」回放的录像（frontend/macos/Sources/JanusState/Tour）：同一套演示数据，脚本化的 Agent 干活，不连模型（--lang en|zh、--out <目录>、--keep）
tour *args:
    python3 -I frontend/macos/e2e/tour.py {{args}}

# 加了迁移后，更新 backend/testdata/data_shape.json（数据结构快照）和 backend/testdata/schema.sql（测试数据库的模板）
data-shape:
    cd backend && cargo run -q --bin janus -- migrate --shape > testdata/data_shape.json
    cd backend && cargo run -q --bin janus -- migrate --schema > testdata/schema.sql

# 按 backend/rustfmt.toml 格式化 Rust 代码
fmt:
    cd backend && cargo fmt

# 与 CI 相同的格式和 Clippy 检查，提交前运行
lint:
    cd backend && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings

# @project-doc docs/operations/20261031-deployment.md#macos_app
# 从源码运行 macOS 原生应用（连接已在运行的 Janus，否则启动 JANUS_HOME/bin/janus）
mac:
    cd frontend/macos && swift run Janus

# @project-doc docs/architecture/20261126-web.md#build
# 构建 Web 版到 frontend/web/dist：按 package-lock.json 安装依赖（不执行安装脚本），类型检查后打包；之后构建的 Janus 服务把它嵌进去
web:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v npm >/dev/null || { echo "找不到 npm：Web 版的构建需要 Node.js 22.19 以上"; exit 1; }
    cd frontend/web && npm ci --ignore-scripts --no-audit --no-fund && npm run build

# Web 版的开发服务器：改了代码就刷新，/api 转给 JANUS_ADDR（默认 127.0.0.1:7878）上的 Janus 服务
web-dev:
    cd frontend/web && npm run dev

# Web 版的类型检查和单元测试（不需要服务和浏览器）
test-web:
    cd frontend/web && { [ -d node_modules ] || npm ci --ignore-scripts --no-audit --no-fund; } && npm run check && npm test

# Web 版的端到端测试：在嵌着 Web 版的真实服务上，用本机的 Chrome 按桌面和手机宽度核对每个页面（--keep 留下临时目录）
e2e-web *args:
    python3 -I frontend/web/e2e/web.py {{args}}

# macOS 应用的测试（Swift Testing）；参数交给 swift test（--skip-build 用已经构建好的测试，just e2e 这样调）
# 只装了命令行工具、没有 Xcode 时，Swift Testing 的宏插件要显式加载：参数由 swift-test-flags.sh 给出，CI 也用它
test-mac *args:
    cd frontend/macos && swift test {{args}} $(scripts/swift-test-flags.sh)

# 构建 dist/Janus.app（原生界面 + 内置服务和 Node.js，不打 DMG）
app:
    frontend/macos/scripts/package.sh --no-dmg

# 构建 dist/Janus.app 和 dist/Janus-<版本>.dmg（Apple 芯片，内置 Janus 服务和 Node.js）；正式发布由 CI 构建
dmg:
    frontend/macos/scripts/package.sh

# @project-doc docs/operations/20261031-deployment.md#install
# 构建 release 二进制并安装到 JANUS_HOME/bin：服务 janus 和代码模式的 janus-code-mode（升级 Janus 也用它，之后 just restart）
install:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v cargo >/dev/null || { echo "找不到 cargo：先安装 Rust（https://rustup.rs）"; exit 1; }
    # The service embeds the web client: built first.
    just web
    (cd backend && cargo build --release --locked)
    mkdir -p "{{janus_home}}/bin"
    # The code mode's helper first: a service that starts finds it beside itself.
    install -m 755 backend/target/release/janus-code-mode "{{bin}}-code-mode.new"
    mv -f "{{bin}}-code-mode.new" "{{bin}}-code-mode"
    install -m 755 backend/target/release/janus "{{bin}}.new"
    mv -f "{{bin}}.new" "{{bin}}"
    echo "已安装 $("{{bin}}" --version) → {{bin}}"
    command -v node >/dev/null || echo "提醒：PATH 里没有 node，ACP 适配器需要 Node 22.19 以上"
    if launchctl print "gui/$(id -u)/{{label}}" >/dev/null 2>&1; then echo "服务还在跑旧版本：执行 just restart"; else echo "下一步：just start 以服务方式启动，或 just run 在前台运行"; fi

# 以 launchd 服务启动：登录时自动启动，异常退出后自动重启（macOS）
start: _macos
    #!/usr/bin/env bash
    set -euo pipefail
    [ -x "{{bin}}" ] || { echo "还没有安装：先执行 just install"; exit 1; }
    just _write-plist "{{plist}}"
    launchctl bootout "gui/$(id -u)/{{label}}" 2>/dev/null || true
    launchctl bootstrap "gui/$(id -u)" "{{plist}}"
    echo "已启动：http://$(just _addr)"

# 停止服务并取消登录自启
stop: _macos
    #!/usr/bin/env bash
    if launchctl print "gui/$(id -u)/{{label}}" >/dev/null 2>&1; then launchctl bootout "gui/$(id -u)/{{label}}"; echo "已停止"; else echo "服务没有在运行"; fi

# 重启服务（just install 升级二进制之后执行）
restart: _macos
    launchctl kickstart -k "gui/$(id -u)/{{label}}" && echo "已重启"

# 服务状态，以及 HTTP 服务是否响应
status:
    #!/usr/bin/env bash
    if launchctl print "gui/$(id -u)/{{label}}" >/dev/null 2>&1; then
      launchctl print "gui/$(id -u)/{{label}}" | sed -n 's/^[[:space:]]*\(state\|pid\|last exit code\) = /  \1: /p'
    else
      echo "服务没有注册"
    fi
    addr="$(just _addr)"
    # The API answers this Mac's programs that carry the local token (docs/operations/20261206-security_network.md#local_token).
    token="$(cat "{{janus_home}}/data/secrets/local-token" 2>/dev/null)"
    if curl -fsS -o /dev/null -H "Authorization: Bearer $token" "http://$addr/api/meta"; then echo "http://$addr 正常响应"; else echo "http://$addr 没有响应"; fi

# 持续查看 Janus 日志
logs:
    mkdir -p "{{janus_home}}/logs" && touch "{{janus_home}}/logs/janus.log"
    tail -n 50 -f "{{janus_home}}/logs/janus.log"

# 在前台运行已安装的二进制
run:
    #!/usr/bin/env bash
    [ -x "{{bin}}" ] || { echo "还没有安装：先执行 just install"; exit 1; }
    exec "{{bin}}"

# 停止服务并删除二进制；数据仍保留在 JANUS_HOME
uninstall:
    #!/usr/bin/env bash
    if [ "$(uname)" = "Darwin" ]; then launchctl bootout "gui/$(id -u)/{{label}}" 2>/dev/null || true; rm -f "{{plist}}"; fi
    rm -f "{{bin}}" "{{bin}}-code-mode"
    echo "已删除服务和 {{bin}}、{{bin}}-code-mode。数据仍在 {{janus_home}}，要彻底删除请自己删掉这个目录。"

# 打印 launchd 服务配置（不安装）
plist:
    @just _write-plist /dev/stdout

# @project-doc docs/operations/20261031-deployment.md#run_as_service
# launchd 启动的进程 PATH 很短，找不到 node、codex、claude、git、npm，
# 所以服务沿用执行 just start 时终端的 PATH。
_write-plist target:
    #!/usr/bin/env bash
    set -euo pipefail
    xml() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$1"; }
    [ "{{target}}" = /dev/stdout ] || mkdir -p "$(dirname "{{target}}")"
    mkdir -p "{{janus_home}}/logs"
    cat >"{{target}}" <<EOF
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
    <plist version="1.0">
    <dict>
      <key>Label</key><string>{{label}}</string>
      <key>ProgramArguments</key><array><string>$(xml "{{bin}}")</string></array>
      <key>EnvironmentVariables</key>
      <dict>
        <key>PATH</key><string>$(xml "$PATH")</string>
        <key>JANUS_HOME</key><string>$(xml "{{janus_home}}")</string>
      </dict>
      <key>RunAtLoad</key><true/>
      <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
      <key>ThrottleInterval</key><integer>10</integer>
      <key>StandardOutPath</key><string>$(xml "{{janus_home}}/logs/janus.out.log")</string>
      <key>StandardErrorPath</key><string>$(xml "{{janus_home}}/logs/janus.out.log")</string>
    </dict>
    </plist>
    EOF

# 监听地址：JANUS_ADDR，否则 config.toml 的 addr，否则默认值
_addr:
    #!/usr/bin/env bash
    file="$(sed -n 's/^addr *= *"\(.*\)"/\1/p' "{{janus_home}}/config.toml" 2>/dev/null | head -1)"
    echo "${JANUS_ADDR:-${file:-127.0.0.1:7878}}"

_macos:
    @[ "$(uname)" = "Darwin" ] || { echo "服务命令使用 launchd（macOS）；其他系统用 just run 配合自己的进程管理器，见 docs/operations/20261031-deployment.md"; exit 1; }
