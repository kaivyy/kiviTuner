const HTML_TEMPLATE: &str = include_str!("ui_html.html");

/// Escapes raw JSON for safe inline `<script>` embedding (`</script>` / HTML line breaks).
pub fn escape_inline_json(raw_json: &str) -> String {
    raw_json
        .replace('<', r"\u003c")
        .replace('>', r"\u003e")
        .replace('&', r"\u0026")
        .replace('\u{2028}', r"\u2028")
        .replace('\u{2029}', r"\u2029")
}

/// Renders the self-contained Windows dark automotive workstation installer HTML/CSS/SVG/JS.
/// Accepts any valid JSON string matching the Rust `BootstrapState` payload.
pub fn render_installer_html(bootstrap_json: &str) -> String {
    let safe_json = escape_inline_json(bootstrap_json);
    HTML_TEMPLATE.replace("__KIVI_BOOTSTRAP_JSON__", &safe_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_embeds_bootstrap_safely_and_contains_no_external_cdns() {
        let html = render_installer_html(r#"{"bad":"</script><img onerror=1>"}"#);
        assert!(!html.contains("</script><img"));
        assert!(html.contains(r"\u003c/script\u003e"));
        assert!(!html.contains("https://"));
        assert!(!html.contains("http://"));
        assert!(html.contains("#07111D"));
        assert!(html.contains("#080F1A"));
        assert!(html.contains("ECU_MODULE // BENCH_LINK"));
    }
}
