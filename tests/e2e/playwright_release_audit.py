#!/usr/bin/env python3
"""Headless Chromium Playwright E2E UI & release-readiness audit against built `dist/`."""

import argparse
import functools
import http.server
import json
import os
import socketserver
import sys
import tempfile
import threading
from pathlib import Path

from playwright.sync_api import sync_playwright

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DIST_DIR = REPO_ROOT / "dist"


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


def start_server(dist_dir: Path):
    handler = functools.partial(QuietHandler, directory=str(dist_dir))
    httpd = socketserver.TCPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    return httpd, port


def build_sample_files(tmpdir: str):
    rom = bytearray([0x20] * 4096)
    rom[0x100:0x104] = bytes([10, 20, 30, 40])
    rom_path = os.path.join(tmpdir, "sample_stage1.bin")
    with open(rom_path, "wb") as f:
        f.write(rom)

    xdf = """<!-- Synthetic offline test definition -->
<XDFFORMAT version="1.60">
  <XDFHEADER>
    <deftitle>Sample Legacy Def</deftitle>
    <REGION type="0xFFFFFFFF" startaddress="0x0" size="0x1000" />
  </XDFHEADER>
  <XDFTABLE uniqueid="0x100" flags="0x0">
    <title>Main Fuel Table</title>
    <XDFAXIS id="x">
      <indexcount>2</indexcount>
      <units>RPM</units>
      <LABEL index="0" value="1000" />
      <LABEL index="1" value="2000" />
      <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="8" />
    </XDFAXIS>
    <XDFAXIS id="y">
      <indexcount>2</indexcount>
      <units>kPa</units>
      <LABEL index="0" value="50" />
      <LABEL index="1" value="100" />
      <EMBEDDEDDATA mmedaddress="0x210" mmedelementsizebits="8" />
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedtypeflags="0x0" mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
      <units>%</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>
"""
    xdf_path = os.path.join(tmpdir, "sample_legacy.xdf")
    with open(xdf_path, "w", encoding="utf-8") as f:
        f.write(xdf)
    return rom_path, xdf_path


def run_audit(dist_dir: Path, screenshot_dir: Path | None) -> int:
    if not dist_dir.is_dir():
        print(f"ERROR: dist directory not found: {dist_dir} (run `npm run build` first)", file=sys.stderr)
        return 2

    if screenshot_dir is not None:
        screenshot_dir.mkdir(parents=True, exist_ok=True)

    httpd, port = start_server(dist_dir)
    base_url = f"http://127.0.0.1:{port}"
    results: dict[str, object] = {}
    console_errors: list[str] = []
    page_errors: list[str] = []

    with tempfile.TemporaryDirectory() as tmpdir, sync_playwright() as p:
        rom_path, xdf_path = build_sample_files(tmpdir)
        browser = p.chromium.launch(headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900})
        page = context.new_page()
        page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda err: page_errors.append(str(err)))

        page.goto(base_url, wait_until="networkidle")
        page.wait_for_selector("text=kiviTuner", timeout=10000)
        results["boot_1440x900"] = True

        # DEF-01: F9 while disconnected must toast safely without pageerror
        page.keyboard.press("F9")
        page.wait_for_timeout(300)
        results["def01_f9_disconnected_toast"] = page.get_by_text("Connect an ECU first").count() >= 1

        # DEF-09: File -> Reference Slots
        page.get_by_role("menuitem", name="File").click()
        page.wait_for_timeout(150)
        page.get_by_text("Reference Slots").hover()
        page.wait_for_timeout(200)
        results["def09_file_ref1_present"] = page.get_by_text("Compare Against ROM File...").count() >= 1
        results["def09_file_ref2_present"] = page.get_by_text("Compare Open ROM Tabs...").count() >= 1
        results["def09_no_empty_slot2"] = page.get_by_text("Slot 2: (Empty)").count() == 0
        page.keyboard.press("Escape")
        page.wait_for_timeout(150)

        # DEF-07: Acquisition & ECU -> Connection & Session -> Read ECU ID
        page.get_by_role("menuitem", name="Acquisition & ECU").click()
        page.wait_for_timeout(150)
        page.get_by_text("Connection & Session").hover()
        page.wait_for_timeout(150)
        page.get_by_text("Read ECU ID").click()
        page.wait_for_timeout(400)
        diag_tab = page.locator("button[role='tab']", has_text="Diagnostics").first
        results["def07_read_ecu_id_diagnostics_selected"] = diag_tab.get_attribute("aria-selected") == "true"
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # DEF-06: Shortcuts modal via F1
        page.keyboard.press("F1")
        page.wait_for_timeout(300)
        results["def06_shortcuts_has_hex_viewer"] = page.get_by_text("Hex Viewer").count() >= 1
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # DEF-08: About modal bounds
        page.get_by_role("menuitem", name="Help").click()
        page.wait_for_timeout(150)
        page.get_by_text("About kiviTuner").click()
        page.wait_for_timeout(300)
        about_body = page.locator("[role='dialog'] .overflow-y-auto").last
        results["def08_about_no_overflow"] = about_body.evaluate("el => el.scrollHeight <= el.clientHeight + 2")
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # DEF-04 & Wave 4: Bilingual How to Use modal copy + EN/ID SVG flag switcher + state preservation
        page.get_by_role("menuitem", name="Help").click()
        page.wait_for_timeout(150)
        page.get_by_text("How to Use", exact=True).click()
        page.wait_for_timeout(400)
        how_dialog = page.locator("[role='dialog']").last
        how_dialog.get_by_test_id("howto-lang-en").click()
        page.wait_for_timeout(150)
        how_dialog.get_by_text("Hex, Wave & MemMap").first.click()
        page.wait_for_timeout(200)
        ch5_text = how_dialog.inner_text()
        how_dialog.get_by_text("Diff & Checksum").first.click()
        page.wait_for_timeout(200)
        ch6_en = how_dialog.inner_text()
        how_dialog.get_by_test_id("howto-lang-id").click()
        page.wait_for_timeout(150)
        ch6_id = how_dialog.inner_text()
        id_persisted = page.evaluate("localStorage.getItem('kivituner-howto-lang')")
        how_dialog.get_by_test_id("howto-lang-en").click()
        page.wait_for_timeout(120)
        combined_how_lower = (ch5_text + "\n" + ch6_en).lower()
        results["def04_howtouse_clean"] = (
            "55 engine" in combined_how_lower
            and "51 engine" not in combined_how_lower
            and "tahoe" not in combined_how_lower
            and "quick savepoints" in combined_how_lower
            and "workflow steps" in ch6_en.lower()
            and "urutan penggunaan" in ch6_id.lower()
            and "diff & checksum" in ch6_id.lower()
            and id_persisted == "id"
        )
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # Engineering Toolkit -> DTC TSV Lookup UI
        page.get_by_label("Open engineering toolkit").click()
        page.wait_for_timeout(400)
        page.get_by_role("tab", name="DTC", exact=True).click()
        page.wait_for_timeout(200)
        results["slice4_toolkit_dtc_tsv_btn"] = page.get_by_test_id("btn-dtc-tsv-lookup").count() == 1
        results["slice4_toolkit_dtc_tsv_input"] = page.get_by_test_id("dtc-custom-tsv").count() == 1
        page.get_by_test_id("btn-dtc-tsv-lookup").click()
        page.wait_for_timeout(200)
        results["slice4_toolkit_dtc_no_backend_notice"] = page.get_by_text("desktop application").count() >= 1
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # Calibration Workbench controls & DEF-05 / Ostrich disclosure
        page.get_by_role("menuitem", name="Reverse Engineer").click()
        page.wait_for_timeout(150)
        page.get_by_text("Calibration Workbench").last.click()
        page.wait_for_timeout(500)
        page.get_by_role("tab", name="A2L / DAMOS / XDF").click()
        page.wait_for_timeout(200)
        results["slice4_workbench_export_ols_btn"] = page.get_by_test_id("btn-export-ols-project").count() == 1
        page.get_by_role("tab", name="Auto Checksums").click()
        page.wait_for_timeout(200)
        results["def05_checksums_tab_says_55"] = page.get_by_text("Auto-Detect All OEM (55)").count() >= 1
        page.get_by_role("tab", name="ECU Tools").click()
        page.wait_for_timeout(200)
        results["slice4_ecu_tools_hex_inspect"] = page.get_by_test_id("input-parse-hex-srec").count() == 1
        results["slice4_ecu_tools_bsl_stacker"] = page.get_by_test_id("btn-parse-bsl").count() == 1
        results["slice1_ostrich_disclosure"] = (
            page.get_by_text("External Moates Ostrich 2.0 SRAM socket emulator only").count() >= 1
        )
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # Load synthetic ROM + XDF -> Split 3D DEF-14 + Inspector tools
        file_inputs = page.locator("input[type='file']")
        smart_input = None
        for i in range(file_inputs.count()):
            acc = file_inputs.nth(i).get_attribute("accept") or ""
            if ".kiviproj" in acc or ".a2l" in acc:
                smart_input = file_inputs.nth(i)
                break
        if smart_input is None:
            smart_input = file_inputs.first
        smart_input.set_input_files([rom_path, xdf_path])
        page.wait_for_timeout(700)
        for btn_label in ("Apply Anyway", "Force Apply", "Proceed", "Import"):
            b = page.locator("button", has_text=btn_label)
            if b.count() > 0:
                b.first.click()
                page.wait_for_timeout(400)
                break
        page.get_by_text("Main Fuel Table").first.click()
        page.wait_for_timeout(300)
        page.get_by_role("button", name="Split 3D", exact=False).click()
        page.wait_for_timeout(500)
        legacy_banners = page.locator("text=Legacy XDF axis").count()
        results["def14_split3d_single_banner_count"] = legacy_banners
        results["def14_split3d_deduplicated"] = legacy_banners == 1

        if page.get_by_text("Quick Savepoints").count() == 0:
            page.get_by_role("button", name="Toggle Inspector Panel").click()
            page.wait_for_timeout(400)
        results["slice4_inspector_savepoints_visible"] = page.get_by_text("Quick Savepoints").count() >= 1
        results["slice4_inspector_annotation_visible"] = page.get_by_text("Map Annotation").count() >= 1
        if screenshot_dir is not None:
            page.screenshot(path=str(screenshot_dir / "split3d_inspector_1440x900.png"))

        page.get_by_role("menuitem", name="Reverse Engineer").click()
        page.wait_for_timeout(150)
        page.get_by_text("Binary Diff Engine").hover()
        page.wait_for_timeout(150)
        page.get_by_text("Compare Open ROM Tabs (Multi-ROM)...").click()
        page.wait_for_timeout(300)
        results["def09_opens_multirom_modal"] = page.get_by_text("Multi-ROM Map Compare").count() >= 1
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        page.get_by_role("menuitem", name="View & Workspace").click()
        page.wait_for_timeout(150)
        page.get_by_text("Theme").first.click()
        page.wait_for_timeout(200)

        page.set_viewport_size({"width": 900, "height": 560})
        page.wait_for_timeout(250)
        rail = page.locator("aside, nav").filter(has=page.locator("[aria-label*='Command Palette']")).first
        results["def02_900x560_rail_scroll_ok"] = rail.evaluate(
            "el => getComputedStyle(el).overflowY === 'auto' || el.scrollHeight <= el.clientHeight + 2"
        )

        # Wave 5 responsive waveform hover sweep across all 6 viewports (canvas midpoint & HUD inside viewport)
        page.get_by_role("button", name="Full Waveform").click()
        page.wait_for_timeout(300)
        wave_hud_ok = True
        wave_overflow_ok = True
        for vw, vh in [(1920, 1080), (1440, 900), (1280, 720), (1024, 768), (900, 560), (640, 480)]:
            page.set_viewport_size({"width": vw, "height": vh})
            page.wait_for_timeout(200)
            has_overflow = page.evaluate("document.documentElement.scrollWidth > window.innerWidth + 2")
            if has_overflow:
                wave_overflow_ok = False
            canvas = page.locator("canvas").first
            cbox = canvas.bounding_box()
            if cbox is None or cbox["width"] <= 0 or cbox["height"] <= 0:
                wave_hud_ok = False
                continue
            page.mouse.move(cbox["x"] + cbox["width"] * 0.5, cbox["y"] + cbox["height"] * 0.5)
            page.wait_for_timeout(120)
            hud = page.get_by_test_id("waveform-hover-hud")
            if hud.count() != 1:
                wave_hud_ok = False
                continue
            hbox = hud.bounding_box()
            if (
                hbox is None
                or hbox["x"] < 0
                or hbox["y"] < 0
                or hbox["x"] + hbox["width"] > vw + 1
                or hbox["y"] + hbox["height"] > vh + 1
            ):
                wave_hud_ok = False
        results["wave5_waveform_hover_hud_all_viewports_ok"] = wave_hud_ok
        results["wave5_waveform_no_horiz_overflow"] = wave_overflow_ok

        # Wave 5 responsive RomMemoryMapBar hover sweep across all 6 viewports with synthetic multi-region ROM
        synth_rom = bytearray()
        synth_rom.extend(bytes((i * 17) & 0xFF for i in range(1024)))
        synth_rom.extend(bytes((i * 73 ^ 0x5A) & 0xFF for i in range(15360)))
        synth_rom.extend(bytes(((i // 8) % 256) for i in range(32768)))
        synth_rom.extend(b"\xFF" * 16384)
        mem_rom_path = os.path.join(tmpdir, "synth_memmap.bin")
        with open(mem_rom_path, "wb") as f:
            f.write(synth_rom)

        page2 = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
        page2.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page2.on("pageerror", lambda err: page_errors.append(str(err)))
        page2.goto(base_url, wait_until="networkidle")
        page2.wait_for_selector("text=kiviTuner", timeout=10000)
        file_inputs2 = page2.locator("input[type='file']")
        smart_input2 = file_inputs2.first
        for i in range(file_inputs2.count()):
            acc = file_inputs2.nth(i).get_attribute("accept") or ""
            if ".kiviproj" in acc or ".a2l" in acc:
                smart_input2 = file_inputs2.nth(i)
                break
        smart_input2.set_input_files([mem_rom_path])
        page2.wait_for_timeout(600)
        page2.get_by_test_id("workspace-viewmode-strip").get_by_role("button", name="Memory Map", exact=True).click()
        page2.wait_for_timeout(350)
        analyze_btn = page2.get_by_role("button", name="Analyze Active ROM Layout")
        if analyze_btn.count() > 0:
            analyze_btn.click()
            page2.wait_for_timeout(300)
        membar_hover_ok = True
        for vw, vh in [(1920, 1080), (1440, 900), (1280, 720), (1024, 768), (900, 560), (640, 480)]:
            page2.set_viewport_size({"width": vw, "height": vh})
            page2.wait_for_timeout(200)
            bar = page2.get_by_test_id("rom-memory-map-bar")
            if bar.count() != 1:
                membar_hover_ok = False
                continue
            before_box = bar.bounding_box()
            segs = bar.locator("button[role='button'], button")
            if before_box is None or segs.count() == 0:
                membar_hover_ok = False
                continue
            last_seg = segs.nth(segs.count() - 1)
            lbox = last_seg.bounding_box()
            if lbox is None:
                membar_hover_ok = False
                continue
            page2.mouse.move(lbox["x"] + lbox["width"] * 0.5, lbox["y"] + lbox["height"] * 0.5)
            page2.wait_for_timeout(120)
            after_box = bar.bounding_box()
            readout = page2.get_by_test_id("rom-memory-map-readout")
            rbox = readout.bounding_box() if readout.count() == 1 else None
            if (
                after_box is None
                or abs(after_box["height"] - before_box["height"]) > 0.5
                or (rbox is not None and rbox["x"] + rbox["width"] > vw + 1)
            ):
                membar_hover_ok = False
            page2.mouse.move(0, 0)
            page2.wait_for_timeout(80)
        results["wave5_memmap_bar_hover_stable_all_viewports"] = membar_hover_ok
        page2.close()

        # AUD-P3-01: 7-viewport responsive check with 128-char active map title & toolbar truncation
        long_name = "Main_Injection_Fuel_Trim_Primary_Cylinder_Bank_Alpha_High_Load_Correction_Map_" + ("X" * 52)
        long_xdf_path = os.path.join(tmpdir, "long_name.xdf")
        long_xdf = f"""<XDFFORMAT version="1.60">
  <XDFHEADER>
    <deftitle>Long Title Def</deftitle>
    <REGION type="0xFFFFFFFF" startaddress="0x0" size="0x1000" />
  </XDFHEADER>
  <XDFTABLE uniqueid="0x200" flags="0x0">
    <title>{long_name}</title>
    <XDFAXIS id="x"><indexcount>2</indexcount><units>RPM</units><LABEL index="0" value="1000" /><LABEL index="1" value="2000" /></XDFAXIS>
    <XDFAXIS id="y"><indexcount>2</indexcount><units>kPa</units><LABEL index="0" value="50" /><LABEL index="1" value="100" /></XDFAXIS>
    <XDFAXIS id="z"><EMBEDDEDDATA mmedtypeflags="0x0" mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" /><units>%</units><MATH equation="X"><VAR id="X" /></MATH></XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"""
        with open(long_xdf_path, "w", encoding="utf-8") as f:
            f.write(long_xdf)

        page3 = browser.new_context(viewport={"width": 1920, "height": 1080}).new_page()
        page3.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page3.on("pageerror", lambda err: page_errors.append(str(err)))
        page3.goto(base_url, wait_until="networkidle")
        page3.wait_for_selector("text=kiviTuner", timeout=10000)
        f3 = page3.locator("input[type='file']")
        in3 = f3.first
        for i in range(f3.count()):
            acc = f3.nth(i).get_attribute("accept") or ""
            if ".kiviproj" in acc or ".a2l" in acc:
                in3 = f3.nth(i)
                break
        in3.set_input_files([rom_path, long_xdf_path])
        page3.wait_for_timeout(600)
        long_title_ok = True
        for vw, vh in [
            (1920, 1080),
            (1536, 864),
            (1440, 900),
            (1280, 720),
            (1024, 768),
            (900, 560),
            (640, 480),
        ]:
            page3.set_viewport_size({"width": vw, "height": vh})
            page3.wait_for_timeout(160)
            no_ov = page3.evaluate("document.documentElement.scrollWidth <= window.innerWidth + 2")
            toolkit_btn = page3.get_by_role("button", name="Open engineering toolkit")
            tbox = toolkit_btn.bounding_box() if toolkit_btn.count() == 1 else None
            if not no_ov or tbox is None or tbox["x"] + tbox["width"] > vw + 1:
                long_title_ok = False
            if vw >= 1536:
                act = page3.get_by_test_id("workspace-active-map-indicator")
                abox = act.bounding_box() if act.count() == 1 else None
                atitle = act.get_attribute("title") if act.count() == 1 else None
                if (
                    abox is None
                    or abox["width"] > 340
                    or not atitle
                    or long_name not in atitle
                    or (tbox is not None and abox["x"] + abox["width"] > tbox["x"] + 1)
                ):
                    long_title_ok = False
        results["aud_p3_01_long_name_7viewports_ok"] = long_title_ok
        page3.close()

        # Wave 4 Final Hardening: 6-viewport Workbench (ECU Tools / Checksums / Scanner) & Long ECU Filename Overflow Guard
        page4 = browser.new_context(viewport={"width": 1920, "height": 1080}).new_page()
        page4.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page4.on("pageerror", lambda err: page_errors.append(str(err)))
        page4.goto(base_url, wait_until="networkidle")
        page4.wait_for_selector("text=kiviTuner", timeout=10000)
        long_ecu_rom_path = os.path.join(
            tmpdir,
            "BOSCH_MG1CS201_BMW_B58B30O1_G20_M340i_10SW067890_LONG_CALIBRATION_VARIANT_TEST_ECU_IMAGE_SAMPLE.bin",
        )
        with open(long_ecu_rom_path, "wb") as f:
            f.write(b"\x20" * 4096)
        f4 = page4.locator("input[type='file']")
        in4 = f4.first
        for i in range(f4.count()):
            acc = f4.nth(i).get_attribute("accept") or ""
            if ".kiviproj" in acc or ".a2l" in acc:
                in4 = f4.nth(i)
                break
        in4.set_input_files([long_ecu_rom_path])
        page4.wait_for_timeout(600)

        page4.get_by_role("menuitem", name="Reverse Engineer").click()
        page4.wait_for_timeout(150)
        page4.get_by_text("Calibration Workbench").last.click()
        page4.wait_for_timeout(400)

        workbench_6vp_ok = True
        for vw, vh in [(1920, 1080), (1440, 900), (1280, 720), (1024, 768), (900, 560), (640, 480)]:
            page4.set_viewport_size({"width": vw, "height": vh})
            page4.wait_for_timeout(160)
            for tab_name in ("ECU Tools", "Auto Checksums", "Blind Scan", "A2L / DAMOS / XDF"):
                tab = page4.get_by_role("tab", name=tab_name)
                if tab.count() > 0:
                    tab.first.click()
                    page4.wait_for_timeout(120)
                if page4.evaluate("document.documentElement.scrollWidth > window.innerWidth + 2"):
                    workbench_6vp_ok = False
        results["wave4_workbench_6viewports_long_ecu_no_overflow"] = workbench_6vp_ok
        page4.keyboard.press("Escape")
        page4.wait_for_timeout(150)
        page4.close()

        ten_vps = [
            (1920, 1080),
            (1600, 900),
            (1440, 900),
            (1366, 768),
            (1280, 720),
            (1152, 864),
            (1024, 768),
            (900, 560),
            (800, 600),
            (640, 480),
        ]
        all_10_dark_light_ok = True
        for theme_target in ("light", "dark"):
            page.evaluate(
                "(t) => { document.documentElement.dataset.theme = t; localStorage.setItem('kivituner-theme', t); }",
                theme_target,
            )
            for vw, vh in ten_vps:
                page.set_viewport_size({"width": vw, "height": vh})
                page.wait_for_timeout(110)
                if page.evaluate("document.documentElement.scrollWidth > window.innerWidth + 2"):
                    all_10_dark_light_ok = False
        results["wave7_10_viewports_dark_light_no_horiz_overflow"] = all_10_dark_light_ok
        results["def03_640x480_no_horiz_overflow"] = page.evaluate(
            "document.documentElement.scrollWidth <= window.innerWidth + 2"
        )
        if screenshot_dir is not None:
            page.screenshot(path=str(screenshot_dir / "compact_640x480_light.png"))

        browser.close()

    httpd.shutdown()
    results["console_errors"] = console_errors
    results["page_errors"] = page_errors
    print(json.dumps(results, indent=2))

    bool_failures = [k for k, v in results.items() if isinstance(v, bool) and not v]
    if bool_failures or console_errors or page_errors:
        return 1
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist-dir", type=Path, default=DEFAULT_DIST_DIR)
    parser.add_argument("--screenshot-dir", type=Path, default=None)
    args = parser.parse_args()
    raise SystemExit(run_audit(args.dist_dir, args.screenshot_dir))


if __name__ == "__main__":
    main()
