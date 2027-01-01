use super::{NodeRef, bits::Bits, letters::Letters};
use crate::{Caps, Suggestion, SuggestionOptions, search::NoLedger};
use rkyv::{Archive, Deserialize, Serialize, rancor, util::AlignedVec};
use std::{fmt, ops::Deref};

/// The highest percentiles below the nodes are rounded up to a multiple of this, so that they fit in a byte. Never down,
/// as the search skips what is below a node if no word there can be common enough.
pub(super) const ROUNDED_TO: u16 = 4;

/// Nodes with fewer words below have no highest percentile, as those words can be looked at instead. This is so for more
/// than 90% of the nodes of a large language.
const MIN_WORDS: u32 = 4;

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
    /// Of each word
    percentiles: Vec<u16>,
    /// For each node that has children: whether it has a highest percentile, see [`MIN_WORDS`]
    has_highest: Bits,
    /// Of the words below those nodes, see [`ROUNDED_TO`]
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
    /// The number of words below
    pub words_below: Vec<u32>,
}

impl From<NodeList> for Tree {
    fn from(nodes: NodeList) -> Self {
        // fits, as the builder only accepts percentiles up to 1000
        let parents = nodes.highest_below.iter().zip(&nodes.words_below);
        let parents = parents.filter_map(|(highest, words)| Some(((*highest)?, *words)));
        let highest_below = parents.clone().filter(|(_, words)| *words >= MIN_WORDS);
        let highest_below = highest_below.map(|(highest, _)| highest.div_ceil(ROUNDED_TO) as u8);
        let is_some =
            |percentiles: &[Option<u16>]| percentiles.iter().map(Option::is_some).collect();
        Self {
            letters: nodes.letters.as_slice().into(),
            is_last_sibling: nodes.is_last_sibling.into_iter().collect(),
            has_children: is_some(&nodes.highest_below),
            is_word: is_some(&nodes.percentiles),
            is_folder: nodes.is_folder.into_iter().collect(),
            percentiles: nodes.percentiles.into_iter().flatten().collect(),
            has_highest: parents
                .clone()
                .map(|(_, words)| words >= MIN_WORDS)
                .collect(),
            highest_below: highest_below.collect(),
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

    /// By the number of nodes with children before the parent
    #[inline]
    pub(super) fn first_child(&self, parent: usize) -> Option<usize> {
        Some(self.is_last_sibling.position_of(parent)? + 1)
    }

    fn parent(&self, pos: usize) -> Option<usize> {
        let group = self.is_last_sibling.count_before(pos);
        let parent = self.has_children.position_of(group.checked_sub(1)?)?;
        (parent < pos).then_some(parent)
    }

    /// By the number of nodes with children before this one. `None` if it only has a few words below.
    #[inline]
    pub(super) fn highest_below(&self, parent: usize) -> Option<u16> {
        if !self.has_highest.get(parent) {
            return None;
        }
        let highest = self
            .highest_below
            .get(self.has_highest.count_before(parent))?;
        Some(u16::from(*highest) * ROUNDED_TO)
    }

    #[cfg(test)]
    pub(super) fn stored_highest(&self) -> usize {
        self.highest_below.len()
    }
}

impl ArchivedTree {
    /// The first one of the first letters, or `None` if there are no words
    pub fn root(&self) -> Option<NodeRef<'_>> {
        (self.letters.len() > 0).then(|| NodeRef::new(self, 0))
    }

    /// The number of words. Their numbers, the `number`, are less than this.
    pub fn word_count(&self) -> u32 {
        self.percentiles.len() as u32
    }

    /// The text of a word, which is [NFC](unicode_normalization::UnicodeNormalization::nfc).
    pub fn word(&self, number: u32) -> Option<String> {
        let mut pos = self.is_word.position_of(number as usize)?;
        let mut letters = vec![self.char(pos)];
        while let Some(parent) = self.parent(pos) {
            letters.push(self.char(parent));
            pos = parent;
        }
        Some(letters.into_iter().rev().collect())
    }

    /// How common a word is
    #[inline]
    pub fn percentile(&self, number: u32) -> u16 {
        let percentile = self.percentiles.get(number as usize);
        percentile.map_or(0, |percentile| percentile.to_native())
    }

    /// get the path of a word. Used for finding the filesystem path of a word
    /// (for reading wiktionary file)
    pub fn path_and_content_of(&self, prefix: &str) -> Option<(String, Vec<String>)> {
        match self.root() {
            Some(mut root) => root.path_and_content_of(prefix),
            // only the top folder exists
            None => prefix.is_empty().then(|| ("/".to_string(), vec![])),
        }
    }

    /// Find the path of the word. Ex: apple -> /a/p
    pub fn path_of(&self, word: &str) -> Option<String> {
        self.root()?.path_of(word)
    }

    pub fn index_of(&self, word: &str) -> Option<u32> {
        self.root()?.index_of(word)
    }

    /// Like [`Self::index_of`], but with any kind of apostrophe and hyphen: `didn't` finds
    /// `didn’t`. See [`plain_text`](crate::plain_text).
    pub fn index_of_plain(&self, word: &str) -> Option<u32> {
        self.root()?.index_of_plain(word)
    }

    /// All words that only differ in upper case, apostrophes or hyphens. First the word itself, then
    /// those that keyboards write like this (`House` can be `house`), then the others. The most common
    /// ones are first in each group. If there are none, then those with other accents: `eleve` gives
    /// `élève`, but only as it isn't a word itself.
    pub fn similar_words(&self, word: &str) -> Vec<u32> {
        let root = self.root();
        root.map_or(vec![], |root| root.similar_words(word))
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
        self.root().map_or(vec![], |root| {
            root.suggestions_with_ledger(search, is_candidate, options, &mut NoLedger::default())
        })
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
        self.root().map_or(vec![], |root| {
            root.completions_with_ledger(prefix, is_candidate, &mut NoLedger::default())
        })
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
        self.root().map_or(vec![], |root| {
            root.corrections_with_ledger(search, is_candidate, caps, &mut NoLedger::default())
        })
    }
}

impl fmt::Display for ArchivedTree {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut vec: Vec<String> = Vec::new();
        if let Some(root) = self.root() {
            tree_dump("", 0, root, &mut vec);
        }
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
        if let Some(number) = childcursor.number() {
            tree.push(format!(
                "{}{}    (idx: {}, {}% & max: {}%)",
                indent,
                path,
                number,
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
