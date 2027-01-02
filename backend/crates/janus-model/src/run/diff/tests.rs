//! The app's diff tests (`DiffTests`, `InlineDiff.lines`, `ChatTurns.lineCounts`), moved here
//! with the code.

use janus_base::process::Start;

use super::*;

const SAMPLE: &str = "diff --git a/pay.js b/pay.js
index 1111111..2222222 100644
--- a/pay.js
+++ b/pay.js
@@ -1,3 +1,4 @@
 export function pay() {
-  return old()
+  return sdk.pay()
+  // new SDK
 }
\\ No newline at end of file
diff --git a/README.md b/README.md
new file mode 100644
--- /dev/null
+++ b/README.md
@@ -0,0 +1 @@
+# 商城

# 未跟踪的新文件
notes.md
";

/// A saved diff read whole.
fn parse(text: &str) -> Vec<File> {
    read(text.as_bytes(), |_| true).unwrap()
}

fn hunks(f: &File) -> &[Hunk] {
    f.hunks.as_deref().expect("its hunks were taken")
}

fn kinds(f: &File) -> Vec<LineKind> {
    hunks(f)[0].lines.iter().map(|l| l.kind).collect()
}

/// Janus's own diff output, file by file: hunks, both sides' line numbers, and the untracked
/// files listed after it.
#[test]
fn diffs_are_read_file_by_file_with_line_numbers() {
    let files = parse(SAMPLE);
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["pay.js", "README.md", "notes.md"]);
    let pay = &files[0];
    assert_eq!((pay.added, pay.removed, pay.lines, hunks(pay).len()), (2, 1, 5, 1));
    use LineKind::*;
    assert_eq!(kinds(pay), [Context, Removed, Added, Added, Context]);
    let l = &hunks(pay)[0].lines;
    assert_eq!((l[1].old, l[1].new), (Some(2), None));
    assert_eq!((l[2].new, l[3].new, l[4].old, l[4].new), (Some(2), Some(3), Some(3), Some(4)));
    assert!(files[1].added == 1 && !files[1].untracked);
    assert!(files[2].untracked && hunks(&files[2]).is_empty());
}

/// An untracked file's content is part of the diff; the trailing list only marks it as new.
#[test]
fn an_untracked_files_content_is_kept_and_marked() {
    let files = parse(
        "diff --git a/notes.md b/notes.md\nnew file mode 100644\n--- /dev/null\n+++ b/notes.md\n@@ -0,0 +1,2 @@\n+# 笔记\n+内容\n\n# 未跟踪的新文件\nnotes.md\n",
    );
    assert_eq!(files.len(), 1);
    let notes = &files[0];
    assert!(notes.untracked && notes.added == 2);
    let l = &hunks(notes)[0].lines;
    assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["# 笔记", "内容"]);
    assert_eq!(l.iter().map(|l| l.new).collect::<Vec<_>>(), [Some(1), Some(2)]);
}

/// Names git writes quoted or with a tab after them read as they are, and an untracked one is
/// listed once; a diff saved with letters outside ASCII escaped reads the same.
#[test]
fn a_files_name_is_read_as_it_is() {
    let file = |a: &str, b: &str, tab: &str| {
        format!("diff --git {a} {b}\nindex 1111111..2222222 100644\n--- {a}{tab}\n+++ {b}{tab}\n@@ -1 +1 @@\n-a\n+b\n")
    };
    let text = [
        file("a/预算.py", "b/预算.py", ""),
        file(r#""a/\351\242\204.py""#, r#""b/\351\242\204.py""#, ""),
        file("a/a b.txt", "b/a b.txt", "\t"),
        file(r#""a/q\"t.txt""#, r#""b/q\"t.txt""#, ""),
        // An empty file has its name in the first line alone.
        "diff --git \"a/new\\nline.txt\" \"b/new\\nline.txt\"\nnew file mode 100644\nindex 0000000..e69de29\n".into(),
        "\n# 未跟踪的新文件\na b.txt\n\"q\\\"t.txt\"\n\"new\\nline.txt\"\n".into(),
    ]
    .concat();
    let files = parse(&text);
    let read: Vec<(&str, bool)> = files.iter().map(|f| (f.path.as_str(), f.untracked)).collect();
    let want = [("预算.py", false), ("预.py", false), ("a b.txt", true), ("q\"t.txt", true), ("new\nline.txt", true)];
    assert_eq!(read, want);
}

/// A deleted tracked file keeps its path and its removed lines.
#[test]
fn a_deleted_file_keeps_its_path_and_removed_lines() {
    let files = parse(
        "diff --git a/old.md b/old.md\ndeleted file mode 100644\nindex 1111111..0000000\n--- a/old.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-# 旧内容\n-正文",
    );
    assert_eq!(files.len(), 1);
    let old = &files[0];
    assert!(old.path == "old.md" && !old.untracked);
    assert_eq!((old.added, old.removed), (0, 2));
    assert_eq!(kinds(old), [LineKind::Removed, LineKind::Removed]);
    assert_eq!(
        hunks(old)[0].lines.iter().map(|l| (l.old, l.new)).collect::<Vec<_>>(),
        [(Some(1), None), (Some(2), None)]
    );
}

/// The comments of a review become one message, in the run's language, by file and line.
#[test]
fn review_comments_become_one_message() {
    let files = parse(SAMPLE);
    let l = &hunks(&files[0])[0].lines;
    let comments = [
        Comment { line: l[2].id, text: "加上错误处理".into() },
        Comment { line: l[1].id, text: "旧接口还有人用吗".into() },
    ];
    let text = message(Lang::Zh, ChangesOf::Subtask("T1"), "T1-a1.diff", &files, &comments, "整体可以");
    assert!(text.starts_with("对 T1 的改动（T1-a1.diff）"), "{text}");
    assert!(text.contains("总体意见：整体可以"));
    assert!(text.contains("pay.js 第 2 行：`+return sdk.pay()`\n  加上错误处理"), "{text}");
    assert!(text.contains("原第 2 行（已删除）"));
    assert!(text.find("旧接口").unwrap() < text.find("错误处理").unwrap(), "in the diff's order");
    assert!(
        message(Lang::Zh, ChangesOf::Run, "run-1.diff", &files, &[], "好")
            .starts_with("对整个任务的改动（run-1.diff）")
    );
    let en = message(Lang::En, ChangesOf::Subtask("T1"), "T1-a1.diff", &files, &comments, "");
    assert!(en.contains("pay.js line 2: `+return sdk.pay()`"), "{en}");
}

/// A file a reading does not take is counted, not kept; the ids of later lines stay the same.
#[test]
fn a_file_left_out_is_counted_and_keeps_the_ids_after_it() {
    let all = parse(SAMPLE);
    let files = read(SAMPLE.as_bytes(), |f| f.path != "pay.js").unwrap();
    assert!(files[0].hunks.is_none() && (files[0].added, files[0].removed, files[0].lines) == (2, 1, 5));
    assert_eq!(hunks(&files[1]), hunks(&all[1]), "README.md reads the same, ids included");
    assert!(files[2].untracked && hunks(&files[2]).is_empty(), "a listed name alone has nothing to leave out");
}

/// A file longer than a window can draw keeps its first `FILE_LINES` lines and counts the rest;
/// a line of minified code is cut short.
#[test]
fn a_long_file_and_a_long_line_are_cut_short() {
    let n = FILE_LINES + 5;
    let body: String = (0..n).map(|i| format!("+{i}\n")).collect();
    let long = "x".repeat(LINE_CHARS + 10);
    let text = format!(
        "diff --git a/big.txt b/big.txt\n--- /dev/null\n+++ b/big.txt\n@@ -0,0 +1,{n} @@\n{body}\
         diff --git a/min.js b/min.js\n--- /dev/null\n+++ b/min.js\n@@ -0,0 +1 @@\n+{long}\n"
    );
    let files = parse(&text);
    let big = &files[0];
    assert_eq!((big.added, big.lines, big.cut), (n, n, 5));
    assert_eq!(big.shown().count(), FILE_LINES);
    let min = files[1].shown().next().unwrap();
    assert_eq!(min.id, n + 1, "the lines left out still count");
    assert!(min.text.ends_with('…') && min.text.chars().count() == LINE_CHARS + 1, "{}", min.text.len());
}

/// A list of hundreds of thousands of untracked files is matched by name, not searched for each.
#[test]
fn a_long_list_of_untracked_files_reads_at_once() {
    let n = 200_000;
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!("diff --git a/f{i} b/f{i}\n--- /dev/null\n+++ b/f{i}\n@@ -0,0 +1 @@\n+{i}\n"));
    }
    text.push_str(&format!("\n{UNTRACKED}\n"));
    for i in 0..n {
        text.push_str(&format!("f{i}\n"));
    }
    let started = std::time::Instant::now();
    let files = read(text.as_bytes(), |f| f.id < 10).unwrap();
    assert!(files.len() == n && files.iter().all(|f| f.untracked));
    assert!(files[9].hunks.is_some() && files[10].hunks.is_none());
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}

fn marks(old: &str, new: &str) -> Vec<String> {
    edit(old, new, None).0.into_iter().map(|m| format!("{}{}", m.mark, m.text)).collect()
}

/// An edit shows what it removed and added, with three lines of context, the rest left out.
#[test]
fn an_edit_shows_its_lines_with_context() {
    assert_eq!(marks("a\nb\nc", "a\nB\nc\nd"), [" a", "-b", "+B", " c", "+d"]);
    let old: Vec<String> = (1..=20).map(|i| i.to_string()).collect();
    let mut new = old.clone();
    new[10] = "x".into();
    assert_eq!(marks(&old.join("\n"), &new.join("\n")), [" 8", " 9", " 10", "-11", "+x", " 12", " 13", " 14"]);
}

/// What git counts between two files holding `old` and `new`.
fn git_counts(dir: &std::path::Path, old: &str, new: &str) -> (usize, usize) {
    std::fs::write(dir.join("old"), old).unwrap();
    std::fs::write(dir.join("new"), new).unwrap();
    let out = std::process::Command::new("git")
        .args(["-c", "core.autocrlf=false", "-c", "core.safecrlf=false"])
        .args(["diff", "--no-index", "--numstat", "old", "new"])
        .current_dir(dir)
        .start_output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let mut n = said.split_whitespace().map(|n| n.parse().unwrap_or_default());
    (n.next().unwrap_or(0), n.next().unwrap_or(0))
}

/// Lines added and removed over an edit are those git counts, whichever way the lines end.
#[test]
fn an_edit_counts_its_lines_as_git_does() {
    let dir = janus_base::testkit::scratch::dir("diff-counts");
    for (old, new, counts) in [
        ("", "a\nb\n", (2, 0)),
        ("", "a\nb", (2, 0)),
        ("", "a\r\nb\r\n", (2, 0)),
        ("", "\n", (1, 0)),
        ("", "", (0, 0)),
        ("a\nb\n", "", (0, 2)),
        ("a\nb\n", "a\nc\n", (1, 1)),
        ("a\nb", "a\nc", (1, 1)),
        ("a\r\nb\r\n", "a\r\nc\r\n", (1, 1)),
        ("a\r\n", "a\n", (1, 1)),
        ("a\nb\n", "a\nb\nc\n", (1, 0)),
        ("a\nb", "a\nc\nd", (2, 1)),
        ("a\nb\nc", "a\nb\nc", (0, 0)),
        ("a\nb\nc\nd\n", "b\nd\ne\n", (1, 2)),
    ] {
        assert_eq!(edit(old, new, None).1, counts, "{old:?} → {new:?}");
        assert_eq!(git_counts(&dir, old, new), counts, "git: {old:?} → {new:?}");
    }
    // A piece of a file, not the whole: what follows it stays on a line of its own.
    assert_eq!(edit("a\nb", "a\nb\n", None).1, (1, 0));
}

/// A new file shows its own lines and nothing before or after them; how a line ends is not shown.
#[test]
fn a_new_file_shows_its_lines_alone() {
    assert_eq!(marks("", "a\nb\n"), ["+a", "+b"]);
    assert_eq!(marks("", "a\r\nb\r\n"), ["+a", "+b"]);
    assert_eq!(marks("a\n", ""), ["-a"]);
    assert_eq!(marks("a\n", "a\nb\n"), [" a", "+b"]);
    assert_eq!(marks("", ""), Vec::<String>::new());
}

/// Inside a hunk a line belongs to it until the header's line counts are read, even when it looks
/// like a file header: a removed SQL comment `-- note` is `--- note`, an added `++ x` is `+++ x`.
#[test]
fn hunk_lines_that_look_like_file_headers_stay_lines() {
    let files = parse(
        "diff --git a/m.sql b/m.sql\nindex 1111111..2222222 100644\n--- a/m.sql\n+++ b/m.sql\n@@ -1,3 +1,3 @@\n--- old note\n-select 1;\n+++ x\n+select 2;\n context\ndiff --git a/n.sql b/n.sql\n--- a/n.sql\n+++ b/n.sql\n@@ -5 +5 @@\n-a\n+b\n",
    );
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["m.sql", "n.sql"]);
    let m = &files[0];
    use LineKind::*;
    assert_eq!((m.added, m.removed), (2, 2));
    assert_eq!(kinds(m), [Removed, Removed, Added, Added, Context]);
    let l = &hunks(m)[0].lines;
    assert_eq!(
        l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["-- old note", "select 1;", "++ x", "select 2;", "context"]
    );
    assert_eq!((l[1].old, l[4].old, l[4].new), (Some(2), Some(3), Some(3)));
    let n = &files[1];
    assert_eq!((n.added, n.removed, hunks(n)[0].lines[0].old), (1, 1, Some(5)));
}

/// What the person brought in follows what the agent changed, and a file may be in both; the same line inside
/// a file is that file's.
#[test]
fn what_was_brought_in_is_told_apart() {
    let mark = crate::worktrees::CARRIED;
    let file = |name: &str, line: &str| {
        format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n@@ -0,0 +1 @@\n+{line}\n")
    };
    let text = format!("{}{}{mark}\n{}", file("a.md", mark), file("b.md", "他改的"), file("a.md", "原来的"));
    let files: Vec<(String, bool)> = parse(&text).into_iter().map(|f| (f.path, f.carried)).collect();
    assert_eq!(files, [("a.md".into(), false), ("b.md".into(), false), ("a.md".into(), true)]);
}

/// A removed line has the number it had, the others the one they have now.
#[test]
fn an_edit_numbers_its_lines_by_where_it_is() {
    let numbers = |from| edit("a\nb\nc\n", "a\nB\nx\nc\n", from).0.iter().map(|m| (m.mark, m.line)).collect::<Vec<_>>();
    let (kept, out, came) = (" ", "-", "+");
    assert_eq!(
        numbers(Some((10, 12))),
        [(kept, Some(12)), (out, Some(11)), (came, Some(13)), (came, Some(14)), (kept, Some(15))]
    );
    assert!(numbers(None).iter().all(|(_, line)| line.is_none()), "nobody said where");
}

/// Of a long text only what changed stays; one rewritten whole says how much it was.
#[test]
fn a_long_edit_keeps_the_stretches_that_changed() {
    let old: String = (1..=3000).map(|i| format!("line {i}\n")).collect();
    let new = old.replace("line 10\n", "ten\n").replace("line 14\n", "").replace("line 2990\n", "a\nb\n");
    let kept = pieces(&old, &new, 1000);
    assert_eq!(kept.iter().map(|p| p.line).collect::<Vec<_>>(), [7, 2986], "{kept:?}");
    assert_eq!(
        kept[0].old,
        "line 7\nline 8\nline 9\nline 10\nline 11\nline 12\nline 13\nline 14\nline 15\nline 16\nline 17\n"
    );
    assert_eq!(kept[0].new, "line 7\nline 8\nline 9\nten\nline 11\nline 12\nline 13\nline 15\nline 16\nline 17\n");
    assert!(kept.iter().all(|p| p.whole.is_none()));

    let rewritten = pieces(&old, &old.replace("line", "row"), 1000);
    assert_eq!((rewritten.len(), rewritten[0].whole), (1, Some((3000, 3000))));
    assert!(rewritten[0].old.len() <= 1000 && rewritten[0].new.ends_with('\n'), "whole lines");
    // One endless line is cut inside it, at a character.
    let endless = pieces("", &"长".repeat(5000), 1000);
    assert!(endless[0].new.ends_with("长…") && endless[0].new.len() <= 1003 && endless[0].whole == Some((1, 0)));
    // Many changes: what there is no more room for is counted with the last one kept.
    let sparse: String = (1..=3000).map(|i| if i % 20 == 0 { "x\n".into() } else { format!("line {i}\n") }).collect();
    let many = pieces(&old, &sparse, 1000);
    let count = |p: &Piece| p.whole.unwrap_or_else(|| edit(&p.old, &p.new, None).1).0;
    assert!(many.len() < 60);
    assert_eq!(many.iter().map(count).sum::<usize>(), 150);
}

/// Myers' search as he wrote it, over every diagonal: what `shortest_edit` has to find without.
fn whole_search(a: &[&str], b: &[&str], most: usize) -> Option<(Vec<usize>, Vec<usize>)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let off = n + m;
    let mut v = vec![0isize; 2 * off as usize + 2];
    let mut trace = vec![];
    let down =
        |v: &[isize], k: isize, d: isize| k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]);
    for d in 0..=off.min(most as isize) {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let at = (off + k) as usize;
            let mut x = if down(&v, k, d) { v[at + 1] } else { v[at - 1] + 1 };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            v[at] = x;
            if x >= n && x - k >= m {
                let (mut x, mut y, mut removed, mut inserted) = (n, m, vec![], vec![]);
                for d in (1..=d).rev() {
                    let (v, k) = (&trace[d as usize], x - y);
                    if down(v, k, d) {
                        x = v[(off + k + 1) as usize];
                        y = x - k - 1;
                        inserted.insert(0, y as usize);
                    } else {
                        x = v[(off + k - 1) as usize];
                        y = x - k + 1;
                        removed.insert(0, x as usize);
                    }
                }
                return Some((removed, inserted));
            }
        }
    }
    None
}

/// Letting go of what cannot be on the script changes nothing of it: of the scripts that are as short it is the
/// same one, and it is given up at the same number of edits.
#[test]
fn an_edit_is_the_one_the_whole_search_finds() {
    // Numbers that look drawn, the same in every run.
    let mut seed = 7u64;
    let mut draw = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };
    let (mut given_up, mut found) = (0, 0);
    for round in 0..30_000 {
        // Few kinds of line make many scripts as short as each other; many kinds leave lines only one side has.
        let kinds = [1, 2, 3, 5, 12, 60][round % 6];
        let longest = if round % 100 == 0 { 120 } else { 14 };
        let old: Vec<usize> = (0..draw(longest)).map(|_| draw(kinds)).collect();
        let new: Vec<usize> = if round % 2 == 0 {
            (0..draw(longest)).map(|_| draw(kinds)).collect()
        } else {
            // The same text with some of it rewritten, taken out, put in.
            let mut new = vec![];
            for &l in &old {
                match draw(6) {
                    0 => new.push(draw(kinds)),
                    1 => {}
                    2 => new.extend([l, draw(kinds) + kinds]),
                    _ => new.push(l),
                }
            }
            new
        };
        let text = |of: &[usize]| of.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let (old, new) = (text(&old), text(&new));
        let (a, b): (Vec<&str>, Vec<&str>) =
            (old.iter().map(|l| l.as_str()).collect(), new.iter().map(|l| l.as_str()).collect());
        let most = if round % 3 == 0 { draw(12) } else { usize::MAX };
        let expected = if a.is_empty() || b.is_empty() {
            Some(((0..a.len()).collect(), (0..b.len()).collect()))
        } else {
            whole_search(&a, &b, most.min(1_000))
        };
        if expected.is_some() {
            found += 1
        } else {
            given_up += 1
        }
        assert_eq!(shortest_edit(&a, &b, most), expected, "{a:?} → {b:?}, at most {most}");
    }
    assert!(given_up > 500 && found > 20_000, "{given_up} {found}");
}
