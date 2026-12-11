// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A set of the nodes of one document: a flag per node, cheaper than
//! hashing for sets that may hold every node.

use rstx_core::{Document, NodeId};

pub(crate) struct NodeSet(Vec<bool>);

impl NodeSet {
    /// An empty set for the nodes of `doc`.
    pub(crate) fn new(doc: &Document) -> Self {
        NodeSet(vec![false; doc.len()])
    }

    fn index(id: NodeId) -> usize {
        usize::try_from(id.as_u32()).unwrap_or(usize::MAX)
    }

    /// Adds `id`; whether it was not in the set.
    pub(crate) fn insert(&mut self, id: NodeId) -> bool {
        let index = Self::index(id);
        if index >= self.0.len() {
            self.0.resize(index + 1, false);
        }
        match self.0.get_mut(index) {
            Some(flag) if !*flag => {
                *flag = true;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn contains(&self, id: NodeId) -> bool {
        self.0.get(Self::index(id)).copied().unwrap_or(false)
    }
}
