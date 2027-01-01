//! Searching text by what a person or an agent types: project memory's `recall`, the steward's
//! `wiki_search` and `search_items` split text into the same terms and rank by the same rule, so
//! a phrase that finds something in one finds it in the others.
//!
//! Only words are matched, without a model: a query that shares no term with a record does not find
//! it. Common words are not taken out, ranking weighs them down. `testdata/search_eval.json` holds
//! queries with the record each must find among the first three: add to it before changing a rule
//! here. The steward's items keep their terms in a table (`steward_items_terms`), so a change to
//! how text is split needs a migration that empties it; the next search fills it again. The sessions
//! it keeps have an index of their own, in their own database: a step there (`janus-steward`'s
//! `sessions::db::STEPS`) makes that anew.

use unicode_normalization::UnicodeNormalization;

/// The terms of `text`, in order and with repeats: NFKC and lowercase first (a full-width `Ｐｏｒｔ`
/// is `port`), then each run of letters and digits is one term, except that Chinese, Japanese
/// and Korean, written without spaces between words, are split into each pair of characters
/// beside each other (a lone character is a term by itself), so 「运行测试」 finds 「测试怎么跑」.
/// Anything else (spaces, punctuation, symbols) only separates terms.
pub fn terms(text: &str) -> Vec<String> {
    let text: String = text.nfkc().collect::<String>().to_lowercase();
    let mut out = vec![];
    let mut run: Vec<char> = vec![];
    let mut cjk = false;
    let end = |run: &mut Vec<char>, cjk: bool, out: &mut Vec<String>| {
        if cjk && run.len() > 1 {
            out.extend(run.windows(2).map(|w| w.iter().collect::<String>()));
        } else if !run.is_empty() {
            out.push(run.iter().collect());
        }
        run.clear();
    };
    for c in text.chars() {
        let here = if is_cjk(c) {
            Some(true)
        } else if c.is_alphanumeric() {
            Some(false)
        } else {
            None
        };
        match here {
            Some(k) if run.is_empty() || k == cjk => {
                cjk = k;
                run.push(c);
            }
            Some(k) => {
                end(&mut run, cjk, &mut out);
                cjk = k;
                run.push(c);
            }
            None => end(&mut run, cjk, &mut out),
        }
    }
    end(&mut run, cjk, &mut out);
    out
}

/// The terms of a query, each once.
pub fn query_terms(query: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    terms(query).into_iter().filter(|t| seen.insert(t.clone())).collect()
}

/// Han, kana and hangul: the scripts written without spaces between words.
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | 0x31F0..=0x31FF // kana
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF // Han
        | 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF // hangul
    )
}

/// How a name matches the letters a person typed to pick it, the better first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hit {
    /// It is them.
    Whole,
    /// It starts with them.
    Start,
    /// The word with this many before it does (words end at `-` `_` `/` `:` `.` and a space).
    Word(usize),
    /// They are in it, after this many bytes.
    Inside(usize),
    /// They are in it in order, this many bytes of others between them where they are closest.
    Letters(usize),
}

/// How `name` matches `typed`, both lowercase; `None` when it does not.
pub fn hit(name: &str, typed: &str) -> Option<Hit> {
    if let Some(rest) = name.strip_prefix(typed) {
        return Some(if rest.is_empty() { Hit::Whole } else { Hit::Start });
    }
    let apart = apart(name, typed)?;
    let words = name.split(|c: char| "-_/:. ".contains(c)).filter(|w| !w.is_empty());
    if let Some(at) = words.into_iter().position(|w| w.starts_with(typed)) {
        return Some(Hit::Word(at));
    }
    Some(name.find(typed).map_or(Hit::Letters(apart), Hit::Inside))
}

/// The bytes of other letters between those of `typed` in `name`, in order: from where the first place they
/// end is, back to the nearest start. `None` when they are not all there.
fn apart(name: &str, typed: &str) -> Option<usize> {
    let mut left = typed.chars().peekable();
    let end = name.char_indices().find_map(|(at, c)| {
        left.next_if_eq(&c)?;
        left.peek().is_none().then_some(at + c.len_utf8())
    })?;
    let mut back = typed.chars().rev().peekable();
    let start = name[..end].char_indices().rev().find_map(|(at, c)| {
        back.next_if_eq(&c)?;
        back.peek().is_none().then_some(at)
    })?;
    Some((end - start).saturating_sub(typed.len()))
}

/// How much a term found in each part of a record counts: its title, the line that says what it
/// is about (a memory's hook, a page's summary), and the rest.
pub const TITLE: f64 = 3.0;
pub const HOOK: f64 = 2.0;
pub const BODY: f64 = 1.0;

/// BM25's saturation and length normalization, at their usual values.
const K1: f64 = 1.2;
const B: f64 = 0.75;

/// The records that match `query`, best first, as (index in `docs`, score): a record matches when
/// any term of the query is in it. Each record is its parts with how much a term there counts
/// ([`TITLE`], [`HOOK`], [`BODY`]); the score is BM25 over the parts weighted that way (BM25F), so
/// a term few records have counts more than one most have, and a long record does not win by
/// length. Records that score the same keep the order they came in.
pub fn rank(query: &str, docs: &[Vec<(f64, &str)>]) -> Vec<(usize, f64)> {
    let query = query_terms(query);
    if query.is_empty() || docs.is_empty() {
        return vec![];
    }
    // Per record: the weighted count of each query term, and the weighted length.
    let counted: Vec<(Vec<f64>, f64)> = docs
        .iter()
        .map(|parts| {
            let mut tf = vec![0.0; query.len()];
            let mut len = 0.0;
            for (w, text) in parts {
                for t in terms(text) {
                    len += w;
                    if let Some(i) = query.iter().position(|q| *q == t) {
                        tf[i] += w;
                    }
                }
            }
            (tf, len)
        })
        .collect();
    let n = docs.len() as f64;
    let avg = (counted.iter().map(|(_, len)| len).sum::<f64>() / n).max(1.0);
    let idf: Vec<f64> = (0..query.len())
        .map(|i| {
            let df = counted.iter().filter(|(tf, _)| tf[i] > 0.0).count() as f64;
            (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
        })
        .collect();
    let mut found: Vec<(usize, f64)> = counted
        .iter()
        .enumerate()
        .filter(|(_, (tf, _))| tf.iter().any(|f| *f > 0.0))
        .map(|(d, (tf, len))| {
            let norm = K1 * (1.0 - B + B * len / avg);
            let score = tf.iter().zip(&idf).map(|(f, idf)| idf * f * (K1 + 1.0) / (f + norm)).sum();
            (d, score)
        })
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found
}

/// The terms of `text` as one line, for a full-text index that splits at spaces (the steward's
/// items): the index then holds the same terms [`terms`] gives.
pub fn indexed(text: &str) -> String {
    terms(text).join(" ")
}

/// A full-text query (SQLite FTS5) that matches any of the query's terms, each quoted.
pub fn fts_query(query: &str) -> Option<String> {
    let q = query_terms(query);
    (!q.is_empty())
        .then(|| q.iter().map(|t| format!("\"{}\"", t.replace('"', "\"\""))).collect::<Vec<_>>().join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_matched_as_people_type_it() {
        assert!(Hit::Whole < Hit::Start && Hit::Start < Hit::Word(0) && Hit::Word(9) < Hit::Inside(1));
        assert!(Hit::Word(1) < Hit::Word(2) && Hit::Inside(9) < Hit::Letters(0));
        for (name, typed, how) in [
            ("main.rs", "main.rs", Some(Hit::Whole)),
            ("main.rs", "ma", Some(Hit::Start)),
            ("main.rs", "", Some(Hit::Start)),
            ("pr-review", "rev", Some(Hit::Word(1))),
            ("startview", "view", Some(Hit::Inside(5))),
            ("startview.swift", "stvi", Some(Hit::Letters(3))),
            ("sxxxstvi", "svi", Some(Hit::Letters(1))),
            ("预算终稿.md", "预终", Some(Hit::Letters(3))),
            ("main.rs", "niam", None),
            ("", "a", None),
        ] {
            assert_eq!(hit(name, typed), how, "{name} {typed}");
        }
    }

    #[test]
    fn terms_split_words_and_pair_cjk() {
        assert_eq!(terms("运行测试, Port"), ["运行", "行测", "测试", "port"]);
        assert_eq!(terms("  空闲 端口 "), ["空闲", "端口"], "two characters are one pair");
        assert_eq!(terms("用 just-e2e 跑"), ["用", "just", "e2e", "跑"], "a lone character is a term");
        assert_eq!(terms("测试7878端口"), ["测试", "7878", "端口"], "digits are a run of their own");
        assert_eq!(terms("Ｐｏｒｔ　８０８０"), ["port", "8080"], "full-width folds to the usual form");
        assert_eq!(terms("リリース手順"), ["リリ", "リー", "ース", "ス手", "手順"]);
        assert!(terms("。，!?").is_empty());
    }

    #[test]
    fn rank_puts_rare_terms_and_titles_first() {
        let docs = vec![
            vec![(TITLE, "发布流程"), (BODY, "先打标签再推送")],
            vec![(TITLE, "测试端口"), (BODY, "测试别用 7878，那是开发服务的端口")],
            vec![(TITLE, "代码风格"), (BODY, "提交前跑 lint，测试也要过")],
        ];
        let ids = |q: &str| rank(q, &docs).into_iter().map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(ids("端口被占用"), [1]);
        assert_eq!(ids("测试")[0], 1, "in the title and twice in the body");
        assert_eq!(ids("怎么发布"), [0], "one term found is enough");
        assert!(ids("数据库").is_empty());
        assert!(ids("").is_empty());
    }

    #[test]
    fn fts_queries_quote_each_term() {
        assert_eq!(fts_query("运行测试 \"x\"").as_deref(), Some("\"运行\" OR \"行测\" OR \"测试\" OR \"x\""));
        assert_eq!(fts_query("，"), None);
    }

    /// The evaluation set: records like project memories and wiki items, and queries in Chinese and
    /// English each with the record it is after, which has to be among the first three found.
    #[test]
    fn evaluation_set_finds_what_each_query_is_after() {
        let set: serde_json::Value = serde_json::from_str(include_str!("../../../testdata/search_eval.json"))
            .expect("the evaluation set is JSON");
        let records = set["records"].as_array().unwrap();
        let docs: Vec<Vec<(f64, &str)>> = records
            .iter()
            .map(|r| {
                vec![
                    (TITLE, r["title"].as_str().unwrap()),
                    (HOOK, r["hook"].as_str().unwrap_or("")),
                    (BODY, r["body"].as_str().unwrap_or("")),
                ]
            })
            .collect();
        let queries = set["queries"].as_array().unwrap();
        assert!(queries.len() >= 100, "about a hundred queries");
        let mut missed = vec![];
        for q in queries {
            let (text, want) = (q["q"].as_str().unwrap(), q["want"].as_str().unwrap());
            let top: Vec<&str> =
                rank(text, &docs).into_iter().take(3).map(|(i, _)| records[i]["id"].as_str().unwrap()).collect();
            if !top.contains(&want) {
                missed.push(format!("{text} → {want}, found {top:?}"));
            }
        }
        assert!(missed.is_empty(), "queries that missed:\n{}", missed.join("\n"));
    }
}
