#!/usr/bin/env python3
"""只取 Markdown 文档中的一节，不为一条规则读完整篇文档。只读，不修改任何文件。

用法（在仓库内任意目录）：
    python3 <skill_dir>/scripts/section.py --toc <路径>...     列出章节：大小、标题、ID
    python3 <skill_dir>/scripts/section.py <路径>#<章节>...    输出这些章节

<路径> 相对于仓库根目录或当前目录，写法与 @project-doc 锚点相同。
<章节> 是标题前 <a id="..."></a> 的 ID；标题没有 ID 时写标题文字。
一节从它的标题开始，到下一个同级或更高级的标题之前结束，包含它的子章节。
"""

import re
import subprocess
import sys
from pathlib import Path

ID_TAG = re.compile(r'^\s*<a id="([^"]*)"></a>\s*$')
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
# 一节超过这个大小又有子章节时，提示改取子章节。
LARGE = 12_000


def locate(path):
    p = Path(path)
    if p.is_file():
        return p
    top = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    if top and (Path(top) / path).is_file():
        return Path(top) / path
    return None


def sections(lines):
    """返回每个标题的 {start, end, level, title, id}，行号从 0 起，end 不含。"""
    heads = []
    in_fence = False
    pending = None  # (行号, id)：标题前的 <a id>
    for i, line in enumerate(lines):
        if line.lstrip().startswith(("```", "~~~")):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        m = ID_TAG.match(line)
        if m:
            pending = (i, m.group(1))
            continue
        m = HEADING.match(line)
        if m:
            start, sid = pending if pending else (i, None)
            heads.append({"start": start, "level": len(m.group(1)), "title": m.group(2), "id": sid})
            pending = None
        elif line.strip():
            pending = None
    for n, h in enumerate(heads):
        h["end"] = next((o["start"] for o in heads[n + 1:] if o["level"] <= h["level"]), len(lines))
        h["children"] = sum(1 for o in heads[n + 1:] if h["start"] < o["start"] < h["end"])
    return heads


def size(lines, h):
    return sum(len(line) + 1 for line in lines[h["start"]:h["end"]])


def human(n):
    return f"{n / 1000:.1f}K" if n >= 1000 else str(n)


def toc(path, lines):
    print(f"{path}（{human(sum(len(line) + 1 for line in lines))} 字符）")
    for h in sections(lines):
        ref = f"#{h['id']}" if h["id"] else ""
        print(f"{human(size(lines, h)):>7}  {'  ' * (h['level'] - 1)}{h['title']}  {ref}".rstrip())


def show(path, lines, want):
    heads = sections(lines)
    hit = [h for h in heads if h["id"] == want] or [h for h in heads if h["title"] == want]
    if not hit:
        print(f"{path}: 找不到章节「{want}」，用 --toc 查看这篇文档的章节", file=sys.stderr)
        return False
    h = hit[0]
    print(f"<!-- {path}#{want} · 第 {h['start'] + 1}–{h['end']} 行 -->")
    print("\n".join(lines[h["start"]:h["end"]]).rstrip())
    print()
    if size(lines, h) > LARGE and h["children"]:
        print(f"{path}#{want}: 这一节有 {human(size(lines, h))} 字符、{h['children']} 个子章节，"
              "只需要其中一部分时用 --toc 选子章节", file=sys.stderr)
    return True


def main(argv):
    args = [a for a in argv if a != "--toc"]
    if not args or "-h" in argv or "--help" in argv:
        print(__doc__.strip())
        return 0 if args else 2
    ok = True
    for arg in args:
        path, _, want = arg.partition("#")
        found = locate(path)
        if not found:
            print(f"{path}: 文件不存在", file=sys.stderr)
            ok = False
            continue
        lines = found.read_text(encoding="utf-8").splitlines()
        if "--toc" in argv:
            toc(path, lines)
        elif not want:
            print(f"{arg}: 缺少章节，写成 <路径>#<章节>，或用 --toc 列出章节", file=sys.stderr)
            ok = False
        else:
            ok = show(path, lines, want) and ok
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
