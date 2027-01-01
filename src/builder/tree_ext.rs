use super::node_ext::InsertionPoint::{Before, First, Last, Match};
use super::{NodeData, NodeRefExt};
use ego_tree::{NodeId, Tree};

pub trait TreeExt {
    /// The child with this char, which is inserted at its alphabetically sorted position if there is none
    fn child_or_insert(&mut self, current: NodeId, node_char: char) -> NodeId;
}

impl TreeExt for Tree<NodeData> {
    fn child_or_insert(&mut self, id: NodeId, node_char: char) -> NodeId {
        let new = || NodeData::new(node_char);
        match self.get_unchecked(id).insertion_point_for(&node_char) {
            First => self.get_unchecked_mut(id).prepend(new()).id(),
            Last => self.get_unchecked_mut(id).append(new()).id(),
            Match(child_id) => child_id,
            Before(child_id) => self.get_unchecked_mut(child_id).insert_before(new()).id(),
        }
    }
}
