//! What changed in a text, line by line: how the history shows a digital employee's instructions
//! changing from one version to the next.

use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use serde::Serialize;

wire_enum! {
    /// What became of a line.
    pub enum LineChange {
        Same = "same",
        Added = "added",
        Removed = "removed",
        /// Unchanged lines far from any change, left out; the line says how many.
        Skipped = "skipped",
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DiffLine {
    pub change: LineChange,
    pub text: String,
}

/// The unchanged lines kept on each side of a change.
const CONTEXT: usize = 2;
/// The most cells the comparison table may have (lines before × lines after, once the lines both
/// begin and end with are set aside); a longer text shows the rest as removed and added whole.
const MAX_CELLS: usize = 4_000_000;

/// How `after` differs from `before`, line by line; empty when they are the same. Unchanged lines
/// away from every change are left out, said in `lang`.
pub fn lines(before: &str, after: &str, lang: Lang) -> Vec<DiffLine> {
    if before == after {
        return vec![];
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (split(before), split(after));
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (mid_a, mid_b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut all: Vec<(LineChange, &str)> = a[..head].iter().map(|l| (LineChange::Same, *l)).collect();
    all.extend(middle(mid_a, mid_b));
    all.extend(a[a.len() - tail..].iter().map(|l| (LineChange::Same, *l)));
    shortened(&all, lang)
}

/// A text's lines; none for an empty text.
fn split(text: &str) -> Vec<&str> {
    if text.is_empty() { vec![] } else { text.split('\n').collect() }
}

/// The lines of `a` and `b`, which share no first or last line, as the fewest lines removed and
/// added (their longest common subsequence kept).
fn middle<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(LineChange, &'a str)> {
    if a.len() * b.len() > MAX_CELLS {
        let removed = a.iter().map(|l| (LineChange::Removed, *l));
        return removed.chain(b.iter().map(|l| (LineChange::Added, *l))).collect();
    }
    // `common[i][j]`: the longest common subsequence of `a[i..]` and `b[j..]`.
    let width = b.len() + 1;
    let mut common = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * width + j] = if a[i] == b[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push((LineChange::Same, a[i]));
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || common[(i + 1) * width + j] >= common[i * width + j + 1]) {
            out.push((LineChange::Removed, a[i]));
            i += 1;
        } else {
            out.push((LineChange::Added, b[j]));
            j += 1;
        }
    }
    out
}

/// `all` with each stretch of unchanged lines more than `CONTEXT` away from a change left out.
fn shortened(all: &[(LineChange, &str)], lang: Lang) -> Vec<DiffLine> {
    let near = |i: usize| {
        let from = i.saturating_sub(CONTEXT);
        let to = (i + CONTEXT + 1).min(all.len());
        all[from..to].iter().any(|(c, _)| *c != LineChange::Same)
    };
    let mut out = vec![];
    let mut skipped = 0;
    for (i, (change, text)) in all.iter().enumerate() {
        if *change == LineChange::Same && !near(i) {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            out.push(skip_line(skipped, lang));
            skipped = 0;
        }
        out.push(DiffLine { change: *change, text: text.to_string() });
    }
    if skipped > 0 {
        out.push(skip_line(skipped, lang));
    }
    out
}

fn skip_line(n: usize, lang: Lang) -> DiffLine {
    DiffLine { change: LineChange::Skipped, text: tr!(lang, "…… {n} 行没变", "… {n} unchanged lines") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(d: &[DiffLine]) -> Vec<String> {
        d.iter()
            .map(|l| {
                let mark = match l.change {
                    LineChange::Same => " ",
                    LineChange::Added => "+",
                    LineChange::Removed => "-",
                    LineChange::Skipped => "~",
                };
                format!("{mark}{}", l.text)
            })
            .collect()
    }

    /// A changed line shows as removed and added, with two unchanged lines on each side; the rest
    /// is counted, not shown. The same text has no changes; from nothing, every line is added.
    #[test]
    fn a_text_is_compared_line_by_line() {
        let before = "1\n2\n3\n4\n5\n6\n7\n8\n9";
        let after = "1\n2\n3\n4\nfive\n6\n7\n8\n9\nten";
        assert_eq!(
            ops(&lines(before, after, Lang::Zh)),
            ["~…… 2 行没变", " 3", " 4", "-5", "+five", " 6", " 7", " 8", " 9", "+ten"]
        );
        assert!(lines("a\nb", "a\nb", Lang::Zh).is_empty());
        assert_eq!(ops(&lines("", "a\nb", Lang::En)), ["+a", "+b"]);
        assert_eq!(ops(&lines("a\nb\nc", "b", Lang::En)), ["-a", " b", "-c"]);
        assert_eq!(
            ops(&lines("x\na\nb\nc\nd\ne\nf\ny", "a\nb\nc\nd\ne\nf", Lang::En)),
            ["-x", " a", " b", "~… 2 unchanged lines", " e", " f", "-y"]
        );
    }

    /// A text too long to compare in full still says what it was and what it became.
    #[test]
    fn a_long_text_is_removed_and_added_whole() {
        let before: Vec<String> = (0..3000).map(|i| format!("a{i}")).collect();
        let after: Vec<String> = (0..3000).map(|i| format!("b{i}")).collect();
        let d = lines(&before.join("\n"), &after.join("\n"), Lang::Zh);
        assert_eq!(d.len(), 6000);
        assert!(d[..3000].iter().all(|l| l.change == LineChange::Removed));
    }
}
