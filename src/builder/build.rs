use super::dft_post::DftPost;
use super::{NodeData, TreeExt};
use crate::trie::NodeList;
use crate::{OwnedTree, Tree as WordTree};
use ego_tree::{NodeId, NodeRef, Tree};
use std::cmp::Reverse;
use std::{collections::VecDeque, iter};
use unicode_normalization::UnicodeNormalization;

pub struct Builder {
    /// an alphabetically sorted tree
    tree: Tree<NodeData>,
    /// Different ones
    word_count: u32,
    /// The [`NodeData::word`] of each added word
    added: Vec<u32>,
}
impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        Builder {
            tree: Tree::new(NodeData::root()),
            word_count: 0,
            added: vec![],
        }
    }

    // currently splits on char level (unicode scalar), but might be
    // better to split on grapheme level (visual char, might include diacritics etc)
    // https://crates.io/crates/unicode-segmentation
    /// Words that are the same, such as composed and decomposed ones, are one word with the higher percentile.
    ///
    /// # Panics
    /// If the word is empty, or the percentile is above 1000
    pub fn add_word(&mut self, word: &str, percentile: u16) {
        if let Err(reason) = Self::check_word(word, percentile) {
            panic!("{reason}: {word:?} with percentile {percentile}");
        }
        let mut current = self.tree.root().id();
        for letter in word.nfc() {
            current = self.tree.child_or_insert(current, letter);
        }
        let node = self.tree.val_mut(current);
        node.percentile = node.percentile.max(percentile);
        let word = *node.word.get_or_insert(self.word_count);
        self.word_count = self.word_count.max(word + 1);
        self.added.push(word);
    }

    /// If [`Self::add_word`] accepts it, otherwise the reason
    pub(crate) fn check_word(word: &str, percentile: u16) -> Result<(), &'static str> {
        match (word.is_empty(), percentile) {
            (true, _) => Err("a word has at least one letter"),
            (false, 1001..) => Err("percentiles are at most 1000"),
            (false, _) => Ok(()),
        }
    }

    pub fn add_words(&mut self, words: Vec<(&str, u16)>) {
        for (word, percentile) in words {
            self.add_word(word, percentile);
        }
    }

    /// Without this there are no folders, and words that are added later aren't taken into account.
    pub fn organize_into_folders(&mut self, folder_size: u32) {
        let df_ids: Vec<NodeId> = DftPost::new(self.tree.root(), |n| n.children())
            .map(|(_, n)| n.id())
            .collect();

        for id in df_ids {
            let mut child_ids = self.tree.child_ids(id);
            let mut total_words = self.count_words(id, &child_ids);

            child_ids.sort_by_key(|i| Reverse(self.tree.val_ref(*i).word_count));

            for child in child_ids {
                let child_word_count = self.tree.val_ref(child).word_count;

                if total_words > folder_size && child_word_count > 1 {
                    self.tree.val_mut(child).is_folder = true;
                    total_words -= child_word_count;
                    total_words += 1;
                } else {
                    self.tree.val_mut(child).is_folder = false;
                }
            }
        }
    }

    fn count_words(&mut self, id: NodeId, child_ids: &[NodeId]) -> u32 {
        let words = child_ids.iter().map(|id| self.tree.val_ref(*id).word_count);
        let below: u32 = words.sum();
        let val = self.tree.val_mut(id);
        val.word_count = below + u32::from(val.word.is_some());
        val.word_count
    }

    /// The tree, and the number of each added word, in the order that they were added. The words are numbered in the order
    /// of the tree, so that it doesn't have to store other numbers. Words that are the same have the same number.
    ///
    /// # Panics
    /// If there are more than 65,281 different letters. Chinese has about 30,000.
    pub fn to_tree(self) -> (WordTree, Vec<u32>) {
        let mut nodes = NodeList::default();
        // of each different word, in the order that they were added
        let mut numbers = vec![0; self.word_count as usize];
        let mut next_number = 0..;
        // of each node
        let mut parents = Vec::new();
        // the first ones of siblings, with the position of their parent
        let mut to_process: VecDeque<(Option<usize>, NodeRef<NodeData>)> = self
            .tree
            .root()
            .first_child()
            .map(|node| (None, node))
            .into_iter()
            .collect();
        while let Some((parent, first)) = to_process.pop_front() {
            for node in iter::successors(Some(first), |node| node.next_sibling()) {
                let data = node.value();
                let pos = parents.len();
                parents.push(parent);
                nodes.letters.push(data.node_char);
                nodes.is_last_sibling.push(node.next_sibling().is_none());
                nodes.is_folder.push(data.is_folder);
                nodes.percentiles.push(data.word.map(|_| data.percentile));
                if let Some(word) = data.word {
                    numbers[word as usize] = next_number.next().unwrap();
                }
                to_process.extend(node.first_child().map(|child| (Some(pos), child)));
            }
        }
        nodes.highest_below = vec![None; parents.len()];
        nodes.words_below = vec![0; parents.len()];
        // children are after their parents, and those without children are words
        for (pos, parent) in parents.into_iter().enumerate().rev() {
            if let Some(parent) = parent {
                let highest = nodes.highest_below[pos].max(nodes.percentiles[pos]);
                nodes.highest_below[parent] = nodes.highest_below[parent].max(highest);
                let words = nodes.words_below[pos] + u32::from(nodes.percentiles[pos].is_some());
                nodes.words_below[parent] += words;
            }
        }
        let added = self.added.iter().map(|word| numbers[*word as usize]);
        (nodes.into(), added.collect())
    }

    /// Like [`Self::to_tree`], for using the tree without a file
    pub fn to_owned_tree(self) -> (OwnedTree, Vec<u32>) {
        let (tree, numbers) = self.to_tree();
        (tree.to_owned(), numbers)
    }
}
