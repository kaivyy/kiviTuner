use crate::model::{Definitions, MapDef};
use serde_json::Error;

pub fn to_json_string(defs: &Definitions) -> Result<String, Error> {
    serde_json::to_string(defs)
}

pub fn to_json_pretty(defs: &Definitions) -> Result<String, Error> {
    serde_json::to_string_pretty(defs)
}

pub fn from_json_str(json_str: &str) -> Result<Definitions, Error> {
    let trimmed = json_str.trim();
    if trimmed.starts_with('[') {
        let maps: Vec<MapDef> = serde_json::from_str(trimmed)?;
        Ok(Definitions {
            maps,
            constants: Vec::new(),
            flags: Vec::new(),
            patches: Vec::new(),
            checksums: Vec::new(),
            ..Default::default()
        })
    } else {
        serde_json::from_str(trimmed)
    }
}

pub fn maps_to_json(maps: &[MapDef]) -> Result<String, Error> {
    serde_json::to_string_pretty(maps)
}

pub fn maps_from_json(json_str: &str) -> Result<Vec<MapDef>, Error> {
    let trimmed = json_str.trim();
    if trimmed.starts_with('[') {
        serde_json::from_str(trimmed)
    } else {
        let defs: Definitions = serde_json::from_str(trimmed)?;
        Ok(defs.maps)
    }
}

/// Parses `.kivi.json` / `.kividef` definitions across v1 (`{ version: 1, maps }`),
/// bare `MapDef[]`, `Definitions`, and schema v2 native draft documents.
pub fn parse_kivi_json_maps(json_str: &str) -> Result<Vec<MapDef>, Error> {
    let trimmed = json_str.trim();
    if trimmed.starts_with('[') {
        return serde_json::from_str(trimmed);
    }
    let val: serde_json::Value = serde_json::from_str(trimmed)?;
    if let Some(ws) = val.get("workspace_maps").and_then(|v| v.as_array()) {
        if !ws.is_empty() {
            return serde_json::from_value(serde_json::Value::Array(ws.clone()));
        }
    }
    if let Some(maps_arr) = val.get("maps").and_then(|v| v.as_array()) {
        let is_wrapped_draft = maps_arr
            .first()
            .and_then(|item| item.get("map_def"))
            .is_some();
        if is_wrapped_draft {
            let mut out = Vec::with_capacity(maps_arr.len());
            for item in maps_arr {
                if let Some(inner) = item.get("map_def") {
                    out.push(serde_json::from_value(inner.clone())?);
                }
            }
            return Ok(out);
        }
        return serde_json::from_value(serde_json::Value::Array(maps_arr.clone()));
    }
    let defs: Definitions = serde_json::from_value(val)?;
    Ok(defs.maps)
}
