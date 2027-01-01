#[derive(Debug)]
pub struct NodeData {
    pub node_char: char,
    /// How many different words were added before the one that ends here
    pub word: Option<u32>,
    pub percentile: u16,
    pub max_child_percentile: u16,
    /// Word count including children
    pub word_count: u32,
    pub is_folder: bool,
}

impl NodeData {
    pub fn root() -> Self {
        Self::new(' ')
    }

    pub fn new(node_char: char) -> Self {
        NodeData {
            node_char,
            word: None,
            percentile: 0,
            max_child_percentile: 0,
            word_count: 0,
            is_folder: false,
        }
    }
}
