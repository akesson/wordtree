use super::{NodeRef, Suggestion};
use std::cmp::Reverse;
use unicode_normalization::{
    UnicodeNormalization,
    char::{canonical_combining_class, decompose_canonical},
};

/// The letter that has to be typed for `c`: `É` can be typed as `e`, and the curly
/// apostrophe as the straight one.
fn base_letter(c: char) -> char {
    let c = plain(c);
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let c = match lower(c) {
        // Unicode doesn't have these as a letter with an accent
        'ł' => return 'l',
        'ø' => return 'o',
        'đ' => return 'd',
        'ı' => return 'i',
        c => c,
    };
    let mut base = c;
    let mut only_accents = true;
    let mut is_first = true;
    decompose_canonical(c, |part| {
        if is_first {
            base = part;
        } else {
            // not the letters of a Korean syllable
            only_accents &= is_accent(part);
        }
        is_first = false;
    });
    if only_accents { base } else { c }
}

/// One that is a character of its own
fn is_accent(c: char) -> bool {
    // Not the vowels of the scripts of India (0) or the marks that make another Japanese letter (8)
    canonical_combining_class(c) >= 200
}

/// `İ` is two characters in lower case
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The characters that look the same, and that keyboards replace by each other
fn plain(c: char) -> char {
    match c {
        '’' | '‘' | 'ʼ' | '´' | '`' => '\'',
        '\u{2010}' | '\u{2011}' => '-',
        // at the end of a word
        'ς' => 'σ',
        _ => c,
    }
}

/// The text with one kind of apostrophe and hyphen, to compare texts that look the same:
/// `didn’t` and `didn't`.
pub fn plain_text(text: &str) -> String {
    text.chars().map(plain).collect()
}

/// The text in lower case and without accents, with one kind of apostrophe and hyphen: `elevee` for `Élevée`. Words that are
/// sorted by it have `éléphant` and `elevator` near each other, as they are found by [`is_start_of`].
pub fn without_accents(text: &str) -> String {
    let letters = text.nfc().filter(|c| !is_accent(*c));
    letters.map(base_letter).collect()
}

/// If the text could be the start of the word. Upper case doesn't matter and accents can be left out:
/// `eleve` and `élè` are the start of `élève`, but `é` isn't the start of `ensemble`. The last letter
/// can be unfinished, as `한구` when `한국` is typed.
pub fn is_start_of(typed: &str, word: &str) -> bool {
    let mut word = word.nfd().peekable();
    // the Turkish upper case of `i`, where the dot isn't an accent
    let typed = typed.chars().map(|c| if c == 'İ' { 'i' } else { c });
    typed.nfd().all(|typed| {
        while word.next_if(|c| is_accent(*c) && *c != typed).is_some() {}
        // some letters, like `ł`, have an accent that isn't a character of its own
        word.next()
            .is_some_and(|c| is_same_letter(typed, c) || base_letter(c) == lower(plain(typed)))
    })
}

fn is_same_letter(a: char, b: char) -> bool {
    lower(plain(a)) == lower(plain(b)) || is_typed(a, b)
}

/// A typed text in upper case can be for a word in lower case, as keyboards start sentences with
/// it. Not the opposite: `polish` isn't about Poland.
fn is_typed(typed: char, c: char) -> bool {
    let (typed, c) = (plain(typed), plain(c));
    // in Turkish `I` is the upper case of `ı`
    c == typed || c == lower(typed) || (typed, c) == ('I', 'ı')
}

/// Makes the characters of the typed text and the tree comparable for finding typos
#[derive(Clone, Copy)]
pub enum Compare {
    Exact,
    Similar { ignore_case: bool },
}

impl Compare {
    pub fn similar(query: &[char]) -> Self {
        let ignore_case = query.iter().any(|c| *c != lower(*c));
        Self::Similar { ignore_case }
    }

    #[inline]
    pub fn apply(self, c: char) -> char {
        match self {
            Self::Exact => c,
            Self::Similar { ignore_case: true } => lower(plain(c)),
            Self::Similar { ignore_case: false } => plain(c),
        }
    }
}

/// A node that is spelled as the typed text, except for upper case, accents and apostrophes
pub(super) struct SimilarNode<'a> {
    pub node: NodeRef<'a>,
    /// If it could be exactly what was typed, see [`is_typed`]
    pub as_typed: bool,
    /// If it has the same accents
    pub same_letters: bool,
}

impl SimilarNode<'_> {
    /// The word that was typed, if there is no exact one. Like that one, it doesn't have to be a
    /// candidate.
    pub fn typed_word(nodes: &[Self], is_candidate: &impl Fn(u32) -> bool) -> Option<Suggestion> {
        let nodes = nodes.iter().filter(|node| node.as_typed);
        let words = nodes.filter_map(|node| node.node.word_value());
        let (percentile, number) =
            words.max_by_key(|(percentile, i)| (is_candidate(*i), *percentile))?;
        Some(Suggestion::matching(percentile, number))
    }
}

impl<'a> NodeRef<'a> {
    pub(super) fn find_similar(&self, query: &[char]) -> Vec<SimilarNode<'a>> {
        let mut found = Vec::new();
        self.add_similar(query, (true, true), &mut found);
        found
    }

    /// See [`crate::ArchivedTree::similar_words`]
    pub(crate) fn similar_words(&self, text: &str) -> Vec<u32> {
        let query: Vec<char> = text.chars().collect();
        let exact = self.clone().index_of(text);
        let similar = self.find_similar(&query).into_iter();
        let mut words: Vec<_> = similar
            .filter_map(|similar| {
                let (percentile, number) = similar.node.word_value()?;
                let is_exact = exact == Some(number);
                let order = (is_exact, similar.as_typed, percentile);
                Some((similar.same_letters, order, number))
            })
            .collect();
        if words.iter().any(|(same_letters, ..)| *same_letters) {
            words.retain(|(same_letters, ..)| *same_letters);
        }
        words.sort_by_key(|(_, order, _)| Reverse(*order));
        words.into_iter().map(|word| word.2).collect()
    }

    /// The word that looks the same, see [`plain_text`]. The most common one if there are several.
    pub(crate) fn index_of_plain(&self, text: &str) -> Option<u32> {
        let chars: Vec<char> = text.chars().map(plain).collect();
        self.plain_word(&chars).map(|(_, number)| number)
    }

    fn plain_word(&self, chars: &[char]) -> Option<(u16, u32)> {
        let (first, rest) = chars.split_first()?;
        let mut node = *self;
        let mut best = None;
        loop {
            if plain(node.char()) == *first {
                best = best.max(if rest.is_empty() {
                    node.word_value()
                } else {
                    node.children().and_then(|below| below.plain_word(rest))
                });
            }
            if !node.move_to_next_sibling() {
                return best;
            }
        }
    }

    fn add_similar(
        &self,
        query: &[char],
        (as_typed, same_letters): (bool, bool),
        found: &mut Vec<SimilarNode<'a>>,
    ) {
        let Some((typed, rest)) = query.split_first() else {
            return;
        };
        let base = base_letter(*typed);
        let mut node = *self;
        loop {
            let c = node.char();
            if base_letter(c) == base {
                let as_typed = as_typed && is_typed(*typed, c);
                let same_letters = same_letters && is_same_letter(*typed, c);
                if rest.is_empty() {
                    found.push(SimilarNode {
                        node,
                        as_typed,
                        same_letters,
                    });
                } else if let Some(children) = node.children() {
                    children.add_similar(rest, (as_typed, same_letters), found);
                }
            }
            if !node.move_to_next_sibling() {
                return;
            }
        }
    }
}
