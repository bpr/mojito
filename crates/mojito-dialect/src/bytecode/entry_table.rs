//! The table a package's type section is: its entries' offsets, then the
//! entries, each read in place by its index.

use std::ops::Range;
use std::sync::Arc;

/// The entries of a package section that holds each value once: a table of
/// offsets, then the entries it places, each read in place by its index.
pub struct EntryTable {
    bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
    /// Where the entries start in `bytes`.
    start: usize,
    /// Where each entry starts, then where the last one ends, relative to
    /// `start`.
    offsets: Vec<u32>,
}

impl EntryTable {
    /// The table at `range` of `bytes`, as [`Self::encode`] writes one.
    ///
    /// # Errors
    ///
    /// When the range leaves `bytes`, or its offset table is malformed.
    pub fn new(
        bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
        range: Range<usize>,
    ) -> Result<Self, String> {
        let section = (*bytes)
            .as_ref()
            .get(range.clone())
            .ok_or_else(|| "the type section overruns its package".to_string())?;
        let word = |at: usize| {
            section
                .get(at * 4..at * 4 + 4)
                .and_then(|word| word.try_into().ok())
                .map(u32::from_le_bytes)
                .ok_or_else(|| "the type section is truncated".to_string())
        };
        let count = word(0)? as usize;
        let offsets = (1..=count + 1).map(word).collect::<Result<Vec<_>, _>>()?;
        let start = (count + 2) * 4;
        let monotonic = offsets.windows(2).all(|pair| pair[0] <= pair[1]);
        if offsets.first() != Some(&0)
            || !monotonic
            || start + offsets[count] as usize != section.len()
        {
            return Err("the type section's offsets are malformed".to_string());
        }
        Ok(Self {
            bytes,
            start: range.start + start,
            offsets,
        })
    }

    /// `entries` as a table: their count, then each entry's start and the
    /// last one's end as 4-byte little-endian offsets, then the entries.
    pub fn encode(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut section = Vec::new();
        let mut offset = 0u32;
        section.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        section.extend_from_slice(&offset.to_le_bytes());
        for entry in entries {
            offset += entry.len() as u32;
            section.extend_from_slice(&offset.to_le_bytes());
        }
        for entry in entries {
            section.extend_from_slice(entry);
        }
        section
    }

    /// How many entries the table holds.
    pub const fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    /// Whether the table holds no entry.
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The entry at `index`; `None` when the table holds no such entry.
    pub fn get(&self, index: usize) -> Option<&[u8]> {
        let (start, end) = (self.offsets.get(index)?, self.offsets.get(index + 1)?);
        (*self.bytes)
            .as_ref()
            .get(self.start + *start as usize..self.start + *end as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(bytes: Vec<u8>, end: usize) -> Result<EntryTable, String> {
        EntryTable::new(Arc::new(bytes), 0..end)
    }

    #[test]
    fn a_table_gives_each_entry_back_by_its_index() {
        let bytes = EntryTable::encode(&[vec![1, 2], Vec::new(), vec![3]]);
        let length = bytes.len();
        let read = table(bytes, length).expect("a well-formed table");
        let entries: Vec<_> = (0..4).map(|index| read.get(index)).collect();
        assert_eq!(entries, [Some(&[1, 2][..]), Some(&[]), Some(&[3]), None]);
    }

    #[test]
    fn a_malformed_table_is_refused() {
        let bytes = vec![1u8, 0, 0, 0, 5, 0, 0, 0];
        assert!(table(bytes.clone(), 8).is_err());
        assert!(table(bytes, 9).is_err());
    }
}
