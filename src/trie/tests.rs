use super::{ArchivedTree, NodeRef, tree::ROUNDED_TO};
use crate::{Builder, Caps, OwnedTree, SuggestionOptions, Tree};
use insta::*;
use rkyv::rancor;
use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

/// The same numbers each time
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, end: usize) -> usize {
        // xorshift
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % end
    }
}

/// Returns (first_child_pos, node_char, percentile, is_folder, max_child_percentile, is_last_sibling, number)
fn read(tree: &ArchivedTree, pos: usize) -> (usize, char, u16, bool, u16, bool, Option<u32>) {
    let cursor = NodeRef::new(tree, pos);
    (
        cursor.children().map_or(0, |first| first.pos()),
        cursor.char(),
        cursor.percentile(),
        cursor.is_folder(),
        cursor.max_child_percentile(),
        cursor.is_last_sibling(),
        cursor.number(),
    )
}

#[test]
fn test_serialize() {
    let mut generator = Builder::new();
    generator.add_words(vec![
        ("aa", 21),
        ("ab1", 22),
        ("ab2", 23),
        ("add", 24),
        ("aee", 25),
        ("aff", 26),
        ("aff1", 27),
        ("aff2", 28),
        ("aff3", 29),
        ("aft", 30),
        ("agg", 31),
    ]);

    generator.organize_into_folders(3);

    let (tree, numbers) = generator.to_owned_tree();
    // (first_child_pos, node_char, percentile, is_folder, max_child_percentile, is_last_sibling, number)
    assert_eq!(read(&tree, 0), (1, 'a', 0, true, 32, true, None)); // a:
    assert_eq!(read(&tree, 1), (0, 'a', 21, false, 0, false, Some(0))); // aa
    assert_eq!(read(&tree, 2), (7, 'b', 0, true, 24, false, None)); // ab:
    assert_eq!(read(&tree, 3), (9, 'd', 0, false, 24, false, None)); // ad
    assert_eq!(read(&tree, 4), (10, 'e', 0, false, 28, false, None)); // ae
    assert_eq!(read(&tree, 5), (11, 'f', 0, true, 32, false, None)); // af
    assert_eq!(read(&tree, 6), (13, 'g', 0, false, 32, true, None)); // ag
    assert_eq!(read(&tree, 7), (0, '1', 22, false, 0, false, Some(1))); // ab1
    assert_eq!(read(&tree, 8), (0, '2', 23, false, 0, true, Some(2))); // ab2
    assert_eq!(read(&tree, 9), (0, 'd', 24, false, 0, true, Some(3))); // add
    assert_eq!(read(&tree, 10), (0, 'e', 25, false, 0, true, Some(4))); // aee
    assert_eq!(read(&tree, 11), (14, 'f', 26, true, 32, false, Some(5))); // aff
    assert_eq!(read(&tree, 12), (0, 't', 30, false, 0, true, Some(6))); // aft
    assert_eq!(read(&tree, 13), (0, 'g', 31, false, 0, true, Some(7))); // agg
    assert_eq!(read(&tree, 14), (0, '1', 27, false, 0, false, Some(8))); // aff1
    assert_eq!(read(&tree, 15), (0, '2', 28, false, 0, false, Some(9))); // aff2
    assert_eq!(read(&tree, 16), (0, '3', 29, false, 0, true, Some(10))); // aff3

    assert_eq!(numbers, [0, 1, 2, 3, 4, 5, 8, 9, 10, 6, 7]);

    assert_snapshot!(*tree);
}

#[test]
fn test_iter() {
    let mut generator = Builder::new();
    generator.add_words(vec![
        ("aa", 21),
        ("ab1", 22),
        ("ab2", 23),
        ("add", 24),
        ("aee", 25),
        ("aff", 26),
        ("aff1", 27),
        ("aff2", 28),
        ("aff3", 29),
        ("aft", 30),
        ("agg", 31),
    ]);

    generator.organize_into_folders(3);

    let (nodes, _) = generator.to_owned_tree();
    // see snap for test_serialize
    let mut cursor = nodes.root().unwrap();
    assert_eq!(cursor.pos(), 0);
    assert!(!cursor.move_to_next_sibling());
    assert_eq!(cursor.pos(), 0);
    assert_eq!(cursor.char(), 'a');
    assert!(cursor.move_to_sibling_matching('a'));
    assert_eq!(cursor.pos(), 0);
    assert!(!cursor.move_to_sibling_matching('c'));
    assert_eq!(cursor.pos(), 0);
    assert_eq!(cursor.children().map(|c| c.pos()), Some(1));
    assert!(cursor.move_to_first_child());
    assert_eq!(cursor.pos(), 1);
    assert!(cursor.move_to_sibling_matching('e')); // ae
    assert_eq!(cursor.char(), 'e');
}

#[test]
fn test_path() {
    let mut generator = Builder::new();
    let words = vec![
        ("ad1", 2),
        ("ad2", 2),
        ("ad3", 2),
        ("add", 2),
        ("adder", 2),
        ("adder1", 2),
        ("adder2", 2),
        ("addition", 2),
    ];
    generator.add_words(words.clone());
    generator.organize_into_folders(3);
    let (ser, _) = generator.to_owned_tree();
    // assert_snapshot!(generator.root().borrow());
    assert_eq!(ser.path_of("a"), Some("/".to_string()));
    assert_eq!(ser.path_of("ad"), Some("a/".to_string()));
    assert_eq!(ser.path_of("ad1"), Some("ad/".to_string()));
    assert_eq!(ser.path_of("ad2"), Some("ad/".to_string()));
    assert_eq!(ser.path_of("ad3"), Some("ad/".to_string()));
    assert_eq!(ser.path_of("add"), Some("ad/".to_string()));
    assert_eq!(ser.path_of("adder"), Some("adde/".to_string()));
    assert_eq!(ser.path_of("adder1"), Some("adde/".to_string()));
    assert_eq!(ser.path_of("adder2"), Some("adde/".to_string()));
    assert_eq!(ser.path_of("addi"), Some("add/".to_string()));
    assert_eq!(ser.path_of("addit"), Some("add/".to_string()));
    assert_eq!(ser.path_of("addition"), Some("add/".to_string()));
}

#[test]
fn test_folders_and_words() {
    let mut generator = Builder::new();
    generator.add_words(vec![
        ("add", 2),
        ("adder", 2),
        ("aardvark", 2),
        ("apple", 2),
        ("addition", 2),
        ("ape", 2),
        ("app", 2),
    ]);

    generator.organize_into_folders(3);
    let (ser, _) = generator.to_owned_tree();
    // assert_snapshot!(generator.root().borrow());

    assert_eq!(
        ser.root().unwrap().content_of("a"),
        vec![
            "aardvark.".to_string(),
            "ad/".to_string(),
            "ap/".to_string()
        ]
    );
    assert_eq!(
        ser.root().unwrap().content_of("ad"),
        vec![
            "add.".to_string(),
            "addition.".to_string(),
            "adder.".to_string(),
        ]
    );
    assert_eq!(
        ser.root().unwrap().content_of("ap"),
        vec!["ape.".to_string(), "app.".to_string(), "apple.".to_string(),]
    );
    assert_eq!(ser.root().unwrap().content_of(""), vec!["a/".to_string(),]);
}

/// Words of many scripts, which start with each other more often than random ones would
fn random_words(random: &mut Random, count: usize) -> Vec<String> {
    // Latin with accents, Greek, Cyrillic, Devanagari, Thai, Korean, Chinese and emoji
    let scripts = [
        ('a', 26),
        ('à', 30),
        ('α', 24),
        ('а', 32),
        ('अ', 50),
        ('ก', 40),
        ('가', 200),
        ('一', 900),
        ('😀', 40),
        ('a', 3),
    ];
    let mut words: Vec<String> = vec![];
    while words.len() < count {
        let (first, letters) = scripts[random.below(scripts.len())];
        let mut word = match random.below(3) {
            0 if !words.is_empty() => words[random.below(words.len())].clone(),
            _ => String::new(),
        };
        for _ in 0..1 + random.below(6) {
            word.extend(char::from_u32(first as u32 + random.below(letters) as u32));
        }
        words.push(word);
    }
    words
}

/// What the tree has to contain with the percentiles, in its order: first the shorter words
type Reference = BTreeMap<(usize, Vec<char>), u16>;

fn tree_and_reference(words: &[(String, u16)]) -> (OwnedTree, Vec<u32>, Reference) {
    let mut builder = Builder::new();
    let mut reference = Reference::new();
    for (word, percentile) in words {
        builder.add_word(word, *percentile);
        let letters: Vec<char> = word.nfc().collect();
        let highest = reference.entry((letters.len(), letters)).or_default();
        *highest = (*percentile).max(*highest);
    }
    builder.organize_into_folders(10);
    let (tree, numbers) = builder.to_owned_tree();
    (tree, numbers, reference)
}

fn check(words: &[(String, u16)]) {
    let (tree, numbers, reference) = tree_and_reference(words);
    assert_eq!(numbers.len(), words.len());
    for ((word, _), number) in words.iter().zip(numbers) {
        assert_eq!(tree.word(number), Some(word.nfc().collect()));
    }
    assert_eq!(tree.word_count() as usize, reference.len());
    assert_eq!(tree.word(tree.word_count()), None);

    // everything that starts a word, with its next letters and the highest percentile below it
    let mut starts: BTreeMap<Vec<char>, (Vec<char>, u16)> = BTreeMap::new();
    for ((_, letters), percentile) in &reference {
        for i in 0..letters.len() {
            let start = starts.entry(letters[..i].to_vec()).or_default();
            start.0.push(letters[i]);
            start.1 = start.1.max(*percentile);
        }
    }
    for (((_, letters), percentile), number) in reference.iter().zip(0..) {
        let word: String = letters.iter().collect();
        assert_eq!(tree.index_of(&word), Some(number), "{word}");
        assert_eq!(tree.word(number).as_ref(), Some(&word));
        assert_eq!(tree.percentile(number), *percentile, "{word}");
        let node = tree.root().unwrap().find(letters).unwrap();
        assert_eq!(node.word_value(), Some((*percentile, number)));
    }
    for (start, (mut next, highest)) in starts {
        next.sort_unstable();
        next.dedup();
        let first = match start.is_empty() {
            true => tree.root(),
            false => tree.root().unwrap().find(&start).unwrap().children(),
        };
        let mut found = vec![];
        let mut node = first.unwrap();
        loop {
            found.push(node.char());
            if !node.move_to_next_sibling() {
                break;
            }
        }
        assert_eq!(found, next, "{start:?}");
        if !start.is_empty() {
            let node = tree.root().unwrap().find(&start).unwrap();
            let rounded = highest.div_ceil(ROUNDED_TO) * ROUNDED_TO;
            assert_eq!(node.max_child_percentile(), rounded, "{start:?}");
            assert_eq!(node.exact_max_child_percentile(), highest, "{start:?}");
            let text: String = start.iter().collect();
            let is_word = reference.contains_key(&(start.len(), start));
            assert_eq!(tree.index_of(&text).is_some(), is_word);
        }
    }
}

#[test]
fn random_trees_have_the_same_words_as_a_map() {
    let mut random = Random(42);
    for (count, percentiles) in [(1, 1), (2, 2), (30, 5), (500, 200), (5000, 1001)] {
        for _ in 0..3 {
            let words = random_words(&mut random, count).into_iter();
            check(
                &words
                    .map(|word| (word, random.below(percentiles) as u16))
                    .collect::<Vec<_>>(),
            );
        }
    }
}

#[test]
fn only_nodes_with_several_words_store_the_highest_percentile() {
    let words = ["abc", "abcd", "abe", "xy", "xyz", "xyza", "xyzb", "xyzc"];
    let words = words.into_iter().zip([7, 9, 5, 3, 1, 8, 2, 6]);
    let words: Vec<_> = words
        .map(|(word, percentile)| (word.to_string(), percentile))
        .collect();
    check(&words);
    let mut builder = crate::Builder::new();
    builder.add_words(words.iter().map(|(w, p)| (w.as_str(), *p)).collect());
    let (tree, _) = builder.to_owned_tree();
    // below `x` and `xy`, but not below `a`, `ab`, `abc` and `xyz`
    assert_eq!(tree.stored_highest(), 2);
}

#[test]
fn many_different_letters() {
    let letters = (0x4E00..0x4E00 + 1000).filter_map(char::from_u32);
    let words: Vec<_> = letters.map(|c| (format!("{c}a{c}"), 5)).collect();
    check(&words);
    for count in [255, 256, 257, 511, 512] {
        check(&words[..count]);
    }
}

#[test]
fn trees_with_one_word_or_none() {
    for word in ["a", "ab", "한", "a long phrase with the same letters"] {
        check(&[(word.to_string(), 0)]);
        check(&[(word.to_string(), 1000)]);
    }
    let (empty, numbers) = Builder::new().to_owned_tree();
    assert!(numbers.is_empty());
    assert_eq!((empty.index_of("a"), empty.word(0)), (None, None));
    assert_eq!(empty.suggestions("abcd", |_| true), []);
    assert!(empty.similar_words("a").is_empty());
}

/// The letter of a node that doesn't exist
const NO_LETTER: &str = "\u{FFFD}";

#[test]
fn nothing_is_found_in_an_empty_tree() {
    let (empty, _) = Builder::new().to_owned_tree();
    assert!(empty.root().is_none());
    assert_eq!(empty.as_list(usize::MAX, |_, _| true).len(), 0);
    assert!(empty.as_lookup().is_empty());
    assert_eq!(empty.to_string(), "");
    assert_eq!((empty.word_count(), empty.percentile(0)), (0, 0));
    assert_eq!(empty.word(0), None);
    // it has a top folder without content
    assert_eq!(
        empty.path_and_content_of(""),
        Some(("/".to_string(), vec![]))
    );
    for text in ["", "a", "abcd", NO_LETTER, "\u{FFFD}a", "a\u{FFFD}"] {
        if !text.is_empty() {
            assert_eq!(empty.path_and_content_of(text), None, "{text:?}");
        }
        assert_eq!(empty.path_of(&format!("{text}ab")), None, "{text:?}");
        assert_eq!(empty.index_of(text), None);
        assert_eq!(empty.index_of_plain(text), None);
        assert!(empty.similar_words(text).is_empty());
        for similar in [true, false] {
            let options = SuggestionOptions {
                caps: Caps::uniform(64),
                similar,
            };
            assert_eq!(empty.suggestions_with(text, |_| true, options), []);
        }
        assert_eq!(empty.completions(text, |_| true), []);
        assert_eq!(
            empty.corrections_with(text, |_| true, Caps::uniform(64)),
            []
        );
    }
}

#[test]
fn searches_find_all_words_without_folders() {
    let words = [("aa", 1), ("ab", 2), ("ac", 3), ("ad", 4), ("ae", 5)];
    let words = || [&words[..], &[("af", 6), ("agz", 1000)]].concat();
    let build = |organize: bool, later: &[(&str, u16)]| {
        let mut builder = Builder::new();
        builder.add_words(words());
        if organize {
            builder.organize_into_folders(3);
        }
        builder.add_words(later.to_vec());
        builder.to_owned_tree().0
    };
    let completions = |tree: &OwnedTree| {
        let found = tree.completions("a", |_| true).into_iter();
        found
            .map(|s| tree.word(s.number).unwrap())
            .collect::<Vec<_>>()
    };
    let expected = ["agz", "af", "ae", "ad", "ac", "ab"];
    assert_eq!(completions(&build(true, &[])), expected);
    assert_eq!(completions(&build(false, &[])), expected);
    let later = build(true, &[("ahxy", 999)]);
    assert_eq!(completions(&later), ["agz", "ahxy", "af", "ae", "ad", "ac"]);
}

/// Also if they are organized again
#[test]
fn folders_are_those_of_the_last_organizing() {
    let words = [("aa", 1), ("ab", 2), ("aba", 2), ("abb", 2), ("b", 3)];
    let (first, last) = words.split_at(3);
    let mut once = Builder::new();
    once.add_words(words.to_vec());
    once.organize_into_folders(2);
    let mut again = Builder::new();
    again.add_words(first.to_vec());
    again.organize_into_folders(1);
    again.add_words(last.to_vec());
    again.organize_into_folders(2);
    assert_eq!(
        again.to_owned_tree().0.as_bytes(),
        once.to_owned_tree().0.as_bytes()
    );
}

#[test]
fn same_words_have_the_same_number() {
    for percentiles in [(5, 4), (4, 5), (5, 5)] {
        let mut builder = Builder::new();
        builder.add_word("z", 1);
        builder.add_word("\u{e9}", percentiles.0);
        builder.add_word("a", 2);
        builder.add_word("e\u{301}", percentiles.1);
        builder.add_word("z", 0);
        let (tree, numbers) = builder.to_owned_tree();
        assert_eq!(numbers, [1, 2, 0, 2, 1]);
        assert_eq!(tree.word(2).as_deref(), Some("\u{e9}"));
        assert_eq!([0, 1, 2].map(|i| tree.percentile(i)), [2, 1, 5]);
    }
}

#[test]
#[should_panic = "a word has at least one letter"]
fn empty_word() {
    Builder::new().add_word("", 5);
}

/// Each child is after its parent, so this ends also when the data is damaged
#[test]
fn damaged_data_is_harmless() {
    let mut random = Random(3);
    let words = random_words(&mut random, 300).into_iter();
    let words: Vec<_> = words.map(|word| (word, 5)).collect();
    let (tree, ..) = tree_and_reference(&words);
    let mut read = 0;
    for _ in 0..3000 {
        let mut bytes = rkyv::util::AlignedVec::<16>::new();
        bytes.extend_from_slice(tree.as_bytes());
        for _ in 0..1 + random.below(20) {
            let i = random.below(bytes.len());
            // the highest value, or any
            bytes[i] = [0xFF, random.below(256) as u8][random.below(2)];
        }
        // as for a file, where the lengths of the lists are checked
        let Ok(tree) = rkyv::access::<ArchivedTree, rancor::Error>(&bytes) else {
            continue;
        };
        read += 1;
        for (word, _) in words.iter().step_by(50) {
            tree.index_of(word);
            tree.similar_words(word);
            tree.suggestions(word, |_| true);
        }
        for number in (0..tree.word_count()).step_by(30) {
            tree.word(number);
        }
    }
    assert!(read > 300, "{read}");
}

#[test]
fn is_part_of_other_data() {
    #[derive(rkyv::Archive, rkyv::Serialize)]
    struct Language {
        name: String,
        tree: Tree,
    }
    let mut builder = Builder::new();
    builder.add_word("hus", 5);
    let (tree, _) = builder.to_tree();
    let name = "Svenska".to_string();
    let bytes = rkyv::to_bytes::<rancor::Error>(&Language { name, tree }).unwrap();
    let language = rkyv::access::<ArchivedLanguage, rancor::Error>(&bytes).unwrap();
    assert_eq!(language.name, "Svenska");
    assert_eq!(language.tree.index_of("hus"), Some(0));
}

#[test]
#[should_panic = "percentiles are at most 1000"]
fn too_high_percentile() {
    let mut builder = Builder::new();
    builder.add_word("ab", 1001);
    builder.organize_into_folders(10);
    builder.to_tree();
}
