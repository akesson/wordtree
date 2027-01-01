use super::{ArchivedTree, NodeRef};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct TreeEntry {
    pub path: String,
    pub is_folder: bool,
    pub number: Option<u32>,
    pub percentile: u16,
    pub max_child_percentile: u16,
}

impl ArchivedTree {
    pub fn as_lookup(&self) -> HashMap<u32, TreeEntry> {
        HashMap::from_iter(
            self.as_list(usize::MAX, |_, _| true)
                .into_iter()
                .filter_map(|item| item.number.map(|idx| (idx, item))),
        )
    }

    pub fn as_list<F>(&self, max: usize, filter: F) -> Vec<TreeEntry>
    where
        F: Fn(&NodeRef, &str) -> bool,
    {
        let mut found = Vec::new();
        if let Some(root) = self.root() {
            root.rec_list("", max, &mut found, &filter);
        }
        found
    }
}

impl NodeRef<'_> {
    fn rec_list<F>(mut self, path: &str, max: usize, found: &mut Vec<TreeEntry>, filter: &F)
    where
        F: Fn(&NodeRef, &str) -> bool,
    {
        loop {
            let path = format!("{}{}", path, &self.char());
            if filter(&self, &path) {
                found.push(TreeEntry {
                    path: path.clone(),
                    is_folder: self.is_folder(),
                    number: self.number(),
                    percentile: self.percentile(),
                    max_child_percentile: self.max_child_percentile(),
                })
            }

            if let Some(child) = self.children() {
                child.rec_list(&path, max, found, filter);
            }
            if !self.move_to_next_sibling() {
                break;
            }
            if found.len() >= max {
                break;
            }
        }
    }
}
