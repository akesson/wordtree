use crate::{OwnedTree, Suggestion, SuggestionOptions, Tree, TsvEntry, tree_as::TreeEntry};
use std::{collections::HashMap, ops::Deref};

/// A tree whose words have the `expr_index` that they were added with, instead of the number in the tree. Tests can
/// choose it, and it doesn't change with the other words.
pub struct TestTree {
    tree: OwnedTree,
    added: Vec<u32>,
}

impl Deref for TestTree {
    type Target = OwnedTree;

    fn deref(&self) -> &OwnedTree {
        &self.tree
    }
}

impl From<(OwnedTree, Vec<u32>)> for TestTree {
    fn from((tree, added): (OwnedTree, Vec<u32>)) -> Self {
        assert_eq!(tree.word_count() as usize, added.len());
        Self { tree, added }
    }
}

impl TestTree {
    pub fn from_tsv(lines: &[TsvEntry]) -> Self {
        Tree::from_tsv(lines).into()
    }

    pub fn added(&self, number: u32) -> u32 {
        self.added[number as usize]
    }

    pub fn with_added(&self, found: Vec<Suggestion>) -> Vec<Suggestion> {
        let found = found.into_iter();
        found
            .map(|suggestion| Suggestion {
                expr_index: self.added(suggestion.expr_index),
                ..suggestion
            })
            .collect()
    }

    pub fn index_of(&self, word: &str) -> Option<u32> {
        self.tree.index_of(word).map(|i| self.added(i))
    }

    pub fn index_of_plain(&self, word: &str) -> Option<u32> {
        self.tree.index_of_plain(word).map(|i| self.added(i))
    }

    pub fn similar_words(&self, word: &str) -> Vec<u32> {
        let words = self.tree.similar_words(word).into_iter();
        words.map(|i| self.added(i)).collect()
    }

    pub fn suggestions(&self, search: &str, is_candidate: impl Fn(u32) -> bool) -> Vec<Suggestion> {
        self.suggestions_with(search, is_candidate, crate::Caps::default())
    }

    pub fn suggestions_with(
        &self,
        search: &str,
        is_candidate: impl Fn(u32) -> bool,
        options: impl Into<SuggestionOptions>,
    ) -> Vec<Suggestion> {
        let is_candidate = |i| is_candidate(self.added(i));
        self.with_added(self.tree.suggestions_with(search, is_candidate, options))
    }

    pub fn corrections(&self, search: &str, is_candidate: impl Fn(u32) -> bool) -> Vec<Suggestion> {
        self.corrections_with(search, is_candidate, crate::Caps::default())
    }

    pub fn corrections_with(
        &self,
        search: &str,
        is_candidate: impl Fn(u32) -> bool,
        caps: crate::Caps,
    ) -> Vec<Suggestion> {
        let is_candidate = |i| is_candidate(self.added(i));
        self.with_added(self.tree.corrections_with(search, is_candidate, caps))
    }

    pub fn completions(&self, search: &str, is_candidate: impl Fn(u32) -> bool) -> Vec<Suggestion> {
        let is_candidate = |i| is_candidate(self.added(i));
        self.with_added(self.tree.completions(search, is_candidate))
    }

    pub fn as_lookup(&self) -> HashMap<u32, TreeEntry> {
        let words = self.tree.as_lookup().into_iter();
        words.map(|(i, entry)| (self.added(i), entry)).collect()
    }
}
