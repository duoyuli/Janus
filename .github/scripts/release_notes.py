#!/usr/bin/env python3
"""What a version changed, as people read it: its section `## <version>` of CHANGELOG.md with the changes put by kind, Chinese, then English
folded. It is the first part of the GitHub release (publish_release.py) and the `release-notes.md` inside both apps, which show it under
「更新内容」 (`ReleaseNotes` in JanusPlatform and Janus.Platform).

    release_notes.py VERSION      prints nothing when there is no such section (a local build)

A section has the items of each platform under a line of its own (`**Mac 和 Windows**`, `**Windows**`): an item of one platform is marked with it,
one of both is not, and neither is one whose heading names no platform. Everything written there stays. An item is its first sentence on one line
and all else under it: it is taken apart here alone, and the apps show the lines they are given.

`wrong` says where a section is not written as a release asks (docs/operations/20261101-ci_release.md#release).

The tags that fold stand between comments on one line: an app of 2026.12.28.1 or before shows HTML as it is written, but no line of comment.
"""
# @project-doc docs/operations/20261101-ci_release.md#release

import re
import sys
from pathlib import Path

CHANGELOG = Path(__file__).resolve().parents[2] / "CHANGELOG.md"
FOLD, END = "<!-- --><details><summary>English</summary><!-- -->", "<!-- --></details><!-- -->"
# The words an item of the kind starts with, and the kind's title: Chinese, English. The apps know the titles.
KINDS = ((("新功能", "新增", "New"), ("新功能", "New")), (("改进", "Improved"), ("改进", "Improved")), (("修复", "Fixed", "Fix"), ("修复", "Fixed")))
OTHER = ("其他", "Other")
PLATFORMS = {"Mac": "macOS", "macOS": "macOS", "Windows": "Windows"}
START = re.compile(r"(?P<bold>\*\*)?(?P<word>%s)(?P<note>（[^）]*）| \([^)]*\))?(?(bold)(?:[：:]\*\*|\*\*[：:])|[：:])\s*" % "|".join(w for words, _ in KINDS for w in words))


def section(version, text=None):
    """The version's own lines in CHANGELOG.md; "" when it has none."""
    lines = (CHANGELOG.read_text(encoding="utf-8") if text is None else text).splitlines()
    if f"## {version}" not in lines:
        return ""
    rest = lines[lines.index(f"## {version}") + 1:]
    return "\n".join(rest[:next((i for i, line in enumerate(rest) if line.startswith("## ")), len(rest))]).strip("\n")


def is_english(text):
    """More words in Latin letters than Chinese characters: a name or a command does not outweigh the sentence it is in."""
    return len(re.findall("[A-Za-z]+", text)) > len(re.findall("[\u4e00-\u9fff]", text))


def heading(line):
    """The platforms a line in bold names and what else it says: `**Windows（第一次发布）**` is ({"Windows"}, "第一次发布"). None for any other line."""
    m = re.fullmatch(r"\*\*([^*（(]+?)\s*(?:（(.*)）|\((.*)\))?\*\*", line.strip())
    names = re.split(r"\s*(?:和|、|,|/|\band\b)\s*", m[1]) if m else []
    return ({PLATFORMS[n] for n in names}, m[2] or m[3] or "") if names and all(n in PLATFORMS for n in names) else None


def in_english(part):
    """The language of a paragraph, by how its first item starts: `- 修复：…` or `- Fixed: …`. Only words that are no such item are weighed."""
    lead = re.match(r"- (?:\*\*)?[^：:`。.]{1,40}?(?:\*\*)?([：:])", part)
    return lead[1] == ":" and not re.search("[\u4e00-\u9fff]", lead[0]) if lead else is_english(part)


def languages(said):
    """The Chinese part of a section and the English one after it. A heading such as `**Windows**` goes with what follows it."""
    parts = re.split(r"\n(?:[ \t]*\n)+", said)
    at = len(parts)
    for i in range(len(parts) - 1, -1, -1):
        if heading(parts[i]):
            at = i if at == i + 1 else at
        elif parts[i].startswith(" "):
            # The rest of an item goes with it.
            continue
        elif in_english(parts[i]):
            at = i
        else:
            break
    return "\n\n".join(parts[:at]), "\n\n".join(parts[at:])


def first_sentence(text):
    """The first sentence without its full stop, and the rest: a stop inside brackets, quotes, code or bold ends nothing, nor does a dot inside a name
    or a number."""
    depth, code, bold = 0, False, False
    for i, c in enumerate(text):
        if c == "`":
            code = not code
        if code:
            continue
        if text[i - 1:i + 1] == "**":
            bold = not bold
        if c in "（(「『“[":
            depth += 1
        if c in "）)」』”]":
            depth = max(depth - 1, 0)
        if depth or bold or c not in "。.":
            continue
        rest = text[i + 1:]
        if c == "." and rest and (len(rest) < 2 or rest[0] != " " or rest[1].islower()):
            continue
        return text[:i], rest.strip()
    return text, ""


def by_kind(said, english):
    """One language's changes under a heading for each kind there is, after what is said of the version as a whole."""
    words, items, platform, inside = [], [], None, False
    for line in said.split("\n"):
        if line.startswith("- "):
            items.append((platform, [line[2:]]))
            inside = True
        elif named := heading(line):
            platforms, more = named
            platform = next(iter(platforms)) if len(platforms) == 1 else None
            if more:
                words += ["", f"**{' / '.join(sorted(platforms))}** · {more}", ""]
            inside = False
        elif items and inside and (not line.strip() or line.startswith(" ") or items[-1][1][-1].strip()):
            items[-1][1].append(line)
        else:
            # A line in bold that names no platform we know is no item's, and says nothing of the platform of what follows.
            words.append(line)
            platform, inside = (None if line.strip() else platform), False
    found = {}
    for platform, (first, *rest) in items:
        kind, first, platform = kind_of(first, platform, english)
        mark = f"**{platform}** · " if platform else ""
        first, more = first_sentence(first)
        # Two spaces end a line in Markdown wherever it is shown.
        found.setdefault(kind, []).append("\n".join([f"- {mark}{first}  \n  {more}" if more else f"- {mark}{first}", *rest]).rstrip())
    out = ["\n".join(words).strip()]
    for title in [*(titles for _, titles in KINDS), OTHER]:
        if title in found:
            out += [f"### {title[english]}", "\n".join(found[title])]
    return re.sub(r"\n{3,}", "\n\n", "\n\n".join(filter(None, out)))


def kind_of(item, platform, english):
    """The titles of the kind an item starts with, the item without that word, and its platform; one of no kind is as it was."""
    m = START.match(item)
    if not m:
        return OTHER, item, platform
    note, rest = (m["note"] or "").strip(), item[m.end():]
    if note.strip("（）()") in PLATFORMS:
        note, platform = "", PLATFORMS[note.strip("（）()")]
    # "Fixed: a crash." starts a line of its own now; a name in its own case (macOS) stays.
    name = re.match(r"[^\W\d_]*", rest)[0]
    if name == name.lower():
        rest = rest[:1].upper() + rest[1:]
    return next(titles for words, titles in KINDS if m["word"] in words), f"{note}{' ' if english and note else ''}{rest}", platform


def written(said):
    """A section of CHANGELOG.md as people read it."""
    chinese, english = languages(said)
    if not chinese or not english:
        return by_kind(chinese or english, bool(english))
    return "\n\n".join([by_kind(chinese, False), FOLD, by_kind(english, True), END])


def wrong(version, text=None):
    """What is not as a release asks in the version's section, each with the line it is on in CHANGELOG.md; none when all is well. Both languages have
    the same headings, and under each as many items of every kind."""
    text = CHANGELOG.read_text(encoding="utf-8") if text is None else text
    said, found = section(version, text), []
    lines = text.splitlines()
    start = lines.index(f"## {version}") + 2 if said else 0
    while said and not lines[start - 1].strip():
        start += 1
    items = [(n, in_english(line)) for n, line in enumerate(said.splitlines(), start) if line.startswith("- ")]
    first = next((n for n, english in items if english), None)
    if late := [n for n, english in items if first and n > first and not english]:
        return [f"第 {n} 行：中文条目写在了英文后面（第 {first} 行已经是英文），要先写完中文，再写英文" for n in late]
    chinese, english = languages(said)
    if not chinese or not english:
        return [f"第 {start} 行起：只有{'英文' if english else '中文'}，要先中文、再英文各写一份"]
    halves = [{"at": start, "blocks": []}, {"at": None, "blocks": []}]
    count = len([line for line in chinese.splitlines() if line.strip()])
    for n, line in enumerate(said.splitlines(), start):
        if not line.strip():
            continue
        half = halves[0] if count > 0 else halves[1]
        count -= 1
        half["at"] = half["at"] or n
        bold = re.fullmatch(r"\*\*[^*]+\*\*", line.strip())
        if line.startswith("#") or bold and not heading(line):
            found.append(f"第 {n} 行：认不出的小节标题「{line.strip()}」，只能是 **Mac**、**Windows** 或 **Mac 和 Windows**（英文 **Mac and Windows**）")
        elif bold:
            half["blocks"].append((n, " / ".join(sorted(heading(line)[0])), []))
        elif line.startswith("- "):
            if not half["blocks"]:
                half["blocks"].append((n, "", []))
            item = START.match(line[2:])
            half["blocks"][-1][2].append(next(titles[0] for words, titles in KINDS if item["word"] in words) if item else OTHER[0])
    one, other = halves
    if [name for _, name, _ in one["blocks"]] != [name for _, name, _ in other["blocks"]]:
        names = lambda half: "、".join(f"{name or '没有标题'}（第 {n} 行）" for n, name, _ in half["blocks"])  # noqa: E731
        return [*found, f"第 {other['at']} 行起：中英文的小节标题对不上：中文是 {names(one)}，英文是 {names(other)}"]
    for (n, name, kinds), (m, _, theirs) in zip(one["blocks"], other["blocks"]):
        for kind in [*(titles[0] for _, titles in KINDS), OTHER[0]]:
            if kinds.count(kind) != theirs.count(kind):
                found.append(f"第 {m} 行起：{name + ' 的' if name else ''}「{kind}」英文有 {theirs.count(kind)} 条，中文（第 {n} 行起）有 {kinds.count(kind)} 条")
    return found


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    text = written(section(sys.argv[1]))
    if text:
        sys.stdout.buffer.write((text + "\n").encode("utf-8"))
