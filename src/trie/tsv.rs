use crate::{Builder, OwnedTree, Tree};
use derive_more::Constructor;
use serde::Deserialize;
use std::path::Path;
use std::{fs, io};

impl Tree {
    /// The tree of a file with a word and its percentile on each line, and the number of each of these words. Further
    /// columns and empty lines are ignored. The error for a line that is wrong says which one it is.
    ///
    /// # Panics
    /// If there are more than 65,281 different letters. Chinese has about 30,000.
    pub fn read_tsv<P>(file: P) -> Result<(OwnedTree, Vec<u32>), io::Error>
    where
        P: AsRef<Path>,
    {
        let text = fs::read_to_string(file)?;
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
        let mut entries = Vec::new();
        for (line, number) in text.lines().zip(1..).filter(|(line, _)| !line.is_empty()) {
            entries.push(Entry::parse(line).map_err(|reason| {
                let reason = format!("line {number}: {reason}");
                io::Error::new(io::ErrorKind::InvalidData, reason)
            })?);
        }
        Ok(Self::from_tsv(&entries))
    }

    /// The tree, and the number of the word of each line
    ///
    /// # Panics
    /// If a word is empty or a percentile is above 1000, as [`Builder::add_word`]
    ///
    /// If there are more than 65,281 different letters. Chinese has about 30,000.
    pub fn from_tsv(lines: &[Entry]) -> (OwnedTree, Vec<u32>) {
        let mut generator = Builder::new();
        for entry in lines {
            generator.add_word(&entry.txt, entry.percentile);
        }

        generator.organize_into_folders(100);
        generator.to_owned_tree()
    }
}

#[derive(Debug, Deserialize, Constructor)]
pub struct Entry {
    txt: String,
    percentile: u16,
}

impl Entry {
    fn parse(line: &str) -> Result<Self, String> {
        let mut columns = line.split('\t');
        let txt = columns.next().unwrap_or_default().to_string();
        let percentile = columns.next().ok_or("the percentile is missing")?;
        let percentile = percentile
            .parse()
            .map_err(|e| format!("{e}: {percentile:?}"))?;
        Builder::check_word(&txt, percentile)?;
        Ok(Self { txt, percentile })
    }
}
