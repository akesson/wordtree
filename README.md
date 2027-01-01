# wordtree

> The `wordtree` crate was extracted from a larger private project to accompany an
> article.

Everything a word-list UI needs — typo-tolerant as-you-type suggestions, exact
lookup, and a browsable A–Z index — served from one small file that loads by
memory-mapping, with no parsing or index-building at startup.

Type `appl` into a search box backed by wordtree and you get `apple`, `apply`
and `application` back; mistype it as `aple` and `apple` still tops the list.
Completions and one-edit spelling fixes come merged in a single frequency-ranked
list, in tens of microseconds per keystroke against a 638,000-word dictionary.
That is the crate's job — shipping a large word list inside an app (a dictionary
or translation app, a keyboard, a command palette) and answering three questions
about it:

- **What is the user trying to type?** `suggestions()` completes the prefix *and*
  forgives one mistake — a wrong, missing, extra or swapped character — ranking
  results by word frequency so common words surface first. `completions()` and
  `corrections()` give either half alone, and the `Caps` budget turns the short
  as-you-type list into an exhaustive spell-check when you need every candidate.
- **What does this word point to?** The tree numbers its words from 0, without gaps
  (`index_of("apple") → 0`), and `word(0)` gives the text back. So order your own table of
  definitions, translations or products by that number, and a match lands directly in
  it — no second lookup structure, and no second copy of the words.
- **What's in the list?** Words are grouped into folders of ~100 (`path_of`), so a
  UI can offer a drill-down index for browsing, not just a search box.

It also ships well: the whole structure — 638k English words in 7 MiB, 113k
Swedish in 1.4 MiB — serialises with [`rkyv`](https://rkyv.org), and its on-disk
form *is* its in-memory form. Loading is an mmap; there is nothing to parse or
rebuild, which matters on phones and other memory-tight, cold-start-sensitive
targets.

The [deep dive](#word-tree) below explains the data structure and edit-distance
design; [`comparisons/REPORT.md`](comparisons/REPORT.md) races it honestly
against the specialist crates (fst, symspell, pruning_radix_trie) — each beats
wordtree on its own axis; wordtree's case is all three jobs from one file.

## Usage

```rust
use wordtree::{Builder, Caps, SuggestionOptions};

// Build a tree from words and how common they are, from 0 to 1000.
let mut builder = Builder::new();
builder.add_word("apple", 99);
builder.add_word("apply", 80);
builder.add_word("apricot", 50);
builder.organize_into_folders(100); // ~100 words per browsable folder
// The number of each word, in the order that they were added.
let (tree, numbers) = builder.to_owned_tree();

// For example, to order your own data by them.
let mut colors = vec![""; tree.word_count() as usize];
for (number, color) in numbers.iter().zip(["red", "", "orange"]) {
    colors[*number as usize] = color;
}

// Exact word -> number lookup.
let apple = tree.index_of("apple").unwrap();
assert_eq!(colors[apple as usize], "red");

// The tree also has the texts, so they don't have to be stored elsewhere.
assert_eq!(tree.word(apple).as_deref(), Some("apple"));

// Browsable folder path for a word.
let _path = tree.path_of("apricot");

// Typo-tolerant autocomplete for a (mis)typed query; the closure filters
// which words are acceptable candidates, by their number. "aple" is a deletion typo
// of "apple"; length-changing edits (indels) within edit distance 1 are
// corrected, so "apple" is among the suggestions.
let suggestions = tree.suggestions("aple", |_number| true);
assert!(suggestions.iter().any(|s| s.number == apple));

// Need only one half? `completions()` is autocomplete only (no edit-distance walk,
// much cheaper); `corrections()` is spelling correction only (no prefix completion).
let _completions = tree.completions("ap", |_| true);   // words extending "ap"
let _corrections = tree.corrections("aple", |_| true); // spelling corrections only

// The default list is deliberately short (good as-you-type behaviour). For
// exhaustive spell-check — the *complete* set of words within edit distance 1,
// including when the query is itself a valid word — widen the per-query budget
// with `Caps`. `Caps::uniform(64)` recalls 100% of the brute-force DL≤1 set.
let _all = tree.corrections_with("aple", |_| true, Caps::uniform(64));

// Phones start sentences in upper case, and accents are often left out. `similar`
// also finds the words that differ in that, or in the kind of apostrophe.
let options = SuggestionOptions { similar: true, ..Default::default() };
let similar = tree.suggestions_with("Áppl", |_| true, options);
assert!(similar.iter().any(|s| s.number == apple));
```

`to_tree()` returns a `Tree` to store in a file with `rkyv`, on its own or as a part of other
data. `rkyv::access` gives an `ArchivedTree` that reads directly from the mapped file, with
the same methods. The per-query suggestion
budget is configurable via `Caps` — see [`comparisons/REPORT.md`](comparisons/REPORT.md)
§1 for the recall trade-off behind the default.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The vendored [`ego-tree`](ego-tree/) crate is licensed separately under
ISC (see [ego-tree/LICENSE](ego-tree/LICENSE)).

## Data

The bundled benchmark and test word lists are derived from PanLex and Wiktionary — see
[DATA-LICENSE](DATA-LICENSE) for attribution and terms.

---

## Contents

- [Word Tree](#word-tree)
  - [Uses](#uses)
  - [Node layout](#node-layout)
  - [Edit distance](#edit-distance)
  - [Benchmarks](#benchmarks)

# Word Tree

A custom trie that stores words as a tree of chars, in about 3 bytes per char. Each node is
followed by all its siblings, so the tree is laid out width-first. Some nodes are marked as
folders such that, where possible, at most ~100 words land in each folder.

## Uses

The three jobs above map onto the structure: folder-marked nodes drive the browsable
index, the char-path to a node yields the number of the word, and a frequency-ranked walk
produces typo-tolerant autocomplete.

The design targets alphabetic scripts (tens of distinct characters per language).
Logographic scripts work, but suggestions are slow, since the walk visits every first letter:
5 ms for Chinese with its 29,000, against 0.07 ms for English.

## Node layout

The nodes are in the order of their depth, and siblings are next to each other. For example,
the words `at`, `an`, `be` and `bee`:

| position        | 0   | 1   | 2   | 3   | 4   | 5   |
| --------------- | --- | --- | --- | --- | --- | --- |
| letter          | a   | b   | n   | t   | e   | e   |
| last sibling    |     | 1   |     | 1   | 1   | 1   |
| has children    | 1   | 1   |     |     | 1   |     |
| is a word       |     |     | 1   | 1   | 1   | 1   |
| number of word  |     |     | 0   | 1   | 2   | 3   |

`b` is the second node that has children, so they start after the second last sibling, at
position 4. The word `be` is the third node that is a word, so its number is 2. That's why
neither positions nor numbers are stored, and the other way around gives the text of a word
from its number.

| data                                       | size                                            |
| ------------------------------------------ | ----------------------------------------------- |
| letter                                     | 1 byte per node, 2 for those that aren't common |
| last sibling, has children, word, folder   | 1 bit per node each, and 1/7 for counting them  |
| highest percentile of the words below      | 1 byte per node with at least 4 words below     |
| has a highest percentile                   | 1 bit per node that has children, and 1/7       |
| percentile                                 | 2 bytes per word                                |

- The [bits](src/trie/bits.rs) have a count for each 448 of them, and the
  [letters](src/trie/letters.rs) for each 64. So finding the children takes the same time
  anywhere in the tree.
- The highest percentile below a node is rounded up to a multiple of 4, for example 997 to
  1000. So the walk below never skips a word, but can look at a few more.
- Most nodes only have a few words below, such as the `s` of `hous`. Those have no highest
  percentile, and the walk looks at the words.

The highest percentile of the words below powers the
[pruning-radix-trie](https://towardsdatascience.com/the-pruning-radix-trie-a-radix-trie-on-steroids-412807f77abc)
walk: a subtree whose best percentile can't beat the current top-k is skipped.

English takes 5.3 MiB, and 2.7 MB when compressed with zstd. With 8 bytes per node and 5 per
word it was 21.1 MiB, and suggestions were about 20% faster.

Which nodes have a highest percentile is a choice between size and speed, here for English:

| nodes with a highest percentile                 | size    | completing `co` |
| ----------------------------------------------- | ------- | --------------- |
| all that have children                          | 6.6 MiB | 6 µs            |
| also the first one of each small group of words | 5.6 MiB | 10 µs           |
| only those with at least 4 words below          | 5.3 MiB | 48 µs           |

The last one is used. Corrections take the same time as with the first one, and completing longer
texts almost the same.

## Edit distance

An edit distance of 1 — counting transposition (swapping two adjacent chars) alongside substitution, insertion and deletion — is sufficient for as-you-type correction.

It is evaluated incrementally as the trie is walked: one small dynamic-programming
Damerau-Levenshtein row per node — stored as a fixed `2K+1`-cell diagonal *band*
(3 cells at edit distance `K=1`) rather than the full row — with a subtree pruned as
soon as its band minimum is out of range. This handles all four edit kinds uniformly
and visits well under 1% of the tree, without a full edit-distance matrix. The
band keeps each visited node at `O(K)` work instead of `O(query length)`; results are
identical to a full-row walk. See [src/editdist/README.md](src/editdist/README.md)

## Benchmarks

Building the full tree from the bundled TSV takes roughly 435 ms (English, ~638k words)
and 71 ms (Swedish, ~113k words) on an Apple M4 Pro. For comparative latency, size and
suggestion-quality benchmarks against specialist crates (fst, symspell,
pruning_radix_trie, boomphf), see [`comparisons/REPORT.md`](comparisons/REPORT.md).
