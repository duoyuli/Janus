#!/usr/bin/env python3
"""Project Doc 检查：索引、命名、链接、代码引用、体量与 @project-doc 锚点。

只读，不修改任何文件。发现问题时逐行输出并以退出码 1 结束。
规则见 references/library_protocol.md 和 references/anchor_protocol.md。

用法（在仓库根目录）：
    python3 <skill_dir>/scripts/check_library.py [--doc-root docs] [--changed]
    python3 <skill_dir>/scripts/check_library.py --sizes [路径...]

--changed 只报告与工作区改动（相对 HEAD 的 diff 和未跟踪文件）相关的问题，
适合日常写任务，要在提交之前运行；不带它即为全库审计。
--sizes 列出每篇文档的体量和上限，不做检查；写文档时用它看还剩多少。
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

SNAKE = re.compile(r"^[a-z][a-z0-9_]*$")
# 文档文件名：创建日期加主题，例如 20261201-run_lifecycle；index 不加日期。
DOC_NAME = re.compile(r"^(19|20)\d\d(0[1-9]|1[0-2])(0[1-9]|[12]\d|3[01])-[a-z][a-z0-9_]*$")
ANCHOR = re.compile(r"@project-doc\s+(\S+)")
ID_TAG = re.compile(r'<a id="([^"]*)"></a>')
# 索引条目：「- [标题](路径)」，允许搭建期状态前缀。
ENTRY = re.compile(r"^- (?:\[(?:planned|in_progress|verified|blocked)\] )?\[[^\]]+\]\(([^)#\s]+)\)")
LINK = re.compile(r"!?\[((?:`[^`]*`|[^\[\]`])*)\]\(([^()\s]+)\)")
CODE = re.compile(r"`([^`]+)`")
SYMBOL = re.compile(r"^@?[A-Za-z_][A-Za-z0-9_]*(?:(?:::|\.)[A-Za-z_][A-Za-z0-9_]*)*(?:\(\)|!)?$")
BOOTSTRAP = ".project_doc_bootstrap.md"
PENDING = ".project_doc_pending"
# 体量上限（读者看到的字符数）和代码指向一篇文档的次数，见两份协议的「体量」和「数量」。
INDEX_CHARS = 4000
DOC_CHARS = 6000
DECISION_CHARS = 3000
MAX_ANCHORS = 10

# 一个名字在源码里的定义：关键字后面，或单独一行开头的字段、枚举值、配置键。
KEYWORDS = (r"fn|struct|enum|union|trait|type|const|static|mod|macro_rules!|func|var|let|class|protocol|extension"
            r"|actor|case|typealias|def|function|interface|CREATE TABLE(?: IF NOT EXISTS)?")


def git(root, *args):
    out = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)
    return out.stdout


def normalize(path):
    parts = []
    for p in PurePosixPath(path).parts:
        if p == "..":
            if not parts:
                return None
            parts.pop()
        elif p != ".":
            parts.append(p)
    return str(PurePosixPath(*parts))


def prose(text):
    """逐行返回 (行号, 行)，跳过代码块。"""
    in_fence = False
    for n, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(("```", "~~~")):
            in_fence = not in_fence
        elif not in_fence:
            yield n, line


def index_entries(root, index_path):
    """返回索引文件中规范条目指向的路径（相对仓库根）。"""
    base = PurePosixPath(index_path).parent
    entries = []
    for _, line in prose((root / index_path).read_text(encoding="utf-8")):
        m = ENTRY.match(line)
        if m and not re.match(r"^[a-z]+://", m.group(1)):
            entries.append(normalize(base / m.group(1)))
    return entries


def size(text):
    """读者看到的字符数：链接只算文字，不算章节 ID 标签。"""
    return len(ID_TAG.sub("", LINK.sub(lambda m: f"[{m.group(1)}]", text)).strip())


def limit(doc_root, path):
    rel = PurePosixPath(path).relative_to(doc_root)
    if rel.name == "index.md":
        return INDEX_CHARS
    return DECISION_CHARS if rel.parts[0] == "decisions" else DOC_CHARS


def defines(text, name):
    """源码 text 里有没有定义 name，而不只是提到它。"""
    word = re.escape(name)
    keyword = rf"\b(?:{KEYWORDS})\s+(?:mut\s+|self\.)?[\"`]?{word}(?!\w)"
    # 字段、枚举值、配置键：一行以它开头，后面是 : , ( {{ = 或行尾。
    member = rf"^\s*(?:pub(?:\([^)]*\))?\s+)?[\"']?{word}[\"']?\s*(?:[:,({{=]|$)"
    return re.search(f"{keyword}|{member}", text, re.M) is not None


def check_code_reference(root, label, target):
    """代码引用 [`label`](target) 的问题；没有问题时返回 None。"""
    m = CODE.fullmatch(label.strip())
    if not m:
        return "指向代码的链接，文字要写成一个行内代码：符号或路径的末尾几段"
    name = m.group(1)
    # 整个文件或目录：文字是路径的末尾几段。
    if f"/{target}".endswith("/" + name.rstrip("/")):
        return None
    if not SYMBOL.match(name):
        return f"`{name}` 既不是符号，也不是 {target} 的末尾几段"
    file = root / target
    if file.is_dir():
        return f"`{name}` 指向目录 {target}，符号要指向定义它的文件"
    text = file.read_text(encoding="utf-8", errors="replace")
    *outer, last = re.split(r"::|\.", name.lstrip("@").rstrip("()!"))
    if not defines(text, last):
        return f"{target} 里没有定义 `{last}`"
    for part in outer:
        if not re.search(rf"\b{re.escape(part)}\b", text) and part not in re.split(r"[/.]", target):
            return f"{target} 里没有 `{part}`"
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--doc-root", default="docs")
    ap.add_argument("--changed", action="store_true")
    ap.add_argument("--sizes", nargs="*", metavar="PATH")
    args = ap.parse_args()

    root = Path(git(".", "rev-parse", "--show-toplevel").strip() or ".")
    doc_root = args.doc_root.strip("/")
    root_index = f"{doc_root}/index.md"
    issues = []

    def report(path, msg):
        issues.append((path, msg))

    if not (root / root_index).is_file():
        print(f"{root_index}: 根索引不存在")
        return 1

    # 成员：根索引条目 + 各分类索引条目。
    members = {root_index: []}  # path -> list of indexes listing it
    routed_dirs = set()
    for target in index_entries(root, root_index):
        members.setdefault(target, []).append(root_index)
        if target.endswith("/index.md"):
            routed_dirs.add(str(PurePosixPath(target).parent))
    for cat_index in sorted(t for t in list(members) if t.endswith("/index.md") and t != root_index):
        if not (root / cat_index).is_file():
            continue
        for target in index_entries(root, cat_index):
            members.setdefault(target, []).append(cat_index)

    for path, listed_in in sorted(members.items()):
        if not (root / path).is_file():
            report(listed_in[0], f"索引链接目标不存在：{path}")
            continue
        if len(listed_in) > 1:
            report(path, f"在多个索引中有规范条目：{', '.join(listed_in)}")
        rel = PurePosixPath(path).relative_to(doc_root)
        for part in rel.parts[:-1]:
            if not SNAKE.match(part):
                report(path, f"目录名不是小写 snake_case：{part}")
        if rel.stem != "index" and not DOC_NAME.match(rel.stem):
            report(path, f"文件名不是 YYYYMMDD-<snake_case 主题>.md：{rel.name}")

    # 分类目录中未被索引的 Markdown。
    for d in sorted(routed_dirs):
        for f in sorted((root / d).rglob("*.md")):
            rel = f.relative_to(root).as_posix()
            if rel not in members:
                report(rel, "位于分类目录但未被任何索引列出")

    texts = {p: (root / p).read_text(encoding="utf-8") for p in members if (root / p).is_file()}

    if args.sizes is not None:
        for path in sorted(texts):
            if not args.sizes or any(path.startswith(s.rstrip("/")) for s in args.sizes):
                print(f"{size(texts[path]):>7} / {limit(doc_root, path)}  {path}")
        return 0

    # 章节 ID。
    ids = {}
    for path, text in texts.items():
        seen = ids.setdefault(path, set())
        for sid in ID_TAG.findall(text):
            if not SNAKE.match(sid):
                report(path, f"章节 ID 不是小写 snake_case：{sid}")
            if sid in seen:
                report(path, f"章节 ID 重复：{sid}")
            seen.add(sid)

    # 放行名单：还没按标准改写的旧文档，不查 standard 里的几项。
    pending_file = root / doc_root / PENDING
    pending = []  # 每行一个路径
    if pending_file.is_file():
        pending = [s for s in pending_file.read_text(encoding="utf-8").split("\n") if s and not s.startswith("#")]
    standard = {}  # path -> 不合标准的地方；名单上的不报，都合格了才报名单
    # 名单上整个目录放行的（等着移走的旧报告）连断开的链接也不查。
    leaving = tuple(e for e in pending if e.endswith("/"))

    # 链接和代码引用。
    tracked = set(git(root, "ls-files", "--cached", "--others", "--exclude-standard").splitlines())
    for path, text in texts.items():
        base = PurePosixPath(path).parent
        wrong = standard.setdefault(path, [])
        for n, line in prose(text):
            for label, ref in LINK.findall(line):
                if re.match(r"^[a-z]+:", ref) or not re.search(r"\w", ref) or path.startswith(leaving):
                    continue
                target, _, sid = ref.partition("#")
                full = normalize(base / target) if target else path
                if full is None or not (root / full).exists():
                    report(f"{path}:{n}", f"链接目标不存在：{ref}")
                elif sid and full in ids and sid not in ids[full] and SNAKE.match(sid):
                    report(f"{path}:{n}", f"链接的章节 ID 不存在：{ref}")
                elif not full.startswith(f"{doc_root}/") and not full.endswith(".md"):
                    problem = check_code_reference(root, label, full)
                    if problem:
                        wrong.append((n, problem))
            for name in CODE.findall(LINK.sub("", line)):
                if "/" in name and re.sub(r":[\d-]+$", "", name) in tracked:
                    wrong.append((n, f"`{name}` 写成代码引用（链接）"))
        chars = size(text)
        if chars > limit(doc_root, path):
            wrong.append((None, f"{chars} 字符，超过上限 {limit(doc_root, path)}"))

    # 代码锚点。git grep 只看已跟踪和未忽略的文件，避开 node_modules、构建产物。
    grep = git(root, "grep", "-n", "--untracked", "-I", "-E", "-e", f"@project-doc |{doc_root}/[a-z_]+/[0-9]{{8}}-",
               "--", ".", f":!{doc_root}", ":!.agents", ":!.claude", ":!*.md")
    anchor_targets = set()
    pointing = {}  # path -> 代码指向它的次数，含注释里直接写出的路径
    plain = re.compile(rf"(?<![\w/.-]){re.escape(doc_root)}/[a-z_]+/\d{{8}}-[a-z0-9_]+\.md")
    for line in grep.splitlines():
        loc, _, text = line.partition(":")
        lineno, _, text = text.partition(":")
        for path in plain.findall(text):
            pointing[path] = pointing.get(path, 0) + 1
        for ref in ANCHOR.findall(text):
            where = f"{loc}:{lineno}"
            path, _, sid = ref.partition("#")
            anchor_targets.add((path, sid))
            if not sid:
                report(where, f"锚点缺少章节 ID：{ref}")
            elif not SNAKE.match(sid):
                report(where, f"锚点章节 ID 不是小写 snake_case：{ref}")
            if path not in members:
                state = "文件不存在" if not (root / path).is_file() else "不是索引成员"
                report(where, f"锚点目标{state}：{ref}")
            elif sid and sid not in ids.get(path, set()):
                report(where, f"锚点目标章节 ID 不存在：{ref}")
    for path, count in pointing.items():
        if path in standard and count > MAX_ANCHORS:
            standard[path].append((None, f"代码里有 {count} 处指向它，超过上限 {MAX_ANCHORS}，只留入口"))

    if (root / doc_root / BOOTSTRAP).is_file():
        report(f"{doc_root}/{BOOTSTRAP}", "初始化备忘录仍存在；搭建完成后应删除")

    covered = set()
    for entry in pending:
        under = {p for p in standard if p == entry or (entry.endswith("/") and p.startswith(entry))}
        covered |= under
        if not (root / entry).exists():
            report(f"{doc_root}/{PENDING}", f"{entry} 已不存在，从名单移出")
        elif not any(standard[p] for p in under):
            report(f"{doc_root}/{PENDING}", f"{entry} 已合格，从名单移出")
    if pending_file.is_file() and not pending:
        report(f"{doc_root}/{PENDING}", "名单已清空，删掉它和处理它的代码（见 library_protocol.md 的「放行名单」）")
    for path, wrong in standard.items():
        if path not in covered:
            for n, msg in wrong:
                report(f"{path}:{n}" if n else path, msg)

    if args.changed:
        changed = set(git(root, "diff", "--name-only", "HEAD").split())
        changed |= set(git(root, "ls-files", "--others", "--exclude-standard").split())
        issues = [(p, m) for p, m in issues
                  if p.split(":")[0] in changed or any(c in m for c in changed)]

    for path, msg in issues:
        print(f"{path}: {msg}")
    scope = "改动相关" if args.changed else "全库"
    waiting = f"，待改写 {len(covered)} 篇" if covered else ""
    print(f"[{scope}] 成员 {len(members)} 篇{waiting}，锚点目标 {len(anchor_targets)} 个，问题 {len(issues)} 个",
          file=sys.stderr)
    return 1 if issues else 0


if __name__ == "__main__":
    sys.exit(main())
