use rkyv::{Archive, Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashMap};

/// The values of a byte
const BYTES: usize = 256;
/// How many letters have a count. Small, as those after it have to be counted.
const BLOCK: usize = 64;

/// A list of letters that takes one byte for each of the most common ones, and two for the others.
///
/// For example, Chinese has 30,000 letters, which are in the alphabet by how common they are. The first byte is for one of
/// the first 138 letters, or one of 118 pages of 256 letters each. The second byte, for the letter in the page, is in a
/// list of its own, so that the first one of each letter can be found directly.
#[derive(Archive, Serialize, Deserialize, Default)]
pub struct Letters {
    alphabet: Vec<char>,
    /// The last letter of the alphabet that doesn't need a page
    last_common: u8,
    first_bytes: Vec<u8>,
    second_bytes: Vec<u8>,
    /// The number of second bytes before each block of letters
    counts: Vec<u32>,
}

impl From<&[char]> for Letters {
    /// # Panics
    /// If there are more than 65,281 different letters
    fn from(letters: &[char]) -> Self {
        let mut counts: HashMap<char, usize> = HashMap::new();
        for letter in letters {
            *counts.entry(*letter).or_default() += 1;
        }
        let mut alphabet: Vec<char> = counts.keys().copied().collect();
        alphabet.sort_by_key(|letter| (Reverse(counts[letter]), *letter));
        let indexes: HashMap<char, usize> = alphabet.iter().copied().zip(0..).collect();

        // one more page is one common letter less
        let has_room = |pages: &usize| BYTES - pages + pages * BYTES >= alphabet.len();
        let pages = (0..BYTES).find(has_room);
        let common = BYTES - pages.expect("at most 65,281 different letters");

        let mut all = Self {
            last_common: (common - 1) as u8,
            ..Self::default()
        };
        for (i, letter) in letters.iter().enumerate() {
            if i % BLOCK == 0 {
                all.counts.push(all.second_bytes.len() as u32);
            }
            let index = indexes[letter];
            all.first_bytes.push(match index.checked_sub(common) {
                None => index as u8,
                Some(index) => {
                    all.second_bytes.push((index % BYTES) as u8);
                    (common + index / BYTES) as u8
                }
            });
        }
        all.alphabet = alphabet;
        all
    }
}

impl ArchivedLetters {
    pub fn len(&self) -> usize {
        self.first_bytes.len()
    }

    /// The replacement character if the data is damaged or there is no letter
    #[inline]
    pub fn get(&self, i: usize) -> char {
        self.find(i).unwrap_or(char::REPLACEMENT_CHARACTER)
    }

    #[inline]
    fn find(&self, i: usize) -> Option<char> {
        let first = *self.first_bytes.get(i)? as usize;
        let common = self.last_common as usize + 1;
        let index = match first.checked_sub(common) {
            None => first,
            Some(page) => common + page * BYTES + self.second_byte(i)? as usize,
        };
        Some(self.alphabet.get(index)?.to_native())
    }

    fn second_byte(&self, i: usize) -> Option<u8> {
        let block = self.first_bytes.get(i / BLOCK * BLOCK..i)?;
        let in_block: u8 = block.iter().map(|b| u8::from(*b > self.last_common)).sum();
        let before = self.counts.get(i / BLOCK)?.to_native() as usize;
        self.second_bytes.get(before + in_block as usize).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trie::tests::Random;

    fn check(letters: &[char]) -> Letters {
        let list = Letters::from(letters);
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&list).unwrap();
        let found = rkyv::access::<ArchivedLetters, rkyv::rancor::Error>(&bytes).unwrap();
        assert_eq!(found.len(), letters.len());
        let all: Vec<char> = (0..letters.len()).map(|i| found.get(i)).collect();
        assert!(all == letters);
        assert_eq!(found.get(letters.len()), char::REPLACEMENT_CHARACTER);
        list
    }

    /// Different ones
    fn letters(count: usize) -> Vec<char> {
        (0x4E00..).filter_map(char::from_u32).take(count).collect()
    }

    #[test]
    fn one_byte_if_there_are_few() {
        for count in [0, 1, 63, 64, 65, 255, 256] {
            assert!(check(&letters(count)).second_bytes.is_empty());
        }
    }

    #[test]
    fn two_bytes_for_the_others() {
        // 255 common ones and a page with 2
        let found = check(&letters(257));
        assert_eq!((found.last_common, found.second_bytes.len()), (254, 2));
        // the last one that fits in a page, and the first one of the next
        assert_eq!(check(&letters(255 + 256)).last_common, 254);
        assert_eq!(check(&letters(255 + 257)).last_common, 253);
        assert_eq!(check(&letters(30_193)).last_common, 137);
        assert_eq!(check(&letters(65_281)).last_common, 0);
    }

    #[test]
    #[should_panic = "at most 65,281 different letters"]
    fn too_many() {
        check(&letters(65_282));
    }

    #[test]
    fn common_ones_are_short() {
        let all = letters(1000);
        let mut random = Random(5);
        let mut text: Vec<char> = all.clone();
        text.extend((0..5000).map(|_| all[900 + random.below(100)]));
        assert!(check(&text).second_bytes.len() < 1000);
    }
}
