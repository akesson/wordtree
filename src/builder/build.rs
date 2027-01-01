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
    /// If the word is empty
    pub fn add_word(&mut self, word: &str, percentile: u16) {
        assert!(!word.is_empty(), "a word has at least one letter");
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

    pub fn add_words(&mut self, words: Vec<(&str, u16)>) {
        for (word, percentile) in words {
            self.add_word(word, percentile);
        }
    }

    pub fn organize_into_folders(&mut self, folder_size: u32) {
        let df_ids: Vec<NodeId> = DftPost::new(self.tree.root(), |n| n.children())
            .map(|(_, n)| n.id())
            .collect();

        for id in df_ids {
            let mut child_ids = self.tree.child_ids(id);
            let mut total_words = self.set_sizes_from_children(id, &child_ids);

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

    fn set_sizes_from_children(&mut self, id: NodeId, child_ids: &[NodeId]) -> u32 {
        let val = self.tree.val_ref(id);
        let mut sum: Counts = child_ids
            .iter()
            .map(|i| Counts::from(self.tree.get(*i).unwrap()))
            .sum();

        sum.word_count += if val.word.is_some() { 1 } else { 0 };
        sum.max_child_percentile = sum.max_child_percentile.max(sum.max_percentile);
        let val = self.tree.val_mut(id);
        val.word_count = sum.word_count;

        val.max_child_percentile = sum.max_child_percentile;
        sum.word_count
    }

    /// The tree, and the number of each added word, in the order that they were added. The words are numbered in the order
    /// of the tree, so that it doesn't have to store other numbers. Words that are the same have the same number.
    pub fn to_tree(self) -> (WordTree, Vec<u32>) {
        let mut nodes = NodeList::default();
        // of each different word, in the order that they were added
        let mut numbers = vec![0; self.word_count as usize];
        let mut next_number = 0..;
        // the first ones of siblings
        let mut to_process: VecDeque<NodeRef<NodeData>> =
            self.tree.root().first_child().into_iter().collect();
        while let Some(first) = to_process.pop_front() {
            for node in iter::successors(Some(first), |node| node.next_sibling()) {
                let data = node.value();
                let first_child = node.first_child();
                nodes.letters.push(data.node_char);
                nodes.is_last_sibling.push(node.next_sibling().is_none());
                nodes.is_folder.push(data.is_folder);
                nodes.percentiles.push(data.word.map(|_| data.percentile));
                nodes
                    .highest_below
                    .push(first_child.map(|_| data.max_child_percentile));
                if let Some(word) = data.word {
                    numbers[word as usize] = next_number.next().unwrap();
                }
                to_process.extend(first_child);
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

#[derive(Default)]
struct Counts {
    word_count: u32,
    max_percentile: u16,
    max_child_percentile: u16,
}

impl Counts {
    fn from(node: NodeRef<NodeData>) -> Self {
        let val = node.value();
        Self {
            word_count: val.word_count,
            max_percentile: val.percentile,
            max_child_percentile: val.max_child_percentile,
        }
    }
    fn add(&mut self, other: &Counts) {
        self.word_count += other.word_count;
        self.max_percentile = self.max_percentile.max(other.max_percentile);
        self.max_child_percentile = self.max_child_percentile.max(other.max_child_percentile);
    }
}

impl std::ops::AddAssign<Counts> for Counts {
    #[inline]
    fn add_assign(&mut self, other: Counts) {
        self.add(&other);
    }
}
impl std::iter::Sum for Counts {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        let mut aggr = Self::default();
        for cnt in iter {
            aggr.add(&cnt)
        }
        aggr
    }
}
