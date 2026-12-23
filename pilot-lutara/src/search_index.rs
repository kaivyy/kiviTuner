//! Precomputed, frame-allocation-free definition search index for Map Explorer.
//!
//! Avoids lowercasing, formatting, and scanning all definitions on every render frame.
//! Rebuilt only when a document's definitions change, and memoizes filtered index lists
//! keyed by `(query, category, dim_filter, defs_revision)`.

use std::collections::HashSet;

use kivi_defs::model::{MapDef, MapKind};

use crate::app::DimFilter;

#[derive(Clone, Debug)]
struct IndexedEntry {
    name_lower: String,
    category_lower: String,
    addr_hex: String,
    kind: MapKind,
    rows: usize,
    cols: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FilterKey {
    query: String,
    category: Option<String>,
    dim_filter: DimFilter,
    defs_revision: u64,
}

/// Precomputed searchable index over a document's `Vec<MapDef>`.
#[derive(Clone, Debug, Default)]
pub struct DefinitionIndex {
    defs_revision: u64,
    entries: Vec<IndexedEntry>,
    cached_key: Option<FilterKey>,
    cached_indices: Vec<usize>,
}

impl DefinitionIndex {
    /// Builds a fresh search index once when definitions load or change.
    pub fn build(defs: &[MapDef], defs_revision: u64) -> Self {
        let mut entries = Vec::with_capacity(defs.len());
        for def in defs {
            let cat = if def.category.trim().is_empty() {
                "Uncategorized".to_owned()
            } else {
                def.category.clone()
            };
            entries.push(IndexedEntry {
                name_lower: def.name.to_ascii_lowercase(),
                category_lower: cat.to_ascii_lowercase(),
                addr_hex: format!("{:04x}", def.address),
                kind: def.kind,
                rows: def.rows,
                cols: def.cols,
            });
        }
        Self {
            defs_revision,
            entries,
            cached_key: None,
            cached_indices: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns memoized matching definition indices for the active query & filters.
    pub fn query(
        &mut self,
        raw_query: &str,
        category_filter: Option<&str>,
        dim_filter: DimFilter,
    ) -> &[usize] {
        let q = raw_query.trim().to_ascii_lowercase();
        let key = FilterKey {
            query: q.clone(),
            category: category_filter.map(str::to_owned),
            dim_filter,
            defs_revision: self.defs_revision,
        };
        if self.cached_key.as_ref() == Some(&key) {
            return &self.cached_indices;
        }
        let needle_hex = q.strip_prefix("0x").unwrap_or(&q);
        let cat_filter_lower = category_filter.map(str::to_ascii_lowercase);
        self.cached_indices.clear();
        for (idx, e) in self.entries.iter().enumerate() {
            if let Some(ref cf) = cat_filter_lower {
                if e.category_lower != *cf {
                    continue;
                }
            }
            if !matches_dim_filter(e, dim_filter) {
                continue;
            }
            if !q.is_empty()
                && !e.name_lower.contains(&q)
                && !e.category_lower.contains(&q)
                && !e.addr_hex.contains(needle_hex)
            {
                continue;
            }
            self.cached_indices.push(idx);
        }
        self.cached_key = Some(key);
        &self.cached_indices
    }

    /// Immutable virtualized row flattening for `&PilotApp` render paths using
    /// pre-lowercased index entries (zero per-frame string lowercasing/formatting).
    pub fn build_visible_rows_ref(
        &self,
        defs: &[MapDef],
        raw_query: &str,
        category_filter: Option<&str>,
        dim_filter: DimFilter,
        collapsed: &HashSet<String>,
    ) -> Vec<ExplorerRow> {
        let q = raw_query.trim().to_ascii_lowercase();
        let needle_hex = q.strip_prefix("0x").unwrap_or(&q);
        let cat_filter_lower = category_filter.map(str::to_ascii_lowercase);
        let mut by_cat: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        for (idx, e) in self.entries.iter().enumerate() {
            if let Some(ref cf) = cat_filter_lower {
                if e.category_lower != *cf {
                    continue;
                }
            }
            if !matches_dim_filter(e, dim_filter) {
                continue;
            }
            if !q.is_empty()
                && !e.name_lower.contains(&q)
                && !e.category_lower.contains(&q)
                && !e.addr_hex.contains(needle_hex)
            {
                continue;
            }
            let cat = defs
                .get(idx)
                .map(|d| {
                    if d.category.trim().is_empty() {
                        "Uncategorized".to_owned()
                    } else {
                        d.category.clone()
                    }
                })
                .unwrap_or_else(|| "Uncategorized".to_owned());
            by_cat.entry(cat).or_default().push(idx);
        }
        let mut rows = Vec::with_capacity(self.entries.len().min(64) + by_cat.len());
        for (cat, items) in by_cat {
            let is_collapsed = collapsed.contains(&cat);
            rows.push(ExplorerRow::Group {
                category: cat,
                count: items.len(),
                collapsed: is_collapsed,
            });
            if !is_collapsed {
                for def_idx in items {
                    rows.push(ExplorerRow::Map(def_idx));
                }
            }
        }
        rows
    }
}

/// Flattened row inside the virtualized Map Explorer list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerRow {
    Group {
        category: String,
        count: usize,
        collapsed: bool,
    },
    Map(usize),
}

fn matches_dim_filter(e: &IndexedEntry, filter: DimFilter) -> bool {
    match filter {
        DimFilter::All => true,
        DimFilter::D2 => e.kind == MapKind::Table && e.rows > 1 && e.cols > 1,
        DimFilter::D1 => {
            e.kind == MapKind::Function
                || (e.kind == MapKind::Table && (e.rows == 1 || e.cols == 1) && e.rows * e.cols > 1)
        }
        DimFilter::Scalar => {
            e.kind == MapKind::Constant || e.kind == MapKind::Flag || (e.rows == 1 && e.cols == 1)
        }
    }
}
