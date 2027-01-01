use super::ArchivedTree;
use std::cmp::Ordering;

/// A letter of a word. The next ones are its children, and the alternatives to it are its siblings.
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    tree: &'a ArchivedTree,
    pos: usize,
}

/// What is below a node that has children. The number of such nodes before it gives both the highest percentile and the
/// children, and is only counted once.
#[derive(Clone, Copy)]
pub struct Below<'a> {
    node: NodeRef<'a>,
    parent: usize,
}

impl<'a> Below<'a> {
    /// `false` if the words have no percentile that is accepted, where higher ones are more likely to be. It's only a
    /// lookup, so it can also be `true` for these: if there are only a few words or if the highest one is almost accepted.
    #[inline]
    pub fn can_have(&self, accepts: impl FnOnce(u16) -> bool) -> bool {
        self.stored_max().is_none_or(accepts)
    }

    /// Rounded up, and `None` if there are only a few words. Then no node below has one either.
    #[inline]
    fn stored_max(&self) -> Option<u16> {
        self.node.tree.highest_below(self.parent)
    }

    /// See [`NodeRef::max_child_percentile`]
    pub fn max_percentile(&self) -> u16 {
        let limit = self.stored_max();
        let mut highest = 0;
        // most often only one at a time, and then nothing is allocated
        let (mut next, mut others) = (Some(*self), vec![]);
        while limit != Some(highest)
            && let Some(below) = next.take().or_else(|| others.pop())
        {
            // the highest one is rounded to the limit
            let can_be_higher = |max| max > highest && Some(max) == limit;
            if limit.is_some() && !below.can_have(can_be_higher) {
                continue;
            }
            let Some(mut node) = below.first_child() else {
                continue;
            };
            loop {
                highest = highest.max(node.percentile());
                if let Some(below) = node.below() {
                    others.extend(next.replace(below));
                }
                if !node.move_to_next_sibling() {
                    break;
                }
            }
        }
        highest
    }

    /// `None` only if the data is damaged
    #[inline]
    pub fn first_child(&self) -> Option<NodeRef<'a>> {
        let pos = self.node.tree.first_child(self.parent)?;
        (pos > self.node.pos).then_some(NodeRef { pos, ..self.node })
    }
}

impl<'a> NodeRef<'a> {
    pub(super) fn new(tree: &'a ArchivedTree, pos: usize) -> Self {
        Self { tree, pos }
    }

    /// In the order of the tree: first all first letters, then all second ones, and so on.
    #[inline]
    pub fn pos(&self) -> usize {
        self.pos
    }

    #[inline]
    pub fn char(&self) -> char {
        self.tree.char(self.pos)
    }

    /// `true` if this node terminates a word, which is faster than [`Self::word_value`].
    #[inline]
    pub fn is_word(&self) -> bool {
        self.tree.is_word.get(self.pos)
    }

    /// The `(percentile, number)` of this node's word, or `None` for a
    /// non-word node. Callers on the hot path should gate this behind cheaper checks (`is_word`, the edit
    /// distance) and call it once.
    #[inline]
    pub fn word_value(&self) -> Option<(u16, u32)> {
        self.is_word().then(|| {
            let number = self.tree.is_word.count_before(self.pos) as u32;
            (self.tree.percentile(number), number)
        })
    }

    #[inline]
    pub fn number(&self) -> Option<u32> {
        self.word_value().map(|(_, number)| number)
    }

    #[inline]
    pub fn percentile(&self) -> u16 {
        self.word_value().map_or(0, |(percentile, _)| percentile)
    }

    #[inline]
    pub fn is_folder(&self) -> bool {
        self.tree.is_folder.get(self.pos)
    }

    /// The highest percentile of the words below this node. 0 if there are none. It's looked up in the children.
    pub fn max_child_percentile(&self) -> u16 {
        self.below().map_or(0, |below| below.max_percentile())
    }

    #[inline]
    pub fn is_last_sibling(&self) -> bool {
        self.tree.is_last_sibling(self.pos)
    }

    #[inline]
    pub fn has_children(&self) -> bool {
        self.tree.has_children.get(self.pos)
    }

    /// returns true if moved to next sibling,
    /// otherwise false without moving
    #[inline]
    pub fn move_to_next_sibling(&mut self) -> bool {
        let has_next = !self.is_last_sibling();
        self.pos += usize::from(has_next);
        has_next
    }

    /// If has children, then return a new NodeRef pointing
    /// to the first child, otherwise returns None
    #[inline]
    pub fn children(&self) -> Option<NodeRef<'a>> {
        self.below()?.first_child()
    }

    #[inline]
    pub(crate) fn below(&self) -> Option<Below<'a>> {
        self.has_children().then(|| Below {
            node: *self,
            parent: self.tree.has_children.count_before(self.pos),
        })
    }

    /// If node has children, then moves to first child
    /// and returns true, otherwise doesn't move and
    /// returns false
    #[inline]
    pub fn move_to_first_child(&mut self) -> bool {
        match self.children() {
            Some(first) => {
                *self = first;
                true
            }
            None => false,
        }
    }

    /// Moves to the sibling with this letter, which can be this node or one after it, and returns
    /// true if found. Otherwise doesn't move and returns false.
    #[inline]
    pub fn move_to_sibling_matching(&mut self, chr: char) -> bool {
        // they are sorted, and the first letters of Chinese words are 29,000 siblings
        let mut end = self.tree.last_sibling(self.pos) + 1;
        let mut pos = self.pos;
        while pos < end {
            let middle = pos.midpoint(end);
            match self.tree.char(middle).cmp(&chr) {
                Ordering::Less => pos = middle + 1,
                Ordering::Equal => {
                    self.pos = middle;
                    return true;
                }
                Ordering::Greater => end = middle,
            }
        }
        false
    }
}

impl std::fmt::Debug for NodeRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at {}", self.char(), self.pos)
    }
}

impl std::fmt::Display for NodeRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.char())
    }
}
