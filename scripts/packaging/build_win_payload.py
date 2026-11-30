#!/usr/bin/env python3
"""Packages Windows kiviTuner application binaries into a verified KIVIPKG1 archive."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import struct
import zlib

KIVIPKG_MAGIC = b"KIVIPKG1"


def build_kivipkg(
    version: str,
    arch: str,
    file_pairs: list[tuple[str, pathlib.Path]],
    out_path: pathlib.Path,
) -> dict:
    entries = []
    blob_parts: list[bytes] = []
    offset = 0
    total_uncompressed = 0

    for rel_path, src_path in file_pairs:
        norm_rel = rel_path.replace("\\", "/").lstrip("/")
        if not norm_rel or ".." in norm_rel.split("/"):
            raise ValueError(f"Unsafe archive relative path: {rel_path}")
        raw = src_path.read_bytes()
        sha256_hex = hashlib.sha256(raw).hexdigest()
        compressed = zlib.compress(raw, level=9)
        uncompressed_len = len(raw)
        compressed_len = len(compressed)

        entries.append(
            {
                "rel_path": norm_rel,
                "uncompressed_len": uncompressed_len,
                "compressed_len": compressed_len,
                "sha256_hex": sha256_hex,
                "offset": offset,
            }
        )
        blob_parts.append(compressed)
        offset += compressed_len
        total_uncompressed += uncompressed_len

    manifest = {
        "version": version,
        "arch": arch,
        "total_uncompressed_bytes": total_uncompressed,
        "entries": entries,
    }
    manifest_bytes = json.dumps(manifest, separators=(",", ":")).encode("utf-8")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("wb") as f:
        f.write(KIVIPKG_MAGIC)
        f.write(struct.pack("<I", len(manifest_bytes)))
        f.write(manifest_bytes)
        for part in blob_parts:
            f.write(part)
    return manifest


def parse_args() -> argparse.Namespace:
    ap = argparse.ArgumentParser(description="Build kiviTuner Windows KIVIPKG1 payload")
    ap.add_argument("--version", required=True)
    ap.add_argument("--arch", required=True, choices=["x64", "x86"])
    ap.add_argument("--exe", required=True, type=pathlib.Path)
    ap.add_argument("--bridge", type=pathlib.Path, default=None)
    ap.add_argument("--license", type=pathlib.Path, default=None)
    ap.add_argument("--out", required=True, type=pathlib.Path)
    return ap.parse_args()


def main() -> int:
    args = parse_args()
    if not args.exe.is_file():
        raise FileNotFoundError(f"Main executable not found: {args.exe}")

    pairs: list[tuple[str, pathlib.Path]] = [("kiviTuner.exe", args.exe)]
    if args.bridge is not None and args.bridge.is_file():
        pairs.append(("binaries/kivi-j2534-bridge-x86.exe", args.bridge))
    if args.license is not None and args.license.is_file():
        pairs.append(("LICENSE", args.license))

    manifest = build_kivipkg(args.version, args.arch, pairs, args.out)
    print(
        f"Built {args.out} (v{args.version} {args.arch}, "
        f"{len(manifest['entries'])} files, {manifest['total_uncompressed_bytes']} raw bytes -> {args.out.stat().st_size} compressed bytes)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
