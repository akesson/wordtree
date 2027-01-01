//! Layer 6 — guard the behaviour we must not break (substitution/transposition
//! recall) and pin the behaviour we just fixed (mid-word indels). Recall here
//! mirrors the `comparisons` study: the target counts as recalled if it appears
//! in *any* suggestion kind (a trailing-delete typo, for instance, surfaces the
//! target as an autocomplete Extension, not a Spelling).

use super::{SV, sv_rows};
use crate::{Caps, test_tree::TestTree};

#[derive(Clone, Copy)]
enum Edit {
    Delete,
    Insert,
    Substitute,
    Transpose,
}

/// One deterministic edit at the word's midpoint (matches
/// `comparisons::apply_edit`). `None` when the edit can't be formed.
fn apply_edit(word: &str, kind: Edit) -> Option<String> {
    let cs: Vec<char> = word.chars().collect();
    let n = cs.len();
    if n < 4 {
        return None;
    }
    let mid = n / 2;
    let mut o = cs.clone();
    match kind {
        Edit::Delete => {
            o.remove(mid);
        }
        Edit::Insert => {
            o.insert(mid, 'x');
        }
        Edit::Substitute => o[mid] = if cs[mid] == 'x' { 'y' } else { 'x' },
        Edit::Transpose => {
            if cs[mid - 1] == cs[mid] {
                return None;
            }
            o.swap(mid - 1, mid);
        }
    }
    Some(o.into_iter().collect())
}

/// Top-`n` fixture words of length 5..=12, most frequent first.
fn sample_words(n: usize) -> Vec<String> {
    let mut rows: Vec<(String, u16)> = sv_rows()
        .into_iter()
        .filter(|(w, _, _)| {
            let len = w.chars().count();
            (5..=12).contains(&len) && w.chars().all(|c| c.is_ascii_lowercase())
        })
        .map(|(w, p, _)| (w, p))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    rows.into_iter().take(n).map(|(w, _)| w).collect()
}

/// (recalled, total) for one edit kind over the sample.
fn recall(kind: Edit, words: &[String]) -> (usize, usize) {
    let mut hits = 0;
    let mut total = 0;
    for w in words {
        if let Some(typo) = apply_edit(w, kind) {
            total += 1;
            if all_words(&SV.0, &typo).iter().any(|g| g == w) {
                hits += 1;
            }
        }
    }
    (hits, total)
}

#[test]
fn substitution_and_transposition_recall_stays_perfect() {
    let words = sample_words(80);
    let (sh, st) = recall(Edit::Substitute, &words);
    let (th, tt) = recall(Edit::Transpose, &words);
    eprintln!("substitute {sh}/{st}  transpose {th}/{tt}");
    assert_eq!(sh, st, "substitution recall regressed: {sh}/{st}");
    assert_eq!(th, tt, "transposition recall regressed: {th}/{tt}");
}

#[test]
fn indel_recall_is_now_high() {
    // The headline fix: delete was ~6% and insert 0% before. They are now high
    // (bounded only by the top-k frequency cap, not by the old algorithmic gap).
    let words = sample_words(80);
    let (dh, dt) = recall(Edit::Delete, &words);
    let (ih, it) = recall(Edit::Insert, &words);
    eprintln!("delete {dh}/{dt}  insert {ih}/{it}");
    assert!(dh * 2 > dt, "delete recall still low: {dh}/{dt}");
    assert!(ih * 2 > it, "insert recall still low: {ih}/{it}");
}

#[test]
fn apple_example_corrects_all_four_edit_kinds() {
    // The README's own example, with the indel assertions now POSITIVE (they were
    // documented as failing before the rewrite).
    let tree = super::tree_of(&[("apple", 99, 1), ("apply", 80, 2), ("apricot", 50, 3)]);
    let words = |q: &str| -> Vec<String> { super::corrections(&tree, q) };
    assert!(words("appel").contains(&"apple".to_string()), "transpose");
    assert!(words("applr").contains(&"apple".to_string()), "substitute");
    assert!(
        words("aple").contains(&"apple".to_string()),
        "delete (was broken)"
    );
    assert!(
        words("appale").contains(&"apple".to_string()),
        "insert (was broken)"
    );
}

/// Only the words that start with the corrected text are completions of it.
#[test]
fn siblings_of_a_correction_are_not_completions() {
    let tree = super::tree_of(&[
        ("algeria", 500, 1),
        ("algerian", 400, 2),
        ("algerie", 900, 3),
        ("algeripithecus", 800, 4),
    ]);
    assert_eq!(all_words(&tree, "algeira"), ["algeria", "algerian"]);
}

/// `abot` is one edit from both `abou` and `about`, so `about` is a correction and
/// a completion. `above` is as frequent, so it was sorted between them.
#[test]
fn a_correction_is_not_repeated_as_a_completion() {
    let tree = super::tree_of(&[
        ("about", 900, 1),
        ("above", 900, 2),
        ("abbot", 900, 3),
        ("abouts", 100, 4),
    ]);
    assert_eq!(
        sorted(all_words(&tree, "abot")),
        ["abbot", "about", "abouts", "above"]
    );
}

/// Also when the typed text is the start of a word.
#[test]
fn a_correction_of_a_valid_prefix_is_not_repeated() {
    let words_ = [("ba", 10), ("bad", 900), ("baby", 900), ("bat", 900)];
    let rest = [("bag", 900), ("bay", 900), ("bar", 900), ("bank", 900)];
    let rows = words_.iter().chain(&rest).enumerate();
    let rows: Vec<_> = rows.map(|(i, (w, p))| (*w, *p, i as u32 + 1)).collect();
    let found = all_words(&super::tree_of(&rows), "ba");
    let mut unique = sorted(found.clone());
    unique.dedup();
    // and no place is lost to a duplicate
    assert_eq!((found.len(), unique.len()), (6, 6), "{found:?}");
}

/// The number of corrections is limited for a short text, but not if there are free places.
#[test]
fn corrections_fill_the_free_places() {
    let words = ["axx", "bxx", "cxx", "dxx", "exx", "fxx", "gxx"];
    let rows = words.iter().zip(1..);
    let rows: Vec<_> = rows.map(|(word, i)| (*word, i as u16 * 100, i)).collect();
    let expected = ["gxx", "fxx", "exx", "dxx", "cxx", "bxx"];
    assert_eq!(all_words(&super::tree_of(&rows), "xxx"), expected);
}

/// More corrections than `Caps` allows don't replace completions.
#[test]
fn corrections_leave_room_for_completions() {
    let words = [
        "qalx", "walx", "zalx", "palx", "nalx", "kalxande", "kalxades", "kalxor", "kalx",
    ];
    let rows = words.iter().zip(1..);
    let rows: Vec<_> = rows
        .map(|(word, i)| (*word, if i < 6 { 900 } else { 950 - i as u16 * 10 }, i))
        .collect();
    let caps = Caps {
        not_found: 3,
        found: 2,
    };
    let found = super::tree_of(&rows).suggestions_with("jalx", |_| true, caps);
    let completions = found.iter().filter(|s| (6..9).contains(&s.expr_index));
    assert_eq!((found.len(), completions.count()), (6, 3));
}

fn all_words(tree: &TestTree, q: &str) -> Vec<String> {
    let found = super::suggestions_of(tree, q).into_iter();
    found.map(|(_, word, _)| word).collect()
}

fn sorted(mut words: Vec<String>) -> Vec<String> {
    words.sort();
    words
}

/// The node of `the` already exists if `they` is added first, which lost the percentile of `the`.
#[test]
fn a_word_keeps_its_percentile_in_any_order() {
    let words = [("the", 999, 0), ("they", 900, 1), ("then", 800, 2)];
    for order in [[0, 1, 2], [1, 0, 2], [1, 2, 0], [2, 1, 0]] {
        let tree = super::tree_of(&order.map(|i: usize| words[i]));
        for (word, percentile, index) in words {
            let found = &tree.suggestions(word, |_| true)[0];
            assert_eq!((found.percentile, found.expr_index), (percentile, index));
        }
        let found = tree.suggestions("th", |_| true);
        let found: Vec<u32> = found.iter().map(|s| s.expr_index).collect();
        assert_eq!(found, [0, 1, 2], "{order:?}");
    }
}

/// The second one is decomposed
#[test]
fn the_better_of_two_that_are_the_same_word() {
    let words = [("\u{e9}t\u{e9}", 900, 0), ("e\u{301}te\u{301}", 100, 1)];
    for words in [[words[0], words[1]], [words[1], words[0]]] {
        let tree = super::tree_of(&words);
        assert_eq!(tree.index_of("\u{e9}t\u{e9}"), Some(0));
        assert_eq!(tree.suggestions("\u{e9}t", |_| true)[0].percentile, 900);
    }
}
