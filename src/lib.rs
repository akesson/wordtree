mod builder;
mod editdist;
mod expression;
mod search;
#[cfg(test)]
mod test_tree;
mod trie;

pub use builder::Builder;
pub use expression::Expression;
pub use search::{Caps, Suggestion, SuggestionOptions, is_start_of, plain_text, without_accents};
pub use trie::tsv::Entry as TsvEntry;
pub use trie::{ArchivedTree, NodeRef, OwnedTree, Tree};

pub const NUL: char = '\u{0}';
pub use search::{StateLedger, ledger};
pub use trie::tree_as;

fn add_to_path(path: &str, node_char: char) -> String {
    let mut path = path.to_string();
    if node_char != crate::NUL {
        path.push(node_char);
    }
    path
}

#[doc = include_str!("../README.md")]
#[cfg(doctest)]
struct Readme;
