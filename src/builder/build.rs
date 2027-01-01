use super::dft_post::DftPost;
use super::{NodeData, TreeExt};
use crate::trie::NodeList;
use crate::{OwnedTree, Tree as WordTree};
use ego_tree::{NodeId, NodeRef, Tree};
use nonmax::NonMaxU32;
use std::cmp::Reverse;
use std::{collections::VecDeque, iter};
use unicode_normalization::UnicodeNormalization;

pub struct Builder {
    /// an alphabetically sorted tree
    tree: Tree<NodeData>,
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
        }
    }

    // currently splits on char level (unicode scalar), but might be
    // better to split on grapheme level (visual char, might include diacritics etc)
    // https://crates.io/crates/unicode-segmentation
    pub fn add_word(&mut self, word: &str, percentile: u16, expr_index: u32) {
        let mut current = self.tree.root().id();
        let chars: Vec<char> = match unicode_normalization::is_nfc(word) {
            true => word.chars().collect(),
            false => word.nfc().collect(),
        };
        let last_idx = chars.len() - 1;
        for (idx, word_char) in chars.into_iter().enumerate() {
            current = if idx == last_idx {
                let expr_index = unsafe { NonMaxU32::new_unchecked(expr_index) };
                self.tree
                    .update_or_insert_child(current, word_char, percentile, Some(expr_index))
            } else {
                self.tree
                    .update_or_insert_child(current, word_char, 0, None)
            };
        }
    }

    pub fn add_words(&mut self, words: Vec<(&str, u16, u32)>) {
        for (word, percentile, expr_index) in words {
            self.add_word(word, percentile, expr_index);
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

        sum.word_count += if val.expr_index.is_some() { 1 } else { 0 };
        sum.max_child_percentile = sum.max_child_percentile.max(sum.max_percentile);
        let val = self.tree.val_mut(id);
        val.node_count = sum.node_count + 1;
        val.word_count = sum.word_count;

        val.max_child_percentile = sum.max_child_percentile;
        sum.word_count
    }

    /// The tree, and for each of its words the `expr_index` that it was added with. The words are numbered in the order of
    /// the tree, so that it doesn't have to store other numbers.
    ///
    /// Of words that are the same, such as composed and decomposed ones, only the better one is there. The others can be
    /// found by their text.
    pub fn to_tree(self) -> (WordTree, Vec<u32>) {
        let mut nodes = NodeList::default();
        let mut added = Vec::new();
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
                nodes
                    .percentiles
                    .push(data.expr_index.map(|_| data.percentile));
                nodes
                    .highest_below
                    .push(first_child.map(|_| data.max_child_percentile));
                added.extend(data.expr_index.map(|index| index.get()));
                to_process.extend(first_child);
            }
        }
        (nodes.into(), added)
    }

    /// Like [`Self::to_tree`], for using the tree without a file
    pub fn to_owned_tree(self) -> (OwnedTree, Vec<u32>) {
        let (tree, added) = self.to_tree();
        (tree.to_owned(), added)
    }
}

#[derive(Default)]
struct Counts {
    node_count: u32,
    word_count: u32,
    max_percentile: u16,
    max_child_percentile: u16,
}

impl Counts {
    fn from(node: NodeRef<NodeData>) -> Self {
        let val = node.value();
        Self {
            node_count: val.node_count,
            word_count: val.word_count,
            max_percentile: val.percentile,
            max_child_percentile: val.max_child_percentile,
        }
    }
    fn add(&mut self, other: &Counts) {
        self.node_count += other.node_count;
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
