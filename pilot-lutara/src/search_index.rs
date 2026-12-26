//! Precomputed, frame-allocation-free definition search index for Map Explorer.
//!
//! Avoids lowercasing, formatting, and scanning all definitions on every render frame.
//! Rebuilt only when a document's definitions change, and memoizes filtered index lists
//! keyed by `(query, category, dim_filter, defs_revision)`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use kivi_defs::model::{MapDef, MapKind};

use crate::app::DimFilter;

#[derive(Clone, Debug)]
struct IndexedEntry {
    name_lower: String,
    category_lower: String,
    category_idx: usize,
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct VisibleRowsKey {
    query: String,
    category: Option<String>,
    dim_filter: DimFilter,
    collapsed: Vec<String>,
    defs_revision: u64,
}

/// Precomputed searchable index over a document's `Vec<MapDef>`.
#[derive(Clone, Debug, Default)]
pub struct DefinitionIndex {
    defs_revision: u64,
    entries: Vec<IndexedEntry>,
    categories: Vec<(usize, String, usize)>,
    cached_key: Option<FilterKey>,
    cached_indices: Vec<usize>,
    cached_rows: RefCell<Option<(VisibleRowsKey, Rc<Vec<ExplorerRow>>)>>,
}

impl DefinitionIndex {
    /// Builds a fresh search index once when definitions load or change.
    pub fn build(defs: &[MapDef], defs_revision: u64) -> Self {
        let mut cat_map: std::collections::BTreeMap<String, (usize, usize)> =
            std::collections::BTreeMap::new();
        for (idx, def) in defs.iter().enumerate() {
            let cat = if def.category.trim().is_empty() {
                "Uncategorized".to_owned()
            } else {
                def.category.clone()
            };
            cat_map
                .entry(cat)
                .and_modify(|e| e.1 += 1)
                .or_insert((idx, 1));
        }
        let mut categories = Vec::with_capacity(cat_map.len());
        let mut cat_pos: std::collections::HashMap<String, usize> =
            std::collections::HashMap::with_capacity(cat_map.len());
        for (pos, (label, (first_idx, count))) in cat_map.into_iter().enumerate() {
            cat_pos.insert(label.clone(), pos);
            categories.push((first_idx, label, count));
        }

        let mut entries = Vec::with_capacity(defs.len());
        for def in defs {
            let cat = if def.category.trim().is_empty() {
                "Uncategorized"
            } else {
                def.category.as_str()
            };
            let category_idx = cat_pos.get(cat).copied().unwrap_or(0);
            entries.push(IndexedEntry {
                name_lower: def.name.to_ascii_lowercase(),
                category_lower: cat.to_ascii_lowercase(),
                category_idx,
                addr_hex: format!("{:04x}", def.address),
                kind: def.kind,
                rows: def.rows,
                cols: def.cols,
            });
        }
        Self {
            defs_revision,
            entries,
            categories,
            cached_key: None,
            cached_indices: Vec::new(),
            cached_rows: RefCell::new(None),
        }
    }

    /// Precomputed sorted `(first_def_idx, category_label, map_count)` list in O(1).
    pub fn categories(&self) -> &[(usize, String, usize)] {
        &self.categories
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

    /// Cached virtualized row flattening for `&PilotApp` render paths.
    /// Avoids rescanning 10k maps on every scroll tick when filters and collapse set are unchanged.
    pub fn build_visible_rows_ref(
        &self,
        _defs: &[MapDef],
        raw_query: &str,
        category_filter: Option<&str>,
        dim_filter: DimFilter,
        collapsed: &HashSet<String>,
    ) -> Rc<Vec<ExplorerRow>> {
        let q = raw_query.trim().to_ascii_lowercase();
        let mut collapsed_sorted: Vec<String> = collapsed.iter().cloned().collect();
        collapsed_sorted.sort_unstable();
        let key = VisibleRowsKey {
            query: q.clone(),
            category: category_filter.map(str::to_owned),
            dim_filter,
            collapsed: collapsed_sorted,
            defs_revision: self.defs_revision,
        };
        if let Some((ref cached_key, ref rows)) = *self.cached_rows.borrow() {
            if cached_key == &key {
                return Rc::clone(rows);
            }
        }

        let needle_hex = q.strip_prefix("0x").unwrap_or(&q);
        let cat_filter_lower = category_filter.map(str::to_ascii_lowercase);
        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); self.categories.len()];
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
            if let Some(bucket) = buckets.get_mut(e.category_idx) {
                bucket.push(idx);
            }
        }
        let mut rows = Vec::with_capacity(self.entries.len().min(64) + buckets.len());
        for (cat_idx, items) in buckets.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            let cat_name = &self.categories[cat_idx].1;
            let is_collapsed = collapsed.contains(cat_name);
            rows.push(ExplorerRow::Group {
                cat_idx,
                category: cat_name.clone(),
                count: items.len(),
                collapsed: is_collapsed,
            });
            if !is_collapsed {
                for def_idx in items {
                    rows.push(ExplorerRow::Map(def_idx));
                }
            }
        }
        let rc = Rc::new(rows);
        *self.cached_rows.borrow_mut() = Some((key, Rc::clone(&rc)));
        rc
    }
}

/// Flattened row inside the virtualized Map Explorer list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerRow {
    Group {
        cat_idx: usize,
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
