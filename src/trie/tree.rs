use super::{NodeRef, bits::Bits, letters::Letters, levels};
use crate::{Caps, Suggestion, SuggestionOptions, search::NoLedger};
use rkyv::{Archive, Deserialize, Serialize, rancor, util::AlignedVec};
use std::{fmt, ops::Deref};

/// The words as a tree of letters, which [`Builder`](crate::Builder) makes. It's only read in its archived form, so that
/// it can be used directly from a file: see [`ArchivedTree`], and [`Self::to_owned`] for a tree that isn't in a file.
///
/// The nodes are in the order of their depth, with siblings next to each other. So the children of the 5th node that has
/// some are after the 5th last sibling, where the first letters count as one more group of siblings. That's why no
/// positions are stored, and neither are the numbers of the words: those are in the order of the nodes.
#[derive(Archive, Serialize, Deserialize, Default)]
pub struct Tree {
    letters: Letters,
    pub(super) is_last_sibling: Bits,
    pub(super) has_children: Bits,
    pub(super) is_word: Bits,
    pub(super) is_folder: Bits,
    /// The percentiles of the levels below
    levels: Vec<u16>,
    /// The level of each word
    words: Vec<u8>,
    /// For each node that has children, the highest level of the words below it
    highest_below: Vec<u8>,
}

/// The nodes in their order, for making a tree of them
#[derive(Default)]
pub struct NodeList {
    pub letters: Vec<char>,
    pub is_last_sibling: Vec<bool>,
    pub is_folder: Vec<bool>,
    /// Of the words
    pub percentiles: Vec<Option<u16>>,
    /// The highest one of the words below, for nodes that have children
    pub highest_below: Vec<Option<u16>>,
}

impl From<NodeList> for Tree {
    fn from(nodes: NodeList) -> Self {
        let levels = levels::levels(nodes.percentiles.iter().copied().flatten());
        let levels_of = |percentiles: &[Option<u16>]| {
            let percentiles = percentiles.iter().flatten();
            percentiles
                .map(|percentile| levels::level_of(&levels, *percentile))
                .collect()
        };
        let is_some =
            |percentiles: &[Option<u16>]| percentiles.iter().map(Option::is_some).collect();
        Self {
            letters: nodes.letters.as_slice().into(),
            is_last_sibling: nodes.is_last_sibling.into_iter().collect(),
            has_children: is_some(&nodes.highest_below),
            is_word: is_some(&nodes.percentiles),
            is_folder: nodes.is_folder.into_iter().collect(),
            words: levels_of(&nodes.percentiles),
            highest_below: levels_of(&nodes.highest_below),
            levels,
        }
    }
}

impl Tree {
    /// To use the tree without a file
    pub fn to_owned(&self) -> OwnedTree {
        // fails for what can't be archived, which these numbers and letters can
        let mut bytes = rkyv::to_bytes::<rancor::Error>(self).unwrap();
        bytes.shrink_to_fit();
        OwnedTree(bytes)
    }
}

/// A tree that isn't in a file
pub struct OwnedTree(AlignedVec);

impl OwnedTree {
    /// As it would be in a file
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Deref for OwnedTree {
    type Target = ArchivedTree;

    fn deref(&self) -> &ArchivedTree {
        // the bytes are only made by `Tree::to_owned`
        unsafe { rkyv::access_unchecked::<ArchivedTree>(&self.0) }
    }
}

/// The nodes. Damaged data gives wrong results, but nothing outside of it is read, and each child is after its parent.
impl ArchivedTree {
    #[inline]
    pub(super) fn char(&self, pos: usize) -> char {
        self.letters.get(pos)
    }

    #[inline]
    pub(super) fn is_last_sibling(&self, pos: usize) -> bool {
        self.is_last_sibling.get(pos) || pos >= self.letters.len()
    }

    #[inline]
    pub(super) fn last_sibling(&self, pos: usize) -> usize {
        let last = self.is_last_sibling.next(pos);
        last.unwrap_or(pos).min(self.letters.len())
    }

    #[inline]
    pub(super) fn first_child(&self, pos: usize) -> Option<usize> {
        if !self.has_children.get(pos) {
            return None;
        }
        let first = self
            .is_last_sibling
            .position_of(self.has_children.count_before(pos))?
            + 1;
        (first > pos).then_some(first)
    }

    fn parent(&self, pos: usize) -> Option<usize> {
        let group = self.is_last_sibling.count_before(pos);
        let parent = self.has_children.position_of(group.checked_sub(1)?)?;
        (parent < pos).then_some(parent)
    }

    #[inline]
    pub(super) fn max_child_percentile(&self, pos: usize) -> u16 {
        let level = self.highest_below.get(self.has_children.count_before(pos));
        level.map_or(0, |level| self.percentile_of(*level))
    }

    #[inline]
    fn percentile_of(&self, level: u8) -> u16 {
        self.levels
            .get(level as usize)
            .map_or(0, |percentile| percentile.to_native())
    }
}

impl ArchivedTree {
    /// The first one of the first letters
    pub fn root(&self) -> NodeRef<'_> {
        NodeRef::new(self, 0)
    }

    /// The number of words. Their numbers, the `expr_index`, are less than this.
    pub fn word_count(&self) -> u32 {
        self.words.len() as u32
    }

    /// The text of a word, which is [NFC](unicode_normalization::UnicodeNormalization::nfc).
    pub fn word(&self, expr_index: u32) -> Option<String> {
        let mut pos = self.is_word.position_of(expr_index as usize)?;
        let mut letters = vec![self.char(pos)];
        while let Some(parent) = self.parent(pos) {
            letters.push(self.char(parent));
            pos = parent;
        }
        Some(letters.into_iter().rev().collect())
    }

    /// How common a word is. Those of rare words can be a bit lower than what was added, see `levels`.
    #[inline]
    pub fn percentile(&self, expr_index: u32) -> u16 {
        let level = self.words.get(expr_index as usize);
        level.map_or(0, |level| self.percentile_of(*level))
    }

    /// get the path of a word. Used for finding the filesystem path of a word
    /// (for reading wiktionary file)
    pub fn path_and_content_of(&self, prefix: &str) -> Option<(String, Vec<String>)> {
        self.root().path_and_content_of(prefix)
    }

    /// Find the path of the word. Ex: apple -> /a/p
    pub fn path_of(&self, word: &str) -> Option<String> {
        self.root().path_of(word)
    }

    pub fn index_of(&self, word: &str) -> Option<u32> {
        self.root().index_of(word)
    }

    /// Like [`Self::index_of`], but with any kind of apostrophe and hyphen: `didn't` finds
    /// `didn’t`. See [`plain_text`](crate::plain_text).
    pub fn index_of_plain(&self, word: &str) -> Option<u32> {
        self.root().index_of_plain(word)
    }

    /// All words that only differ in upper case, apostrophes or hyphens. First the word itself, then
    /// those that keyboards write like this (`House` can be `house`), then the others. The most common
    /// ones are first in each group. If there are none, then those with other accents: `eleve` gives
    /// `élève`, but only as it isn't a word itself.
    pub fn similar_words(&self, word: &str) -> Vec<u32> {
        self.root().similar_words(word)
    }

    /// Exact match, fuzzy corrections and completions merged into one ranked
    /// list — the combined as-you-type call. Use [`Self::completions`] or
    /// [`Self::corrections`] to pay for only one job.
    pub fn suggestions<F: Fn(u32) -> bool>(
        &self,
        search: &str,
        is_candidate: F,
    ) -> Vec<Suggestion> {
        self.suggestions_with(search, is_candidate, Caps::default())
    }

    /// [`Self::suggestions`] with an explicit correction budget — e.g.
    /// `Caps::uniform(64)` to also surface corrections of valid prefixes.
    pub fn suggestions_with<F: Fn(u32) -> bool>(
        &self,
        search: &str,
        is_candidate: F,
        options: impl Into<SuggestionOptions>,
    ) -> Vec<Suggestion> {
        self.root()
            .suggestions_with_ledger(search, is_candidate, options, &mut NoLedger::default())
    }

    /// Frequency-ranked completions of `prefix` (plus the exact match when
    /// `prefix` is itself a word). Completion-only: no fuzzy correction is run,
    /// so a query that is not an exact prefix of any word returns nothing. Much
    /// cheaper than [`Self::suggestions`] when only autocomplete is wanted.
    pub fn completions<F: Fn(u32) -> bool>(
        &self,
        prefix: &str,
        is_candidate: F,
    ) -> Vec<Suggestion> {
        self.root()
            .completions_with_ledger(prefix, is_candidate, &mut NoLedger::default())
    }

    /// Fuzzy spelling corrections of `search` within the configured edit
    /// distance (plus the exact match when `search` is itself a word).
    /// Correction-only: no completions are appended.
    pub fn corrections<F: Fn(u32) -> bool>(
        &self,
        search: &str,
        is_candidate: F,
    ) -> Vec<Suggestion> {
        self.corrections_with(search, is_candidate, Caps::default())
    }

    /// [`Self::corrections`] with an explicit correction budget. Pass a generous
    /// `Caps::uniform(n)` for exhaustive spell-checking, including of queries that
    /// are themselves valid words (where the default keeps only [`Caps::found`]).
    pub fn corrections_with<F: Fn(u32) -> bool>(
        &self,
        search: &str,
        is_candidate: F,
        caps: Caps,
    ) -> Vec<Suggestion> {
        self.root()
            .corrections_with_ledger(search, is_candidate, caps, &mut NoLedger::default())
    }
}

impl fmt::Display for ArchivedTree {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut vec: Vec<String> = Vec::new();
        tree_dump("", 0, self.root(), &mut vec);
        write!(f, "{}", vec.join("\n"))
    }
}

fn tree_dump(path: &str, level: usize, mut childcursor: NodeRef, tree: &mut Vec<String>) {
    let indent: String = " ".repeat(level);
    loop {
        if childcursor.is_folder() {
            tree.push(format!("{}{}:", indent, childcursor.char()));
        }
        let path = crate::add_to_path(path, childcursor.char());
        if let Some(expr_index) = childcursor.expr_index() {
            tree.push(format!(
                "{}{}    (idx: {}, {}% & max: {}%)",
                indent,
                path,
                expr_index,
                childcursor.percentile(),
                childcursor.max_child_percentile(),
            ));
        }
        let level = level + if childcursor.is_folder() { 1 } else { 0 };
        if let Some(children) = childcursor.children() {
            tree_dump(&path, level, children, tree);
        }
        if !childcursor.move_to_next_sibling() {
            break;
        }
    }
}
