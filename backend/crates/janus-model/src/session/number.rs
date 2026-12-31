//! What agents and the person call a question, an approval or a form: `#4`. Which one that is
//! depends on where it is said; the number is given and looked up in `janus_kernel::records::numbers`.

/// Request `n` as it is written.
pub fn named(n: i64) -> String {
    format!("#{n}")
}

/// The number `s` names, when it is one and nothing else: `#4`, also with a full-width sign. A bare
/// number is none, as other things are counted too.
pub fn of(s: &str) -> Option<i64> {
    let digits = s.trim().strip_prefix(['#', '＃'])?.trim_start();
    digits.bytes().all(|b| b.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
}

/// Whether `s` is how a subtask or a critique is numbered: `T3`, `C1`.
pub fn of_subtask(s: &str) -> bool {
    s.strip_prefix(['T', 'C']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_read_only_with_its_sign() {
        assert_eq!(of(&named(4)), Some(4));
        assert_eq!(of(" ＃ 12 "), Some(12));
        for other in ["4", "#", "#4a", "#-4", "#4 #5", "T1", "r_4", "q-lead-1", "#99999999999999999999"] {
            assert_eq!(of(other), None, "{other}");
        }
    }
}
