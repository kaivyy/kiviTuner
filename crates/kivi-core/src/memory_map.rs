use crate::hash::{compute_hashes_chunks, BinaryHashes};
use crate::types::{DType, Endian, TypeError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, OnceLock};
use thiserror::Error;

pub const MEMORY_PAGE_SIZE: usize = 4096;

#[derive(Error, Debug, PartialEq)]
pub enum MemoryError {
    #[error("Address 0x{addr:X} out of bounds (size 0x{size:X})")]
    OutOfBounds { addr: usize, size: usize },
    #[error("Type conversion error: {0}")]
    Type(#[from] TypeError),
}

/// Paged copy-on-write ROM buffer split into 4 KiB `Arc<Vec<u8>>` pages.
/// Clones share page allocations in O(pages) until individual pages are mutated,
/// while a lazy `flat_cache` preserves zero-cost slice access for legacy scanners.
#[derive(Debug)]
pub struct MemoryMap {
    pages: Vec<Arc<Vec<u8>>>,
    byte_len: usize,
    hashes: BinaryHashes,
    flat_cache: OnceLock<Arc<[u8]>>,
    /// Lowest logical address represented by this image, when known.
    ///
    /// * `Some(0)` — the image is known to start at address zero.
    /// * `Some(n)` — the image is known to start at address `n`.
    /// * `None` — the address is **unknown**.
    base_address: Option<u32>,
}

impl Clone for MemoryMap {
    fn clone(&self) -> Self {
        Self {
            pages: self.pages.clone(),
            byte_len: self.byte_len,
            hashes: self.hashes.clone(),
            // Keep cloned instances free of eager flat allocations until requested.
            flat_cache: OnceLock::new(),
            base_address: self.base_address,
        }
    }
}

#[derive(Deserialize)]
struct MemoryMapWire {
    data: Vec<u8>,
    hashes: BinaryHashes,
    #[serde(default)]
    base_address: Option<u32>,
}

mod flat_bytes_serde {
    use serde::Serializer;

    pub fn serialize<S: Serializer>(data: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(data)
    }
}

impl Serialize for MemoryMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct WireRef<'a> {
            #[serde(with = "flat_bytes_serde")]
            data: &'a [u8],
            hashes: &'a BinaryHashes,
            base_address: Option<u32>,
        }

        if let Some(cached) = self.flat_cache.get() {
            return WireRef {
                data: cached,
                hashes: &self.hashes,
                base_address: self.base_address,
            }
            .serialize(serializer);
        }
        let materialized = self.materialize_vec();
        WireRef {
            data: &materialized,
            hashes: &self.hashes,
            base_address: self.base_address,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MemoryMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = MemoryMapWire::deserialize(deserializer)?;
        let byte_len = wire.data.len();
        let pages = Self::split_into_pages(&wire.data);
        Ok(Self {
            pages,
            byte_len,
            hashes: wire.hashes,
            flat_cache: OnceLock::new(),
            base_address: wire.base_address,
        })
    }
}

impl MemoryMap {
    fn split_into_pages(data: &[u8]) -> Vec<Arc<Vec<u8>>> {
        if data.is_empty() {
            return Vec::new();
        }
        data.chunks(MEMORY_PAGE_SIZE)
            .map(|chunk| Arc::new(chunk.to_vec()))
            .collect()
    }

    fn materialize_vec(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.byte_len);
        for page in &self.pages {
            out.extend_from_slice(page);
        }
        out
    }

    fn materialize_flat_arc(&self) -> Arc<[u8]> {
        Arc::from(self.materialize_vec())
    }

    fn copy_range_into(&self, offset: usize, dst: &mut [u8]) {
        if dst.is_empty() {
            return;
        }
        let mut cur_off = offset;
        let mut dst_pos = 0usize;
        while dst_pos < dst.len() {
            let page_idx = cur_off / MEMORY_PAGE_SIZE;
            let in_page = cur_off % MEMORY_PAGE_SIZE;
            let page = &self.pages[page_idx];
            let take = (page.len() - in_page).min(dst.len() - dst_pos);
            dst[dst_pos..dst_pos + take].copy_from_slice(&page[in_page..in_page + take]);
            cur_off += take;
            dst_pos += take;
        }
    }

    fn write_range_cow(&mut self, offset: usize, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut cur_off = offset;
        let mut src_pos = 0usize;
        while src_pos < bytes.len() {
            let page_idx = cur_off / MEMORY_PAGE_SIZE;
            let in_page = cur_off % MEMORY_PAGE_SIZE;
            let page = Arc::make_mut(&mut self.pages[page_idx]);
            let take = (page.len() - in_page).min(bytes.len() - src_pos);
            page[in_page..in_page + take].copy_from_slice(&bytes[src_pos..src_pos + take]);
            cur_off += take;
            src_pos += take;
        }
        self.flat_cache = OnceLock::new();
    }

    pub fn new(data: Vec<u8>) -> Self {
        Self::with_base(data, None)
    }

    /// Wraps raw image bytes while preserving the caller-supplied base address (`None` if unknown).
    pub fn with_base(data: Vec<u8>, base_address: Option<u32>) -> Self {
        let byte_len = data.len();
        let pages = Self::split_into_pages(&data);
        let hashes = compute_hashes_chunks(pages.iter().map(|p| p.as_slice()));
        // Reuse the caller-owned Vec if small/already contiguous only isn't stored directly;
        // splitting into 4 KiB pages lets cloned baselines share unmodified pages with zero copy.
        Self {
            pages,
            byte_len,
            hashes,
            flat_cache: OnceLock::new(),
            base_address,
        }
    }

    /// Returns the base address of this memory image (`None` when unknown).
    pub fn base_address(&self) -> Option<u32> {
        self.base_address
    }

    /// Updates the logical base address of this image without modifying bytes or hashes.
    pub fn set_base_address(&mut self, base_address: Option<u32>) {
        self.base_address = base_address;
    }

    pub fn len(&self) -> usize {
        self.byte_len
    }

    pub fn is_empty(&self) -> bool {
        self.byte_len == 0
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn as_slice(&self) -> &[u8] {
        self.flat_cache
            .get_or_init(|| self.materialize_flat_arc())
            .as_ref()
    }

    pub fn shared_flat_arc(&self) -> Arc<[u8]> {
        Arc::clone(self.flat_cache.get_or_init(|| self.materialize_flat_arc()))
    }

    pub fn drop_flat_cache(&mut self) -> bool {
        if self.flat_cache.get().is_some() {
            self.flat_cache = OnceLock::new();
            true
        } else {
            false
        }
    }

    pub fn flat_cache_bytes(&self) -> usize {
        self.flat_cache.get().map_or(0, |b| b.len())
    }

    /// Counts resident bytes on pages whose `Arc` pointer diverges from `baseline`.
    pub fn unique_resident_bytes_against(&self, baseline: &MemoryMap) -> usize {
        self.pages
            .iter()
            .enumerate()
            .filter(|(idx, page)| {
                baseline
                    .pages
                    .get(*idx)
                    .is_none_or(|orig| !Arc::ptr_eq(page, orig))
            })
            .map(|(_, page)| page.len())
            .sum()
    }

    pub fn hashes(&self) -> &BinaryHashes {
        &self.hashes
    }

    pub fn read_value(
        &self,
        addr: usize,
        dtype: DType,
        endian: Endian,
    ) -> Result<f64, MemoryError> {
        let size = dtype.byte_size();
        if addr
            .checked_add(size)
            .is_none_or(|end| end > self.byte_len)
        {
            return Err(MemoryError::OutOfBounds {
                addr,
                size: self.byte_len,
            });
        }
        let mut stack = [0u8; 8];
        let buf = &mut stack[..size];
        self.copy_range_into(addr, buf);
        dtype.read_f64(buf, endian).map_err(Into::into)
    }

    pub fn recompute_hashes(&mut self) -> &BinaryHashes {
        self.hashes = compute_hashes_chunks(self.pages.iter().map(|p| p.as_slice()));
        &self.hashes
    }

    pub fn write_value_deferred_hash(
        &mut self,
        addr: usize,
        val: f64,
        dtype: DType,
        endian: Endian,
    ) -> Result<(usize, Vec<u8>, Vec<u8>), MemoryError> {
        let size = dtype.byte_size();
        if addr
            .checked_add(size)
            .is_none_or(|end| end > self.byte_len)
        {
            return Err(MemoryError::OutOfBounds {
                addr,
                size: self.byte_len,
            });
        }
        let mut old_bytes = vec![0u8; size];
        self.copy_range_into(addr, &mut old_bytes);
        let mut new_bytes = vec![0u8; size];
        dtype.write_f64(val, &mut new_bytes, endian)?;
        if old_bytes != new_bytes {
            self.write_range_cow(addr, &new_bytes);
        }
        Ok((addr, old_bytes, new_bytes))
    }

    pub fn write_slice_deferred_hash(
        &mut self,
        offset: usize,
        bytes: &[u8],
    ) -> Result<(Vec<u8>, Vec<u8>), MemoryError> {
        if bytes.is_empty() {
            if offset > self.byte_len {
                return Err(MemoryError::OutOfBounds {
                    addr: offset,
                    size: self.byte_len,
                });
            }
            return Ok((Vec::new(), Vec::new()));
        }
        if offset
            .checked_add(bytes.len())
            .is_none_or(|end| end > self.byte_len)
        {
            return Err(MemoryError::OutOfBounds {
                addr: offset,
                size: self.byte_len,
            });
        }
        let mut old_bytes = vec![0u8; bytes.len()];
        self.copy_range_into(offset, &mut old_bytes);
        let new_bytes = bytes.to_vec();
        if old_bytes != new_bytes {
            self.write_range_cow(offset, bytes);
        }
        Ok((old_bytes, new_bytes))
    }

    pub fn write_value(
        &mut self,
        addr: usize,
        val: f64,
        dtype: DType,
        endian: Endian,
    ) -> Result<(), MemoryError> {
        self.write_value_deferred_hash(addr, val, dtype, endian)?;
        self.recompute_hashes();
        Ok(())
    }

    pub fn search_pattern(
        &self,
        pattern: &[u8],
        start_offset: usize,
        max_hits: usize,
    ) -> Vec<usize> {
        if pattern.is_empty()
            || max_hits == 0
            || start_offset
                .checked_add(pattern.len())
                .is_none_or(|end| end > self.byte_len)
        {
            return Vec::new();
        }
        let data = self.as_slice();
        let mut hits = Vec::new();
        let mut pos = start_offset;
        while let Some(rel) = data[pos..].windows(pattern.len()).position(|w| w == pattern) {
            let abs = pos + rel;
            hits.push(abs);
            if hits.len() >= max_hits {
                break;
            }
            pos = abs + 1;
        }
        hits
    }

    pub fn read_window_vec(&self, offset: usize, length: usize) -> Vec<u8> {
        if offset >= self.byte_len || length == 0 {
            return Vec::new();
        }
        let end = offset.saturating_add(length).min(self.byte_len);
        let actual = end - offset;
        let mut out = vec![0u8; actual];
        self.copy_range_into(offset, &mut out);
        out
    }

    pub fn get_window(&self, offset: usize, length: usize) -> &[u8] {
        let slice = self.as_slice();
        if offset >= slice.len() {
            &[]
        } else {
            let end = offset.saturating_add(length).min(slice.len());
            &slice[offset..end]
        }
    }

    /// Returns `(offset, old_byte, new_byte)` for every differing byte vs `baseline`,
    /// skipping identical 4 KiB CoW pages in O(1) via `Arc::ptr_eq`.
    pub fn diff_bytes_against(&self, baseline: &MemoryMap) -> Vec<(usize, u8, u8)> {
        let len = self.byte_len.min(baseline.byte_len);
        let full_pages = len.div_ceil(MEMORY_PAGE_SIZE);
        let mut diffs = Vec::new();
        for p_idx in 0..full_pages {
            let page_cur = &self.pages[p_idx];
            let page_orig = &baseline.pages[p_idx];
            if Arc::ptr_eq(page_cur, page_orig) {
                continue;
            }
            let base_off = p_idx * MEMORY_PAGE_SIZE;
            let page_limit = (len - base_off).min(page_cur.len()).min(page_orig.len());
            for i in 0..page_limit {
                let c = page_cur[i];
                let o = page_orig[i];
                if c != o {
                    diffs.push((base_off + i, o, c));
                }
            }
        }
        diffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cow_clone_shares_pages_and_isolates_only_mutated_page() {
        let mut raw = vec![0x10u8; MEMORY_PAGE_SIZE * 2 + 512];
        for (i, b) in raw.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let orig = MemoryMap::new(raw);
        let mut cloned = orig.clone();
        assert_eq!(orig.page_count(), 3);
        for p in 0..3 {
            assert!(Arc::ptr_eq(&orig.pages[p], &cloned.pages[p]));
        }
        assert_eq!(cloned.unique_resident_bytes_against(&orig), 0);

        cloned
            .write_value_deferred_hash(16, 42.0, DType::U8, Endian::Little)
            .expect("write cloned page 0");
        assert!(!Arc::ptr_eq(&orig.pages[0], &cloned.pages[0]));
        assert!(Arc::ptr_eq(&orig.pages[1], &cloned.pages[1]));
        assert!(Arc::ptr_eq(&orig.pages[2], &cloned.pages[2]));
        assert_eq!(cloned.unique_resident_bytes_against(&orig), MEMORY_PAGE_SIZE);
        assert_eq!(
            orig.read_value(16, DType::U8, Endian::Little).unwrap(),
            16.0
        );
        assert_eq!(
            cloned.read_value(16, DType::U8, Endian::Little).unwrap(),
            42.0
        );
    }

    #[test]
    fn cross_page_reads_writes_windows_and_diffs_stay_exact() {
        let mut mem = MemoryMap::new(vec![0u8; MEMORY_PAGE_SIZE * 2 + 128]);
        let baseline = mem.clone();
        let boundary = MEMORY_PAGE_SIZE - 2;
        mem.write_value(boundary, 0x1234_5678u32 as f64, DType::U32, Endian::Big)
            .expect("cross-page u32 write");
        assert_eq!(
            mem.read_value(boundary, DType::U32, Endian::Big).unwrap(),
            0x1234_5678u32 as f64
        );
        assert_eq!(
            mem.read_window_vec(boundary, 4),
            vec![0x12, 0x34, 0x56, 0x78]
        );
        // read_window_vec must not materialize flat_cache.
        assert_eq!(mem.flat_cache_bytes(), 0);
        assert_eq!(mem.as_slice().len(), MEMORY_PAGE_SIZE * 2 + 128);
        assert_eq!(mem.flat_cache_bytes(), MEMORY_PAGE_SIZE * 2 + 128);
        assert!(mem.drop_flat_cache());
        assert_eq!(mem.flat_cache_bytes(), 0);

        let diffs = mem.diff_bytes_against(&baseline);
        assert_eq!(
            diffs,
            vec![
                (boundary, 0, 0x12),
                (boundary + 1, 0, 0x34),
                (boundary + 2, 0, 0x56),
                (boundary + 3, 0, 0x78),
            ]
        );
        assert_eq!(mem.hashes(), &crate::hash::compute_hashes(mem.as_slice()));
    }
}
