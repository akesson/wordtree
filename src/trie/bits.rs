use rkyv::{Archive, Deserialize, Serialize, rend::u64_le};

/// The bits of a block, which is a cache line together with its count
const BLOCK_BITS: usize = 448;
/// In words of 64 bits. The first one is the number of ones in all blocks before.
const BLOCK_WORDS: usize = 8;
/// For how many ones there is a sample
const SAMPLED: usize = 256;

/// One bit per position, that can be counted and found without reading those before it.
#[derive(Archive, Serialize, Deserialize, Default)]
pub struct Bits {
    blocks: Vec<u64>,
    /// The block of the 1st, 257th, 513th, .. one
    samples: Vec<u32>,
}

impl FromIterator<bool> for Bits {
    fn from_iter<I: IntoIterator<Item = bool>>(bits: I) -> Self {
        let mut all = Self::default();
        let mut ones = 0;
        for (i, bit) in bits.into_iter().enumerate() {
            let (block, offset) = (i / BLOCK_BITS, i % BLOCK_BITS);
            if offset == 0 {
                all.blocks.push(ones as u64);
                all.blocks.extend([0; BLOCK_WORDS - 1]);
            }
            if bit {
                all.blocks[block * BLOCK_WORDS + 1 + offset / 64] |= 1 << (offset % 64);
                if ones % SAMPLED == 0 {
                    all.samples.push(block as u32);
                }
                ones += 1;
            }
        }
        all
    }
}

/// Positions after the end have no ones. Damaged data gives wrong results, but nothing worse.
impl ArchivedBits {
    #[inline]
    fn block(&self, i: usize) -> Option<&[u64_le; BLOCK_WORDS]> {
        let start = i * BLOCK_WORDS;
        self.blocks.get(start..start + BLOCK_WORDS)?.try_into().ok()
    }

    #[inline]
    pub fn get(&self, i: usize) -> bool {
        let (block, offset) = (i / BLOCK_BITS, i % BLOCK_BITS);
        let word = self.blocks.get(block * BLOCK_WORDS + 1 + offset / 64);
        word.is_some_and(|word| word.to_native() >> (offset % 64) & 1 == 1)
    }

    /// The number of ones before this position
    #[inline]
    pub fn count_before(&self, i: usize) -> usize {
        let (block, offset) = (i / BLOCK_BITS, i % BLOCK_BITS);
        let Some(block) = self.block(block) else {
            return self.count();
        };
        let words = block[1..].iter().map(|word| word.to_native());
        let (before, last) = (offset / 64, offset % 64);
        let ones: u32 = words.clone().take(before).map(u64::count_ones).sum();
        let partial = words.clone().nth(before).unwrap_or(0) & ((1 << last) - 1);
        // damaged data can have any count
        (block[0].to_native() as usize).wrapping_add((ones + partial.count_ones()) as usize)
    }

    /// The number of ones
    pub fn count(&self) -> usize {
        let last = (self.blocks.len() / BLOCK_WORDS).checked_sub(1);
        last.and_then(|last| self.block(last)).map_or(0, |block| {
            let ones = block[1..].iter().map(|word| word.to_native().count_ones());
            (block[0].to_native() as usize).wrapping_add(ones.sum::<u32>() as usize)
        })
    }

    /// The position of a one, by the number of ones before it
    #[inline]
    pub fn position_of(&self, count: usize) -> Option<usize> {
        let sample = |i: usize| self.samples.get(i).map(|block| block.to_native() as usize);
        let first = sample(count / SAMPLED)?;
        let last = (self.blocks.len() / BLOCK_WORDS).saturating_sub(1);
        let end = sample(count / SAMPLED + 1).unwrap_or(last);
        // most are near each other
        let mut i = first;
        while i < end && self.blocks.get((i + 1) * BLOCK_WORDS)?.to_native() as usize <= count {
            i += 1;
        }
        let block = self.block(i)?;
        let mut count = count.checked_sub(block[0].to_native() as usize)? as u32;
        for (word_index, word) in block[1..].iter().enumerate() {
            let word = word.to_native();
            let ones = word.count_ones();
            if count < ones {
                let offset = word_index * 64 + position_in_word(word, count) as usize;
                return Some(i * BLOCK_BITS + offset);
            }
            count -= ones;
        }
        None
    }

    /// The first one from this position
    #[inline]
    pub fn next(&self, i: usize) -> Option<usize> {
        let (mut block, offset) = (i / BLOCK_BITS, i % BLOCK_BITS);
        let mut word_index = offset / 64;
        let mut mask = u64::MAX << (offset % 64);
        loop {
            let word = self.blocks.get(block * BLOCK_WORDS + 1 + word_index)?;
            let word = word.to_native() & mask;
            if word != 0 {
                return Some(block * BLOCK_BITS + word_index * 64 + word.trailing_zeros() as usize);
            }
            mask = u64::MAX;
            word_index += 1;
            if word_index == BLOCK_WORDS - 1 {
                (block, word_index) = (block + 1, 0);
            }
        }
    }
}

/// The word has to have more than `count` ones.
#[inline]
fn position_in_word(word: u64, count: u32) -> u32 {
    /// The same in each byte
    const fn all(byte: u64) -> u64 {
        byte * 0x0101_0101_0101_0101
    }
    let mut ones = word - ((word >> 1) & all(0x55));
    ones = (ones & all(0x33)) + ((ones >> 2) & all(0x33));
    ones = (ones + (ones >> 4)) & all(0x0F);
    // in each byte and those before it
    let ones = ones.wrapping_mul(all(1));
    // the highest bit remains in those bytes that have more than `count`
    let has_more = (ones | all(0x80)) - all(u64::from(count + 1));
    let start = (has_more & all(0x80)).trailing_zeros() & !7;
    let before = ((ones << 8) >> start) as u32 & 0xFF;
    let mut word = word >> start;
    for _ in before..count {
        word &= word - 1;
    }
    start + word.trailing_zeros()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(bits: &[bool]) {
        let bytes =
            rkyv::to_bytes::<rkyv::rancor::Error>(&bits.iter().copied().collect::<Bits>()).unwrap();
        let found = rkyv::access::<ArchivedBits, rkyv::rancor::Error>(&bytes).unwrap();
        let ones: Vec<usize> = (0..bits.len()).filter(|i| bits[*i]).collect();
        let mut before = 0;
        for (i, bit) in bits.iter().enumerate() {
            assert_eq!(found.get(i), *bit, "{i}");
            assert_eq!(found.count_before(i), before, "{i}");
            assert_eq!(found.next(i), ones.get(before).copied(), "{i}");
            before += usize::from(*bit);
        }
        for (count, position) in ones.iter().enumerate() {
            assert_eq!(found.position_of(count), Some(*position), "{count}");
        }
        assert_eq!(found.count(), ones.len());
        for outside in [bits.len(), bits.len() + 1000] {
            assert!(!found.get(outside));
            assert_eq!(found.count_before(outside), ones.len());
            assert_eq!(found.next(outside), None);
        }
        assert_eq!(found.position_of(ones.len()), None);
        assert_eq!(found.position_of(ones.len() + 1000), None);
    }

    #[test]
    fn counts_and_finds_at_the_borders() {
        for len in [0, 1, 63, 64, 65, 447, 448, 449, 895, 896, 897, 5000] {
            check(&vec![true; len]);
            check(&vec![false; len]);
            for step in [2, 7, 64, 448, 449] {
                let first: Vec<bool> = (0..len).map(|i| i % step == 0).collect();
                check(&first);
                let last: Vec<bool> = (0..len).map(|i| i % step == step - 1).collect();
                check(&last);
            }
        }
    }

    #[test]
    fn finds_ones_that_are_far_apart() {
        let mut bits = vec![true; 255];
        bits.extend(vec![false; 10_000]);
        bits.extend([true, true]);
        bits.extend(vec![false; 10_000]);
        bits.push(true);
        check(&bits);
    }

    #[test]
    fn random_bits() {
        let mut random = crate::trie::tests::Random(7);
        for density in [1, 10, 50, 90, 99] {
            let bits: Vec<bool> = (0..3000).map(|_| random.below(100) < density).collect();
            check(&bits);
        }
    }
}
