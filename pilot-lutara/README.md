# kiviTuner — Lutara Phase 6A/6B Read-Only Pilot (`pilot-lutara`)

Isolated downstream UI integration pilot on branch `migration/lutara` using the **Lutara** Rust GUI framework (`kaivyy/lutara`, pinned to `dev` revision `881985c17ed54fa7644c7778757ebb84b1d6be08` with minimal `features = ["desktop-cpu", "visualization"]`).

- **Zero mutation of production `kiviTuner`:** Root `Cargo.toml` excludes `pilot-lutara`; root `Cargo.lock` stays completely untouched (`pilot-lutara/Cargo.lock` independently pins `245` packages).
- **Direct Rust domain integration:** Reads real `kivi-core` (`MemoryMap`, `RomImage`, `LiveEmulator`, `sha256_bytes`), `kivi-defs` (`MapDef`, `MapDimensions`, `MapDataType`, `evaluate_scaling`), `kivi-checksum` (`crc32`), and `kivi-telemetry` structures directly without JSON/Tauri IPC.
- **Safety boundary:** Strictly read-only (`HexView` `editable = false`, deterministic `64 KiB` / `1 MiB` synthetic ROM fixtures, zero J2534/serial/flashing/ECU hardware I/O).

See [MIGRATION.md](MIGRATION.md) for the complete architecture, 3-trial benchmark medians, binary footprints, live Xvfb trace, and honest non-equivalence comparison against the Tauri/React assets.

## Commands

Run the full isolated qualification script (checks upstream pin, `54` domain unit tests, `11` pilot tests, `--headless-bench`, and root lockfile immutability):

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-rev 881985c17ed54fa7644c7778757ebb84b1d6be08
```

Run zero-warning pilot tests or release benchmark manually:

```sh
CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target RUSTFLAGS="-D warnings" \
  cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --headless-bench
```

Run the live native X11 CPU desktop window under `xvfb-run` with trace telemetry:

```sh
CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target \
  xvfb-run -a -s "-screen 0 1280x800x24" \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --trace
```

## Latest Measured Summary (`881985c17ed54fa7644c7778757ebb84b1d6be08`)

- **Tests (`RUSTFLAGS="-D warnings"`):** `11/11` `pilot-lutara` tests PASS (`0` warnings); `54/54` existing domain tests (`18` `kivi-core`, `20` `kivi-defs`, `12` `kivi-checksum`, `4` `kivi-telemetry`) PASS.
- **Release executable (`kivituner-lutara-pilot`):** `9,328,472 B` (`8.90 MiB`) raw / **`6,679,792 B` (`6.37 MiB`) stripped**.
- **3-run `--headless-bench` median (`1200x760`, CPU):** `VmRSS = 12,812 KiB`, `VmHWM = 12,812 KiB`, `Pss = 10,691 KiB`.
- **Xvfb trace (`kivituner-lutara-pilot --trace`):** Renders `1200x760` `cpu_presenter` frames (`render_us=3493` initial, `2061` interactive `Tab` redraw) and exits `0` on `Escape` with `resources released window_state=true`.
