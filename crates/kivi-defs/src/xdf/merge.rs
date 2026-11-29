use super::finalize::resolve_linked_axes;
use super::parser::parse_xdf_full;
use super::types::{normalize_unique_id, XdfError};
use crate::model::{Definitions, XdfMergeDef, XdfMergeMapDef};
use std::collections::HashSet;

/// Preview action for merging items from an external definition into the current XDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XdfMergeAction {
    Add,
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct XdfMergePreviewEntry {
    pub kind: String,
    pub item_id: String,
    pub name: String,
    pub existing_name: Option<String>,
    pub action: XdfMergeAction,
}

fn extend_defs_from_include(target: &mut Definitions, child: Definitions, overrides: &HashSet<String>) {
    for m in child.maps {
        let uid = m.unique_id.as_deref().unwrap_or(&m.id);
        if overrides.contains(uid) || target.maps.iter().any(|x| x.unique_id.as_deref() == Some(uid)) {
            continue;
        }
        target.maps.push(m);
    }
    for c in child.constants {
        let uid = c.unique_id.as_deref().unwrap_or(&c.id);
        if overrides.contains(uid) || target.constants.iter().any(|x| x.unique_id.as_deref() == Some(uid)) {
            continue;
        }
        target.constants.push(c);
    }
    for f in child.flags {
        let uid = f.unique_id.as_deref().unwrap_or(&f.id);
        if overrides.contains(uid) || target.flags.iter().any(|x| x.unique_id.as_deref() == Some(uid)) {
            continue;
        }
        target.flags.push(f);
    }
    for fn_def in child.functions {
        if overrides.contains(&fn_def.unique_id)
            || target.functions.iter().any(|x| x.unique_id == fn_def.unique_id)
        {
            continue;
        }
        target.functions.push(fn_def);
    }
    for p in child.patches {
        if overrides.contains(&p.id) || target.patches.iter().any(|x| x.id == p.id) {
            continue;
        }
        target.patches.push(p);
    }
    for lt in child.lookup_tables {
        if !target.lookup_tables.iter().any(|x| x.id == lt.id) {
            target.lookup_tables.push(lt);
        }
    }
    for cs in child.checksums {
        if overrides.contains(&cs.id) || target.checksums.iter().any(|x| x.id == cs.id) {
            continue;
        }
        target.checksums.push(cs);
    }
    for sg in child.sync_groups {
        if let Some(existing) = target
            .sync_groups
            .iter_mut()
            .find(|x| x.name.eq_ignore_ascii_case(&sg.name))
        {
            for m in sg.member_ids {
                if !existing.member_ids.contains(&m) {
                    existing.member_ids.push(m);
                }
            }
        } else {
            target.sync_groups.push(sg);
        }
    }
    for (idx, cat_name) in child.categories {
        if !target
            .categories
            .iter()
            .any(|(ci, cn)| *ci == idx && cn.eq_ignore_ascii_case(&cat_name))
        {
            target.categories.push((idx, cat_name));
        }
    }
}

/// Resolves `<INCLUDE>` XDF sub-definitions recursively up to depth 4, skipping circular paths
/// and respecting `<INCLUDEOVERRIDE>` local copies.
pub fn resolve_xdf_includes<F>(
    root_xml: &str,
    mut load_include: F,
) -> Result<(Definitions, Vec<String>), XdfError>
where
    F: FnMut(&str) -> Result<String, String>,
{
    fn recurse<F>(
        xml: &str,
        depth: usize,
        visited: &mut HashSet<String>,
        warnings: &mut Vec<String>,
        load_include: &mut F,
    ) -> Result<Definitions, XdfError>
    where
        F: FnMut(&str) -> Result<String, String>,
    {
        let mut defs = parse_xdf_full(xml)?;
        if depth >= 4 {
            if !defs.includes.is_empty() {
                warnings.push("Maximum include nesting depth (4) reached".to_string());
            }
            return Ok(defs);
        }
        let overrides: HashSet<String> = defs
            .include_overrides
            .iter()
            .filter_map(|o| {
                if !o.source_id.is_empty() {
                    Some(o.source_id.clone())
                } else if !o.id.is_empty() {
                    Some(o.id.clone())
                } else {
                    None
                }
            })
            .collect();

        let include_list = defs.includes.clone();
        for inc in include_list {
            let norm_path = inc.path.replace('\\', "/").to_ascii_lowercase();
            if !visited.insert(norm_path) {
                warnings.push(format!("Circular XDF include skipped: {}", inc.path));
                continue;
            }
            match load_include(&inc.path) {
                Ok(child_xml) => {
                    let child = recurse(&child_xml, depth + 1, visited, warnings, load_include)?;
                    extend_defs_from_include(&mut defs, child, &overrides);
                }
                Err(err) => {
                    warnings.push(format!("Skipped missing/unreadable XDF include '{}': {err}", inc.path));
                }
            }
        }
        resolve_linked_axes(&mut defs);
        Ok(defs)
    }

    let mut visited = HashSet::new();
    let mut warnings = Vec::new();
    let defs = recurse(root_xml, 0, &mut visited, &mut warnings, &mut load_include)?;
    Ok((defs, warnings))
}

/// Computes an item-by-item merge preview between `target` and `incoming` definitions.
pub fn preview_xdf_merge(target: &Definitions, incoming: &Definitions) -> Vec<XdfMergePreviewEntry> {
    let mut out = Vec::new();
    if let (Some(tg), Some(ig)) = (&target.header.def_guid, &incoming.header.def_guid) {
        let t_clean = tg.trim();
        let i_clean = ig.trim();
        if !t_clean.is_empty() && t_clean.eq_ignore_ascii_case(i_clean) {
            out.push(XdfMergePreviewEntry {
                kind: "guid_collision".to_string(),
                item_id: i_clean.to_string(),
                name: format!("Matching DEFGUID {i_clean} (target and incoming share definition GUID)"),
                existing_name: Some(target.header.title.clone()),
                action: XdfMergeAction::Skip,
            });
        }
    }
    for m in &incoming.maps {
        let uid = m.unique_id.as_deref().unwrap_or(&m.id).to_string();
        let existing = target
            .maps
            .iter()
            .find(|x| x.unique_id.as_deref() == Some(uid.as_str()) || x.id == m.id);
        out.push(XdfMergePreviewEntry {
            kind: "table".to_string(),
            item_id: uid,
            name: m.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for c in &incoming.constants {
        let uid = c.unique_id.as_deref().unwrap_or(&c.id).to_string();
        let existing = target
            .constants
            .iter()
            .find(|x| x.unique_id.as_deref() == Some(uid.as_str()) || x.id == c.id);
        out.push(XdfMergePreviewEntry {
            kind: "constant".to_string(),
            item_id: uid,
            name: c.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for f in &incoming.flags {
        let uid = f.unique_id.as_deref().unwrap_or(&f.id).to_string();
        let existing = target
            .flags
            .iter()
            .find(|x| x.unique_id.as_deref() == Some(uid.as_str()) || x.id == f.id);
        out.push(XdfMergePreviewEntry {
            kind: "flag".to_string(),
            item_id: uid,
            name: f.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for fn_def in &incoming.functions {
        let existing = target
            .functions
            .iter()
            .find(|x| x.unique_id == fn_def.unique_id || x.id == fn_def.id);
        out.push(XdfMergePreviewEntry {
            kind: "function".to_string(),
            item_id: fn_def.unique_id.clone(),
            name: fn_def.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for cs in &incoming.checksums {
        let existing = target.checksums.iter().find(|x| x.id == cs.id);
        out.push(XdfMergePreviewEntry {
            kind: "checksum".to_string(),
            item_id: cs.id.clone(),
            name: cs.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for sg in &incoming.sync_groups {
        let existing = target
            .sync_groups
            .iter()
            .find(|x| x.name.eq_ignore_ascii_case(&sg.name));
        out.push(XdfMergePreviewEntry {
            kind: "sync_group".to_string(),
            item_id: sg.name.clone(),
            name: sg.name.clone(),
            existing_name: existing.map(|e| e.name.clone()),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    for lt in &incoming.lookup_tables {
        let existing = target.lookup_tables.iter().find(|x| x.id == lt.id);
        out.push(XdfMergePreviewEntry {
            kind: "lookup_table".to_string(),
            item_id: lt.id.clone(),
            name: if lt.title.is_empty() { lt.id.clone() } else { lt.title.clone() },
            existing_name: existing.map(|e| if e.title.is_empty() { e.id.clone() } else { e.title.clone() }),
            action: if existing.is_some() {
                XdfMergeAction::Overwrite
            } else {
                XdfMergeAction::Add
            },
        });
    }
    out
}

/// Applies selected items from `incoming` into `target` and records a `<MERGE>` ancestry entry.
pub fn apply_xdf_merge(
    target: &mut Definitions,
    incoming: &Definitions,
    source_file: &str,
    selected_ids: Option<&[String]>,
    overwrite_existing: bool,
) -> usize {
    let allow = |uid: &str, id: &str| {
        selected_ids.is_none_or(|list| list.iter().any(|s| s == uid || s == id))
    };
    let mut merged_count = 0usize;
    let mut maps = Vec::new();

    for m in &incoming.maps {
        let uid = m.unique_id.as_deref().unwrap_or(&m.id);
        if !allow(uid, &m.id) {
            continue;
        }
        if let Some(pos) = target
            .maps
            .iter()
            .position(|x| x.unique_id.as_deref() == Some(uid) || x.id == m.id)
        {
            if overwrite_existing {
                target.maps[pos] = m.clone();
                maps.push(XdfMergeMapDef { kind: 0, from: uid.to_string(), to: uid.to_string() });
                merged_count += 1;
            }
        } else {
            target.maps.push(m.clone());
            maps.push(XdfMergeMapDef { kind: 0, from: uid.to_string(), to: uid.to_string() });
            merged_count += 1;
        }
    }
    for c in &incoming.constants {
        let uid = c.unique_id.as_deref().unwrap_or(&c.id);
        if !allow(uid, &c.id) {
            continue;
        }
        if let Some(pos) = target
            .constants
            .iter()
            .position(|x| x.unique_id.as_deref() == Some(uid) || x.id == c.id)
        {
            if overwrite_existing {
                target.constants[pos] = c.clone();
                maps.push(XdfMergeMapDef { kind: 1, from: uid.to_string(), to: uid.to_string() });
                merged_count += 1;
            }
        } else {
            target.constants.push(c.clone());
            maps.push(XdfMergeMapDef { kind: 1, from: uid.to_string(), to: uid.to_string() });
            merged_count += 1;
        }
    }
    for f in &incoming.flags {
        let uid = f.unique_id.as_deref().unwrap_or(&f.id);
        if !allow(uid, &f.id) {
            continue;
        }
        if let Some(pos) = target
            .flags
            .iter()
            .position(|x| x.unique_id.as_deref() == Some(uid) || x.id == f.id)
        {
            if overwrite_existing {
                target.flags[pos] = f.clone();
                maps.push(XdfMergeMapDef { kind: 2, from: uid.to_string(), to: uid.to_string() });
                merged_count += 1;
            }
        } else {
            target.flags.push(f.clone());
            maps.push(XdfMergeMapDef { kind: 2, from: uid.to_string(), to: uid.to_string() });
            merged_count += 1;
        }
    }

    for fn_def in &incoming.functions {
        if !allow(&fn_def.unique_id, &fn_def.id) {
            continue;
        }
        if let Some(pos) = target
            .functions
            .iter()
            .position(|x| x.unique_id == fn_def.unique_id || x.id == fn_def.id)
        {
            if overwrite_existing {
                target.functions[pos] = fn_def.clone();
                maps.push(XdfMergeMapDef { kind: 3, from: fn_def.unique_id.clone(), to: fn_def.unique_id.clone() });
                merged_count += 1;
            }
        } else {
            target.functions.push(fn_def.clone());
            maps.push(XdfMergeMapDef { kind: 3, from: fn_def.unique_id.clone(), to: fn_def.unique_id.clone() });
            merged_count += 1;
        }
    }
    for cs in &incoming.checksums {
        if !allow(&cs.id, &cs.id) {
            continue;
        }
        if let Some(pos) = target.checksums.iter().position(|x| x.id == cs.id) {
            if overwrite_existing {
                target.checksums[pos] = cs.clone();
                maps.push(XdfMergeMapDef { kind: 4, from: cs.id.clone(), to: cs.id.clone() });
                merged_count += 1;
            }
        } else {
            target.checksums.push(cs.clone());
            maps.push(XdfMergeMapDef { kind: 4, from: cs.id.clone(), to: cs.id.clone() });
            merged_count += 1;
        }
    }
    for sg in &incoming.sync_groups {
        if !allow(&sg.name, &sg.name) {
            continue;
        }
        if let Some(pos) = target
            .sync_groups
            .iter()
            .position(|x| x.name.eq_ignore_ascii_case(&sg.name))
        {
            if overwrite_existing {
                target.sync_groups[pos] = sg.clone();
                merged_count += 1;
            }
        } else {
            target.sync_groups.push(sg.clone());
            merged_count += 1;
        }
    }
    for lt in &incoming.lookup_tables {
        if !allow(&lt.id, &lt.id) {
            continue;
        }
        if let Some(pos) = target.lookup_tables.iter().position(|x| x.id == lt.id) {
            if overwrite_existing {
                target.lookup_tables[pos] = lt.clone();
                merged_count += 1;
            }
        } else {
            target.lookup_tables.push(lt.clone());
            merged_count += 1;
        }
    }
    for (idx, cat_name) in &incoming.categories {
        if !target
            .categories
            .iter()
            .any(|(ci, cn)| *ci == *idx && cn.eq_ignore_ascii_case(cat_name))
        {
            target.categories.push((*idx, cat_name.clone()));
        }
    }

    if merged_count > 0 {
        target.merges.push(XdfMergeDef {
            file: source_file.to_string(),
            guid: incoming.header.def_guid.clone().unwrap_or_default(),
            maps,
        });
    }
    resolve_linked_axes(target);
    merged_count
}

/// Returns `(sync_group_name, peer_member_ids)` for every sync group containing `item_uid`.
pub fn find_sync_group_peers<'a>(defs: &'a Definitions, item_uid: &str) -> Vec<(&'a str, Vec<String>)> {
    let norm = normalize_unique_id(item_uid);
    defs.sync_groups
        .iter()
        .filter(|sg| sg.member_ids.iter().any(|m| normalize_unique_id(m) == norm))
        .map(|sg| {
            let peers = sg
                .member_ids
                .iter()
                .filter(|m| normalize_unique_id(m) != norm)
                .cloned()
                .collect();
            (sg.name.as_str(), peers)
        })
        .collect()
}

