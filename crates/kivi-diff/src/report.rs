use crate::model::{DiffKind, DiffRegion};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangedMapSummary {
    pub map_id: String,
    pub map_name: String,
    pub unit: String,
    pub changed_cells: usize,
    pub min_delta: f64,
    pub max_delta: f64,
    pub mean_delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuningCompareReportInput {
    pub title: String,
    pub base_label: String,
    pub tuned_label: String,
    pub base_sha256: Option<String>,
    pub tuned_sha256: Option<String>,
    pub total_rom_bytes: usize,
    pub regions: Vec<DiffRegion>,
    pub changed_maps: Vec<ChangedMapSummary>,
}

/// Strictly escapes HTML special characters so untrusted ROM/map strings cannot inject markup.
pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_diff_kind(kind: &DiffKind) -> String {
    match kind {
        DiffKind::Scalar => "Scalar".to_string(),
        DiffKind::Axis1D { length } => format!("1D Axis ({length})"),
        DiffKind::Table2D {
            suggested_rows,
            suggested_cols,
        } => format!("2D Table ({suggested_rows}x{suggested_cols})"),
        DiffKind::ChecksumOrRawBlock => "Checksum / Raw".to_string(),
    }
}

fn total_changed_bytes(input: &TuningCompareReportInput) -> usize {
    input.regions.iter().map(|r| r.changed_byte_count).sum()
}

pub fn generate_tuning_compare_markdown(input: &TuningCompareReportInput) -> String {
    let changed = total_changed_bytes(input);
    let pct = if input.total_rom_bytes > 0 {
        (changed as f64 * 100.0) / input.total_rom_bytes as f64
    } else {
        0.0
    };

    let mut md = String::new();
    let _ = writeln!(md, "# {}", input.title);
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Base Image:** {} (`{}`)",
        input.base_label,
        input.base_sha256.as_deref().unwrap_or("n/a")
    );
    let _ = writeln!(
        md,
        "- **Tuned Image:** {} (`{}`)",
        input.tuned_label,
        input.tuned_sha256.as_deref().unwrap_or("n/a")
    );
    let _ = writeln!(
        md,
        "- **Total Changed Bytes:** {} / {} ({:.3}%)",
        changed, input.total_rom_bytes, pct
    );
    let _ = writeln!(md, "- **Modified Regions:** {}", input.regions.len());
    let _ = writeln!(md, "- **Changed Maps:** {}", input.changed_maps.len());

    if !input.changed_maps.is_empty() {
        let _ = writeln!(md, "\n## Changed Calibration Maps\n");
        let _ = writeln!(md, "| Map | Unit | Changed Cells | Min Delta | Max Delta | Mean Delta |");
        let _ = writeln!(md, "| --- | --- | ---: | ---: | ---: | ---: |");
        for m in &input.changed_maps {
            let _ = writeln!(
                md,
                "| {} | {} | {} | {:+.3} | {:+.3} | {:+.3} |",
                m.map_name.replace('|', "\\|"),
                m.unit.replace('|', "\\|"),
                m.changed_cells,
                m.min_delta,
                m.max_delta,
                m.mean_delta
            );
        }
    }

    if !input.regions.is_empty() {
        let _ = writeln!(md, "\n## Binary Diff Regions\n");
        let _ = writeln!(md, "| Range | Changed Bytes | Class | Max |Delta| |");
        let _ = writeln!(md, "| --- | ---: | --- | ---: |");
        for r in &input.regions {
            let _ = writeln!(
                md,
                "| `0x{:06X}..0x{:06X}` | {} | {} | {:.3} |",
                r.start_addr,
                r.end_addr,
                r.changed_byte_count,
                format_diff_kind(&r.classification),
                r.max_abs_delta
            );
        }
    }

    md
}

pub fn generate_tuning_compare_html(input: &TuningCompareReportInput) -> String {
    let changed = total_changed_bytes(input);
    let pct = if input.total_rom_bytes > 0 {
        (changed as f64 * 100.0) / input.total_rom_bytes as f64
    } else {
        0.0
    };

    let mut html = String::new();
    let title_esc = escape_html(&input.title);
    let base_esc = escape_html(&input.base_label);
    let tuned_esc = escape_html(&input.tuned_label);
    let base_sha = escape_html(input.base_sha256.as_deref().unwrap_or("n/a"));
    let tuned_sha = escape_html(input.tuned_sha256.as_deref().unwrap_or("n/a"));

    let _ = writeln!(
        html,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title_esc}</title><style>body{{font-family:system-ui,-apple-system,sans-serif;background:#111318;color:#e6e8ec;margin:24px}}table{{border-collapse:collapse;width:100%;margin-top:12px;font-size:13px}}th,td{{border:1px solid #2b303a;padding:6px 10px;text-align:left}}th{{background:#1b1f27}}code{{font-family:ui-monospace,monospace}}</style></head><body>"
    );
    let _ = writeln!(html, "<h1>{title_esc}</h1>");
    let _ = writeln!(
        html,
        "<p><strong>Base:</strong> {base_esc} (<code>{base_sha}</code>)<br><strong>Tuned:</strong> {tuned_esc} (<code>{tuned_sha}</code>)<br><strong>Total Changed Bytes:</strong> {changed} / {} ({pct:.3}%)</p>",
        input.total_rom_bytes
    );

    if !input.changed_maps.is_empty() {
        let _ = writeln!(html, "<h2>Changed Calibration Maps</h2><table><thead><tr><th>Map</th><th>Unit</th><th>Changed Cells</th><th>Min Delta</th><th>Max Delta</th><th>Mean Delta</th></tr></thead><tbody>");
        for m in &input.changed_maps {
            let _ = writeln!(
                html,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:+.3}</td><td>{:+.3}</td><td>{:+.3}</td></tr>",
                escape_html(&m.map_name),
                escape_html(&m.unit),
                m.changed_cells,
                m.min_delta,
                m.max_delta,
                m.mean_delta
            );
        }
        let _ = writeln!(html, "</tbody></table>");
    }

    if !input.regions.is_empty() {
        let _ = writeln!(html, "<h2>Binary Diff Regions</h2><table><thead><tr><th>Range</th><th>Changed Bytes</th><th>Class</th><th>Max |Delta|</th></tr></thead><tbody>");
        for r in &input.regions {
            let _ = writeln!(
                html,
                "<tr><td><code>0x{:06X}..0x{:06X}</code></td><td>{}</td><td>{}</td><td>{:.3}</td></tr>",
                r.start_addr,
                r.end_addr,
                r.changed_byte_count,
                escape_html(&format_diff_kind(&r.classification)),
                r.max_abs_delta
            );
        }
        let _ = writeln!(html, "</tbody></table>");
    }

    let _ = writeln!(html, "</body></html>");
    html
}
