//! `CellId`: a state cell of the run-time queue program (docs/DESIGN-newtypes.md 2.1, 2.3).

/// A state cell of the queue program: an index into the f32 cells the queue builder allocates (`cells.len()`).
/// `Default` is cell 0, as `u32`'s default, for the queue's structs that derive `Default`.
#[repr(transparent)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellId(u32);

impl CellId {
    /// The cell numbered `i`; a `const fn`, so a cell constant or a pattern's constant can name one.
    pub const fn new(i: u32) -> Self {
        CellId(i)
    }

    /// The cell's number (the value an IR constant takes).
    pub fn get(self) -> u32 {
        self.0
    }

    /// The cell's number as a `Vec` index.
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The cell `k` past this one (`cell..cell + 3` of a `line~`'s state).
    pub fn offset(self, k: u32) -> CellId {
        CellId(self.0 + k)
    }

    /// The bridge from untyped code (docs/DESIGN-newtypes.md 2.3).
    pub fn from_untyped(i: u32) -> Self {
        CellId(i)
    }

    /// The bridge into untyped code.
    pub fn untyped(self) -> u32 {
        self.0
    }
}

impl std::fmt::Debug for CellId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl std::fmt::Display for CellId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::CellId;

    #[test]
    fn a_cell_prints_and_orders_as_its_number() {
        let c = CellId::new(7);
        assert_eq!(format!("{c} {c:?} {:?}", [c, c.offset(2)]), "7 7 [7, 9]");
        assert_eq!((c.get(), c.index()), (7, 7));
        assert!(c < c.offset(1));
        assert_eq!(CellId::from_untyped(c.untyped()), c);
    }

    #[test]
    fn a_cell_formats_with_the_numbers_flags() {
        let c = CellId::new(42);
        assert_eq!(
            format!("{c:>4}|{c:04}|{c:#x?}"),
            format!("{:>4}|{:04}|{:#x?}", 42u32, 42u32, 42u32)
        );
        assert_eq!(format!("{:?}", Some((c, 1usize))), "Some((42, 1))");
    }

    #[test]
    fn a_cell_defaults_to_zero_and_hashes_as_its_number() {
        use std::collections::BTreeSet;
        assert_eq!(CellId::default(), CellId::new(0));
        const FIRST: CellId = CellId::new(0);
        assert!(matches!(CellId::default(), FIRST));
        let set: BTreeSet<CellId> = [5, 1, 3].map(CellId::new).into_iter().collect();
        assert_eq!(set.iter().map(|c| c.get()).collect::<Vec<_>>(), [1, 3, 5]);
        assert_eq!(std::mem::size_of::<CellId>(), 4);
        assert_eq!(CellId::new(3).offset(4), CellId::new(7));
    }
}
