//! Tests for [`SuggestionOptions::similar`]: words that differ from the typed text in upper case,
//! accents or the kind of apostrophe.

use super::{SuggestionType, decode, tree_of};
use crate::{Caps, SuggestionOptions, test_tree::TestTree};
use SuggestionType::{Extension, Matching, Spelling};

const SIMILAR: SuggestionOptions = SuggestionOptions {
    caps: Caps {
        not_found: 3,
        found: 2,
    },
    similar: true,
};

fn found(tree: &TestTree, q: &str, options: SuggestionOptions) -> Vec<(SuggestionType, String)> {
    let found = decode(tree, tree.suggestions_with(q, |_| true, options));
    found
        .into_iter()
        .map(|(kind, word, _)| (kind, word))
        .collect()
}

fn words(tree: &TestTree, q: &str) -> Vec<String> {
    let found = found(tree, q, SIMILAR).into_iter();
    found.map(|(_, word)| word).collect()
}

#[test]
fn upper_case_is_completed_to_both() {
    let tree = tree_of(&[("house", 900, 1), ("Houston", 800, 2), ("hour", 700, 3)]);
    let all = ["house", "Houston", "hour"];
    assert_eq!(words(&tree, "Hou"), all);
    assert_eq!(words(&tree, "HOU"), all);
    assert_eq!(
        found(&tree, "House", SIMILAR)[0],
        (Matching, "house".into())
    );
}

#[test]
fn it_is_an_option() {
    let tree = tree_of(&[("house", 900, 1), ("Houston", 100, 2)]);
    let exact = found(&tree, "Hou", Caps::default().into());
    assert_eq!(exact, [(Extension, "Houston".to_string())]);
}

/// Names don't take the places of the words that start with what was typed.
#[test]
fn lower_case_prefers_lower_case() {
    let mut rows = vec![("Germany", 1000, 1), ("gérant", 1000, 2)];
    let lower = ["germ", "gerbil", "gerund", "gerbera", "geriatric"];
    let lower = lower.iter().zip(3..);
    rows.extend(lower.map(|(word, i)| (*word, 100, i)));
    let found = words(&tree_of(&rows), "ger");
    assert_eq!(found.len(), 6);
    // there is one free place, for either of them
    let others = found.iter().filter(|w| !w.starts_with("ger")).count();
    assert_eq!(others, 1, "{found:?}");
}

#[test]
fn finds_words_typed_without_accents() {
    let rows = [("élève", 500, 1), ("élevé", 400, 2), ("elever", 900, 3)];
    let tree = tree_of(&rows[..2]);
    let expected = [(Spelling, "élève".into()), (Spelling, "élevé".into())];
    assert_eq!(found(&tree, "eleve", SIMILAR), expected);
    assert_eq!(found(&tree, "Eleve", SIMILAR), expected);
    // with the wrong accents
    assert_eq!(words(&tree, "élevè")[0], "élève");

    // it can also be the start of another word
    let tree = tree_of(&rows);
    assert_eq!(words(&tree, "eleve"), ["elever", "élève", "élevé"]);
    assert_eq!(words(&tree, "Élev"), ["élevé", "elever", "élève"]);
}

#[test]
fn the_typed_word_is_first() {
    let tree = tree_of(&[("hal", 10, 1), ("häl", 900, 2), ("hål", 800, 3)]);
    assert_eq!(words(&tree, "hal"), ["hal", "häl", "hål"]);
    assert_eq!(found(&tree, "hal", SIMILAR)[0].0, Matching);
}

#[test]
fn finds_either_apostrophe() {
    let curly = tree_of(&[("don’t", 500, 1), ("donut", 900, 2)]);
    assert_eq!(words(&curly, "don't"), ["don’t", "donut"]);
    let straight = tree_of(&[("don't", 500, 1), ("donut", 900, 2)]);
    assert_eq!(words(&straight, "don’t"), ["don't", "donut"]);
    assert_eq!(words(&straight, "Don’")[0], "don't");
    assert_eq!(words(&straight, "don`t")[0], "don't");
}

#[test]
fn corrects_typos_at_the_start_of_a_sentence() {
    let tree = tree_of(&[("house", 900, 1), ("Boston", 800, 2)]);
    assert_eq!(words(&tree, "Huose"), ["house"]);
    assert_eq!(words(&tree, "Bostno"), ["Boston"]);
}

/// Without translations it isn't a candidate, but it isn't misspelled either.
#[test]
fn the_word_that_is_typed_does_not_have_to_be_a_candidate() {
    let tree = tree_of(&[("didn’t", 500, 1), ("élève", 400, 2)]);
    let count = |q| tree.suggestions_with(q, |_| false, SIMILAR).len();
    assert_eq!([count("didn't"), count("Didn't")], [1, 1]);
    // that would be a guess
    assert_eq!(count("eleve"), 0);
}

/// `th` is the start of `the`, so it isn't a misspelled `Th`.
#[test]
fn a_rare_name_is_not_before_the_common_words() {
    let tree = tree_of(&[("the", 999, 1), ("that", 998, 2), ("Th", 50, 3)]);
    assert_eq!(words(&tree, "th"), ["the", "that", "Th"]);
    assert_eq!(words(&tree, "Th")[0], "Th");
    let tree = tree_of(&[("the", 999, 1), ("Hte", 5, 2)]);
    assert_eq!(words(&tree, "hte"), ["the", "Hte"]);
}

/// Also with the default options, which have more corrections than there are places.
#[test]
fn similar_words_are_not_replaced_by_rarer_corrections() {
    let mut rows = vec![("hälla", 990, 1), ("hålla", 980, 2)];
    let others = [
        "halva", "halka", "malla", "kalla", "galla", "palla", "balla",
    ];
    rows.extend(others.iter().zip(3..).map(|(word, i)| (*word, 100, i)));
    let options = SuggestionOptions {
        similar: true,
        ..Default::default()
    };
    let found = found(&tree_of(&rows), "halla", options);
    assert_eq!(
        (found[0].1.as_str(), found[1].1.as_str()),
        ("hälla", "hålla")
    );
}

/// Also if everything else is more common.
#[test]
fn a_word_in_lower_case_always_has_a_place() {
    let mut rows = vec![("To", 0, 1), ("to", 0, 2)];
    let others = ["top", "tom", "toe", "tone", "total", "touch", "tour"];
    rows.extend(others.iter().zip(3..).map(|(word, i)| (*word, 500, i)));
    let found = words(&tree_of(&rows), "To");
    assert_eq!(found[0], "To");
    assert!(found.contains(&"to".to_string()), "{found:?}");
    assert_eq!(found.len(), 6);
}

/// The variants of the typed text don't take the places of the corrections.
#[test]
fn completes_corrections_besides_variants() {
    let tree = tree_of(&[
        ("hälaren", 500, 1),
        ("hålaren", 500, 2),
        ("hàlaren", 500, 3),
        ("halkande", 400, 4),
    ]);
    assert_eq!(words(&tree, "hala").len(), 4);
}

/// The vowels are combining characters, but not accents.
#[test]
fn letters_of_other_scripts_are_not_accents() {
    let tree = tree_of(&[("কোন", 500, 1), ("কেন", 400, 2)]);
    assert_eq!(words(&tree, "কে"), ["কেন"]);
    let tree = tree_of(&[("が", 500, 1), ("か", 400, 2)]);
    assert_eq!(words(&tree, "か"), ["か"]);
}

#[test]
fn a_similar_word_only_takes_one_place() {
    let rows = [("Bob", 900, 1), ("bop", 800, 2), ("rob", 700, 3)];
    assert_eq!(words(&tree_of(&rows), "bob"), ["Bob", "bop", "rob"]);
    let rest = ["parisa", "parisb", "parisc", "parisd", "parise", "parisf"];
    let mut rows = vec![("Paris", 900, 1)];
    rows.extend(rest.iter().zip(2..).map(|(word, i)| (*word, 100, i)));
    assert_eq!(words(&tree_of(&rows), "paris").len(), 6);
}

#[test]
fn an_accent_does_not_hide_the_corrections() {
    let rows = [("hello", 900, 1), ("hellos", 800, 2), ("héloïse", 100, 3)];
    assert_eq!(
        words(&tree_of(&rows), "helo"),
        ["hello", "hellos", "héloïse"]
    );
}

#[test]
fn letters_that_have_no_separate_accent() {
    let tree = tree_of(&[("Łódź", 500, 1), ("smørrebrød", 400, 2), ("đi", 300, 3)]);
    assert_eq!(words(&tree, "lodz"), ["Łódź"]);
    assert_eq!(words(&tree, "smorrebrod"), ["smørrebrød"]);
    assert_eq!(words(&tree, "di"), ["đi"]);
}

#[test]
fn greek_in_upper_case() {
    let tree = tree_of(&[("λόγος", 500, 1)]);
    assert_eq!(words(&tree, "ΛΌΓΟΣ"), ["λόγος"]);
    assert_eq!(words(&tree, "ΛΟΓΟΣ"), ["λόγος"]);
}

/// They consist of letters, as `é` of `e` and an accent, but aren't similar.
#[test]
fn korean_syllables_are_not_accents() {
    let tree = tree_of(&[("한국", 500, 1), ("하늘", 400, 2)]);
    assert_eq!(words(&tree, "하"), ["하늘"]);
    assert_eq!(words(&tree, "한국"), ["한국"]);
}

/// `İ` is two characters in lower case.
#[test]
fn turkish_letters() {
    let tree = tree_of(&[("İstanbul", 500, 1)]);
    assert_eq!(words(&tree, "istan"), ["İstanbul"]);
    assert_eq!(words(&tree, "İstan"), ["İstanbul"]);
    // `I` is the upper case of `ı`, but other keyboards also type it for `i`
    let tree = tree_of(&[("ısınmak", 500, 1), ("istemek", 400, 2)]);
    assert_eq!(words(&tree, "Is"), ["ısınmak", "istemek"]);
}

#[test]
fn never_returns_duplicates_or_too_many() {
    let (tree, lookup) = (&super::SV.0, &super::SV.1);
    let mut rows: Vec<&str> = lookup.values().map(|e| e.path.as_str()).collect();
    rows.sort();
    let mut checked = 0;
    for word in rows.into_iter().step_by(50) {
        for n in 1..=word.chars().count() {
            let start: String = word.chars().take(n).collect();
            for q in [start.to_uppercase(), start.replace('ä', "a"), start] {
                let found = tree.suggestions_with(&q, |_| true, SIMILAR);
                let mut unique: Vec<u32> = found.iter().map(|s| s.number).collect();
                unique.sort();
                unique.dedup();
                assert!((1..=6).contains(&found.len()), "{q}: {found:?}");
                assert_eq!(unique.len(), found.len(), "{q}: {found:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 1000);
}

#[test]
fn looks_up_words_with_any_apostrophe() {
    let tree = tree_of(&[("didn’t", 500, 1), ("don't", 400, 2), ("don’t", 300, 3)]);
    for text in ["didn't", "didn’t", "didn`t"] {
        assert_eq!(tree.index_of_plain(text), Some(1), "{text}");
    }
    assert_eq!(tree.index_of_plain("don’t"), Some(2));
    for text in ["", "Didn't", "didn", "didn't x", "didnt"] {
        assert_eq!(tree.index_of_plain(text), None, "{text}");
    }
    assert_eq!(crate::plain_text("rock‘n’roll"), "rock'n'roll");
}

#[test]
fn similar_words() {
    let tree = tree_of(&[
        ("tack", 900, 1),
        ("Tack", 300, 2),
        ("täck", 950, 3),
        ("élève", 500, 4),
        ("élevé", 600, 5),
        ("don’t", 700, 6),
        ("don't", 600, 7),
        ("tacka", 990, 8),
        ("Polish", 800, 9),
    ]);
    for (text, expected) in [
        ("tack", vec![1, 2]),
        ("Tack", vec![2, 1]),
        ("TACK", vec![1, 2]),
        ("täck", vec![3]),
        ("tàck", vec![3, 1, 2]),
        ("eleve", vec![5, 4]),
        ("ÉLÈVE", vec![4]),
        ("don't", vec![7, 6]),
        ("don`t", vec![6, 7]),
        // not a name, but it's the only one
        ("polish", vec![9]),
        ("tac", vec![]),
        ("tacks", vec![]),
        ("", vec![]),
    ] {
        assert_eq!(tree.similar_words(text), expected, "{text}");
    }
}

#[test]
fn nothing_is_similar_to_an_empty_text() {
    let tree = tree_of(&[("!", 900, 1), ("a", 800, 2)]);
    assert_eq!(words(&tree, ""), [""; 0]);
}

#[test]
fn is_start_of() {
    for (typed, word) in [
        ("", "a"),
        ("eleve", "élève"),
        ("élè", "élève"),
        ("ELE", "élève"),
        ("ÉL", "élève"),
        ("sie", "Sie"),
        ("d'e", "d’eau"),
        ("Σας", "σασ"),
        ("lodz", "Łódź"),
        // the accent of the first letter is a character of its own
        ("ọna", "ọ\u{300}nà"),
        ("ona", "ọ\u{300}nà"),
        ("ọ\u{300}n", "ọ\u{300}nà"),
        ("한", "한국"),
        ("한구", "한국"),
        ("하", "한국"),
        ("viêt", "việt"),
        ("viẹt", "việt"),
        ("İ", "istanbul"),
        ("IS", "ısı"),
    ] {
        assert!(crate::is_start_of(typed, word), "{typed} {word}");
    }
    for (typed, word) in [
        ("é", "ensemble"),
        ("å", "att"),
        ("élé", "élève"),
        ("eleves", "élève"),
        ("o\u{300}", "ona"),
        ("a", ""),
        ("한가", "한국"),
        ("ł", "lodz"),
        ("viét", "việt"),
        ("हि", "हा"),
    ] {
        assert!(!crate::is_start_of(typed, word), "{typed} {word}");
    }
}

#[test]
fn without_accents() {
    for (text, expected) in [
        ("Élevée", "elevee"),
        ("e\u{301}te\u{301}", "ete"),
        ("ŁÓDŹ", "lodz"),
        ("d’Eau", "d'eau"),
        // the accent of the first letter is a character of its own
        ("ọ\u{300}nà", "ona"),
        ("İstanbul", "istanbul"),
        // these are other letters
        ("한국", "한국"),
        ("が", "が"),
        ("कि", "कि"),
        ("", ""),
    ] {
        assert_eq!(crate::without_accents(text), expected, "{text}");
    }
}
