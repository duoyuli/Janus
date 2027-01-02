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

# 开发：从源码启动 Janus 服务（配合 just mac 查看界面）；先构建全部，janus-code-mode 和 janus-file-text 要在 janus 旁边
dev:
    cd backend && cargo build && cargo run --bin janus

# 运行后端测试（参数交给 cargo test）：改代码的中途用 --changed 只跑改到的包和直接用到它们的包，或 -p <包> 只跑指定的包；不带它们是完整运行，推送后 CI 也会跑，在这台 Mac 上同一时间只跑一份，别的在排队
test *args:
    python3 -I backend/e2e/cargo_test.py {{args}}

# 量一条命令连同它启动的所有进程写了多少磁盘，在当前目录运行它（--json FILE 把结果追加进文件，--label NAME 起名）；--top 列出开机以来各程序写了多少
[no-cd]
[positional-arguments]
diskio *args:
    @python3 -I "{{justfile_directory()}}/backend/e2e/diskio.py" "$@"

# 开始时写明要跑哪些产品场景、为什么：主流程和高频的每次都跑，再加高风险的改动要的；--all 全跑，每周一次，大改动也用。其他参数交给产品端到端测试：--packaged 测打包的 Janus.app，--real 加跑用真实 Agent 和模型的场景，验收时两个都带，模型配置在 ~/.config/janus/e2e，只把用到的带进虚拟机
# --jobs N 是同时跑几样（默认 6，也可以设 JANUS_E2E_JOBS 或写进仓库根目录的 .env），各步和场景都按它限制，并以低优先级运行
# Mac 的验收，合进 main 以后、发版之前运行：先把服务和应用各构建一次，再跑 Clippy 和后端测试、应用测试、产品端到端测试、数据升级测试、Artifact 页面测试和只有 Mac 能跑的脚本测试，都跑完再汇总；全部 Swift 测试和有页面操作的测试都在一台虚拟机里跑，桌面上不出现窗口，锁着屏也能跑（先运行一次 just e2e-vm setup）
e2e *args:
    python3 -I backend/e2e/all.py {{args}}

# 合并前跑这个分支改到的场景：和 origin/main 比，按改到的文件挑，两个平台分开列，跑完写一份记录（--list 只看不跑，--system mac|windows 只跑一边，--since <提交> 换个起点）
e2e-changed *args:
    @python3 -I backend/e2e/changed.py {{args}}

# 列出验收时两个平台各要跑哪些场景、为什么，不启动任何东西：不带提交时看现在的工作区（--all 看全套，--json 给程序读）
e2e-scope *args:
    @python3 -I backend/e2e/release_scope.py {{args}}

# 产品端到端测试：真实的服务和应用，替身 Agent 跑完每条用户旅程，在虚拟机里跑（--only <场景>、--list、--no-app、--keep、--jobs N；--this-mac 留在本机跑，窗口开在桌面上）
e2e-product *args:
    python3 -I frontend/macos/e2e/product.py {{args}}

# 端到端测试的虚拟机：setup 下载并准备好（约 31 GB，可以断点续传，不用管理员权限；换了版本后再运行一次就是更新），remove 全部删掉
e2e-vm do="setup":
    python3 -I backend/e2e/vm_setup.py {{do}}

# 在本机的 Windows 虚拟机里编译一个提交，跑验收要跑的 Windows 测试（平时由 GitHub 的 Acceptance (Windows) 跑），取回报告和截图：setup 准备（一次），run [提交]（--all 场景全跑，也试安装；--only <组[:一项]>、--out <目录>）
[positional-arguments]
e2e-windows *args:
    @python3 -I backend/e2e/windows_vm/janus_tests.py "$@"

# 数据升级的端到端测试：从最近 3 个发布版本（总有最新的稳定版）写入数据，再用当前版本升级并逐项核对（可加 --from <标签>）
e2e-upgrade *args:
    python3 -I backend/e2e/upgrade.py {{args}}

# 重拍 docs/assets/screenshots 里的界面截图：演示数据，中英文、浅色和深色各一套（--lang en|zh、--out <目录>、--keep；--vm 在虚拟机里拍，本机锁着屏也行）；需要 ImageMagick
screenshots *args:
    python3 -I frontend/macos/e2e/screenshots.py {{args}}

# 重录 docs/assets/demo 里 README 的演示视频（GIF）：同一套演示数据走完一个任务，中英文、浅色和深色各一个（--lang en|zh、--out <目录>、--keep；--vm 在虚拟机里录，本机锁着屏也行）；需要 ImageMagick
video *args:
    python3 -I frontend/macos/e2e/video.py {{args}}

# 重录应用里「观看演示」回放的录像（frontend/macos/Sources/JanusState/Tour）：同一套演示数据，脚本化的 Agent 干活，不连模型（--lang en|zh、--out <目录>、--keep；--vm 在虚拟机里录，本机锁着屏也行）
tour *args:
    python3 -I frontend/macos/e2e/tour.py {{args}}

# 加了迁移后，更新 backend/testdata/data_shape.json（数据结构快照）和 backend/testdata/schema.sql（测试数据库的模板）
data-shape:
    cd backend && cargo run -q --bin janus -- migrate --shape > testdata/data_shape.json
    cd backend && cargo run -q --bin janus -- migrate --schema > testdata/schema.sql

# 接口的回复改了字段后，更新 backend/testdata/replies.json（两个应用的测试都读它），再跑两个应用的测试
replies:
    JANUS_REPLIES_OUT="$PWD/backend/testdata/replies.json" just test -p janus replies

# 按 backend/rustfmt.toml 格式化 Rust 代码
fmt:
    cd backend && cargo fmt

# 小基准：解析、排版、列表滚动和服务端热点各花多少指令，和从 main 分出来的地方比，本机约两分钟，不开窗口（--against 版本、--only 词、--alone、--sample、--blank）
perf *args:
    python3 -I backend/e2e/perf/bench.py {{args}}

# 产品场景：在虚拟机里滑动、开关、打字、边写边显示，新旧交替着比（--windows、--against 版本、--only 词、--all、--alone、--sample、--blank）
perf-app *args:
    python3 -I backend/e2e/perf/perf_app.py {{args}}

# 格式和 Clippy 检查，提交前运行
lint: && clippy
    cd backend && cargo fmt --check

# 只跑 Clippy
clippy:
    cd backend && cargo clippy --all-targets --locked -- -D warnings

# 从源码运行 macOS 原生应用（连接已在运行的 Janus，否则启动 JANUS_HOME/bin/janus）
mac:
    cd frontend/macos && swift run Janus

# Artifact 页面测试：在真实服务上，用虚拟机里的 Chrome 打开 Agent 发布的页面，写评论、填表单、发回去（--keep 留下临时目录；--this-mac 用本机的 Chrome）
e2e-browser *args:
    python3 -I backend/e2e/browser/browser.py {{args}}

# 在本机构建，在虚拟机里跑全部 macOS 应用测试（可用 --filter 选测试）
[positional-arguments]
test-mac *args:
    python3 -I frontend/macos/e2e/window_tests.py "$@"

# 只跑需要把窗口显示出来的应用测试
test-mac-window:
    just test-mac --filter 'JanusTests\.RealWindow/'

# 构建 dist/Janus.app（原生界面 + 内置服务和 Node.js，不打 DMG）
app:
    frontend/macos/scripts/package.sh --no-dmg

# 构建 dist/Janus.app 和 dist/Janus-Installer-macOS-<版本>.dmg（Apple 芯片，内置 Janus 服务和 Node.js）；正式发布由 Release 工作流构建
dmg:
    frontend/macos/scripts/package.sh

# 给检出的提交打上发布要看的标记 janus/tested，凭 just e2e --packaged --real 写出的 summary.json，和 GitHub 上 Acceptance (Windows) 的报告（也可以给 just e2e-windows run 的）：要跑的（just e2e-scope）一个不少，也都通过；GitHub 的 CI 也要整套通过。之后只改了文档的提交可以沿用。提交要先推送，工作区要干净
mark-tested *reports:
    python3 -I .github/scripts/mark_tested.py {{reports}}

# GitHub 的 Mac 排不到时，在本机打包、签名并发布 Mac 版：检出标签的提交后运行，不覆盖已经发布的；--dry-run 只打包不发布
release-mac tag *args:
    .github/scripts/release-mac.sh {{tag}} {{args}}

# GitHub 的 Windows 用不了时，在本机的 Windows 虚拟机里打包，再在这台 Mac 上签名并发布：检出标签的提交后运行，不覆盖已经发布的；--dry-run 只打包，--packed 接着发上次打好的
release-windows tag *args:
    python3 -I .github/scripts/release_windows.py {{tag}} {{args}}

# 在 Windows 上打安装包和更新文件，放在 dist/windows/（--version <版本>）
windows-package *args:
    python frontend/windows/scripts/package.py {{args}}

# @project-doc docs/operations/20261031-deployment.md#install
# 构建 release 二进制并安装到 JANUS_HOME/bin：服务 janus 和它旁边的 janus-code-mode、janus-file-text（升级 Janus 也用它，之后 just restart）
install:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v cargo >/dev/null || { echo "找不到 cargo：先安装 Rust（https://rustup.rs）"; exit 1; }
    (cd backend && cargo build --release --locked)
    mkdir -p "{{janus_home}}/bin"
    # Its helpers first: a service that starts finds them beside itself.
    for helper in code-mode file-text; do
        install -m 755 "backend/target/release/janus-$helper" "{{bin}}-$helper.new"
        mv -f "{{bin}}-$helper.new" "{{bin}}-$helper"
    done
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
    # The API answers this Mac's programs that carry the local token.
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
    rm -f "{{bin}}" "{{bin}}-code-mode" "{{bin}}-file-text"
    echo "已删除服务和 {{bin}}、{{bin}}-code-mode、{{bin}}-file-text。数据仍在 {{janus_home}}，要彻底删除请自己删掉这个目录。"

# 打印 launchd 服务配置（不安装）
plist:
    @just _write-plist /dev/stdout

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
