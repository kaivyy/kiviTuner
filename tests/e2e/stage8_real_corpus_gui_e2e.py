#!/usr/bin/env python3
"""Stage 8: Real-Corpus Playwright GUI Workflow End-to-End Validation against built `dist/`.

Strictly read-only against `ECU_MASTER_DB`;
exports modified/re-opened files solely to a temporary directory.
Degrades cleanly with `NOT_RUN_EXTERNAL_CORPUS` when corpus is absent.
"""

from __future__ import annotations

import argparse
import functools
import hashlib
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
DEFAULT_CORPUS_ROOT = Path(os.environ["ECU_MASTER_DB"]) if os.environ.get("ECU_MASTER_DB") else None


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


def find_smart_file_input(page):
    file_inputs = page.locator("input[type='file']")
    for i in range(file_inputs.count()):
        acc = file_inputs.nth(i).get_attribute("accept") or ""
        if ".kiviproj" in acc or ".a2l" in acc:
            return file_inputs.nth(i)
    return file_inputs.first


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(65536):
            h.update(chunk)
    return h.hexdigest()


def run_stage8(dist_dir: Path, corpus_root: Path | None) -> int:
    if corpus_root is None:
        print("NOT_RUN_EXTERNAL_CORPUS: ECU_MASTER_DB not configured")
        return 0
    if not corpus_root.exists():
        print(f"BLOCKED_ENVIRONMENT: configured ECU_MASTER_DB missing at {corpus_root}", file=sys.stderr)
        return 2
    if not dist_dir.is_dir():
        print(f"ERROR: dist directory not found: {dist_dir}", file=sys.stderr)
        return 2

    k64_bin = corpus_root / "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin"
    k64_xdf = corpus_root / "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf"
    gm_bin = corpus_root / "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin"
    gm_xdf = corpus_root / "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf"

    for p in (k64_bin, k64_xdf, gm_bin, gm_xdf):
        if not p.is_file():
            print(f"ERROR: expected corpus fixture missing: {p}", file=sys.stderr)
            return 2

    before_hashes = {str(p): sha256_file(p) for p in (k64_bin, k64_xdf, gm_bin, gm_xdf)}

    httpd, port = start_server(dist_dir)
    base_url = f"http://127.0.0.1:{port}"
    console_errors: list[str] = []
    page_errors: list[str] = []
    results: dict[str, object] = {}

    with tempfile.TemporaryDirectory() as tmpdir, sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        context = browser.new_context(
            viewport={"width": 1440, "height": 900},
            accept_downloads=True,
        )
        page = context.new_page()
        page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda err: page_errors.append(str(err)))

        page.goto(base_url, wait_until="networkidle")
        page.wait_for_selector("text=kiviTuner", timeout=10000)

        # 1. Open Honda CBR250RR K64-N04 ROM + XDF
        smart_input = find_smart_file_input(page)
        smart_input.set_input_files([str(k64_bin), str(k64_xdf)])
        page.wait_for_timeout(1200)
        for btn_label in ("Apply Anyway", "Force Apply", "Proceed", "Import"):
            b = page.locator("button", has_text=btn_label)
            if b.count() > 0:
                b.first.click()
                page.wait_for_timeout(500)
                break
        # Expand Explorer category folder if collapsed and click real map "Start Of Injection"
        soi = page.get_by_text("Start Of Injection", exact=False)
        if soi.count() == 0:
            # Expand collapsed category node in sidebar
            cat_btn = page.locator("aside button").first
            if cat_btn.count() > 0:
                cat_btn.click()
                page.wait_for_timeout(300)
        results["k64_loaded_maps_visible"] = (
            page.get_by_text("Start Of Injection", exact=False).count() >= 1
            or page.get_by_text("TBW05 #1", exact=False).count() >= 1
        )

        # 2. Open map table + switch Split 3D + check Hex View
        target_map_btn = page.get_by_text("Start Of Injection", exact=False).first
        target_map_btn.click()
        page.wait_for_timeout(400)
        results["k64_split3d_works"] = False
        split3d_btn = page.get_by_role("button", name="Split 3D", exact=False)
        if split3d_btn.count() > 0:
            split3d_btn.first.click()
            page.wait_for_timeout(500)
            results["k64_split3d_works"] = True

        # Switch to Hex viewer tab
        hex_tab = page.get_by_role("button", name="Hex View", exact=False)
        if hex_tab.count() > 0:
            hex_tab.first.click()
            page.wait_for_timeout(300)
        results["hex_mode_f32_present"] = page.get_by_test_id("hex-mode-f32").count() == 1

        # 3. Open GM P01 Silverado 512KB + XDF (272 tables stress check in browser UI)
        smart_input = find_smart_file_input(page)
        smart_input.set_input_files([str(gm_bin), str(gm_xdf)])
        page.wait_for_timeout(1800)
        for btn_label in ("Apply Anyway", "Force Apply", "Proceed", "Import"):
            b = page.locator("button", has_text=btn_label)
            if b.count() > 0:
                b.first.click()
                page.wait_for_timeout(500)
                break
        results["gm_p01_loaded_without_errors"] = len(page_errors) == 0

        # 4. Open Calibration Workbench -> ECU Tools -> check Stage 7 EPROM + Translator UI
        page.get_by_role("menuitem", name="Reverse Engineer").click()
        page.wait_for_timeout(150)
        page.get_by_text("Calibration Workbench").last.click()
        page.wait_for_timeout(400)
        page.get_by_role("tab", name="ECU Tools").click()
        page.wait_for_timeout(200)
        results["stage7_swap_btn"] = page.get_by_test_id("btn-swap-16bit-words").count() == 1
        results["stage7_split_eprom_btn"] = page.get_by_test_id("btn-split-odd-even-eprom").count() == 1
        results["stage7_merge_eprom_btn"] = page.get_by_test_id("btn-merge-odd-even-eprom").count() == 1
        results["stage7_translate_addr_btn"] = page.get_by_test_id("btn-translate-address").count() == 1
        page.keyboard.press("Escape")
        page.wait_for_timeout(200)

        # 5. Export active ROM to /tmp via File -> Save (triggers downloadBlob without native file picker) and reopen
        exported_path = Path(tmpdir) / "exported_reopen.bin"
        with page.expect_download(timeout=6000) as dl_info:
            page.get_by_role("menuitem", name="File").click()
            page.wait_for_timeout(150)
            page.get_by_text("Save", exact=True).first.click()
            page.wait_for_timeout(250)
            guard_btn = page.get_by_text("Export Tanpa Perbaiki", exact=False)
            if guard_btn.count() > 0:
                guard_btn.first.click()
        dl = dl_info.value
        dl.save_as(str(exported_path))
        results["export_bin_downloaded"] = (
            exported_path.is_file() and exported_path.stat().st_size == gm_bin.stat().st_size
        )
        find_smart_file_input(page).set_input_files([str(exported_path)])
        page.wait_for_timeout(600)
        results["reopen_exported_bin_ok"] = len(page_errors) == 0 and bool(results["export_bin_downloaded"])

        # 6. Responsive viewports on real loaded corpus UI
        page.set_viewport_size({"width": 900, "height": 560})
        page.wait_for_timeout(200)
        page.set_viewport_size({"width": 640, "height": 480})
        page.wait_for_timeout(200)
        results["compact_640x480_no_horiz_overflow"] = page.evaluate(
            "document.documentElement.scrollWidth <= window.innerWidth + 2"
        )
        browser.close()

    httpd.shutdown()

    # Verify external corpus files remained completely untouched
    after_hashes = {str(p): sha256_file(p) for p in (k64_bin, k64_xdf, gm_bin, gm_xdf)}
    results["corpus_files_unmodified"] = before_hashes == after_hashes
    results["console_errors"] = console_errors
    results["page_errors"] = page_errors
    print(json.dumps(results, indent=2))

    bool_failures = [k for k, v in results.items() if isinstance(v, bool) and not v]
    if bool_failures or console_errors or page_errors:
        return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist-dir", type=Path, default=DEFAULT_DIST_DIR)
    parser.add_argument("--corpus-root", type=Path, default=DEFAULT_CORPUS_ROOT)
    args = parser.parse_args()
    return run_stage8(args.dist_dir, args.corpus_root)


if __name__ == "__main__":
    raise SystemExit(main())
