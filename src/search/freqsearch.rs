use super::Ledger;
use super::ledger::KeepDecision::{CandidateDiscarded, NotAWord, PercentileTooLow, WordKept};
use super::ledger::SearchDecision::{DoSearch, MaxChildPercentileTooSmall, NoChildren};

use super::{MaxArr, NodeRef, Suggestion};
use std::collections::VecDeque;

pub type TracePath = String;

impl<'a> NodeRef<'a> {
    /// Selects the words with the highest percentile that start with the text of this node, without
    /// that text itself.
    pub fn search_below<F, L: Ledger>(
        &self,
        is_candidate: &F,
        selector: &mut MaxArr<u16, Suggestion>,
        path: &str,
        ledger: &mut L,
    ) where
        F: Fn(u32) -> bool,
    {
        if selector.capacity() > 0
            && let Some(children) = self.children()
        {
            children.freq_search(is_candidate, selector, path, ledger);
        }
    }

    /// Selects the words with the highest percentile, among this node, its next siblings and
    /// everything below them.
    ///
    /// searches so that the node arr is read sequentially (though with jumps)
    fn freq_search<F, L: Ledger>(
        &self,
        is_candidate: &F,
        selector: &mut MaxArr<u16, Suggestion>,
        path: &str,
        ledger: &mut L,
    ) where
        F: Fn(u32) -> bool,
    {
        let mut to_search: VecDeque<(NodeRef<'a>, TracePath)> = VecDeque::new();

        let seed = if L::ACTIVE {
            path.to_string()
        } else {
            String::new()
        };
        to_search.push_back((*self, seed));

        while let Some((mut childcursor, path)) = to_search.pop_front() {
            loop {
                let path = if L::ACTIVE {
                    format!("{}{}", path, childcursor.char())
                } else {
                    String::new()
                };

                let keep = if let Some((percentile, number)) = childcursor.word_value() {
                    if selector.accepts(percentile) {
                        // it can be found from two corrections, `about` from both `abou` and `about`
                        let is_new = selector.iter().all(|s| s.number != number);
                        if is_new && is_candidate(number) {
                            selector.add(Suggestion::extension(percentile, number));
                            WordKept
                        } else {
                            CandidateDiscarded
                        }
                    } else {
                        PercentileTooLow
                    }
                } else {
                    NotAWord
                };

                // The queue receives a fresh child node (not the borrowed
                // `childcursor`), so the push can happen in-branch and
                // `record_freq` records once afterwards.
                let search = match childcursor.below() {
                    None => NoChildren,
                    Some(below) if !below.can_have(|max| selector.accepts(max)) => {
                        MaxChildPercentileTooSmall
                    }
                    Some(below) => {
                        let first = below.first_child();
                        to_search.extend(first.map(|child| (child, path.clone())));
                        DoSearch
                    }
                };

                ledger.record_freq(&childcursor, &path, keep, search);

                if !childcursor.move_to_next_sibling() {
                    break;
                }
            }
        }
    }
}

#[test]
fn test_basic() {
    use crate::search::NoLedger;

    let mut generator = crate::Builder::new();
    generator.add_words(vec![
        ("abcd", 121),
        ("a123", 132),
        ("ab23", 112),
        ("abc3", 143),
    ]);
    generator.organize_into_folders(3);

    let nodes = generator.to_owned_tree().0;
    let mut ledger = NoLedger::default();
    let mut selector = MaxArr::<u16, Suggestion>::with_capacity(3);
    nodes
        .root()
        .unwrap()
        .freq_search(&|_| true, &mut selector, "hi", &mut ledger);

    // insta::assert_snapshot!(ledger
    //     .iter()
    //     .map(|e| e.to_string())
    //     .collect::<Vec<String>>()
    //     .join("\n"));

    assert_eq!(
        "Extension 0 13.2%, Extension 3 12.1%, Extension 2 14.3%",
        selector.to_string()
    )
}

#[test]
fn comp_opt() {
    assert!(Some(3) > Some(2));
    assert!(Some(2) == Some(2));
    assert!(None < Some(2));
    assert!(Some(2) > None);
    assert!(None::<usize> <= None);
}
