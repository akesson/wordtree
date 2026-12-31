mod distsearch;
mod freqsearch;
pub mod ledger;
mod maxarr;
mod similar;
mod suggestion;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::ops::Deref;

use super::NodeRef;
use ledger::{KeepDecision, SearchDecision};
use maxarr::{MaxArr, MaxVal};
use similar::{Compare, SimilarNode};
pub use similar::{is_start_of, plain_text};
pub use suggestion::Suggestion;

pub type LedgerLine = ledger::LedgerLine;

/// Records the per-node decisions made while searching. The production
/// [`NoLedger`] implements every method as an inlined no-op, so the search
/// builds no `LedgerLine`s (and allocates no trace strings) when `ACTIVE` is
/// false; [`StateLedger`] keeps the full trace for the TUI/tests.
pub trait Ledger: Default {
    const ACTIVE: bool;
    #[allow(clippy::too_many_arguments)]
    fn record_dist(
        &mut self,
        word: &str,
        query: &str,
        dist: u8,
        min: u8,
        keep: KeepDecision,
        search: Option<SearchDecision>,
    );
    fn record_freq<V: Deref<Target = [u8]>>(
        &mut self,
        node: &NodeRef<'_, V>,
        path: &str,
        keep: KeepDecision,
        search: SearchDecision,
    );
}

#[derive(Default)]
pub struct NoLedger {}
impl Ledger for NoLedger {
    const ACTIVE: bool = false;

    fn record_dist(
        &mut self,
        _word: &str,
        _query: &str,
        _dist: u8,
        _min: u8,
        _keep: KeepDecision,
        _search: Option<SearchDecision>,
    ) {
    }
    fn record_freq<V: Deref<Target = [u8]>>(
        &mut self,
        _node: &NodeRef<'_, V>,
        _path: &str,
        _keep: KeepDecision,
        _search: SearchDecision,
    ) {
    }
}

#[derive(Default)]
pub struct StateLedger(pub Vec<ledger::LedgerLine>);

impl Ledger for StateLedger {
    const ACTIVE: bool = true;

    fn record_dist(
        &mut self,
        word: &str,
        query: &str,
        dist: u8,
        min: u8,
        keep: KeepDecision,
        search: Option<SearchDecision>,
    ) {
        self.0
            .push(LedgerLine::dist(word, query, dist, min, keep, search));
    }
    fn record_freq<V: Deref<Target = [u8]>>(
        &mut self,
        node: &NodeRef<'_, V>,
        path: &str,
        keep: KeepDecision,
        search: SearchDecision,
    ) {
        self.0.push(LedgerLine::freq(node, path, keep, search));
    }
}

/// The corrections can be more, see [`Caps`]
const MAX_SUGGESTIONS: usize = 6;

/// Per-query bounds on how many spelling corrections the fuzzy search keeps,
/// split by whether the query is itself a known word/prefix. Both apply only to
/// longer (len ≥ 4) queries — shorter queries keep a fixed, smaller bound (a
/// 1–2 char query has too many neighbours to be useful).
///
/// [`Caps::default`] is the bounded as-you-type policy: it favours completions
/// over corrections for valid prefixes (a deletion typo such as "abut" or "brad"
/// often spells another real word, and flooding it with 40 corrections would be
/// poor autocomplete). For exhaustive spell-checking — every Damerau-Levenshtein
/// ≤1 neighbour, including of valid words — pass a generous [`Caps::uniform`] to
/// `corrections_with` / `suggestions_with`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Caps {
    /// Corrections kept when the query is not a known word/prefix (a plain typo).
    pub not_found: usize,
    /// Corrections kept when the query is itself a known word/prefix — e.g. a
    /// deletion typo that spells another real word. Small by default so the
    /// merged `suggestions()` favours completions here.
    pub found: usize,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            not_found: 20,
            found: 2,
        }
    }
}

impl Caps {
    /// The same bound whether or not the query is a known word — use a generous
    /// value (real DL≤1 sets top out around ~45 words) for near-exhaustive
    /// spell-check recall.
    pub fn uniform(n: usize) -> Self {
        Self {
            not_found: n,
            found: n,
        }
    }
}

/// How `suggestions_with` searches. [`Caps`] can be passed instead of it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SuggestionOptions {
    pub caps: Caps,
    /// Also finds words that differ in upper case, accents or the kind of apostrophe. For
    /// example, `Hou` is completed to `house`, `eleve` finds `élève`, and `don't` finds
    /// `don’t`. If the typed text isn't a word, then one that only differs in
    /// letters typed in upper case or the apostrophe is the matching one.
    ///
    /// A letter in upper case is often automatic, but the others are how it was meant. So `ha`
    /// is only completed to `Haag` or `här` if there aren't enough words that start with `ha`,
    /// and they are last.
    pub similar: bool,
}

impl From<Caps> for SuggestionOptions {
    fn from(caps: Caps) -> Self {
        Self {
            caps,
            similar: false,
        }
    }
}

/// The number of spelling corrections [`NodeRef::corrections_with_ledger`] and
/// [`NodeRef::suggestions_with_ledger`] gather, by query length, whether an
/// exact prefix/word was found, and the caller's [`Caps`]. Short queries admit
/// fewer corrections (a 1-char query has too many words within edit distance to
/// be useful) regardless of `caps`.
fn spellings_cap(query_len: usize, is_known: bool, caps: Caps) -> usize {
    match (query_len, is_known) {
        (0 | 1, _) => 0,
        (2, _) => 1,
        (3, true) => 1,
        (3, false) => 2,
        (_, false) => caps.not_found,
        (_, true) => caps.found,
    }
}

/// Order the collected suggestions: any exact match first, then descending
/// percentile. Of those with the same `expr_index` only the first is kept.
fn finish(mut suggestions: Vec<Suggestion>) -> Vec<Suggestion> {
    suggestions.sort();
    let mut seen = HashSet::new();
    suggestions.retain(|s| seen.insert(s.expr_index));
    suggestions
}

impl<'a, V: Deref<Target = [u8]>> NodeRef<'a, V> {
    /// Resolve the exact match for `chars`: the matched node (if any) and the seed
    /// suggestion list — a single `Matching` when the query is itself a
    /// word, otherwise empty. Shared by all three searchers.
    fn exact_match(&self, chars: &[char]) -> (Option<NodeRef<'a, V>>, Vec<Suggestion>) {
        let found = self.find(chars);
        let suggestions = match found.as_ref().and_then(|f| f.word_value()) {
            Some((percentile, expr_index)) => vec![Suggestion::matching(percentile, expr_index)],
            None => vec![],
        };
        (found, suggestions)
    }

    /// The full as-you-type result: the exact match, fuzzy spelling corrections
    /// ([`Self::dist_search`]) and frequency-ranked completions
    /// ([`Self::freq_search`]) merged into one ranked, de-duplicated list. When
    /// the query is not an exact prefix, completions are seeded from the distance
    /// walk's `altpaths` so a typo like `blla` still completes to `allas`. For
    /// one job at a time use [`Self::completions_with_ledger`] (completion-only)
    /// or [`Self::corrections_with_ledger`] (fuzzy-only).
    pub fn suggestions_with_ledger<F, L: Ledger>(
        &self,
        search: &str,
        is_candidate: F,
        options: impl Into<SuggestionOptions>,
        ledger: &mut L,
    ) -> Vec<Suggestion>
    where
        F: Fn(u32) -> bool,
    {
        let SuggestionOptions { caps, similar } = options.into();
        let mut chars: Vec<char> = search.chars().collect();
        let (found, mut suggestions) = self.exact_match(&chars);

        let (starts, compare) = if similar {
            (self.find_similar(&chars), Compare::similar(&chars))
        } else {
            let (as_typed, same_letters) = (true, true);
            let exact = found.map(|node| SimilarNode {
                node,
                as_typed,
                same_letters,
            });
            (exact.into_iter().collect(), Compare::Exact)
        };
        let is_known = starts.iter().any(|start| start.as_typed);
        if suggestions.is_empty() {
            suggestions.extend(SimilarNode::typed_word(&starts, &is_candidate));
        }
        let start_words: Vec<(u16, u32)> = starts
            .iter()
            .filter_map(|start| start.node.word_value())
            .collect();
        chars.iter_mut().for_each(|c| *c = compare.apply(*c));

        let cap = spellings_cap(chars.len(), is_known, caps);
        // if nothing starts with the text, then more corrections can fill the free places
        let mut spellings = MaxArr::with_capacity(match cap {
            1.. if !is_known => cap.max(MAX_SUGGESTIONS),
            _ => cap,
        });
        // the starts can be among them, and are searched anyway
        let mut altpaths = MaxArr::with_capacity(3 + starts.len());
        self.dist_search::<{ crate::editdist::BAND }, _, _>(
            &chars,
            &|i| start_words.iter().all(|word| word.1 != i) && is_candidate(i),
            &mut spellings,
            &mut altpaths,
            compare,
            ledger,
        );
        let is_new = |suggestions: &[Suggestion], expr_index| {
            suggestions.iter().all(|s| s.expr_index != expr_index) && is_candidate(expr_index)
        };
        for (percentile, expr_index) in &start_words {
            if spellings.accepts(*percentile) && is_new(&suggestions, *expr_index) {
                spellings.add(Suggestion::spelling(*percentile, *expr_index));
            }
        }
        let mut spellings: Vec<Suggestion> = spellings.into_iter().collect();
        spellings.sort();
        let more_spellings = spellings.split_off(cap.min(spellings.len()));
        suggestions.extend(spellings);
        // `to` for `To` at the start of a sentence, also if others are more common. It's
        // among the completions, so that a rare one isn't before those.
        for start in starts.iter().filter(|start| start.as_typed) {
            if let Some((percentile, expr_index)) = start.node.word_value()
                && is_new(&suggestions, expr_index)
            {
                suggestions.push(Suggestion::extension(percentile, expr_index));
            }
        }

        let mut extensions =
            MaxArr::with_capacity(MAX_SUGGESTIONS.saturating_sub(suggestions.len()));
        // a correction can also be a completion, and would take the place of another word
        let is_new = |expr_index| is_new(&suggestions, expr_index);
        for (percentile, expr_index) in start_words {
            if extensions.accepts(percentile) && is_new(expr_index) {
                extensions.add(Suggestion::spelling(percentile, expr_index));
            }
        }
        let below = |as_typed| {
            let starts = starts.iter().filter(move |s| s.as_typed == as_typed);
            starts
                .map(|start| &start.node)
                .filter(|node| node.has_children())
        };
        let mut less_similar = MaxArr::with_capacity(0);
        if below(true).next().is_some() {
            for node in below(true) {
                node.search_below(&is_new, &mut extensions, search, ledger);
            }
            less_similar = MaxArr::with_capacity(extensions.capacity() - extensions.len());
            for node in below(false) {
                node.search_below(&is_new, &mut less_similar, search, ledger);
            }
        } else {
            for node in below(false) {
                node.search_below(&is_new, &mut extensions, search, ledger);
            }
            for altpath in altpaths.into_iter() {
                let path = &altpath.path;
                altpath
                    .node
                    .search_below(&is_new, &mut extensions, path, ledger);
            }
            for word in more_spellings {
                let is_new = extensions.iter().all(|s| s.expr_index != word.expr_index);
                if is_new && extensions.len() < extensions.capacity() {
                    extensions.add(Suggestion::extension(word.percentile, word.expr_index));
                }
            }
        }
        suggestions.extend(extensions.into_iter());
        let mut suggestions = finish(suggestions);
        suggestions.extend(finish(less_similar.into_iter().collect()));
        suggestions
    }

    /// Fuzzy spelling corrections only: the exact match (when the query is a
    /// word) plus complete words within the configured edit distance of the
    /// query, via the Damerau-Levenshtein walk ([`Self::dist_search`]). Runs no
    /// completion sweep, so it never returns prefix extensions — the spell-check
    /// slice of [`Self::suggestions_with_ledger`].
    pub fn corrections_with_ledger<F, L: Ledger>(
        &self,
        search: &str,
        is_candidate: F,
        caps: Caps,
        ledger: &mut L,
    ) -> Vec<Suggestion>
    where
        F: Fn(u32) -> bool,
    {
        let chars: Vec<char> = search.chars().collect();
        let (found, mut suggestions) = self.exact_match(&chars);

        let mut spellings =
            MaxArr::with_capacity(spellings_cap(chars.len(), found.is_some(), caps));
        // Corrections never seed completions, so the altpath collector is a
        // no-op sink: capacity 0 makes `dist_search` skip altpath bookkeeping.
        let mut altpaths = MaxArr::with_capacity(0);
        self.dist_search::<{ crate::editdist::BAND }, _, _>(
            &chars,
            &is_candidate,
            &mut spellings,
            &mut altpaths,
            Compare::Exact,
            ledger,
        );
        suggestions.extend(spellings.into_iter());

        finish(suggestions)
    }

    /// Prefix completions only: the highest-frequency words extending `prefix`,
    /// via the frequency sweep ([`Self::freq_search`]) from the matched node's
    /// children, plus the exact word itself (when `prefix` is a word) competing
    /// for a slot by its own frequency rather than pinned on top. Runs no
    /// Damerau-Levenshtein walk, so a query that is not an exact prefix of any
    /// word returns nothing — the autocomplete slice of
    /// [`Self::suggestions_with_ledger`].
    pub fn completions_with_ledger<F, L: Ledger>(
        &self,
        prefix: &str,
        is_candidate: F,
        ledger: &mut L,
    ) -> Vec<Suggestion>
    where
        F: Fn(u32) -> bool,
    {
        let chars: Vec<char> = prefix.chars().collect();
        let (found, seed) = self.exact_match(&chars);

        // The exact word (when `prefix` is itself a word) competes for a slot by
        // its own frequency — exactly like the rival pruning-radix-trie and the
        // frequency oracle — rather than being pinned above higher-frequency
        // continuations. A low-frequency stub (e.g. "co") is evicted from the
        // top-k; a high-frequency word (e.g. "the") survives.
        let mut extensions = MaxArr::with_capacity(MAX_SUGGESTIONS);
        for suggestion in seed {
            extensions.add(suggestion);
        }
        if let Some(node) = found {
            node.search_below(&is_candidate, &mut extensions, prefix, ledger);
        }

        // Rank purely by percentile (no `Matching`-first pin) — this is the
        // completion ordering; the merged `suggestions()` keeps the pin.
        let mut out: Vec<Suggestion> = extensions.into_iter().collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.percentile));
        out
    }

    /// `None` for an empty text, as no node stands for it: this one is already the first letter.
    pub fn find(&self, chars: &[char]) -> Option<NodeRef<'a, V>> {
        if chars.is_empty() {
            return None;
        }
        let mut cursor = self.clone();
        let mut to_find = chars.len();

        for (i, chr) in chars.iter().enumerate() {
            match cursor.move_to_sibling_matching(*chr) {
                true => to_find -= 1,
                false => return None,
            }
            if i + 1 == chars.len() {
                break;
            }
            cursor = cursor.children()?;
        }
        match to_find {
            0 => Some(cursor),
            _ => None,
        }
    }
}
