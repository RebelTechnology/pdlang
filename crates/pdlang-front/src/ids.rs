//! The index newtypes of a parsed patch: a node's index ([`NodeId`]), an inlet's ([`InletIdx`]) and an outlet's
//! ([`OutletIdx`]).
//!
//! Each holds a `u32` (`pdparse::MAX_CANVASES` keeps every node index below 2^32) and converts only by a named call:
//! no `From`, no arithmetic operators and no comparison with a bare number, so every place an index leaves or enters
//! its type is a call `git grep` can count. `Debug` and `Display` print the bare number, as `usize` does, so a text
//! that prints an index reads the same whichever of the two carries it.
//!
//! `from_untyped` / `untyped` are the seams between typed and still-untyped code, kept apart from the permanent
//! conversions `new` / `index` (a parser making an index, a `Vec` indexed by one) so that the seams can be counted
//! and removed on their own.

use std::fmt;

use crate::pdparse::{Patch, SUB_BASE};

macro_rules! index_type {
    ($(#[$doc:meta])* $name:ident, $what:literal, $a:literal) => {
        $(#[$doc])*
        #[repr(transparent)]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u32);

        impl $name {
            #[doc = concat!("The ", $what, " of index `index`. Panics if it does not fit 32 bits.")]
            pub fn new(index: usize) -> Self {
                $name(u32::try_from(index).unwrap_or_else(|_| {
                    panic!(concat!($what, " index {} does not fit ", $a, " ", stringify!($name)), index)
                }))
            }

            #[doc = concat!("The ", $what, " of index `index`, for a constant: a `u32` always fits, so no panic.")]
            pub const fn from_u32(index: u32) -> Self {
                $name(index)
            }

            /// The index as a `usize` (a `Vec` position, or a number to compute with).
            pub fn index(self) -> usize {
                self.0 as usize
            }

            /// The typed index of an untyped one, where typed code meets code that still carries a `usize`.
            pub fn from_untyped(index: usize) -> Self {
                Self::new(index)
            }

            /// The untyped index, where typed code meets code that still carries a `usize`.
            pub fn untyped(self) -> usize {
                self.index()
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&self.0, f)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }
    };
}

index_type!(
    /// A node's index in its patch: the k-th flattened canvas's nodes are `SUB_BASE * k + ordinal`.
    NodeId,
    "node",
    "a"
);
index_type!(
    /// An inlet's number on its box.
    InletIdx,
    "inlet",
    "an"
);
index_type!(
    /// An outlet's number on its box.
    OutletIdx,
    "outlet",
    "an"
);

impl NodeId {
    /// The node of ordinal `ordinal` in the flattened canvas `canvas` (`canvas * SUB_BASE + ordinal`). The round trip
    /// through [`NodeId::canvas`] and [`NodeId::ordinal`] holds for an ordinal below `SUB_BASE`.
    pub fn in_canvas(canvas: usize, ordinal: usize) -> Self {
        NodeId::new(canvas * SUB_BASE + ordinal)
    }

    /// The flattened canvas the node is in (`index / SUB_BASE`).
    pub fn canvas(self) -> usize {
        self.index() / SUB_BASE
    }

    /// The node's ordinal in its flattened canvas (`index % SUB_BASE`).
    pub fn ordinal(self) -> usize {
        self.index() % SUB_BASE
    }

    /// The next index (`index + 1`), for a pass that numbers the nodes it adds one after another.
    pub fn succ(self) -> Self {
        NodeId::new(self.index() + 1)
    }
}

impl Patch {
    /// A fresh node index: one past the largest node index of the patch, 1 for a patch with no node.
    pub fn next_id(&self) -> NodeId {
        self.nodes
            .iter()
            .map(|n| n.index)
            .max()
            .map_or(NodeId::new(1), NodeId::succ)
    }
}

#[cfg(test)]
mod ids_tests;
