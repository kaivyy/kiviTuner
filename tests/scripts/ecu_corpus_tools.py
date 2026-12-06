#!/usr/bin/env python3
"""
Read-only streaming ECU Master Database inventory, manifest generator, validator,
and deterministic stratified sampler for kiviTuner (Stages 1, 2 & 10).

Strictly read-only with respect to the caller-supplied `ECU_MASTER_DB` directory.
Never modifies, renames, copies binaries into git, or exposes absolute host paths in manifests.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import math
import os
import re
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

DEFAULT_CORPUS_ROOT = Path(os.environ["ECU_MASTER_DB"]) if os.environ.get("ECU_MASTER_DB") else None
REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MANIFEST_PATH = REPO_ROOT / "tests/fixtures/ecu_master_database/manifest.json"
DEFAULT_SAMPLES_DIR = REPO_ROOT / "tests/fixtures/ecu_master_database"

EXCLUDED_TOP_DIRS = {".git", "graphify-out"}

# Known ROM / flash / EEPROM extensions (content signature still decides actual format).
ROM_EXTS = {
    ".bin",
    ".ori",
    ".rom",
    ".mod",
    ".std",
    ".mpc",
    ".fls",
    ".epr",
    ".e2p",
    ".bck",
    ".hex",
    ".s19",
}
CONTAINER_EXTS = {".rwd", ".tun", ".ctz", ".pak"}
DEF_EXTS = {".xdf", ".a2l", ".xml", ".dam", ".kp", ".ols", ".ecu", ".adx", ".cde"}
DOC_EXTS = {".md", ".txt", ".pdf", ".html"}

KNOWN_OEM_DIRS = {
    "HONDA": "Honda",
    "HONDA_ACURA": "Honda / Acura",
    "YAMAHA": "Yamaha",
    "SUZUKI": "Suzuki",
    "KAWASAKI": "Kawasaki",
    "DUCATI": "Ducati",
    "KTM": "KTM",
    "APRILIA": "Aprilia",
    "BMW": "BMW",
    "BUELL": "Buell",
    "ROYAL_ENFIELD": "Royal Enfield",
    "TRIUMPH": "Triumph",
    "VAG_AUDI_VOLKSWAGEN": "VAG (Audi / VW / Seat / Skoda)",
    "TOYOTA_DAIHATSU": "Toyota / Daihatsu",
    "NISSAN_INFINITI": "Nissan / Infiniti",
    "GM_CHEVROLET": "General Motors / Chevrolet",
    "GENERAL_MOTORS": "General Motors",
    "SUBARU": "Subaru",
    "MITSUBISHI": "Mitsubishi",
    "MAZDA": "Mazda",
    "FORD": "Ford",
    "MERCEDES_BENZ": "Mercedes-Benz",
    "HYUNDAI_KIA": "Hyundai / Kia",
    "VOLVO_SAAB": "Volvo / Saab",
    "ALFA_ROMEO": "Alfa Romeo",
    "PORSCHE": "Porsche",
    "FERRARI": "Ferrari",
    "CHEVROLET": "Chevrolet",
    "LAND_ROVER": "Land Rover",
    "PSA_PEUGEOT_CITROEN": "PSA (Peugeot / Citroen)",
    "EUROPEAN_OTHER": "European Multi-Brand",
    "MULTI_BRAND_COMMUNITY_TUNES": "Multi-Brand Community",
}

ECU_FAMILY_RE = re.compile(
    r"\b("
    r"MED17(?:\.\d+(?:\.\d+)?)?|EDC17(?:[A-Z0-9]+)?|EDC16(?:[A-Z0-9]+)?|EDC15(?:[A-Z0-9]+)?|"
    r"MG1(?:[A-Z0-9]+)?|MD1(?:[A-Z0-9]+)?|ME7(?:\.\d+(?:\.\d+)?)?|MED9(?:\.\d+)?|"
    r"MS41|MS42|MS43|MS45|MSS52|MSS54|MSS60|MSS65|MSD80|MSD81|MSD85|"
    r"SIMOS(?:18(?:\.\d+)?|12|8|PCR2\.1)?|SIM2K[-_]?\d+|SID\d+|DCM\d+(?:\.\d+)?|"
    r"DELCO|P01|P59|E38|E39A?|E67|E78|E92|"
    r"KEIHIN|SHINDENGEN|DENSO|HITACHI|MITSUBISHI|MELCO|MARELLI|TRIONIC\s*[578]"
    r")\b",
    re.IGNORECASE,
)

PART_NUMBER_RES = [
    re.compile(r"\b(38770-[A-Z0-9]{3}-[A-Z0-9]{3,4})\b", re.IGNORECASE),  # Honda
    re.compile(r"\b(329[0-9]{2}-[A-Z0-9]{4,5})\b", re.IGNORECASE),  # Suzuki
    re.compile(r"\b([A-Z0-9]{3}-H59[0-9A-Z]{2}-[0-9]{2})\b", re.IGNORECASE),  # Yamaha
    re.compile(r"\b(8966[0-9]-[A-Z0-9]{5})\b", re.IGNORECASE),  # Toyota Denso
    re.compile(r"\b(0\d{2}90\d[0-9]{3}[A-Z]{0,3})\b", re.IGNORECASE),  # VAG PN
    re.compile(r"\b(0261[0-9A-Z]{6}|0281[0-9A-Z]{6}|1037[0-9A-Z]{6})\b", re.IGNORECASE),  # Bosch
    re.compile(r"\b(12[2-9][0-9]{5})\b"),  # GM OSID
]

YEAR_RE = re.compile(r"(?:19[7-9]\d|20[0-2]\d)(?:\s*[-–]\s*(?:19[7-9]\d|20[0-2]\d|\+?))?")
SECRET_PATTERNS = [
    re.compile(rb"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"),
    re.compile(rb"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(rb"ghp_[0-9A-Za-z]{36}"),
]


def size_category(size: int) -> str:
    if size == 0:
        return "Empty"
    if size <= 4 * 1024:
        return "Tiny"
    if size <= 64 * 1024:
        return "Small"
    if size <= 256 * 1024:
        return "Medium"
    if size <= 1024 * 1024:
        return "Large"
    if size <= 4 * 1024 * 1024:
        return "Very Large"
    return "Extended"


def is_ascii_hex_record(lines: list[bytes]) -> str | None:
    non_empty = [ln.strip() for ln in lines if ln.strip()]
    if not non_empty:
        return None
    first = non_empty[0]
    if first.startswith(b"\xef\xbb\xbf"):
        first = first[3:]
    if re.match(rb"^:[0-9A-Fa-f]{8,}$", first):
        return "INTEL_HEX"
    if re.match(rb"^S[0-9][0-9A-Fa-f]{6,}$", first):
        return "MOTOROLA_SREC"
    return None


def looks_mostly_text(buf: bytes) -> bool:
    if not buf:
        return True
    if b"\x00" in buf[:4096]:
        return False
    # Reject uniform byte fills like 0x41 ('A') or 0x55 ('U') common in blank EPROM regions.
    if len(set(buf[:256])) < 8:
        return False
    try:
        decoded = buf.decode("utf-8", errors="replace")
        printable = sum(1 for ch in decoded if ch.isprintable() or ch in "\t\r\n")
        return (printable / len(decoded)) >= 0.85
    except Exception:
        printable = sum(1 for b in buf if (32 <= b <= 126) or b in (9, 10, 13))
        return (printable / len(buf)) >= 0.85


def detect_format_from_signature(ext: str, header: bytes, size: int) -> tuple[str, str, bool]:
    """
    Returns (detected_format, asset_role, extension_mismatch).
    Content signature takes precedence over filename extension.
    """
    if size == 0:
        role = "ROM_BINARY" if ext in ROM_EXTS else ("DEFINITION" if ext in DEF_EXTS else "OTHER")
        return "EMPTY_FILE", role, False

    if header.startswith(b"\xff\xfe"):
        try:
            u16_head = header[:2048].decode("utf-16-le", errors="ignore").lower()
            if "<xdfformat" in u16_head or "written by tunerpro" in u16_head:
                return "XDF_XML_UTF16", "DEFINITION", ext != ".xdf"
        except Exception:
            pass
    elif header.startswith(b"\xfe\xff"):
        try:
            u16_head = header[:2048].decode("utf-16-be", errors="ignore").lower()
            if "<xdfformat" in u16_head:
                return "XDF_XML_UTF16", "DEFINITION", ext != ".xdf"
        except Exception:
            pass

    if header.startswith(b"\x05\x22\x97\x00"):
        return "XDF_LEGACY_BINARY_0522", "DEFINITION", ext != ".xdf"

    if header.startswith((b"XDF\n", b"XDF\r\n")):
        return "XDF_LEGACY_ASCII_1_11", "DEFINITION", ext != ".xdf"

    h_stripped = header.lstrip(b"\xef\xbb\xbf \t\r\n")
    h_lower = h_stripped[:512].lower()

    if header.startswith(b"\x0b\x00\x00\x00WinOLS File\x00"):
        fmt = "WINOLS_KP_MAPPACK" if ext == ".kp" else "WINOLS_OLS_PROJECT"
        return fmt, "DEFINITION", ext not in {".ols", ".kp"}

    if header.startswith(b"\x7fELF"):
        return "ELF_BINARY", "TOOLING_OTHER", ext != ".elf"

    if header.startswith(b"MZ"):
        return "PE_EXECUTABLE", "TOOLING_OTHER", ext not in {".exe", ".dll"}

    if header.startswith(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"):
        return "OLE_COMPOUND_DOC", "DOCUMENTATION", ext != ".xls"

    if header.startswith(b"%PDF-"):
        return "PDF_DOCUMENT", "DOCUMENTATION", ext != ".pdf"

    if header.startswith(b"\x89PNG\r\n\x1a\n") or header.startswith(b"\xff\xd8\xff") or header.startswith(b"\x00\x00\x01\x00"):
        return "IMAGE_MEDIA", "OTHER", ext not in {".png", ".jpg", ".jpeg", ".ico"}

    if header.startswith(b"\x1f\x8b\x08"):
        return "GZIP_COMPRESSED", "CONTAINER_ARCHIVE", ext != ".gz"

    if header.startswith(b"PK\x03\x04"):
        return "ZIP_ARCHIVE", "CONTAINER_ARCHIVE", ext not in {".zip", ".jar"}

    if ext == ".rwd" and (header[:3] in {b"Z\r\n", b"X\r\n", b"1\r\n", b"0\r\n"} or b"\r\n" in header[:8]):
        return "HONDA_RWD_CONTAINER", "CONTAINER_BINARY", False

    if ext == ".tun" and header[:2] in {b"\x78\x9c", b"\x78\xda", b"\x78\x01"}:
        return "EFILIVE_ZLIB_TUN", "CONTAINER_BINARY", False

    if ext in {".ctz", ".pak"}:
        return ("EFILIVE_CTZ_CONTAINER" if ext == ".ctz" else "PAK_BINARY_CONTAINER"), "CONTAINER_BINARY", False

    lines = h_stripped[:1024].splitlines()
    hex_or_srec = is_ascii_hex_record(lines[:4])
    if hex_or_srec == "INTEL_HEX":
        return "INTEL_HEX", "ROM_BINARY", ext not in {".hex", ".ihex", ".h86"}
    if hex_or_srec == "MOTOROLA_SREC":
        return "MOTOROLA_SREC", "ROM_BINARY", ext not in {".s19", ".s28", ".s37", ".srec", ".mot"}

    if b"<xdfformat" in h_lower:
        return "XDF_XML", "DEFINITION", ext != ".xdf"
    if b"<adxformat" in h_lower:
        return "ADX_XML", "DEFINITION", ext != ".adx"
    if b"<ecuparameters" in h_lower or (h_lower.startswith(b"<rom") or b"\n<rom>" in h_lower or b"<roms" in h_lower):
        return "ECUFLASH_OR_ROMRAIDER_XML", "DEFINITION", ext != ".xml"
    if h_lower.startswith(b"<?xml") or h_lower.startswith(b"<"):
        if ext == ".xdf":
            return "XDF_XML", "DEFINITION", False
        if ext == ".xml":
            return "XML_STRUCTURED", "DEFINITION", False
        if ext == ".html" or b"<html" in h_lower or b"<!doctype html" in h_lower:
            return "HTML_DOC", "DOCUMENTATION", ext != ".html"
        return "XML_UNKNOWN_EXT", "DEFINITION", True

    if h_stripped.startswith(b"*** Created by ASAP2DAM") or b"ASAP2DAM" in h_stripped[:256] or h_stripped.startswith(b"/EPR,"):
        return "WINOLS_DAMOS", "DEFINITION", ext != ".dam"

    if (
        b"/begin " in h_stripped[:2048]
        or b"ASAP2_VERSION" in h_stripped[:2048]
        or b"A2ML_VERSION" in h_stripped[:2048]
        or (ext == ".a2l" and looks_mostly_text(header[:1024]))
    ):
        return "ASAM_A2L", "DEFINITION", ext != ".a2l"

    if ext == ".json" and h_stripped.startswith((b"{", b"[")):
        return "JSON_DATA", "METADATA", False

    if ext == ".csv" and looks_mostly_text(header[:1024]):
        return "CSV_DATA", "METADATA", False

    if ext == ".ecu" and looks_mostly_text(header[:1024]):
        return "ME7LOGGER_ECU_CFG", "DEFINITION", False

    if ext == ".md" and looks_mostly_text(header[:1024]):
        return "MARKDOWN_DOC", "DOCUMENTATION", False

    if ext == "<none>" and h_stripped.startswith(b"#") and looks_mostly_text(header):
        return "CONFIG_DOTFILE", "METADATA", False

    if looks_mostly_text(header):
        # Verify whether full 4KB looks genuinely textual (not a 32KB EPROM with copyright banner in byte 0..64).
        if ext in ROM_EXTS:
            # Disassembly/text dumps stay printable text across >= 3KB and have >= 5 newlines
            if header.count(b"\n") >= 5 and size > 1024:
                return "TEXT_MISNAMED_AS_ROM", "OTHER", True
        elif ext in {".txt", ".log", ".cfg", ".set", ".sew", ".prp", ".ini"}:
            return f"TEXT_{ext.lstrip('.').upper()}", "METADATA", False
        elif ext in {".py", ".js", ".cs", ".bat"}:
            return f"SOURCE_{ext.lstrip('.').upper()}", "TOOLING_OTHER", False
        else:
            return "TEXT_OTHER", "OTHER", False

    # Binary payloads
    if ext == ".hex":
        return "RAW_ECU_BINARY", "ROM_BINARY", True
    if ext in ROM_EXTS:
        return "RAW_ECU_BINARY", "ROM_BINARY", False
    if ext == "<none>":
        return "RAW_ECU_BINARY_NO_EXT", "ROM_BINARY", True
    if ext in {".cde", ".rec"}:
        return f"BINARY_{ext.lstrip('.').upper()}", "OTHER", False

    return "UNKNOWN_BINARY", "OTHER", False


def infer_directory_metadata(rel_path: str) -> dict[str, Any]:
    parts = Path(rel_path).parts
    domain = "UNKNOWN"
    brand = "UNKNOWN"
    brand_prov = "UNKNOWN"
    platform = "UNKNOWN"
    if len(parts) >= 1 and parts[0] in {"01_MOTORCYCLES", "02_CARS", "00_TOOLS_AND_CHECKSUM_ENGINES"}:
        domain = parts[0]
    if len(parts) >= 2 and parts[0] in {"01_MOTORCYCLES", "02_CARS"}:
        raw_brand = parts[1]
        if raw_brand in KNOWN_OEM_DIRS:
            brand = KNOWN_OEM_DIRS[raw_brand]
            brand_prov = "DIRECTORY_DERIVED"
        elif raw_brand.isupper():
            brand = raw_brand.replace("_", " ").title()
            brand_prov = "DIRECTORY_DERIVED"
    if len(parts) >= 3:
        platform = parts[2]
    return {
        "domain": domain,
        "brand": brand,
        "brand_provenance": brand_prov,
        "platform_dir": platform,
    }


def extract_filename_metadata(filename: str, platform_dir: str) -> dict[str, Any]:
    stem = Path(filename).stem
    norm_stem = re.sub(r"[_]+", " ", stem)
    norm_dir = re.sub(r"[_]+", " ", platform_dir)
    hay = f"{norm_dir} {norm_stem}"
    fam_m = ECU_FAMILY_RE.search(hay)
    ecu_family = fam_m.group(1).upper() if fam_m else "UNKNOWN"
    ecu_family_prov = (
        ("FILENAME_DERIVED" if ECU_FAMILY_RE.search(norm_stem) else "DIRECTORY_DERIVED")
        if fam_m
        else "UNKNOWN"
    )

    part_num = "UNKNOWN"
    part_prov = "UNKNOWN"
    for pat in PART_NUMBER_RES:
        m = pat.search(stem)
        if m:
            part_num = m.group(1).upper()
            part_prov = "FILENAME_DERIVED"
            break

    year_m = YEAR_RE.search(norm_stem)
    gen_year = year_m.group(0) if year_m else "UNKNOWN"
    gen_prov = "FILENAME_DERIVED" if year_m else "UNKNOWN"
    if gen_year == "UNKNOWN":
        dir_yr = YEAR_RE.search(norm_dir)
        if dir_yr:
            gen_year = dir_yr.group(0)
            gen_prov = "DIRECTORY_DERIVED"

    ecu_vendor = "UNKNOWN"
    ecu_vendor_prov = "UNKNOWN"
    low = hay.lower()
    for token, vname in [
        ("bosch", "Bosch"),
        ("me7", "Bosch"),
        ("med9", "Bosch"),
        ("med17", "Bosch"),
        ("edc15", "Bosch"),
        ("edc16", "Bosch"),
        ("edc17", "Bosch"),
        ("mg1", "Bosch"),
        ("md1", "Bosch"),
        ("siemens", "Siemens / Continental"),
        ("simos", "Siemens / Continental"),
        ("mss", "Siemens / Continental"),
        ("ms4", "Siemens / Continental"),
        ("msd8", "Siemens / Continental"),
        ("sid", "Siemens / Continental"),
        ("denso", "Denso"),
        ("keihin", "Keihin"),
        ("shindengen", "Shindengen"),
        ("delco", "GM Delco"),
        ("delphi", "Delphi"),
        ("hitachi", "Hitachi"),
        ("mitsubishi", "Mitsubishi Electric"),
        ("melco", "Mitsubishi Electric"),
        ("marelli", "Magneti Marelli"),
    ]:
        if token in low:
            ecu_vendor = vname
            ecu_vendor_prov = "FILENAME_DERIVED" if token in stem.lower() else "DIRECTORY_DERIVED"
            break

    return {
        "ecu_family": ecu_family,
        "ecu_family_provenance": ecu_family_prov,
        "ecu_part_number": part_num,
        "ecu_part_number_provenance": part_prov,
        "generation_year": gen_year,
        "generation_year_provenance": gen_prov,
        "ecu_manufacturer": ecu_vendor,
        "ecu_manufacturer_provenance": ecu_vendor_prov,
    }


def extract_explicit_def_header(path: Path, fmt: str) -> dict[str, Any]:
    """Read compact header tags from XDF/XML/A2L without loading huge docs excessively."""
    out: dict[str, Any] = {}
    try:
        with open(path, "rb") as fp:
            chunk = fp.read(32768)
    except OSError:
        return out
    text = chunk.decode("utf-8", errors="replace")
    if fmt in {"XDF_XML", "XDF_XML_UTF16"}:
        if fmt == "XDF_XML_UTF16":
            text = chunk.decode("utf-16", errors="replace")
        m_title = re.search(r"<title>(.*?)</title>", text, re.IGNORECASE | re.DOTALL)
        if m_title:
            out["explicit_title"] = m_title.group(1).strip()[:160]
        m_base = re.search(r'<BASEOFFSET\s+offset="([^"]+)"', text, re.IGNORECASE)
        if m_base:
            out["explicit_base_offset"] = m_base.group(1).strip()
        m_author = re.search(r"<author>(.*?)</author>", text, re.IGNORECASE | re.DOTALL)
        if m_author and m_author.group(1).strip():
            out["explicit_author"] = m_author.group(1).strip()[:80]
    elif fmt in {"ECUFLASH_OR_ROMRAIDER_XML", "XML_STRUCTURED"}:
        for tag in ("xmlid", "make", "model", "year", "ecuid", "internalidstring"):
            m = re.search(rf"<{tag}>(.*?)</{tag}>", text, re.IGNORECASE | re.DOTALL)
            if m and m.group(1).strip():
                out[f"explicit_{tag}"] = m.group(1).strip()[:120]
    elif fmt == "ASAM_A2L":
        m_mod = re.search(r'/begin\s+MODULE\s+([^\s"\n]+)', text)
        if m_mod:
            out["explicit_module"] = m_mod.group(1)[:80]
        m_proj = re.search(r'/begin\s+PROJECT\s+([^\s"\n]+)', text)
        if m_proj:
            out["explicit_project"] = m_proj.group(1)[:80]
    return out


def _extract_md_link_or_path(cell: str, subdir: str) -> str:
    m = re.search(r"\]\(([^)]+)\)", cell)
    if m:
        return m.group(1).strip()
    name = cell.strip().strip("`")
    if "/" in name:
        return name
    sub = subdir.strip().strip("`").strip("/")
    return f"{sub}/{name}" if sub else name


def get_git_corpus_revision(corpus_root: Path) -> dict[str, Any]:
    git_dir = corpus_root / ".git"
    if not git_dir.exists():
        return {"vcs": "none", "git_head": None, "git_branch": None, "git_dirty": None}
    import subprocess

    def run_git(*git_args: str) -> str:
        try:
            cp = subprocess.run(
                ["git", "-C", str(corpus_root), *git_args],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            return cp.stdout.strip() if cp.returncode == 0 else ""
        except Exception:
            return ""

    head = run_git("rev-parse", "HEAD")
    branch = run_git("rev-parse", "--abbrev-ref", "HEAD")
    status = run_git("status", "-uno", "--short")
    return {
        "vcs": "git",
        "git_head": head or None,
        "git_branch": branch or None,
        "git_dirty": bool(status),
    }


def parse_markdown_catalog_pairs(corpus_root: Path) -> set[tuple[str, str]]:
    """
    Parse verified markdown pairing tables from ECU Master Database.
    Supports both [file](rel/path) markdown links and cell filename + subdir columns.
    Notice: marks them SOURCE_DOCUMENTED cleanly rather than fabricating external verification.
    """
    pairs: set[tuple[str, str]] = set()
    xdf_cat = corpus_root / "DAFTAR_PASANGAN_BIN_XDF_TERVERIFIKASI.md"
    if xdf_cat.is_file():
        for line in xdf_cat.read_text("utf-8", errors="replace").splitlines():
            if not line.startswith("|"):
                continue
            cols = [c.strip() for c in line.split("|")]
            # Columns: | No | Code | Match | BIN | XDF | Subfolder |
            if len(cols) >= 7 and cols[1].isdigit():
                bin_rel = _extract_md_link_or_path(cols[4], cols[6])
                xdf_rel = _extract_md_link_or_path(cols[5], cols[6])
                if bin_rel and xdf_rel:
                    pairs.add((bin_rel, xdf_rel))

    def_cat = corpus_root / "DAFTAR_PASANGAN_BIN_DAMOS_A2L_KP_TERVERIFIKASI.md"
    if def_cat.is_file():
        for line in def_cat.read_text("utf-8", errors="replace").splitlines():
            if not line.startswith("|"):
                continue
            cols = [c.strip() for c in line.split("|")]
            # Columns: | No | Code | Match | Type | FW File | FW Dir | Def File | Def Dir |
            if len(cols) >= 9 and cols[1].isdigit():
                bin_rel = _extract_md_link_or_path(cols[5], cols[6])
                def_rel = _extract_md_link_or_path(cols[7], cols[8])
                if bin_rel and def_rel:
                    pairs.add((bin_rel, def_rel))
    return pairs


def tokenize_stem(path_str: str) -> set[str]:
    stem = Path(path_str).stem.lower()
    raw = re.split(r"[^a-z0-9]+", stem)
    stop = {"ori", "bin", "stock", "org", "xdf", "mod", "map", "v1", "v2", "ecu", "flash", "file"}
    return {t for t in raw if len(t) >= 3 and t not in stop}


def cmd_inventory(args: argparse.Namespace) -> int:
    t0 = time.monotonic()
    corpus_root = Path(args.corpus_root).resolve()
    if not corpus_root.is_dir():
        print(f"ERROR: corpus root not found: {corpus_root}", file=sys.stderr)
        return 2

    manifest_path = Path(args.manifest).resolve()
    manifest_path.parent.mkdir(parents=True, exist_ok=True)

    catalog_pairs = parse_markdown_catalog_pairs(corpus_root)
    rel_paths: list[str] = []
    for dp, dn, fn in os.walk(corpus_root):
        rel_dir = os.path.relpath(dp, corpus_root)
        # Skip excluded root directories
        dn[:] = sorted(
            d for d in dn
            if not (rel_dir == "." and d in EXCLUDED_TOP_DIRS) and d != ".git"
        )
        for f in sorted(fn):
            full = os.path.join(dp, f)
            if os.path.islink(full):
                continue
            rel = os.path.relpath(full, corpus_root).replace(os.sep, "/")
            if rel.startswith("graphify-out/") or rel.startswith(".git/"):
                continue
            rel_paths.append(rel)

    rel_paths.sort()
    total_files = len(rel_paths)
    print(f"Discovered {total_files} corpus files (excluding .git and graphify-out). Streaming scan...", file=sys.stderr)

    records: list[dict[str, Any]] = []
    sha_groups: dict[str, list[str]] = collections.defaultdict(list)
    near_sig_groups: dict[tuple[int, str, str], list[str]] = collections.defaultdict(list)
    suspicious_secrets: list[str] = []

    for idx, rel in enumerate(rel_paths, start=1):
        full = corpus_root / rel
        stat = full.stat()
        fsize = stat.st_size
        ext = Path(rel).suffix.lower() or "<none>"

        h = hashlib.sha256()
        first_4k = b""
        tail_4k = b""
        with open(full, "rb") as fp:
            while True:
                buf = fp.read(65536)
                if not buf:
                    break
                if not first_4k:
                    first_4k = buf[:4096]
                if len(buf) >= 4096:
                    tail_4k = buf[-4096:]
                elif fsize <= 65536:
                    tail_4k = buf[-4096:]
                h.update(buf)
        sha256_hex = h.hexdigest()

        # Quick secret/credential check on small text headers
        for sp in SECRET_PATTERNS:
            if sp.search(first_4k):
                suspicious_secrets.append(rel)
                break

        fmt, asset_role, ext_mismatch = detect_format_from_signature(ext, first_4k, fsize)
        dir_meta = infer_directory_metadata(rel)
        fn_meta = extract_filename_metadata(Path(rel).name, dir_meta["platform_dir"])
        explicit_meta = extract_explicit_def_header(full, fmt) if asset_role == "DEFINITION" else {}

        # Derive generation/model metadata honestly without inventing
        brand = dir_meta["brand"]
        brand_prov = dir_meta["brand_provenance"]
        if explicit_meta.get("explicit_make"):
            brand = explicit_meta["explicit_make"]
            brand_prov = "EXPLICIT"

        model_val = dir_meta["platform_dir"] if dir_meta["platform_dir"] != "UNKNOWN" else "UNKNOWN"
        model_prov = "DIRECTORY_DERIVED" if model_val != "UNKNOWN" else "UNKNOWN"
        if explicit_meta.get("explicit_model"):
            model_val = explicit_meta["explicit_model"]
            model_prov = "EXPLICIT"

        gen_year = fn_meta["generation_year"]
        gen_prov = fn_meta["generation_year_provenance"]
        if explicit_meta.get("explicit_year"):
            gen_year = explicit_meta["explicit_year"]
            gen_prov = "EXPLICIT"

        sz_cat = size_category(fsize) if asset_role in {"ROM_BINARY", "CONTAINER_BINARY"} else "N/A"
        cid = f"ecu-{idx:05d}"

        # Compute measurable prefix/tail hash for ROM near-duplicate analysis
        if fmt == "RAW_ECU_BINARY" and fsize > 0:
            head_hash = hashlib.sha256(first_4k).hexdigest()[:16]
            tail_hash = hashlib.sha256(tail_4k).hexdigest()[:16]
            near_sig_groups[(fsize, head_hash, tail_hash)].append(cid)

        sha_groups[sha256_hex].append(cid)

        # Eligibility & test profile suggestion
        if fmt in {"RAW_ECU_BINARY", "RAW_ECU_BINARY_NO_EXT", "INTEL_HEX", "MOTOROLA_SREC"} and fsize > 0:
            eligibility = "ELIGIBLE_ROM"
            expected_profile = "profile_b_rom_parse_and_blind_v3"
        elif fmt in {
            "XDF_XML",
            "XDF_XML_UTF16",
            "XDF_LEGACY_ASCII_1_11",
            "XDF_LEGACY_BINARY_0522",
            "ASAM_A2L",
            "ECUFLASH_OR_ROMRAIDER_XML",
            "WINOLS_DAMOS",
            "WINOLS_KP_MAPPACK",
            "WINOLS_OLS_PROJECT",
        }:
            eligibility = "ELIGIBLE_DEFINITION"
            expected_profile = "profile_b_definition_parse"
        elif asset_role == "CONTAINER_BINARY":
            eligibility = "CONTAINER_ONLY"
            expected_profile = "container_inspect_only"
        else:
            eligibility = "AUXILIARY_NON_ECU"
            expected_profile = "metadata_only"

        notes: list[str] = []
        if ext_mismatch:
            notes.append(f"extension_mismatch:{ext}->{fmt}")
        if fsize == 0:
            notes.append("zero_byte_file")

        rec = {
            "corpus_id": cid,
            "logical_id": f"cid-{sha256_hex[:16]}-{fsize}",
            "relative_path": rel,
            "sha256": sha256_hex,
            "size_bytes": fsize,
            "size_category": sz_cat,
            "extension": ext,
            "detected_format": fmt,
            "asset_role": asset_role,
            "extension_mismatch": ext_mismatch,
            "manufacturer": brand,
            "manufacturer_provenance": brand_prov,
            "model_or_platform": model_val,
            "model_provenance": model_prov,
            "generation_year": gen_year,
            "generation_provenance": gen_prov,
            "ecu_manufacturer": fn_meta["ecu_manufacturer"],
            "ecu_family": fn_meta["ecu_family"],
            "ecu_part_number": fn_meta["ecu_part_number"],
            "metadata_provenance": {
                "manufacturer": brand_prov,
                "model": model_prov,
                "generation_year": gen_prov,
                "ecu_family": fn_meta["ecu_family_provenance"],
                "ecu_part_number": fn_meta["ecu_part_number_provenance"],
                "ecu_manufacturer": fn_meta["ecu_manufacturer_provenance"],
            },
            "paired_definition_ids": [],
            "paired_rom_ids": [],
            "ground_truth_status": "UNVERIFIED" if asset_role == "DEFINITION" else "N/A",
            "eligibility_status": eligibility,
            "expected_test_profile": expected_profile,
            "known_limitations": notes,
        }
        if explicit_meta:
            rec["explicit_header"] = explicit_meta
        records.append(rec)

        if idx % 2500 == 0 or idx == total_files:
            print(f"  Scanned {idx}/{total_files} files...", file=sys.stderr)

    # Pairing pass (by directory) without loading binaries
    by_rel = {r["relative_path"]: r for r in records}
    by_id = {r["corpus_id"]: r for r in records}
    by_dir_roms: dict[str, list[dict[str, Any]]] = collections.defaultdict(list)
    by_dir_defs: dict[str, list[dict[str, Any]]] = collections.defaultdict(list)
    for r in records:
        parent = str(Path(r["relative_path"]).parent).replace(os.sep, "/")
        if r["asset_role"] == "ROM_BINARY":
            by_dir_roms[parent].append(r)
        elif r["asset_role"] == "DEFINITION":
            by_dir_defs[parent].append(r)

    # 1. Explicit catalog pairs from vault markdown
    for rom_rel, def_rel in catalog_pairs:
        rom_r = by_rel.get(rom_rel)
        def_r = by_rel.get(def_rel)
        if rom_r and def_r:
            if def_r["corpus_id"] not in rom_r["paired_definition_ids"]:
                rom_r["paired_definition_ids"].append(def_r["corpus_id"])
            if rom_r["corpus_id"] not in def_r["paired_rom_ids"]:
                def_r["paired_rom_ids"].append(rom_r["corpus_id"])
            def_r["ground_truth_status"] = "SOURCE_DOCUMENTED"

    # 2. Co-located filename / part-number pairing (strictly tagged COMMUNITY_REFERENCE unless cataloged)
    for parent, defs in by_dir_defs.items():
        roms = by_dir_roms.get(parent, [])
        if not roms:
            continue
        for d in defs:
            d_toks = tokenize_stem(d["relative_path"])
            d_pn = d["ecu_part_number"]
            d_stem = Path(d["relative_path"]).stem.lower()
            matched_here: list[dict[str, Any]] = []
            for rm in roms:
                if d["corpus_id"] in rm["paired_definition_ids"]:
                    continue
                rm_stem = Path(rm["relative_path"]).stem.lower()
                rm_toks = tokenize_stem(rm["relative_path"])
                pn_match = d_pn != "UNKNOWN" and (d_pn == rm["ecu_part_number"] or d_pn.lower() in rm_stem)
                stem_match = d_stem == rm_stem or (len(d_toks & rm_toks) >= 2)
                single_rom_folder = len(roms) == 1 and len(defs) <= 3 and d["detected_format"].startswith("XDF_")
                if pn_match or stem_match or single_rom_folder:
                    matched_here.append(rm)
            for rm in matched_here:
                if d["corpus_id"] not in rm["paired_definition_ids"]:
                    rm["paired_definition_ids"].append(d["corpus_id"])
                if rm["corpus_id"] not in d["paired_rom_ids"]:
                    d["paired_rom_ids"].append(rm["corpus_id"])
            if d["paired_rom_ids"] and d["ground_truth_status"] == "UNVERIFIED":
                d["ground_truth_status"] = "COMMUNITY_REFERENCE"

    # Exact duplicate cluster annotation
    dup_clusters = [cids for cids in sha_groups.values() if len(cids) > 1]
    near_clusters = [cids for cids in near_sig_groups.values() if len(cids) > 1]
    for cids in dup_clusters:
        for cid in cids:
            by_id[cid]["is_exact_duplicate"] = True
            by_id[cid]["duplicate_cluster_size"] = len(cids)

    # Aggregate statistics cleanly
    rom_records = [r for r in records if r["asset_role"] == "ROM_BINARY"]
    def_records = [r for r in records if r["asset_role"] == "DEFINITION"]
    rom_sizes = sorted(r["size_bytes"] for r in rom_records if r["size_bytes"] > 0)

    def pct(vals: list[int], q: float) -> int:
        if not vals:
            return 0
        pos = int(round((len(vals) - 1) * q))
        return vals[pos]

    summary = {
        "generated_at_epoch": int(time.time()),
        "scan_duration_sec": round(time.monotonic() - t0, 2),
        "total_files": len(records),
        "total_bytes": sum(r["size_bytes"] for r in records),
        "excluded_dirs": sorted(EXCLUDED_TOP_DIRS),
        "suspicious_secret_hits": suspicious_secrets,
        "rom_binary_count": len(rom_records),
        "definition_count": len(def_records),
        "container_binary_count": sum(1 for r in records if r["asset_role"] == "CONTAINER_BINARY"),
        "extension_mismatches_count": sum(1 for r in records if r["extension_mismatch"]),
        "exact_duplicate_clusters": len(dup_clusters),
        "exact_duplicate_files": sum(len(c) for c in dup_clusters),
        "near_duplicate_rom_head_tail_clusters": len(near_clusters),
        "rom_size_stats": {
            "count_nonempty": len(rom_sizes),
            "min": rom_sizes[0] if rom_sizes else 0,
            "p10": pct(rom_sizes, 0.10),
            "median": pct(rom_sizes, 0.50),
            "p90": pct(rom_sizes, 0.90),
            "p99": pct(rom_sizes, 0.99),
            "max": rom_sizes[-1] if rom_sizes else 0,
        },
        "by_detected_format": dict(collections.Counter(r["detected_format"] for r in records).most_common()),
        "by_extension": dict(collections.Counter(r["extension"] for r in records).most_common()),
        "rom_by_size_category": dict(collections.Counter(r["size_category"] for r in rom_records).most_common()),
        "by_manufacturer": dict(collections.Counter(r["manufacturer"] for r in records).most_common()),
        "rom_by_manufacturer": dict(collections.Counter(r["manufacturer"] for r in rom_records).most_common()),
        "paired_rom_count": sum(1 for r in rom_records if r["paired_definition_ids"]),
        "unpaired_rom_count": sum(1 for r in rom_records if not r["paired_definition_ids"]),
        "paired_def_count": sum(1 for r in def_records if r["paired_rom_ids"]),
        "unpaired_def_count": sum(1 for r in def_records if not r["paired_rom_ids"]),
        "catalog_pairs_declared": len(catalog_pairs),
        "catalog_pairs_resolved": sum(1 for r_rel, d_rel in catalog_pairs if r_rel in by_rel and d_rel in by_rel),
    }

    corpus_revision = get_git_corpus_revision(corpus_root)
    manifest_obj = {
        "schema_version": 2,
        "corpus_name": "ecu_master_database",
        "corpus_revision": corpus_revision,
        "relative_root_policy": "All paths relative to caller-supplied ECU_MASTER_DB root; zero absolute paths embedded.",
        "summary": summary,
        "files": records,
    }
    manifest_path.write_text(json.dumps(manifest_obj, separators=(",", ":")), encoding="utf-8")
    print(json.dumps(summary, indent=2))
    print(f"Manifest written to {manifest_path} ({manifest_path.stat().st_size / (1024*1024):.2f} MiB)")
    return 0


def cmd_validate_manifest(args: argparse.Namespace) -> int:
    manifest_path = Path(args.manifest).resolve()
    if not manifest_path.is_file():
        print(
            json.dumps(
                {
                    "ok": not args.require_corpus,
                    "result_state": "INVALID_FIXTURE",
                    "external_corpus_status": "NOT_RUN_EXTERNAL_CORPUS",
                    "manifest_present": False,
                    "entries": 0,
                    "sha256_spot_checked": 0,
                }
            )
        )
        return 2 if args.require_corpus else 0
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    files = data.get("files", [])
    ids = [r["corpus_id"] for r in files]
    assert len(ids) == len(set(ids)), "Duplicate corpus_id found"
    by_sha: dict[str, list[str]] = collections.defaultdict(list)
    for r in files:
        rp = r["relative_path"]
        assert not rp.startswith("/") and not rp.startswith("\\"), f"Absolute path leak: {rp}"
        assert "/root/" not in rp and "C:\\" not in rp, f"Host path leak: {rp}"
        by_sha[r["sha256"]].append(rp)

    corpus_rev = data.get("corpus_revision")
    corpus_root = Path(args.corpus_root).resolve() if args.corpus_root else None
    verified = 0
    batch_total = 0
    missing = 0
    failed = 0
    rev_match: bool | None = None
    status = "NOT_RUN_EXTERNAL_CORPUS"
    result_state = "NOT_RUN_EXTERNAL_CORPUS"
    if corpus_root and corpus_root.is_dir():
        live_rev = get_git_corpus_revision(corpus_root)
        if corpus_rev and corpus_rev.get("git_head") and live_rev.get("git_head"):
            rev_match = corpus_rev["git_head"] == live_rev["git_head"]
        status = "VERIFIED_EXTERNAL_CORPUS"
        if args.batch_index is not None or args.batch_size is not None:
            bsize = max(1, args.batch_size or 500)
            bidx = max(0, args.batch_index or 0)
            start = bidx * bsize
            targets = files[start : start + bsize]
        else:
            step = max(1, len(files) // max(1, args.sample))
            targets = files[::step][: args.sample]
        batch_total = len(targets)
        for r in targets:
            target = corpus_root / r["relative_path"]
            if not target.is_file():
                missing += 1
                failed += 1
                continue
            h = hashlib.sha256()
            with open(target, "rb") as fp:
                while buf := fp.read(65536):
                    h.update(buf)
            if h.hexdigest() != r["sha256"]:
                failed += 1
                continue
            verified += 1
        result_state = "PASS" if failed == 0 and batch_total > 0 else "FAIL"
    else:
        print(
            f"NOT_RUN_EXTERNAL_CORPUS: corpus directory missing at {args.corpus_root}",
            file=sys.stderr,
        )
        if args.require_corpus:
            print(
                json.dumps(
                    {
                        "ok": False,
                        "result_state": "NOT_RUN_EXTERNAL_CORPUS",
                        "external_corpus_status": status,
                        "entries": len(files),
                        "sha256_spot_checked": 0,
                    }
                )
            )
            return 2

    ok = (failed == 0) and (rev_match is not False)
    if rev_match is False:
        result_state = "INVALID_FIXTURE"
    print(
        json.dumps(
            {
                "ok": ok,
                "result_state": result_state,
                "external_corpus_status": status,
                "corpus_revision": corpus_rev,
                "corpus_revision_match": rev_match,
                "unique_sha256_count": len(by_sha),
                "entries": len(files),
                "batch_targets": batch_total,
                "sha256_spot_checked": verified,
                "missing": missing,
                "failed": failed,
            }
        )
    )
    return 0 if ok else 2


def cmd_sample(args: argparse.Namespace) -> int:
    """
    Deterministic stratified sampling across manufacturer, format, size category,
    pairing status, metadata provenance, duplicates, and anomalous files (Stage 2).
    """
    manifest_path = Path(args.manifest).resolve()
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    files = data["files"]

    def pick_stratified(max_per_stratum: int) -> list[dict[str, Any]]:
        strata: dict[tuple[str, str, str, bool], list[dict[str, Any]]] = collections.defaultdict(list)
        selected: dict[str, dict[str, Any]] = {}

        # Always include all extension-mismatched ROM/HEX files (up to limit), all unusual sizes, duplicate exemplars
        for r in files:
            key = (
                r["manufacturer"],
                r["detected_format"],
                r["size_category"],
                bool(r["paired_definition_ids"] or r["paired_rom_ids"]),
            )
            strata[key].append(r)

        for key in sorted(strata.keys()):
            bucket = sorted(strata[key], key=lambda x: x["corpus_id"])
            for item in bucket[:max_per_stratum]:
                selected[item["corpus_id"]] = item

        # Ensure every paired XDF has its paired ROM included and vice versa
        by_id = {r["corpus_id"]: r for r in files}
        for cid in list(selected.keys()):
            item = selected[cid]
            for pid in item.get("paired_definition_ids", [])[:2]:
                if pid in by_id:
                    selected[pid] = by_id[pid]
            for rid in item.get("paired_rom_ids", [])[:2]:
                if rid in by_id:
                    selected[rid] = by_id[rid]

        return [selected[k] for k in sorted(selected.keys())]

    fast_items = pick_stratified(1)
    # Trim fast profile to a curated representative core covering every size tier, format, and manufacturer
    fast_buckets: dict[tuple[str, str], dict[str, Any]] = {}
    for r in fast_items:
        k = (r["size_category"], r["detected_format"])
        if k not in fast_buckets:
            fast_buckets[k] = r
    # Add one per manufacturer ROM + paired XDFs (cap ~180 items)
    for r in fast_items:
        if r["asset_role"] == "ROM_BINARY":
            fast_buckets[("MFR_ROM", r["manufacturer"])] = r
            if r["paired_definition_ids"]:
                fast_buckets[("MFR_PAIRED", r["manufacturer"])] = r
        elif r["extension_mismatch"]:
            fast_buckets[("MISMATCH", r["extension"])] = r

    by_id = {r["corpus_id"]: r for r in files}
    for cid in list({v["corpus_id"] for v in fast_buckets.values()}):
        item = by_id[cid]
        for pid in item.get("paired_definition_ids", [])[:1]:
            if pid in by_id:
                fast_buckets[("PAIR_DEF", pid)] = by_id[pid]
        for rid in item.get("paired_rom_ids", [])[:1]:
            if rid in by_id:
                fast_buckets[("PAIR_ROM", rid)] = by_id[rid]

    fast_list = sorted({v["corpus_id"]: v for v in fast_buckets.values()}.values(), key=lambda x: x["corpus_id"])
    deep_list = pick_stratified(2)

    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    fast_path = out_dir / "sample_fast.json"
    deep_path = out_dir / "sample_deep.json"

    for p, items, name in [
        (fast_path, fast_list, "Profile A/Fast Representative Stratified Corpus"),
        (deep_path, deep_list, "Profile B/Deep Stratified ECU Master Database Sample"),
    ]:
        payload = {
            "profile_name": name,
            "corpus_revision": data.get("corpus_revision"),
            "count": len(items),
            "counts_by_format": dict(collections.Counter(i["detected_format"] for i in items).most_common()),
            "counts_by_size_category": dict(collections.Counter(i["size_category"] for i in items).most_common()),
            "items": items,
        }
        p.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    print(json.dumps({"fast_sample_count": len(fast_list), "deep_sample_count": len(deep_list)}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="kiviTuner ECU Master Database Read-Only Corpus Tooling")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_inv = sub.add_parser("inventory", help="Scan corpus and emit manifest.json")
    p_inv.add_argument("--corpus-root", default=os.environ.get("ECU_MASTER_DB", ""))
    p_inv.add_argument("--manifest", default=str(DEFAULT_MANIFEST_PATH))

    p_val = sub.add_parser("validate-manifest", help="Validate manifest schema and spot-check SHA-256")
    p_val.add_argument("--manifest", default=str(DEFAULT_MANIFEST_PATH))
    p_val.add_argument("--corpus-root", default=os.environ.get("ECU_MASTER_DB", ""))
    p_val.add_argument("--sample", type=int, default=50)
    p_val.add_argument("--batch-index", type=int, default=None)
    p_val.add_argument("--batch-size", type=int, default=None)
    p_val.add_argument("--require-corpus", action="store_true")

    p_smp = sub.add_parser("sample", help="Generate deterministic stratified samples")
    p_smp.add_argument("--manifest", default=str(DEFAULT_MANIFEST_PATH))
    p_smp.add_argument("--out-dir", default=str(DEFAULT_SAMPLES_DIR))

    args = parser.parse_args()
    if args.cmd == "inventory":
        return cmd_inventory(args)
    if args.cmd == "validate-manifest":
        return cmd_validate_manifest(args)
    if args.cmd == "sample":
        return cmd_sample(args)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
