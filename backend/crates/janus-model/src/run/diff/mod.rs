//! Changes as the person reads them: a subtask's saved diff (`git diff-index -p HEAD`, then a list
//! of new untracked files) file by file, hunk by hunk, with each line's number on both sides; the
//! lines a tool call's edit removed and added, with three lines of context; and a review of a diff
//! written back to an agent as one message. Worked out here once for every client.

use janus_base::git::unquoted;
use janus_base::lang::Lang;
use janus_base::tr;
use rustc_hash::{FxBuildHasher, FxHashMap};
use serde::Serialize;
use std::collections::HashMap;

janus_base::wire_enum! {
    /// What a line of a diff is.
    pub enum LineKind {
        Context = "context",
        Added = "added",
        Removed = "removed",
    }
}

/// One line of a hunk. `id` counts the lines of the whole diff, so a comment names one line.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub id: usize,
    pub kind: LineKind,
    pub text: String,
    /// Its number before the change and after it; none on the side it is not on.
    pub old: Option<usize>,
    pub new: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hunk {
    pub id: usize,
    pub header: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct File {
    pub id: usize,
    pub path: String,
    /// Its hunks, up to `FILE_LINES` lines, when the reading took them (`read`); `None` when it
    /// only counted them.
    pub hunks: Option<Vec<Hunk>>,
    pub added: usize,
    pub removed: usize,
    /// All its lines, shown or not.
    pub lines: usize,
    /// Its lines past `FILE_LINES`, left out of `hunks`; their ids are still counted, so the ids
    /// of later lines do not depend on what is shown.
    pub cut: usize,
    /// A new file Git does not track yet. Its diff is included when Git could read it; otherwise
    /// the output lists its name alone.
    pub untracked: bool,
    /// Not the agent's: what the person had not committed when the chat's copy was made
    /// (`worktrees::CARRIED`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub carried: bool,
}

impl File {
    fn new(id: usize, path: String) -> File {
        File { id, path, hunks: Some(vec![]), added: 0, removed: 0, lines: 0, cut: 0, untracked: false, carried: false }
    }

    /// The lines it shows, by their ids.
    pub fn shown(&self) -> impl Iterator<Item = &Line> {
        self.hunks.iter().flatten().flat_map(|h| &h.lines)
    }
}

/// The heading of the list of untracked files Janus adds after Git's diff.
const UNTRACKED: &str = "# 未跟踪的新文件";

/// The most lines of one file a reading keeps: a window cannot draw a generated file whole.
pub(crate) const FILE_LINES: usize = 2000;
/// The most characters of one line kept; a longer one (minified code) ends in `…`.
const LINE_CHARS: usize = 1000;

/// A saved diff, read file by file from `r` without holding all of it: every file is counted, and
/// `take` decides, once a file is read, whether its hunks stay (`File::hunks`). A diff of hundreds
/// of thousands of files is read in one pass and kept as their counts.
pub fn read(mut r: impl std::io::BufRead, mut take: impl FnMut(&File) -> bool) -> std::io::Result<Vec<File>> {
    let mut files: Vec<File> = vec![];
    let (mut old_n, mut new_n, mut line_id) = (0usize, 0usize, 0usize);
    // The lines of each side the current hunk header (`@@ -a,b +c,d @@`) says are still to come.
    // Until both are read every line is the hunk's, even one that looks like a file header (a
    // removed `-- comment` reads `--- comment`); lines count only inside a hunk.
    let (mut old_left, mut new_left) = (0usize, 0usize);
    let (mut in_untracked, mut carried) = (false, false);
    // A file is decided on once the next one starts, or the diff ends.
    let mut decide = |f: Option<&mut File>| {
        if let Some(f) = f.filter(|f| f.hunks.is_some())
            && !take(f)
        {
            f.hunks = None;
        }
    };
    let mut by_path: HashMap<String, usize> = Default::default();
    let mut buf = vec![];
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let raw = String::from_utf8_lossy(&buf);
        let line = raw.strip_suffix('\n').unwrap_or(&raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        // Between two files; what a file says inside a hunk is its own.
        if line == crate::worktrees::CARRIED && old_left == 0 && new_left == 0 {
            carried = true;
            continue;
        }
        if line == UNTRACKED {
            decide(files.last_mut());
            in_untracked = true;
            by_path = files.iter().map(|f| (f.path.clone(), f.id)).collect();
            continue;
        }
        if in_untracked {
            if line.is_empty() {
                continue;
            }
            let p = unquoted(line);
            // The file's diff is above this list when Git could read it: mark it instead of
            // adding it twice.
            match by_path.get(&p) {
                Some(&i) => files[i].untracked = true,
                None => {
                    let mut f = File::new(files.len(), p);
                    f.untracked = true;
                    by_path.insert(f.path.clone(), f.id);
                    files.push(f);
                }
            }
            continue;
        }
        if line.starts_with("diff --git ") {
            decide(files.last_mut());
            (old_left, new_left) = (0, 0);
            // "diff --git a/x b/x": the b side is the file as it is now. Quoted, both sides are.
            let path = match line.strip_suffix('"').and_then(|l| l.rsplit_once(" \"b/")) {
                Some((_, p)) => unquoted(&format!("\"{p}\"")),
                None => line.rsplit(" b/").next().unwrap_or(line).to_string(),
            };
            files.push(File { carried, ..File::new(files.len(), path) });
            continue;
        }
        let Some(f) = files.last_mut() else { continue };
        if old_left > 0 || new_left > 0 {
            let (kind, old, new) = match line.chars().next() {
                Some('+') if new_left > 0 => (LineKind::Added, None, Some(new_n)),
                Some('-') if old_left > 0 => (LineKind::Removed, Some(old_n), None),
                Some(' ') if old_left > 0 && new_left > 0 => (LineKind::Context, Some(old_n), Some(new_n)),
                // "\\ No newline at end of file".
                _ => continue,
            };
            line_id += 1;
            if old.is_some() {
                (old_n, old_left) = (old_n + 1, old_left - 1);
            }
            if new.is_some() {
                (new_n, new_left) = (new_n + 1, new_left - 1);
            }
            match kind {
                LineKind::Added => f.added += 1,
                LineKind::Removed => f.removed += 1,
                LineKind::Context => {}
            }
            f.lines += 1;
            if f.lines > FILE_LINES {
                f.cut += 1;
                continue;
            }
            let Some(h) = f.hunks.as_mut().and_then(|h| h.last_mut()) else { continue };
            h.lines.push(Line { id: line_id, kind, text: clipped(&line[1..]), old, new });
            continue;
        }
        if let Some(p) = line.strip_prefix("+++ ") {
            // A name with a space in it ends with a tab.
            let p = unquoted(p.strip_suffix('\t').unwrap_or(p));
            if p != "/dev/null" {
                f.path = p.strip_prefix("b/").unwrap_or(&p).to_string();
            }
            continue;
        }
        if line.starts_with("@@") {
            // @@ -a,b +c,d @@ context; a side without ",b" has one line.
            let nums: Vec<&str> = line.split(' ').filter(|s| !s.is_empty()).take(3).collect();
            let side = |s: Option<&&str>| -> (usize, usize) {
                let mut parts = s.and_then(|s| s.get(1..)).unwrap_or("").split(',');
                let start = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                (start, parts.next().map_or(1, |n| n.parse().unwrap_or(0)))
            };
            ((old_n, old_left), (new_n, new_left)) = (side(nums.get(1)), side(nums.get(2)));
            if f.lines < FILE_LINES
                && let Some(hunks) = f.hunks.as_mut()
            {
                hunks.push(Hunk { id: hunks.len(), header: line.to_string(), lines: vec![] });
            }
        }
        // Anything else outside a hunk: a file header ("--- ", "index ", "new file", a mode, a
        // rename), "\\ No newline at end of file", a trailing blank line.
    }
    if !in_untracked {
        decide(files.last_mut());
    }
    Ok(files)
}

/// A line's text as a window can draw it: at most `LINE_CHARS` characters.
fn clipped(text: &str) -> String {
    match text.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

/// One line of an edit as it reads beside its neighbours: `+` added, `-` removed, ` ` kept.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Mark {
    pub mark: &'static str,
    pub text: String,
    /// Its number in the file after the edit, a removed line's the one it had before; none when
    /// nobody said where in the file the edit is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

/// The most lines an edit shows.
const SHOWN_LINES: usize = 600;

/// An edit from `old` to `new` as a conversation shows it: the lines removed and added, each with
/// three lines of context around it, the rest left out; and how many lines it added and removed, as
/// git counts them. One search for the shortest edit serves both: it costs the square of the
/// differences, and a long rewrite was searched twice. `from`: the numbers the first lines of `old`
/// and of `new` have in the file, when that is known.
pub fn edit(old: &str, new: &str, from: Option<(usize, usize)>) -> (Vec<Mark>, (usize, usize)) {
    let (a, b) = lines(old, new);
    let (removed, inserted) = changes(&a, &b, MAX_EDIT);
    let counts = (inserted.iter().filter(|&&x| x).count(), removed.iter().filter(|&&x| x).count());
    (marks(&a, &b, &removed, &inserted, from), counts)
}

/// One stretch of an edit as it is kept on record: what it replaced, what stands there now, and the
/// line of the new text it starts at, counted from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub old: String,
    pub new: String,
    pub line: usize,
    /// How many lines it added and removed in all, when it does not hold all of them.
    pub whole: Option<(usize, usize)>,
}

/// How many pieces' worth of text one edit keeps.
const MOST_PIECES: usize = 4;
/// Beyond this many differences a long text is kept as replaced whole.
const MAX_LONG_EDIT: usize = 1000;

/// An edit from `old` to `new` with no side of a piece longer than `most` bytes. A short one is one
/// piece, as it is; of a long one, such as a whole file an agent reports for a change of one line, only
/// the stretches that changed stay, each with three lines around it. Cut at its start alone, a change
/// further down was not in it.
pub fn pieces(old: &str, new: &str, most: usize) -> Vec<Piece> {
    if old.len() <= most && new.len() <= most {
        return vec![Piece { old: old.into(), new: new.into(), line: 1, whole: None }];
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
    let (removed, inserted) = changes(&a, &b, MAX_LONG_EDIT);
    // Each stretch as the lines of both sides it spans, with what it added and removed.
    let mut spans: Vec<([usize; 4], (usize, usize))> = vec![];
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (out, came) = (i < a.len() && removed[i], j < b.len() && inserted[j]);
        if !out && !came {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let (i2, j2) = (i + usize::from(out), j + usize::from(!out));
        match spans.last_mut().filter(|(s, _)| i <= s[1] + 6) {
            Some((s, n)) => {
                (s[1], s[3]) = (i2, j2);
                *n = (n.0 + usize::from(!out), n.1 + usize::from(out));
            }
            None => spans.push(([i, i2, j, j2], (usize::from(!out), usize::from(out)))),
        }
        (i, j) = (i2, j2);
    }
    let mut kept: Vec<Piece> = vec![];
    let mut room = most * MOST_PIECES;
    for ([i1, i2, j1, j2], (added, gone)) in spans {
        if room == 0
            && let Some(last) = kept.last_mut()
        {
            let (x, y) = last.whole.unwrap_or_else(|| edit(&last.old, &last.new, None).1);
            last.whole = Some((x + added, y + gone));
            continue;
        }
        let before = i1.min(j1).min(3);
        let after = (a.len() - i2).min(b.len() - j2).min(3);
        let (old, all_old) = upto(&a[i1 - before..i2 + after], most);
        let (new, all_new) = upto(&b[j1 - before..j2 + after], most);
        room = room.saturating_sub(old.len() + new.len());
        let whole = (!(all_old && all_new)).then_some((added, gone));
        kept.push(Piece { old, new, line: j1 - before + 1, whole });
    }
    kept
}

/// The first of `lines` that fit in `most` bytes, and whether that is all of them. A first line longer than
/// that is cut.
fn upto(lines: &[&str], most: usize) -> (String, bool) {
    let mut out = String::new();
    for l in lines {
        if out.len() + l.len() > most {
            if out.is_empty() {
                out.push_str(&l[..l.floor_char_boundary(most)]);
                out.push('…');
            }
            return (out, false);
        }
        out.push_str(l);
    }
    (out, true)
}

/// The lines of both sides of an edit. An empty text has none, and the newline that ends a text begins
/// no further line. Where only one of two texts ends in a newline they are pieces of a file, as some
/// agents report an edit, and that newline does begin the next line.
fn lines<'a>(old: &'a str, new: &'a str) -> (Vec<&'a str>, Vec<&'a str>) {
    let ends = old.is_empty() || new.is_empty() || old.ends_with('\n') && new.ends_with('\n');
    let split = |s: &'a str| match s {
        "" => vec![],
        s if ends => s.strip_suffix('\n').unwrap_or(s).split('\n').collect(),
        s => s.split('\n').collect(),
    };
    (split(old), split(new))
}

/// The lines of an edit from `a` to `b` that removed and inserted the lines marked, each with
/// three lines of context around it, the rest left out.
fn marks(a: &[&str], b: &[&str], removed: &[bool], inserted: &[bool], from: Option<(usize, usize)>) -> Vec<Mark> {
    // Each with its place on its own side.
    let mut out: Vec<(&'static str, &str, usize)> = vec![];
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && removed[i] {
            out.push(("-", a[i], i));
            i += 1;
        } else if j < b.len() && inserted[j] {
            out.push(("+", b[j], j));
            j += 1;
        } else {
            if j < b.len() {
                out.push((" ", b[j], j));
            }
            i += 1;
            j += 1;
        }
    }
    (0..out.len())
        .filter(|&k| out[k.saturating_sub(3)..out.len().min(k + 4)].iter().any(|x| x.0 != " "))
        .take(SHOWN_LINES)
        .map(|k| {
            let (mark, text, at) = out[k];
            let line = from.map(|(old, new)| at + if mark == "-" { old } else { new });
            Mark { mark, text: clipped(text.strip_suffix('\r').unwrap_or(text)), line }
        })
        .collect()
}

/// Beyond this many differences the middle of two texts is shown as replaced whole: finding the
/// shortest edit costs the square of it.
const MAX_EDIT: usize = 4000;

/// The shortest edit from `a` to `b` (Myers): which lines of `a` it removes and which of `b` it
/// inserts. The common start and end are taken off first; past `most` differences the middle is
/// replaced whole.
fn changes(a: &[&str], b: &[&str], most: usize) -> (Vec<bool>, Vec<bool>) {
    let mut removed = vec![false; a.len()];
    let mut inserted = vec![false; b.len()];
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (a2, b2) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    match shortest_edit(a2, b2, most) {
        Some((r, i)) => {
            for x in r {
                removed[head + x] = true;
            }
            for y in i {
                inserted[head + y] = true;
            }
        }
        None => {
            removed[head..a.len() - tail].fill(true);
            inserted[head..b.len() - tail].fill(true);
        }
    }
    (removed, inserted)
}

/// The indices removed from `a` and inserted from `b`.
type Script = (Vec<usize>, Vec<usize>);

/// Myers' greedy shortest edit script; none when it would take more than `most` edits.
///
/// Myers follows every diagonal at every number of edits, the square of the differences, though most of
/// them lie too far off to end up in the script. A few changes are found that way before anything else
/// would pay. For more, the lines are numbered, which tells those only one side has: what is left from a
/// point takes at least them, and as many more as the sides then differ in length. Where that is over
/// `goal`, the point is let go. The script is the one the whole search finds, as no point on it is ever
/// let go. The goal starts at the least the edit can take and doubles what it allows over that until it
/// is enough, so the work follows how far the edit strays from the straight way.
fn shortest_edit(a: &[&str], b: &[&str], most: usize) -> Option<Script> {
    if a.is_empty() || b.is_empty() {
        return Some(((0..a.len()).collect(), (0..b.len()).collect()));
    }
    let most = most.min(a.len() + b.len()) as i32;
    // To follow a diagonal one edit further costs less than to number a line.
    match search(a, b, |_, _| 0, most, (a.len() + b.len()) * 3 / 2) {
        Searched::Found(script) => return Some(script),
        Searched::Over => return None,
        Searched::Stopped => {}
    }
    let sides = Sides::new(a, b);
    let least = sides.left(0, 0);
    if least > most {
        return None;
    }
    let mut over = 0;
    loop {
        let goal = most.min(least + over);
        if let Searched::Found(script) =
            search(&sides.a.lines, &sides.b.lines, |x, y| sides.left(x, y), goal, usize::MAX)
        {
            return Some(script);
        }
        if goal == most {
            return None;
        }
        over = (over * 2).max(16);
    }
}

/// Both sides of an edit as numbers, equal where the lines are.
struct Sides {
    a: Side,
    b: Side,
}

struct Side {
    lines: Vec<u32>,
    /// From each line on: how many only this side has, and how many both have.
    left: Vec<(i32, i32)>,
}

impl Side {
    fn new(lines: Vec<u32>, both: impl Fn(u32) -> bool) -> Side {
        let mut left = vec![(0, 0); lines.len() + 1];
        for (i, &l) in lines.iter().enumerate().rev() {
            let (alone, shared) = left[i + 1];
            left[i] = if both(l) { (alone, shared + 1) } else { (alone + 1, shared) };
        }
        Side { lines, left }
    }
}

/// On a diagonal nothing worth following has reached: before any line, and one further still is.
const NOWHERE: i32 = i32::MIN / 2;

/// How far down `a` each diagonal got after each number of edits, for the way back. First comes what is
/// before any edit, as if an insertion led to the start.
struct Trace {
    /// Of each number of edits, the lowest diagonal and where it stands in `x`; every other one follows.
    rows: Vec<(i32, usize)>,
    x: Vec<i32>,
}

impl Trace {
    fn at(&self, row: usize, k: i32) -> i32 {
        let (low, from) = self.rows[row];
        let to = self.rows.get(row + 1).map_or(self.x.len(), |next| next.1);
        let of = &self.x[from..to];
        usize::try_from((k - low) >> 1).ok().and_then(|i| of.get(i)).copied().unwrap_or(NOWHERE)
    }
}

impl Sides {
    fn new<'a>(a: &[&'a str], b: &[&'a str]) -> Sides {
        let mut numbers: FxHashMap<&'a str, u32> =
            FxHashMap::with_capacity_and_hasher(a.len() + b.len(), FxBuildHasher);
        let mut number = |lines: &[&'a str]| -> Vec<u32> {
            let mut one = |l: &&'a str| {
                let next = numbers.len() as u32;
                *numbers.entry(l).or_insert(next)
            };
            lines.iter().map(&mut one).collect()
        };
        let (a, b) = (number(a), number(b));
        // `a` was numbered first: what only `b` has comes after all of it.
        let of_a = a.iter().max().map_or(0, |n| n + 1);
        let mut in_b = vec![false; of_a as usize];
        for &l in b.iter().filter(|&&l| l < of_a) {
            in_b[l as usize] = true;
        }
        Sides { a: Side::new(a, |l| in_b[l as usize]), b: Side::new(b, |l| l < of_a) }
    }

    /// The fewest edits that can still be to come at `x` of `a` and `y` of `b`.
    fn left(&self, x: i32, y: i32) -> i32 {
        let ((a, shared_a), (b, shared_b)) = (self.a.left[x as usize], self.b.left[y as usize]);
        a + b + (shared_a - shared_b).abs()
    }
}

enum Searched {
    Found(Script),
    /// It takes more edits than the goal.
    Over,
    /// Not found in the steps it was given.
    Stopped,
}

/// The script, when it takes no more than `goal` edits and is found in some `steps`. `left` is the fewest
/// edits that can still be to come at a line of `a` and one of `b`.
fn search<T: PartialEq>(a: &[T], b: &[T], left: impl Fn(i32, i32) -> i32, goal: i32, steps: usize) -> Searched {
    let (n, m) = (a.len() as i32, b.len() as i32);
    let mut trace = Trace { rows: vec![(1, 0)], x: vec![0] };
    let (mut low, mut from) = (1, 0);
    for d in 0..=goal {
        let to = trace.x.len();
        trace.x.resize(to + (to - from) + 1, NOWHERE);
        let (before, now) = trace.x.split_at_mut(to);
        let before = &before[from..];
        let (mut k, mut removal) = (low - 1, NOWHERE);
        for (i, reached) in now.iter_mut().enumerate() {
            let insertion = before.get(i).copied().unwrap_or(NOWHERE);
            let mut x = if removal < insertion { insertion } else { removal + 1 };
            let mut y = x - k;
            // Not off an end of a side, nor from nowhere.
            if x as u32 <= n as u32 && y as u32 <= m as u32 {
                while x < n && y < m && a[x as usize] == b[y as usize] {
                    (x, y) = (x + 1, y + 1);
                }
                if x == n && y == m {
                    trace.x.truncate(to);
                    return Searched::Found(back(&trace, n, m));
                }
                if d + left(x, y) <= goal {
                    *reached = x;
                }
            }
            (k, removal) = (k + 2, insertion);
        }
        // Only the ends are let go of: one between two others costs nothing to keep.
        let Some(last) = now.iter().rposition(|&x| x != NOWHERE) else { return Searched::Over };
        let first = now.iter().take_while(|&&x| x == NOWHERE).count();
        trace.x.truncate(to + last + 1);
        (low, from) = (low - 1 + 2 * first as i32, to + first);
        if from > steps {
            return Searched::Stopped;
        }
        trace.rows.push((low, from));
    }
    Searched::Over
}

/// Walk the edits back from the end.
fn back(trace: &Trace, n: i32, m: i32) -> Script {
    let (mut removed, mut inserted) = (vec![], vec![]);
    let (mut x, mut y) = (n, m);
    for row in (1..trace.rows.len()).rev() {
        let k = x - y;
        let (removal, insertion) = (trace.at(row, k - 1), trace.at(row, k + 1));
        if removal < insertion {
            (x, y) = (insertion, insertion - k - 1);
            inserted.push(y as usize);
        } else {
            (x, y) = (removal, removal - k + 1);
            removed.push(x as usize);
        }
    }
    removed.reverse();
    inserted.reverse();
    (removed, inserted)
}

/// One comment of a review: the line it is about, by its id in the parsed diff, and what to do.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Comment {
    pub line: usize,
    pub text: String,
}

/// ChangesOf changes a review is of.
#[derive(Clone, Copy, Debug)]
pub enum ChangesOf<'a> {
    Run,
    Chat,
    Subtask(&'a str),
}

/// A review of a diff as one message to an agent, in `lang`: what it is about, then where each
/// comment is, the line it is on, and what to do. The agent reads the working directory for the rest.
/// Comments on lines the diff does not have are left out.
pub fn message(
    lang: Lang,
    whose: ChangesOf<'_>,
    output: &str,
    files: &[File],
    comments: &[Comment],
    summary: &str,
) -> String {
    let what = match whose {
        ChangesOf::Run => lang.pick("整个任务的改动", "the whole run's changes").to_string(),
        ChangesOf::Chat => lang.pick("副本里的改动", "the changes in the copy").to_string(),
        ChangesOf::Subtask(subtask) => tr!(lang, "{subtask} 的改动", "the changes of {subtask}"),
    };
    let mut out = vec![tr!(
        lang,
        "对{what}（{output}）的审阅意见，请按这些意见修改，改完再逐条说明怎么处理的：",
        "Review comments on {what} ({output}). Make these changes, then say how you handled each one:"
    )];
    let s = summary.trim();
    if !s.is_empty() {
        out.push(tr!(lang, "\n总体意见：{s}", "\nOverall: {s}"));
    }
    // As the review lists them: by file, then by line.
    let mut found: Vec<(&str, &Line, &str)> = files
        .iter()
        .flat_map(|f| f.shown().map(move |l| (f.path.as_str(), l)))
        .flat_map(|(path, l)| comments.iter().filter(move |c| c.line == l.id).map(move |c| (path, l, c.text.as_str())))
        .collect();
    found.sort_by(|a, b| (a.0, a.1.id).cmp(&(b.0, b.1.id)));
    let sep = lang.pick("：", ": ");
    for (path, l, text) in found {
        let at = match (l.new, l.old) {
            (Some(n), _) => tr!(lang, "第 {n} 行", "line {n}"),
            (None, Some(o)) => tr!(lang, "原第 {o} 行（已删除）", "former line {o} (removed)"),
            _ => String::new(),
        };
        let mark = match l.kind {
            LineKind::Added => "+",
            LineKind::Removed => "-",
            LineKind::Context => " ",
        };
        let line = l.text.trim_matches([' ', '\t']);
        out.push(format!("\n- {path} {at}{sep}`{mark}{line}`\n  {text}"));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests;
