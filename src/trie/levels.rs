use std::collections::BTreeMap;

/// Of the percentiles, as each word only has a byte for it
pub const MAX_LEVELS: usize = 256;

/// The lowest percentile of each level, from the lowest to the highest one.
///
/// They're exact if there are at most 256 different ones. Otherwise those of the common words are kept apart, and similar
/// ones of rare words are the same. For example, the most common 20 words can have a level each, and the last one can
/// have 50,000 words. A level can have more words the more there are above it.
pub fn levels(percentiles: impl IntoIterator<Item = u16>) -> Vec<u16> {
    let mut counts = BTreeMap::new();
    for percentile in percentiles {
        *counts.entry(percentile).or_insert(0_u64) += 1;
    }
    // in thousandths of the number of words above
    (0..)
        .map(|part| levels_with(&counts, part))
        .find(|levels| levels.len() <= MAX_LEVELS)
        .unwrap_or_default()
}

fn levels_with(counts: &BTreeMap<u16, u64>, part: u64) -> Vec<u16> {
    let mut levels: Vec<u16> = vec![];
    let (mut above, mut in_level) = (0, 0);
    for (percentile, count) in counts.iter().rev() {
        match levels.last_mut() {
            Some(lowest) if (in_level + count) * 1000 <= above * part => {
                *lowest = *percentile;
                in_level += count;
            }
            _ => {
                levels.push(*percentile);
                above += in_level;
                in_level = *count;
            }
        }
    }
    levels.reverse();
    levels
}

/// The highest level that isn't above the percentile, or the lowest one
pub fn level_of(levels: &[u16], percentile: u16) -> u8 {
    let count = levels.partition_point(|lowest| *lowest <= percentile);
    count.saturating_sub(1) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_percentiles_are_exact() {
        assert_eq!(levels([5, 1000, 5, 0]), [0, 5, 1000]);
        assert!(levels([]).is_empty());
        let all: Vec<u16> = (100..356).collect();
        assert_eq!(levels(all.clone()), all);
    }

    #[test]
    fn common_words_are_exact() {
        // as languages without counted words: the same number of words for each percentile
        let words = || (0..=1000).flat_map(|percentile| [percentile; 200]);
        let found = levels(words());
        assert!((200..=MAX_LEVELS).contains(&found.len()), "{}", found.len());
        assert_eq!(found[0], 0);
        assert_eq!(found[found.len() - 20..], (981..=1000).collect::<Vec<_>>());
        // the order is kept
        let level = |percentile| level_of(&found, percentile);
        assert!((1..=1000).all(|p| level(p - 1) <= level(p)));
        assert!((0..=1000).all(|p| found[level(p) as usize] <= p));
        assert_eq!((level(0), level(1000) as usize), (0, found.len() - 1));
    }
}
