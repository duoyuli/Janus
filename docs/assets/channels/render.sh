#!/usr/bin/env bash
# 重画聊天渠道的示意图：三个应用，中英文、浅色和深色各一张，<应用>-<zh|en>-<light|dark>.png。
# 用法：docs/assets/channels/render.sh [输出目录]，默认就在这个目录；要用本机的 Chrome。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$(cd "${1:-$here}" && pwd)"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

draw() {
  local app="$1" lang theme page title name
  local run=("$chrome" --headless=new --user-data-dir="$tmp/$app" --hide-scrollbars --window-size=360,820)
  for lang in zh en; do
    for theme in light dark; do
      page="file://$here/channels.html?app=$app&lang=$lang&theme=$theme"
      name="$app-$lang-$theme.png"
      # 放不下时页面的标题会写明（channels.js）
      title="$("${run[@]}" --dump-dom "$page" 2>/dev/null | sed -n 's/.*<title>\(.*\)<\/title>.*/\1/p')"
      case "$title" in Janus*) ;; *) echo "${name}：${title:-没画出来}" >&2; return 1 ;; esac
      "${run[@]}" --default-background-color=00000000 --force-device-scale-factor=3 --screenshot="$tmp/$name" "$page" 2>/dev/null
      mv "$tmp/$name" "$out/$name"
    done
  done
}

pids=()
for app in wechat feishu telegram; do draw "$app" & pids+=($!); done
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
[ "$failed" = 0 ] || exit 1
ls -l "$out"/{wechat,feishu,telegram}-*.png
