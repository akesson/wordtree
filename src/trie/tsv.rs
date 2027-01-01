use crate::{Builder, OwnedTree, Tree};
use derive_more::Constructor;
use serde::Deserialize;
use std::fs::File;
use std::io;
use std::path::Path;

impl Tree {
    /// The tree of a file with a word and its percentile on each line, and the number of each of these words. Further
    /// columns are ignored.
    pub fn read_tsv<P>(file: P) -> Result<(OwnedTree, Vec<u32>), io::Error>
    where
        P: AsRef<Path>,
    {
        Self::from_tsv_reader(
            csv::ReaderBuilder::new()
                .has_headers(false)
                .delimiter(b'\t')
                .quoting(false) // words may contain a bare `"`; don't treat it as a field quote
                .from_path(&file)?,
        )
    }

    fn from_tsv_reader(mut rdr: csv::Reader<File>) -> Result<(OwnedTree, Vec<u32>), io::Error> {
        let mut generator = Builder::new();
        for result in rdr.deserialize() {
            let record: Entry = result?;
            generator.add_word(&record.txt, record.percentile);
        }
        generator.organize_into_folders(100);
        Ok(generator.to_owned_tree())
    }

    /// The tree, and the number of the word of each line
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
