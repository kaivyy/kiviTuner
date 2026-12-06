#!/usr/bin/env python3
"""Playwright E2E audit for KiviTuner v0.1.9 desktop workspace polish:
- Activity Rail active-state synchronization (startup, clicks, tabs, modals, keyboard roving)
- Compact StatusBar height (24-28px), hairline separators, >=11px typography, single-line overflow
- Discriminated Map Explorer empty states (no_rom, rom_no_definitions, filtered_empty)
- Expanded bounding-box collision matrix across 12 viewports x 2 themes & 180..520px widths
- 4,084-map virtualization benchmark and PNG screenshots under docs/report/v0.1.9-desktop-polish/screenshots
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
SCREENSHOT_DIR = REPO_ROOT / "docs/report/v0.1.9-desktop-polish/screenshots"

VIEWPORTS = [
    (1920, 1080),
    (1600, 900),
    (1440, 900),
    (1366, 768),
    (1280, 800),
    (1280, 720),
    (1152, 864),
    (1024, 768),
    (900, 600),
    (900, 560),
    (800, 600),
    (640, 480),
]

EXPLORER_WIDTHS = [180, 220, 240, 264, 300, 360, 440, 520]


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


def set_theme(page, theme: str):
    cur = page.evaluate("document.documentElement.getAttribute('data-theme') || 'dark'")
    if cur != theme:
        page.get_by_role("menuitem", name="View & Workspace").click()
        page.wait_for_timeout(120)
        target_label = "Lab Light" if theme == "light" else "Carbon Dark"
        page.locator("[role='menuitem'], button", has_text=target_label).first.click()
        page.wait_for_timeout(150)


def ensure_explorer_visible(page):
    aside = page.locator('[data-testid="drawer-map-explorer"]')
    if aside.count() == 0 or not aside.first.is_visible():
        btn = page.get_by_label("Toggle Map Explorer")
        if btn.count() == 0:
            btn = page.get_by_role("button", name="Maps")
        if btn.count() > 0:
            btn.first.click()
            page.wait_for_timeout(280)


def get_active_rail_items(page) -> list[str]:
    return page.evaluate(
        """() => Array.from(document.querySelectorAll('[data-rail-item][data-rail-active="true"]'))
          .map((el) => el.getAttribute('data-rail-item'))"""
    )


def inspect_statusbar(page) -> dict:
    return page.evaluate(
        """() => {
          const bar = document.querySelector('[data-testid="workspace-status-bar"]');
          if (!bar) return { missing: true, issueCount: 1, issues: ['missing'] };
          const br = bar.getBoundingClientRect();
          const barFont = parseFloat(getComputedStyle(bar).fontSize || '0');
          const issues = [];
          if (br.height < 23 || br.height > 29) {
            issues.push({ kind: 'statusbar_height_oob', height: Math.round(br.height) });
          }
          if (bar.scrollWidth > bar.clientWidth + 1.5) {
            issues.push({ kind: 'statusbar_horiz_overflow', sw: bar.scrollWidth, cw: bar.clientWidth });
          }
          if (bar.scrollHeight > bar.clientHeight + 2) {
            issues.push({ kind: 'statusbar_wrapped', sh: bar.scrollHeight, ch: bar.clientHeight });
          }
          if ((bar.textContent || '').includes('|')) {
            issues.push({ kind: 'legacy_ascii_pipe_separator' });
          }
          const leaves = Array.from(bar.querySelectorAll('span, button'));
          let minFont = barFont;
          for (const el of leaves) {
            const st = getComputedStyle(el);
            if (st.display === 'none' || st.visibility === 'hidden') continue;
            const r = el.getBoundingClientRect();
            if (r.width === 0 || r.height === 0) continue;
            const fs = parseFloat(st.fontSize || '0');
            if (fs > 0 && fs < minFont) minFont = fs;
            if (r.top < br.top - 1 || r.bottom > br.bottom + 1.5) {
              issues.push({ kind: 'statusbar_child_clipped', text: (el.textContent || '').trim().slice(0, 24), top: r.top, bottom: r.bottom, btop: br.top, bbottom: br.bottom });
            }
          }
          if (minFont < 10.9) {
            issues.push({ kind: 'statusbar_micro_font', minFont });
          }
          return {
            missing: false,
            height: Math.round(br.height),
            minFont: Math.round(minFont * 10) / 10,
            issueCount: issues.length,
            issues: issues.slice(0, 8),
          };
        }"""
    )


def measure_shell_collisions(page, container_sel: str) -> dict:
    return page.evaluate(
        """(sel) => {
          const el = document.querySelector(sel);
          if (!el) return { missing: true, width: 0, issueCount: 1, sampleIssues: [{ kind: 'missing', sel }] };
          const cr = el.getBoundingClientRect();
          if (cr.width === 0 || cr.height === 0) {
            return { missing: true, width: 0, issueCount: 0, sampleIssues: [] };
          }
          const issues = [];
          if (el.scrollWidth > el.clientWidth + 1.5) {
            issues.push({ kind: 'container_scroll_overflow', sw: el.scrollWidth, cw: el.clientWidth });
          }
          if (sel.includes('drawer-map-explorer')) {
            const op = parseFloat(getComputedStyle(el).opacity || '1');
            if (op < 0.95) {
              issues.push({ kind: 'drawer_opacity_glitch', opacity: op });
            }
          }
          const controls = Array.from(el.querySelectorAll('button, input, select, [role="treeitem"]'));
          for (const c of controls) {
            const st = getComputedStyle(c);
            if (st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) === 0) continue;
            const r = c.getBoundingClientRect();
            if (r.width === 0 || r.height === 0) continue;
            if (r.right > cr.right + 1.5 || r.left < cr.left - 1.5) {
              issues.push({ kind: 'child_oob', tag: c.tagName, text: (c.textContent || '').trim().slice(0, 24), left: Math.round(r.left), right: Math.round(r.right), cleft: Math.round(cr.left), cright: Math.round(cr.right) });
            }
            if ((c.tagName === 'BUTTON' || c.tagName === 'SELECT') && st.textOverflow !== 'ellipsis' && st.overflowX !== 'hidden' && c.scrollWidth > c.clientWidth + 1.5) {
              issues.push({ kind: 'control_text_overflow', text: (c.textContent || '').trim().slice(0, 24), sw: c.scrollWidth, cw: c.clientWidth });
            }
          }
          // Check sibling overlaps inside toolbars, titlebars, groups, header+toolbar stacks, and badge-to-button rows
          const groups = Array.from(el.querySelectorAll('[role="group"], [data-testid="panel-titlebar-map-explorer"], [data-testid="explorer-active-chips"], [data-testid="explorer-verification-banner"]'));
          for (const g of groups) {
            const kids = Array.from(g.querySelectorAll('button, select, input, span')).filter((k) => {
              // skip nested spans inside buttons so button inner spans don't self-collide with button parent
              if (k.tagName === 'SPAN' && k.closest('button')) return false;
              const st = getComputedStyle(k);
              const r = k.getBoundingClientRect();
              return st.display !== 'none' && parseFloat(st.opacity) > 0 && r.width > 1 && r.height > 1;
            });
            for (let i = 0; i < kids.length; i++) {
              const a = kids[i].getBoundingClientRect();
              for (let j = i + 1; j < kids.length; j++) {
                if (kids[i].contains(kids[j]) || kids[j].contains(kids[i])) continue;
                const b = kids[j].getBoundingClientRect();
                const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left);
                const oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
                if (ox > 1.5 && oy > 1.5) {
                  issues.push({ kind: 'sibling_overlap', a: (kids[i].textContent || '').trim().slice(0, 20), b: (kids[j].textContent || '').trim().slice(0, 20), ox: Math.round(ox), oy: Math.round(oy) });
                }
              }
            }
          }
          // Header-to-search-toolbar check inside Map Explorer
          const header = el.querySelector('[data-testid="panel-titlebar-map-explorer"]');
          const searchInput = el.querySelector('[data-testid="explorer-search-input"]');
          if (header && searchInput) {
            const hr = header.getBoundingClientRect();
            const sr = searchInput.getBoundingClientRect();
            if (hr.bottom > sr.top + 1.0) {
              issues.push({ kind: 'header_toolbar_overlap', headerBottom: Math.round(hr.bottom), searchTop: Math.round(sr.top) });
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

            with sync_playwright() as p:
                browser = p.chromium.launch(headless=True)
                ctx = browser.new_context(viewport={"width": 1440, "height": 900})
                page = ctx.new_page()
                page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
                page.on("pageerror", lambda err: page_errors.append(str(err)))

                page.goto(base_url, wait_until="networkidle")
                page.wait_for_selector('[data-testid="drawer-map-explorer"]', timeout=15000)
                page.wait_for_timeout(150)

                # 1. Verify v0.1.9 version pill renders in top menu bar
                menubar_text = page.get_by_test_id("main-window-menubar").inner_text()
                assert "v0.1.9" in menubar_text, f"Expected v0.1.9 in menubar, got: {menubar_text}"
                report["menubar_has_v019"] = True

                # 2. Verify fresh startup empty state (no_rom) & Activity Rail active immediately without click!
                empty_box = page.get_by_test_id("map-explorer-empty-state")
                empty_kind_startup = empty_box.get_attribute("data-empty-kind")
                startup_active_rail = get_active_rail_items(page)
                assert empty_kind_startup == "no_rom", f"Expected no_rom empty kind, got {empty_kind_startup}"
                assert startup_active_rail == ["maps"], (
                    f"Expected Activity Rail ['maps'] active immediately on startup, got {startup_active_rail}"
                )
                page.screenshot(path=str(SCREENSHOT_DIR / "01_startup_dark_1440x900.png"))

                # Startup Light screenshot + rail active parity
                set_theme(page, "light")
                assert get_active_rail_items(page) == ["maps"]
                page.screenshot(path=str(SCREENSHOT_DIR / "02_startup_light_1440x900.png"))
                set_theme(page, "dark")

                # Verify startup active state on 1280x800 and 1920x1080 freshly loaded
                for vw, vh in [(1280, 800), (1920, 1080)]:
                    p2 = ctx.new_page()
                    p2.set_viewport_size({"width": vw, "height": vh})
                    p2.goto(base_url, wait_until="networkidle")
                    p2.wait_for_selector('[data-testid="drawer-map-explorer"]', timeout=15000)
                    p2.wait_for_timeout(120)
                    fresh_items = get_active_rail_items(p2)
                    assert fresh_items == ["maps"], f"Fresh {vw}x{vh} active rail was {fresh_items}"
                    p2.close()

                # 3. Full Activity Rail transition sequence & keyboard roving
                rail_transitions: list[dict] = []
                def record_step(step_name: str, expected: list[str]):
                    actual = get_active_rail_items(page)
                    rail_transitions.append({"step": step_name, "expected": expected, "actual": actual})
                    assert actual == expected, f"Step '{step_name}': expected {expected}, got {actual}"

                record_step("startup", ["maps"])

                page.get_by_role("button", name="Hex Viewer Tab").click()
                page.wait_for_timeout(120)
                record_step("open_hex", ["hex"])
                page.screenshot(path=str(SCREENSHOT_DIR / "03_rail_hex_active_1440x900.png"))

                page.get_by_role("button", name="2D Binary Waveform Tab").click()
                page.wait_for_timeout(120)
                record_step("open_waveform", ["waveform"])

                page.get_by_role("button", name="ROM Memory Map").click()
                page.wait_for_timeout(120)
                record_step("open_memory_map", ["memory-map"])

                page.get_by_role("button", name="Toggle Heuristic Auto-Scanner").click()
                page.wait_for_timeout(150)
                record_step("open_scanner", ["scanner"])

                page.get_by_role("button", name="Toggle Inspector Panel").click()
                page.wait_for_timeout(150)
                record_step("open_inspector", ["inspector"])
                page.screenshot(path=str(SCREENSHOT_DIR / "04_rail_scanner_inspector_1440x900.png"))

                # Close Inspector -> Memory Map tab is active, so rail moves to memory-map
                page.get_by_role("button", name="Toggle Inspector Panel").click()
                page.wait_for_timeout(150)
                record_step("close_inspector_with_memmap_tab", ["memory-map"])

                # Switch focus back to Maps by clicking Toggle Map Explorer off and back on,
                # or closing special tabs first
                for close_btn_label in ("Close ROM Memory Map", "Close 2D Waveform", "Close Hex Viewer"):
                    loc = page.get_by_role("button", name=close_btn_label)
                    if loc.count() > 0:
                        loc.first.click()
                        page.wait_for_timeout(80)
                record_step("after_closing_special_tabs", ["maps"])

                # Workbench modal priority & restore to maps
                page.get_by_role("button", name="Calibration Workbench (Ctrl+Shift+W)").click()
                page.wait_for_timeout(160)
                record_step("open_workbench", ["workbench"])
                page.keyboard.press("Escape")
                page.wait_for_timeout(160)
                record_step("close_workbench_restores_maps", ["maps"])

                # Close Map Explorer when no right panel & no special tab -> 0 active rail items
                page.get_by_role("button", name="Toggle Map Explorer").click()
                page.wait_for_timeout(180)
                record_step("close_map_explorer_all_closed", [])

                # Reopen Map Explorer -> maps active again
                page.get_by_role("button", name="Toggle Map Explorer").click()
                page.wait_for_timeout(180)
                record_step("reopen_map_explorer", ["maps"])

                # Keyboard roving test on Activity Rail
                maps_rail_btn = page.locator('[data-rail-item="maps"]')
                maps_rail_btn.focus()
                page.keyboard.press("ArrowDown")
                roved_item = page.evaluate("document.activeElement?.getAttribute('data-rail-item')")
                assert roved_item == "scanner", f"ArrowDown from maps expected 'scanner', got {roved_item}"
                page.keyboard.press("Home")
                home_item = page.evaluate("document.activeElement?.getAttribute('data-rail-item')")
                assert home_item == "maps", f"Home expected 'maps', got {home_item}"
                report["activity_rail_transitions"] = rail_transitions
                report["activity_rail_keyboard_roving"] = {"down": roved_item, "home": home_item}

                # 4. Empty state: ROM loaded without definitions
                smart = find_smart_file_input(page)
                smart.set_input_files([str(rom_path)])
                page.wait_for_timeout(350)
                # Switch back focus / verify Map Explorer shows rom_no_definitions
                empty_rom_kind = page.get_by_test_id("map-explorer-empty-state").get_attribute("data-empty-kind")
                assert empty_rom_kind == "rom_no_definitions", (
                    f"Expected rom_no_definitions after loading ROM only, got {empty_rom_kind}"
                )
                assert page.get_by_test_id("empty-action-import_definition").is_visible()
                assert page.get_by_test_id("empty-action-run_scan").is_visible()
                page.screenshot(path=str(SCREENSHOT_DIR / "05_empty_rom_no_defs.png"))

                # 5. Load 4,084-map fixture & test filtered_empty + benchmark
                t0 = time.perf_counter()
                smart.set_input_files([str(rom_path), str(xdf_4084_path)])
                accept_safety_modal_if_open(page)
                page.wait_for_selector('[data-testid="map-tree-virtual-list"]', timeout=25000)
                load_ms = (time.perf_counter() - t0) * 1000.0
                # Ensure switching from Memory Map tab back to Map table when selecting a map
                search_input = page.get_by_test_id("explorer-search-input")
                search_input.fill("zzzz_no_match_999")
                page.wait_for_timeout(150)
                empty_filt_el = page.get_by_test_id("map-explorer-empty-state")
                empty_filt_kind = empty_filt_el.get_attribute("data-empty-kind")
                empty_filt_text = empty_filt_el.inner_text()
                assert empty_filt_kind == "filtered_empty", f"Expected filtered_empty, got {empty_filt_kind}"
                assert "0 of 4084" in empty_filt_text, f"Expected count context in '{empty_filt_text}'"
                assert "No map definitions loaded" not in empty_filt_text
                page.screenshot(path=str(SCREENSHOT_DIR / "06_empty_filtered_reset.png"))

                page.get_by_test_id("empty-action-reset_filters").click()
                page.wait_for_timeout(150)
                assert page.get_by_test_id("explorer-map-count").inner_text().strip() == "4084"

                # Measure 4,084 performance & DOM stats
                filter_samples = []
                for q in ("CalMap_05", "cat:Fuel AND 0x", "CalMap_39", "Fuel", ""):
                    ts = time.perf_counter()
                    search_input.fill(q)
                    page.wait_for_timeout(40)
                    filter_samples.append((time.perf_counter() - ts) * 1000.0)

                dom_stats = page.evaluate(
                    """() => {
                      const vlist = document.querySelector('[data-testid="map-tree-virtual-list"]');
                      return {
                        totalDomNodes: document.querySelectorAll('*').length,
                        renderedVirtualRows: vlist ? vlist.querySelectorAll('[role="treeitem"]').length : 0,
                      };
                    }"""
                )
                report["perf_4084"] = {
                    "load_ms": round(load_ms, 2),
                    "filter_ms_samples": [round(x, 2) for x in filter_samples],
                    "dom_stats": dom_stats,
                }
                assert dom_stats["renderedVirtualRows"] < 80, f"Tree did not virtualize: {dom_stats}"

                # Select first visible category & first map to make workspace realistic
                first_folder = page.locator('[role="tree"][aria-label="Calibration maps"] [role="treeitem"]').first
                first_folder.click()
                page.wait_for_timeout(120)
                page.keyboard.press("ArrowDown")
                page.keyboard.press("Enter")
                page.wait_for_timeout(250)
                set_theme(page, "light")
                page.wait_for_timeout(120)
                page.screenshot(path=str(SCREENSHOT_DIR / "11_explorer_4084_light_1440x900.png"))
                set_theme(page, "dark")

                # 6. Explorer width drag matrix including 180px clamp test
                handle = page.locator('[data-testid="resize-handle-explorer"]')
                width_results = {}
                for target_w in EXPLORER_WIDTHS:
                    hb = handle.bounding_box()
                    ab = page.locator('[data-testid="drawer-map-explorer"]').bounding_box()
                    assert hb and ab
                    page.mouse.move(hb["x"] + hb["width"] / 2, hb["y"] + hb["height"] / 2)
                    page.mouse.down()
                    page.mouse.move(ab["x"] + target_w, hb["y"] + hb["height"] / 2, steps=6)
                    page.mouse.up()
                    page.wait_for_timeout(120)
                    exp_res = measure_shell_collisions(page, '[data-testid="drawer-map-explorer"]')
                    assert exp_res["width"] >= 180, f"Width fell below 180 min clamp: {exp_res}"
                    assert exp_res["issueCount"] == 0, f"Width {target_w} collision: {exp_res}"
                    width_results[str(target_w)] = exp_res

                # Restore default 264px width
                hb = handle.bounding_box()
                ab = page.locator('[data-testid="drawer-map-explorer"]').bounding_box()
                if hb and ab:
                    page.mouse.move(hb["x"] + hb["width"] / 2, hb["y"] + hb["height"] / 2)
                    page.mouse.down()
                    page.mouse.move(ab["x"] + 264, hb["y"] + hb["height"] / 2, steps=5)
                    page.mouse.up()
                    page.mouse.move(10, 10)
                    page.wait_for_timeout(120)
                report["width_matrix"] = width_results

                # 7. 12 Viewports x 2 Themes matrix (StatusBar + Explorer + Menubar + Rail)
                vp_results = {}
                for theme in ("dark", "light"):
                    page.set_viewport_size({"width": 1440, "height": 900})
                    page.wait_for_timeout(100)
                    set_theme(page, theme)
                    for vw, vh in VIEWPORTS:
                        page.set_viewport_size({"width": vw, "height": vh})
                        page.wait_for_timeout(240)
                        ensure_explorer_visible(page)
                        doc_overflow = page.evaluate(
                            "document.documentElement.scrollWidth > window.innerWidth + 1.5"
                        )
                        sb = inspect_statusbar(page)
                        exp = measure_shell_collisions(page, '[data-testid="drawer-map-explorer"]')
                        bar = measure_shell_collisions(page, '[data-testid="main-window-menubar"]')
                        rail = measure_shell_collisions(page, '[data-testid="activity-rail"]') if vw >= 768 else {"issueCount": 0}
                        rail_scroll = False
                        if vw >= 768:
                            rail_scroll = page.evaluate(
                                """() => {
                                  const r = document.querySelector('[data-testid="activity-rail"]');
                                  return r ? r.scrollHeight > r.clientHeight + 2 : false;
                                }"""
                            )
                        key = f"{theme}_{vw}x{vh}"
                        vp_results[key] = {
                            "doc_overflow": doc_overflow,
                            "statusbar": sb,
                            "explorer": exp,
                            "menubar": bar,
                            "rail": rail,
                            "rail_needs_scroll": rail_scroll,
                        }
                        if theme == "dark":
                            if (vw, vh) == (1280, 720):
                                page.screenshot(path=str(SCREENSHOT_DIR / "07_viewport_1280x720_dark.png"))
                            elif (vw, vh) == (1152, 864):
                                page.screenshot(path=str(SCREENSHOT_DIR / "08_viewport_1152x864_dark.png"))
                            elif (vw, vh) == (900, 560):
                                page.screenshot(path=str(SCREENSHOT_DIR / "09_viewport_900x560_dark.png"))
                            elif (vw, vh) == (640, 480):
                                page.screenshot(path=str(SCREENSHOT_DIR / "10_viewport_640x480_dark.png"))
                        assert not doc_overflow, f"Document overflow at {key}"
                        assert sb["issueCount"] == 0, f"StatusBar issues at {key}: {sb}"
                        assert exp["issueCount"] == 0, f"Explorer issues at {key}: {exp}"
                        assert bar["issueCount"] == 0, f"MenuBar issues at {key}: {bar}"
                        assert rail["issueCount"] == 0, f"ActivityRail issues at {key}: {rail}"
                        assert not rail_scroll, f"ActivityRail required vertical scrolling at {key}"

                report["viewport_matrix_24"] = vp_results

                # Focus visibility check on focused control
                page.set_viewport_size({"width": 1280, "height": 720})
                page.get_by_test_id("explorer-filters-trigger").focus()
                focus_box = page.get_by_test_id("explorer-filters-trigger").bounding_box()
                assert focus_box and focus_box["y"] >= 0 and focus_box["y"] + focus_box["height"] <= 720

                browser.close()
    finally:
        httpd.shutdown()

    assert len(console_errors) == 0, f"Console errors: {console_errors}"
    assert len(page_errors) == 0, f"Page errors: {page_errors}"
    report["console_errors"] = 0
    report["page_errors"] = 0
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_audit())
