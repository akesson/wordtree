use crate::{Builder, OwnedTree, Suggestion, SuggestionOptions, tree_as::TreeEntry};
use std::{collections::HashMap, ops::Deref};

/// A tree whose words have ids that the tests choose, instead of their numbers in the tree. Those change with the other
/// words. So a [`Suggestion::number`] from here is an id.
pub struct TestTree {
    tree: OwnedTree,
    /// By the number of the word
    ids: Vec<u32>,
}

impl Deref for TestTree {
    type Target = OwnedTree;

    fn deref(&self) -> &OwnedTree {
        &self.tree
    }
}

impl TestTree {
    /// Of words with their percentiles and ids
    pub fn new(words: &[(impl AsRef<str>, u16, u32)]) -> Self {
        let mut builder = Builder::new();
        for (word, percentile, _) in words {
            builder.add_word(word.as_ref(), *percentile);
        }
        builder.organize_into_folders(100);
        let (tree, numbers) = builder.to_owned_tree();
        let mut ids = vec![0; tree.word_count() as usize];
        for ((_, percentile, id), number) in words.iter().zip(numbers) {
            // of the same words, the id of the better one
            if *percentile == tree.percentile(number) {
                ids[number as usize] = *id;
            }
        }
        Self { tree, ids }
    }

    fn id(&self, number: u32) -> u32 {
        self.ids[number as usize]
    }

    pub fn with_ids(&self, found: Vec<Suggestion>) -> Vec<Suggestion> {
        let found = found.into_iter();
        found
            .map(|suggestion| Suggestion {
                number: self.id(suggestion.number),
                ..suggestion
            })
            .collect()
    }

    pub fn index_of(&self, word: &str) -> Option<u32> {
        self.tree.index_of(word).map(|i| self.id(i))
    }

    pub fn index_of_plain(&self, word: &str) -> Option<u32> {
        self.tree.index_of_plain(word).map(|i| self.id(i))
    }

    pub fn similar_words(&self, word: &str) -> Vec<u32> {
        let words = self.tree.similar_words(word).into_iter();
        words.map(|i| self.id(i)).collect()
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
        let is_candidate = |i| is_candidate(self.id(i));
        self.with_ids(self.tree.suggestions_with(search, is_candidate, options))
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
        let is_candidate = |i| is_candidate(self.id(i));
        self.with_ids(self.tree.corrections_with(search, is_candidate, caps))
    }

    pub fn completions(&self, search: &str, is_candidate: impl Fn(u32) -> bool) -> Vec<Suggestion> {
        let is_candidate = |i| is_candidate(self.id(i));
        self.with_ids(self.tree.completions(search, is_candidate))
    }

    pub fn as_lookup(&self) -> HashMap<u32, TreeEntry> {
        let words = self.tree.as_lookup().into_iter();
        words.map(|(i, entry)| (self.id(i), entry)).collect()
    }
}
