#!/usr/bin/env python3
"""Playwright E2E audit for Map Explorer unification, responsive collision matrix,
Beginner Simple/Advanced modes, Inspector Sources & Conflicts, and 4,084-map benchmark.
Serves built `dist/` on an ephemeral localhost port (never touches dev port 1420).
"""

from __future__ import annotations

import functools
import http.server
import json
import pathlib
import socketserver
import sys
import tempfile
import threading
import time
from playwright.sync_api import sync_playwright

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
DIST_DIR = REPO_ROOT / "dist"
SCREENSHOT_DIR = REPO_ROOT / "docs/report/map-explorer-program/screenshots"

VIEWPORTS = [
    (1920, 1080),
    (1600, 900),
    (1440, 900),
    (1366, 768),
    (1280, 800),
    (1280, 720),
    (1024, 768),
    (900, 600),
    (800, 600),
    (640, 480),
]

EXPLORER_WIDTHS = [220, 240, 264, 300, 360, 440, 520]


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


def start_server(directory: pathlib.Path):
    handler = functools.partial(QuietHandler, directory=str(directory))
    httpd = socketserver.TCPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    t = threading.Thread(target=httpd.serve_forever, daemon=True)
    t.start()
    return httpd, port


def find_smart_file_input(page):
    idx = page.evaluate(
        """() => {
          const inputs = Array.from(document.querySelectorAll("input[type='file']"));
          return inputs.findIndex((i) => {
            const acc = (i.getAttribute('accept') || '').toLowerCase();
            return acc.includes('.kiviproj') || acc.includes('.a2l');
          });
        }"""
    )
    assert idx >= 0, f"Could not find Smart Open input[type='file'], idx={idx}"
    return page.locator("input[type='file']").nth(idx)


def accept_safety_modal_if_open(page):
    for btn_text in ("Proceed", "Apply Anyway", "Force Apply", "Load"):
        loc = page.get_by_role("button", name=btn_text)
        if loc.count() > 0 and loc.first.is_visible():
            loc.first.click()
            page.wait_for_timeout(200)
            break


def build_4084_fixture(tmp: pathlib.Path):
    rom_path = tmp / "32990-48L20-EU.bin"
    rom = bytearray(262144)
    for i in range(0, len(rom), 2):
        val = (200 + (i // 2) % 900) & 0xFFFF
        rom[i] = val & 0xFF
        rom[i + 1] = (val >> 8) & 0xFF
    rom_path.write_bytes(rom)

    cats = [
        "Launch Control",
        "Limiters",
        "Meter",
        "Quickshifter",
        "Ride Mode Presets",
        "Scalars - Fuel",
        "Scalars - HO2",
        "Scalars - Idle Control",
        "Scalars - Ignition",
        "Scalars - IMU",
        "Fuel/Main Target",
        "Ignition/Spark Advance",
    ]
    lines = ['<?xml version="1.0" encoding="utf-8"?>', '<XDFFORMAT version="1.70">']
    lines.append("  <XDFHEADER><deftitle>32990-48L20-EU 4084 Benchmark</deftitle>")
    for cid, cname in enumerate(cats, 1):
        lines.append(f'    <CATEGORY index="0x{cid:X}" name="{cname}" />')
    lines.append("  </XDFHEADER>")
    for i in range(4084):
        cat_idx = (i % len(cats)) + 1
        addr = 0x100 + ((i * 32) % 240000)
        is_scalar = i % 5 == 0
        is_1d = i % 5 == 1
        rows = 1 if (is_scalar or is_1d) else 8
        cols = 1 if is_scalar else 8
        long_suffix = "_UltraLongCalibrationIdentifier_BankA_Gear3" if (i % 100 == 0) else ""
        vis = i % 11
        title = f"CalMap_{i:04d}_{cats[cat_idx - 1].replace(' ', '_')}{long_suffix}"
        lines.append(f'  <XDFTABLE uniqueid="0x{i+1:X}" flags="0x30">')
        lines.append(f"    <title>{title}</title>")
        lines.append(f'    <CATEGORYMEM index="0" category="{cat_idx}" />')
        lines.append(f"    <baseflags>0</baseflags><vislevel>{vis}</vislevel>")
        lines.append(
            f'    <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x{addr:X}" mmedelementsizebits="16" mmedrowcount="{rows}" mmedcolcount="{cols}" mmedtypeflags="0x02" /><units>deg</units><MATH equation="X*0.1" /></XDFAXIS>'
        )
        lines.append("  </XDFTABLE>")
    lines.append("</XDFFORMAT>")
    xdf_path = tmp / "32990-48L20-EU_4084.xdf"
    xdf_path.write_text("\n".join(lines), encoding="utf-8")
    return rom_path, xdf_path


def build_conflict_kivi_json(tmp: pathlib.Path):
    doc = {
        "schema_version": 2,
        "title": "Reconciled Multi-Source Pack",
        "workspace_maps": [
            {
                "id": "spark_advance_primary",
                "name": "Spark Advance Main",
                "category": "Ignition/Timing",
                "address": 0x2000,
                "rows": 8,
                "cols": 8,
                "dtype": "u16",
                "endian": "little",
                "kind": "table",
                "origin": "definition",
                "scaling": {"equation": "X * 0.5", "unit": "deg", "decimals": 2},
                "canonical_key": "wmap:2000_8x8_u16_le",
                "verification_stamp": {
                    "rom_revision": 1,
                    "maps_revision": 1,
                    "status": "stale",
                    "stale": True,
                    "stale_reasons": ["rom_bytes_changed"],
                    "invalidated_dimensions": ["PayloadInterpretation"],
                    "verified_at_ms": 1700000000000,
                    "history": [],
                },
                "source_records": [
                    {
                        "source_id": "xdf:pack_a.xdf",
                        "source_name": "pack_a.xdf",
                        "source_format": "xdf",
                        "imported_at_ms": 1,
                        "original_id": "spark_advance_primary",
                        "original_name": "Spark Advance Main",
                        "category": "Ignition/Timing",
                        "address": 0x2000,
                        "rows": 8,
                        "cols": 8,
                        "dtype": "u16",
                        "endian": "little",
                        "column_major": False,
                        "major_stride_bits": 0,
                        "minor_stride_bits": 0,
                        "equation": "X * 0.5",
                        "unit": "deg",
                        "is_active": True,
                    },
                    {
                        "source_id": "blind_v3",
                        "source_name": "Blind V3 Scan",
                        "source_format": "blind_v3",
                        "imported_at_ms": 2,
                        "original_id": "v3_tbl_2000",
                        "original_name": "Auto Timing 8x8",
                        "category": "Auto-Detected (Ignition)",
                        "address": 0x2000,
                        "rows": 8,
                        "cols": 8,
                        "dtype": "u16",
                        "endian": "little",
                        "column_major": False,
                        "major_stride_bits": 0,
                        "minor_stride_bits": 0,
                        "equation": "X",
                        "unit": "",
                        "is_active": False,
                    },
                ],
                "conflict_records": [
                    {
                        "conflict_id": "cf_spark_pack_b",
                        "other_map_id": "spark_advance_alt",
                        "other_source_id": "xdf:pack_b.xdf",
                        "other_source_name": "pack_b.xdf",
                        "other_source_format": "xdf",
                        "relationship_kind": "layout_conflict",
                        "reason": "dtype and scaling equation differ",
                        "resolved": False,
                        "field_diffs": [
                            {"field": "dtype", "active_value": "u16", "other_value": "u8"},
                            {
                                "field": "scaling",
                                "active_value": "X * 0.5 (deg)",
                                "other_value": "X * 0.75 (degBTDC)",
                            },
                        ],
                    }
                ],
            },
            {
                "id": "spark_advance_alt",
                "name": "Spark Advance Alt",
                "category": "Ignition/Timing",
                "address": 0x2000,
                "rows": 8,
                "cols": 8,
                "dtype": "u8",
                "endian": "little",
                "kind": "table",
                "origin": "definition",
                "scaling": {"equation": "X * 0.75", "unit": "degBTDC", "decimals": 2},
                "canonical_key": "wmap:2000_8x8_u8_le",
                "source_records": [
                    {
                        "source_id": "xdf:pack_b.xdf",
                        "source_name": "pack_b.xdf",
                        "source_format": "xdf",
                        "imported_at_ms": 3,
                        "original_id": "spark_advance_alt",
                        "original_name": "Spark Advance Alt",
                        "category": "Ignition/Timing",
                        "address": 0x2000,
                        "rows": 8,
                        "cols": 8,
                        "dtype": "u8",
                        "endian": "little",
                        "column_major": False,
                        "major_stride_bits": 0,
                        "minor_stride_bits": 0,
                        "equation": "X * 0.75",
                        "unit": "degBTDC",
                        "is_active": True,
                    }
                ],
                "conflict_records": [
                    {
                        "conflict_id": "cf_spark_pack_a",
                        "other_map_id": "spark_advance_primary",
                        "other_source_id": "xdf:pack_a.xdf",
                        "other_source_name": "pack_a.xdf",
                        "other_source_format": "xdf",
                        "relationship_kind": "layout_conflict",
                        "reason": "dtype and scaling equation differ",
                        "resolved": False,
                        "field_diffs": [
                            {"field": "dtype", "active_value": "u8", "other_value": "u16"},
                            {
                                "field": "scaling",
                                "active_value": "X * 0.75 (degBTDC)",
                                "other_value": "X * 0.5 (deg)",
                            },
                        ],
                    }
                ],
            },
            {
                "id": "fuel_verified_main",
                "name": "Fuel Main Target",
                "category": "Fuel/Main",
                "address": 0x3000,
                "rows": 8,
                "cols": 8,
                "dtype": "u16",
                "endian": "little",
                "kind": "table",
                "origin": "definition",
                "scaling": {"equation": "X * 0.1", "unit": "mg/stk", "decimals": 1},
                "canonical_key": "wmap:3000_8x8_u16_le",
                "verification_stamp": {
                    "rom_revision": 1,
                    "maps_revision": 1,
                    "status": "smooth",
                    "stale": False,
                    "stale_reasons": [],
                    "invalidated_dimensions": [],
                    "verified_at_ms": 1700000000000,
                    "history": [],
                },
                "source_records": [
                    {
                        "source_id": "xdf:pack_a.xdf",
                        "source_name": "pack_a.xdf",
                        "source_format": "xdf",
                        "imported_at_ms": 1,
                        "original_id": "fuel_verified_main",
                        "original_name": "Fuel Main Target",
                        "category": "Fuel/Main",
                        "address": 0x3000,
                        "rows": 8,
                        "cols": 8,
                        "dtype": "u16",
                        "endian": "little",
                        "column_major": False,
                        "major_stride_bits": 0,
                        "minor_stride_bits": 0,
                        "equation": "X * 0.1",
                        "unit": "mg/stk",
                        "is_active": True,
                    }
                ],
                "conflict_records": [],
            },
        ],
    }
    p = tmp / "reconciled_conflict.kivi.json"
    p.write_text(json.dumps(doc, indent=2), encoding="utf-8")
    return p


def measure_container_issues(page, container_sel: str):
    return page.evaluate(
        """(sel) => {
          const el = document.querySelector(sel);
          if (!el) return { missing: true, width: 0, issueCount: 1, sampleIssues: [{ kind: 'missing' }] };
          const cr = el.getBoundingClientRect();
          const issues = [];
          if (el.scrollWidth > el.clientWidth + 1.5) {
            issues.push({ kind: 'container_scroll_overflow', scrollWidth: el.scrollWidth, clientWidth: el.clientWidth });
          }
          const controls = Array.from(el.querySelectorAll('button, input, select, [role="treeitem"]'));
          for (const c of controls) {
            const st = getComputedStyle(c);
            if (st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) === 0) continue;
            const r = c.getBoundingClientRect();
            if (r.width === 0 || r.height === 0) continue;
            if (r.right > cr.right + 1.5 || r.left < cr.left - 1.5) {
              issues.push({ kind: 'child_oob', tag: c.tagName, text: (c.textContent || '').trim().slice(0, 32), left: Math.round(r.left), right: Math.round(r.right), cleft: Math.round(cr.left), cright: Math.round(cr.right) });
            }
            if ((c.tagName === 'BUTTON' || c.tagName === 'SELECT') && st.textOverflow !== 'ellipsis' && st.overflowX !== 'hidden' && c.scrollWidth > c.clientWidth + 1.5) {
              issues.push({ kind: 'control_text_overflow', text: (c.textContent || '').trim().slice(0, 32), sw: c.scrollWidth, cw: c.clientWidth });
            }
          }
          const groups = Array.from(el.querySelectorAll('[role="group"], [data-testid="panel-titlebar-map-explorer"], [data-testid="panel-titlebar-inspector"]'));
          for (const g of groups) {
            const kids = Array.from(g.querySelectorAll('button, select, input')).filter((k) => {
              const st = getComputedStyle(k);
              const r = k.getBoundingClientRect();
              return st.display !== 'none' && parseFloat(st.opacity) > 0 && r.width > 0 && r.height > 0;
            });
            for (let i = 0; i < kids.length; i++) {
              const a = kids[i].getBoundingClientRect();
              for (let j = i + 1; j < kids.length; j++) {
                const b = kids[j].getBoundingClientRect();
                const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left);
                const oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
                if (ox > 1.5 && oy > 1.5) {
                  issues.push({ kind: 'sibling_overlap', a: (kids[i].textContent || '').trim().slice(0, 20), b: (kids[j].textContent || '').trim().slice(0, 20), ox: Math.round(ox), oy: Math.round(oy) });
                }
              }
            }
          }
          return {
            missing: false,
            width: Math.round(cr.width),
            issueCount: issues.length,
            sampleIssues: issues.slice(0, 8),
          };
        }""",
        container_sel,
    )


def set_theme(page, theme: str):
    cur = page.evaluate("document.documentElement.getAttribute('data-theme') || 'dark'")
    if cur != theme:
        page.get_by_role("menuitem", name="View & Workspace").click()
        page.wait_for_timeout(120)
        target_label = "Lab Light" if theme == "light" else "Carbon Dark"
        item = page.locator("[role='menuitem'], button", has_text=target_label).first
        item.click()
        page.wait_for_timeout(150)


def ensure_explorer_visible(page, vw: int):
    aside = page.locator('[data-testid="drawer-map-explorer"]')
    if aside.count() == 0 or not aside.first.is_visible():
        # Toggle via ActivityRail or MobileBottomNav
        btn = page.get_by_label("Toggle Map Explorer")
        if btn.count() == 0:
            btn = page.get_by_role("button", name="Map Explorer")
        if btn.count() > 0:
            btn.first.click()
            page.wait_for_timeout(320)


def run_audit() -> int:
    if not DIST_DIR.is_dir():
        print(f"ERROR: dist directory missing at {DIST_DIR}", file=sys.stderr)
        return 2
    SCREENSHOT_DIR.mkdir(parents=True, exist_ok=True)

    httpd, port = start_server(DIST_DIR)
    base_url = f"http://127.0.0.1:{port}/index.html"
    console_errors: list[str] = []
    page_errors: list[str] = []
    report: dict[str, object] = {}

    try:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            rom_path, xdf_4084_path = build_4084_fixture(tmp)
            kivi_conflict_path = build_conflict_kivi_json(tmp)

            with sync_playwright() as p:
                browser = p.chromium.launch(headless=True)
                ctx = browser.new_context(viewport={"width": 1440, "height": 900})
                page = ctx.new_page()
                page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
                page.on("pageerror", lambda err: page_errors.append(str(err)))

                page.goto(base_url, wait_until="networkidle")
                page.wait_for_selector('[data-testid="drawer-map-explorer"]', timeout=15000)

                # Load 4,084-map benchmark fixture & measure load/DOM/search metrics
                t0 = time.perf_counter()
                smart = find_smart_file_input(page)
                smart.set_input_files([str(rom_path), str(xdf_4084_path)])
                accept_safety_modal_if_open(page)
                page.wait_for_selector('[data-testid="map-tree-virtual-list"]', timeout=25000)
                load_ms = (time.perf_counter() - t0) * 1000.0

                dom_stats = page.evaluate(
                    """() => {
                      const explorer = document.querySelector('[data-testid="drawer-map-explorer"]');
                      const vlist = document.querySelector('[data-testid="map-tree-virtual-list"]');
                      return {
                        totalDomNodes: document.querySelectorAll('*').length,
                        explorerButtons: explorer ? explorer.querySelectorAll('button, select, input').length : 0,
                        renderedVirtualRows: vlist ? vlist.querySelectorAll('[role="treeitem"]').length : 0,
                      };
                    }"""
                )

                # Journey A: Verify Beginner Simple defaults (zero jargon placeholder, minimal visible controls)
                search_input = page.get_by_test_id("explorer-search-input")
                placeholder = search_input.get_attribute("placeholder") or ""
                mode_toggle = page.get_by_test_id("explorer-mode-toggle")
                mode_text = (mode_toggle.inner_text() or "").strip()
                syntax_help_count = page.get_by_test_id("explorer-syntax-help-btn").count()
                filters_open_default = page.get_by_test_id("explorer-filters-popover").count()
                report["journey_a_beginner_simple_defaults"] = {
                    "placeholder": placeholder,
                    "no_raw_syntax_hint": "AND" not in placeholder and "cat:" not in placeholder,
                    "mode_label": mode_text,
                    "mode_is_simple": mode_text == "Simple",
                    "syntax_help_hidden_in_simple": syntax_help_count == 0,
                    "filters_closed_by_default": filters_open_default == 0,
                }
                assert report["journey_a_beginner_simple_defaults"]["no_raw_syntax_hint"]
                assert report["journey_a_beginner_simple_defaults"]["mode_is_simple"]
                assert report["journey_a_beginner_simple_defaults"]["syntax_help_hidden_in_simple"]
                assert report["journey_a_beginner_simple_defaults"]["filters_closed_by_default"]

                # Expand first category so tree items are visible for clean screenshot 01 & 02
                page.wait_for_timeout(150)
                page.screenshot(path=str(SCREENSHOT_DIR / "01_beginner_simple_dark_1440.png"))

                set_theme(page, "light")
                page.wait_for_timeout(150)
                page.screenshot(path=str(SCREENSHOT_DIR / "02_beginner_simple_light_1440.png"))
                set_theme(page, "dark")

                # Measure search responsiveness across identical query set to before_perf_bench.py
                search_samples = []
                for q in ("CalMap_05", "cat:Fuel AND 0x", "unit:deg", "CalMap_39", "Fuel", ""):
                    ts = time.perf_counter()
                    search_input.fill(q)
                    page.wait_for_timeout(40)
                    search_samples.append((time.perf_counter() - ts) * 1000.0)

                report["after_perf_4084"] = {
                    "load_4084_ms": round(load_ms, 2),
                    "dom_stats": dom_stats,
                    "search_filter_ms_samples": [round(x, 2) for x in search_samples],
                }

                # Journey B/C: Filters popover + Source / Type / Reset
                page.get_by_test_id("explorer-filters-trigger").click()
                page.wait_for_selector('[data-testid="explorer-filters-popover"]', timeout=5000)
                page.get_by_test_id("source-chip-definition").click()
                page.get_by_test_id("type-chip-2d").click()
                page.get_by_test_id("vis-level-filter").get_by_role("button", name="<= Lv").click()
                page.wait_for_timeout(150)
                badge_val = page.get_by_test_id("explorer-filters-badge").inner_text().strip()
                chips_text = page.get_by_test_id("explorer-active-chips").inner_text()
                count_filtered = page.get_by_test_id("explorer-map-count").inner_text().strip()
                page.screenshot(path=str(SCREENSHOT_DIR / "03_filters_popover_active.png"))

                page.get_by_test_id("btn-reset-explorer-filters").click()
                page.wait_for_timeout(120)
                count_reset = page.get_by_test_id("explorer-map-count").inner_text().strip()
                report["journey_bc_filters_popover"] = {
                    "badge_count_while_active": badge_val,
                    "chips_text": chips_text,
                    "count_filtered": count_filtered,
                    "count_after_reset": count_reset,
                }
                assert badge_val == "3", f"Expected 3 active filters badge, got {badge_val}"
                assert "/" in count_filtered and int(count_filtered.split("/")[0]) < 4084, (
                    f"Expected filtered map count < 4084, got {count_filtered}"
                )
                assert count_reset == "4084", f"Expected 4084 maps after reset, got {count_reset}"
                # Close popover cleanly
                page.get_by_test_id("explorer-filters-trigger").click()
                page.wait_for_timeout(120)

                # Journey D: Toggle Simple -> Advanced & test kind:2d AND cat:Fuel
                page.get_by_test_id("explorer-mode-toggle").click()
                page.wait_for_selector('[data-testid="explorer-syntax-help-btn"]', timeout=5000)
                search_input.fill("kind:2d AND cat:Fuel")
                page.wait_for_timeout(150)
                adv_raw = page.get_by_test_id("explorer-map-count").inner_text().strip()
                adv_count = int(adv_raw.split("/")[0])
                assert 0 < adv_count < 4084, f"Expected subset for kind:2d AND cat:Fuel, got {adv_count}"
                page.screenshot(path=str(SCREENSHOT_DIR / "04_advanced_mode_query.png"))
                report["journey_d_advanced_query"] = {
                    "mode_after_toggle": page.get_by_test_id("explorer-mode-toggle").inner_text().strip(),
                    "matched_count_kind_2d_fuel": adv_count,
                }
                search_input.fill("")
                page.get_by_test_id("explorer-mode-toggle").click()
                page.wait_for_timeout(120)

                # Journey E: Keyboard tree navigation + Map selection + 1366x768 screenshot
                tree = page.locator('[role="tree"][aria-label="Calibration maps"]')
                tree.focus()
                page.keyboard.press("ArrowDown")
                page.keyboard.press("ArrowDown")
                page.keyboard.press("Enter")
                page.wait_for_timeout(300)
                page.set_viewport_size({"width": 1366, "height": 768})
                page.wait_for_timeout(200)
                page.screenshot(path=str(SCREENSHOT_DIR / "09_map_selected_workspace_1366.png"))
                page.set_viewport_size({"width": 1440, "height": 900})
                page.wait_for_timeout(150)

                # Journey F: 7-Width Drag-Resize Collision Sweep (220..520)
                width_results = {}
                handle = page.locator('[data-testid="resize-handle-explorer"]')
                for target_w in EXPLORER_WIDTHS:
                    hb = handle.bounding_box()
                    aside_box = page.locator('[data-testid="drawer-map-explorer"]').bounding_box()
                    assert hb and aside_box
                    page.mouse.move(hb["x"] + hb["width"] / 2, hb["y"] + hb["height"] / 2)
                    page.mouse.down()
                    page.mouse.move(aside_box["x"] + target_w, hb["y"] + hb["height"] / 2, steps=6)
                    page.mouse.up()
                    page.wait_for_timeout(120)
                    closed_metrics = measure_container_issues(page, '[data-testid="drawer-map-explorer"]')
                    # Also test with Filters popover open at extremes 220 & 520
                    if target_w in (220, 520):
                        page.get_by_test_id("explorer-filters-trigger").click()
                        page.wait_for_timeout(120)
                        open_metrics = measure_container_issues(page, '[data-testid="drawer-map-explorer"]')
                        if target_w == 220:
                            page.screenshot(path=str(SCREENSHOT_DIR / "05_narrow_220px_dark.png"))
                        else:
                            page.screenshot(path=str(SCREENSHOT_DIR / "06_wide_520px_dark.png"))
                        page.get_by_test_id("explorer-filters-trigger").click()
                        page.wait_for_timeout(100)
                        assert open_metrics["issueCount"] == 0, f"Width {target_w} open popover issues: {open_metrics}"
                    assert closed_metrics["issueCount"] == 0, f"Width {target_w} closed issues: {closed_metrics}"
                    width_results[str(target_w)] = closed_metrics

                # Restore standard 264px width
                hb = handle.bounding_box()
                aside_box = page.locator('[data-testid="drawer-map-explorer"]').bounding_box()
                if hb and aside_box:
                    page.mouse.move(hb["x"] + hb["width"] / 2, hb["y"] + hb["height"] / 2)
                    page.mouse.down()
                    page.mouse.move(aside_box["x"] + 264, hb["y"] + hb["height"] / 2, steps=5)
                    page.mouse.up()
                    page.wait_for_timeout(120)

                report["width_matrix"] = width_results

                # 10 Viewports x 2 Themes responsive collision sweep
                vp_matrix = {}
                for theme in ("dark", "light"):
                    page.set_viewport_size({"width": 1440, "height": 900})
                    page.wait_for_timeout(120)
                    set_theme(page, theme)
                    for vw, vh in VIEWPORTS:
                        page.set_viewport_size({"width": vw, "height": vh})
                        page.wait_for_timeout(160)
                        ensure_explorer_visible(page, vw)
                        doc_overflow = page.evaluate(
                            "document.documentElement.scrollWidth > window.innerWidth + 1.5"
                        )
                        exp_issues = measure_container_issues(page, '[data-testid="drawer-map-explorer"]')
                        key = f"{theme}_{vw}x{vh}"
                        vp_matrix[key] = {
                            "doc_horiz_overflow": doc_overflow,
                            "explorer": exp_issues,
                        }
                        if theme == "dark" and (vw, vh) == (640, 480):
                            page.wait_for_timeout(300)
                            page.screenshot(path=str(SCREENSHOT_DIR / "07_compact_640x480.png"))
                        assert not doc_overflow, f"Document horizontal overflow at {key}"
                        assert exp_issues["issueCount"] == 0, f"Explorer collision at {key}: {exp_issues}"

                report["viewport_theme_matrix_count"] = len(vp_matrix)
                report["viewport_theme_matrix"] = vp_matrix
                page.close()

                # Phase 4: Multi-Source Conflict + Stale Stamp in Inspector (.kivi.json v2)
                page2 = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
                page2.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
                page2.on("pageerror", lambda err: page_errors.append(str(err)))
                page2.goto(base_url, wait_until="networkidle")
                page2.wait_for_selector('[data-testid="drawer-map-explorer"]', timeout=15000)

                smart2 = find_smart_file_input(page2)
                smart2.set_input_files([str(rom_path), str(kivi_conflict_path)])
                accept_safety_modal_if_open(page2)
                page2.wait_for_selector('[data-testid="map-row-spark_advance_primary"]', timeout=15000)

                conflict_pills = page2.locator('[data-testid^="map-conflict-pill-"]').count()
                page2.get_by_test_id("map-row-spark_advance_primary").click()
                page2.wait_for_timeout(200)
                if page2.locator('[data-testid="inspector-sources-conflicts"]').count() == 0:
                    page2.get_by_label("Toggle Inspector Panel").click()
                    page2.wait_for_timeout(250)

                page2.wait_for_selector('[data-testid="inspector-sources-conflicts"]', timeout=5000)
                insp_metrics = measure_container_issues(page2, '[data-testid="drawer-inspector"]')
                assert insp_metrics["issueCount"] == 0, f"Inspector issues: {insp_metrics}"
                page2.get_by_test_id("inspector-sources-conflicts").scroll_into_view_if_needed()
                page2.wait_for_timeout(120)
                page2.screenshot(path=str(SCREENSHOT_DIR / "08_inspector_sources_conflicts.png"))

                # Click resolve button choosing pack_b.xdf
                use_btn = page2.get_by_test_id("btn-resolve-conflict-use-xdf:pack_b.xdf")
                assert use_btn.count() == 1, "Expected resolve conflict Use button"
                use_btn.click()
                page2.wait_for_timeout(250)
                remaining_conflicts = page2.locator('[data-testid^="conflict-card-"]').count()
                assert remaining_conflicts == 0, f"Expected 0 remaining conflicts, got {remaining_conflicts}"
                insp_after_metrics = measure_container_issues(page2, '[data-testid="drawer-inspector"]')
                assert insp_after_metrics["issueCount"] == 0, f"Inspector post-resolve issues: {insp_after_metrics}"

                report["journey_gh_conflict_inspector"] = {
                    "initial_conflict_pills": conflict_pills,
                    "remaining_conflict_cards_after_resolve": remaining_conflicts,
                    "inspector_metrics": insp_metrics,
                }
                page2.close()
                browser.close()
    finally:
        httpd.shutdown()

    report["console_errors"] = console_errors
    report["page_errors"] = page_errors
    assert len(console_errors) == 0, f"Console errors observed: {console_errors}"
    assert len(page_errors) == 0, f"Page errors observed: {page_errors}"

    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_audit())
