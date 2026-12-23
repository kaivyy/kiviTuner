# Kualifikasi Phase 6B-0C: Audit UI Penuh, Fidelitas Visual & Desain Native

- **Tanggal:** 2026-12-23
- **Branch `kiviTuner`:** `migration/lutara`
- **Pin Lutara:** `lutara = "=0.1.0-dev.6"` (`crates.io`, `default-features = false`, `features = ["desktop-cpu", "visualization"]`)
- **Branch generik Lutara (terisolasi, tidak di-merge/publish):** `feat/phase6b0c-ui-ergonomics` (`ae32c27`)
- **Cakupan keamanan:** Read-only murni (`#![forbid(unsafe_code)]`, `HexView::editable(false)`, nol penulisan ROM, nol I/O ECU/serial/J2534/CAN/flash)
- **Status gerbang:** **LULUS KUALIFIKASI TEKNIS LINUX CPU; MENUNGGU PERSETUJUAN VISUAL OWNER sebelum Phase 6B-1**

## 1. Ringkasan Eksekusi

Phase 6B-0C mengaudit seluruh permukaan antarmuka React/Tauri `v0.1.16` (`main` @ `f255118`), mengekstraksi geometri dan token warna aktual melalui Chromium (`react-geometry.json`), lalu membangun ulang struktur UI aplikasi lengkap di dalam `pilot-lutara/` menggunakan kontrak publik `lutara 0.1.0-dev.6`.

Pekerjaan mencakup:
- Inventaris forensik lengkap seluruh `92` berkas `.tsx`, `8` store, `12` tool window (`window_manager.rs`), `9` menu macOS (`native_menu.rs`), dan `7` menu desktop (`menuModel.ts`) di [UI_AUDIT_INVENTORY.md](UI_AUDIT_INVENTORY.md).
- Spesifikasi geometri hidup di [VISUAL_SPEC.md](VISUAL_SPEC.md) (`1440x900`, `1280x800`, `640x480`, `1920x1080`).
- `37` ikon vektor SVG stroke yang di-cache via `OnceLock` (dipangkas ke `15` fungsi aktif di `src/icons.rs` untuk zero dead-code warnings) dan logo `16x16` (`assets/kivi-mark-16.rgba`, `1024 B`).
- Sistem desain Carbon Dark dan Lab Light dengan **semua pasangan kontras utama lulus WCAG AA >= 4.5:1** (diuji otomatis di `src/tests.rs`).
- Cakupan workspace penuh: Menubar (`32px`), ROM strip (`38px`), Tab bar (`40px`, inline close/pin/split + `Ctrl+K`), Activity Rail (`44px`) / Mobile Bottom Nav (`46px` di `<768px`), Map Explorer (`264px`, `Simple`/`Adv`, search, filter, badge `2D/1D/1x1/BIT`), Viewbar (`40px`, `2D Table`, `Split 3D`, `Split Wave`, `Waveform`, `Full 3D`, `Memory Map`), Split Pane, Right Dock eksklusif (`Inspector` dan `Map Scanner`), dan Status Bar (`26px`).
- Seluruh **14 modal melayang** dengan layer `Stack` + scrim: Command Palette, Engineering Toolkit (`10` tab kalkulator pure Rust), BIN Diff & Change Ledger, Reverse Engineering Workbench (`6` tab), Live Telemetry Replay (arc gauge Canvas + 6 kartu metrik + grafik), ECU Flash & Diagnostics (terkunci read-only, semua tombol berbahaya `disabled`), Map Properties, Multi-ROM Compare, Shortcuts, How To Use (`EN/ID`), About, Smart Open, Export Checksum Guard, dan Session Safety Scope.
- Penyempurnaan generik di cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`): `HexStyle::font_family`, `GridStyle::font_family`, `Overlay::hide_chevron`, dan `Overlay::min_width` + `2` unit test baru (`110/110` test `lutara-ui` lulus).

## 2. Validasi Visual & Perbaikan Poles (Step B2)

`32` render PNG lossless dibuat via `--dump-review` (`lutara-review-png/`) dan dibandingkan berdampingan dengan `21` referensi Chromium React `v0.1.16` (`react-refs/`). Inspeksi visual menemukan dan memperbaiki `11` cacat:
1. Kontras teks tab aktif dan peta terpilih di tema Light maupun Dark (`ButtonVariant::Ghost` + `foreground` eksplisit).
2. Overlap footer `cursor_info` dengan Data Inspector pada Hex View (digabung ke satu footer 2 baris bersih).
3. Pemotongan sudut tabel `kPa \ RPM` (dilebarkan ke `78px`, label `kPa/RPM`).
4. Pemotongan vertikal peta terbawah (`Torque Envelope Cap`) di Explorer `1280x800` (dirapikan sehingga ke-7 peta tampil utuh).
5. Teks kosong Explorer terpotong di lebar `264px` (diringkas).
6. Badge `Cranking Fuel Curve` (`1x12`) diperbaiki dari `2D` menjadi `1D`.
7. Skala dan posisi kamera proyeksi 3D isometrik diperbesar (`0.44 -> 0.58`) agar mengisi `Split 3D` dan `Full 3D` secara proporsional.
8. Pemotongan baris bawah di Command Palette (dibatasi `8` baris agar muat di `440px`).
9. Label kapital ditambahkan di 4 kartu ringkasan BIN Diff.
10. Label `5,420 RPM` di modal Telemetry dipusatkan di bawah arc gauge.
11. Logo `32x32` di layar Empty Workspace dipusatkan dan status bar/menubar menyembunyikan CRC/deltas palsu saat ROM belum dimuat.

## 3. Paket Review Visual

- Arsip: `/root/kiviTuner/kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (untracked, tidak di-commit ke Git)
- Ukuran: `11,104,484 B` (`10.59 MiB`)
- SHA-256: `2b506496600e69ec2931b0857190ddee429c61c4cf24843ee10aa568fe441130`
- Verifikasi manifest internal: `SHA256SUMS_VERIFIED=60 files`
  - `4` contact sheet resolusi tinggi (`sheet-01` s/d `sheet-04`, sudah diinspeksi visual)
  - `32` PNG full-res Lutara (`1280x800`, `1440x900`, `1920x1080`, `640x480`, `1.25x`, `1.5x`, `2.0x`)
  - `21` PNG referensi Chromium React `v0.1.16`
  - `UI_AUDIT_INVENTORY.md`, `VISUAL_SPEC.md`, `INDEX.md`, `SHA256SUMS`

## 4. Hasil Pengujian & Tolok Ukur Performa

### Gerbang Verifikasi
- `RUSTUP_HOME=/root/.rustup CARGO_HOME=/root/.cargo KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: **PASS**
  - `6` paket `lutara*` terverifikasi dari `crates.io` pada versi `0.1.0-dev.6`
  - `15/15` test `pilot-lutara` **PASS** (`RUSTFLAGS="-D warnings"`, `0` warning)
  - `clippy --all-targets -- -D warnings`: **0** warning
  - `54/54` test domain non-regresi **PASS** (`12` `kivi-checksum`, `18` `kivi-core`, `20` `kivi-defs`, `4` `kivi-telemetry`)
- Protected files (`Cargo.lock`, `Cargo.toml`, `.gitignore`, `src/`, `src-tauri/`, `pilot-lutara/Cargo.toml`, `pilot-lutara/Cargo.lock`): **0 diff**
- Cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`): `cargo fmt --check` **PASS**, `110/110` test `lutara-ui --lib` **PASS** (`0.34s`).

### Perbandingan Release (Median 3 Run vs Baseline 6B-0B)

| Metrik | Sebelum (6B-0B) | Sesudah (6B-0C) | Delta |
| --- | ---: | ---: | ---: |
| Binary release stripped | `6,899,920 B` (`6.58 MiB`) | `7,286,344 B` (`6.95 MiB`) | `+5.6%` |
| Binary release unstripped | N/A | `10,011,344 B` (`9.55 MiB`) | - |
| `pilot_first_frame_us` | `9,010 us` | `14,187 us` | `+5.18 ms` (4 font face) |
| `VmRSS` (median) | `13,392 KiB` (`13.08 MiB`) | `15,328 KiB` (`14.97 MiB`) | `+1.89 MiB` |
| `VmHWM` (median) | `13,392 KiB` (`13.08 MiB`) | `16,252 KiB` (`15.87 MiB`) | `+2.80 MiB` |
| `PSS` (median) | `11,290 KiB` (`11.03 MiB`) | `13,303 KiB` (`12.99 MiB`) | `+1.96 MiB` |
| `inc_tab_us` (median, Full) | `2,025 us` | `6,120 us` | `+4.10 ms` |
| `glyph_cache` | `417` / `19,326 B` / `evictions=1` | `143` / `5,955 B` / `evictions=8` | bounded |

Data mentah `bench-after-{1,2,3}.txt`:
- Run 1: `first=14187`, `rss=15324`, `hwm=16200`, `pss=13303`, `inc_tab=5874`
- Run 2: `first=13989`, `rss=15328`, `hwm=16252`, `pss=13220`, `inc_tab=6145`
- Run 3: `first=14279`, `rss=15504`, `hwm=16408`, `pss=13349`, `inc_tab=6120`

### Live Xvfb Native Window Smoke (`--trace`)
- **`1.0x` (`1280x800`):** `redraws=1 submissions=1 presentation_requests=1 render_us=3322 convert_us=3316 present_us=6`, `0` idle redraws, shutdown bersih.
- **`1.25x` (`1600x1000`):** `redraws=1 submissions=1 presentation_requests=1 render_us=5289 convert_us=5128 present_us=6`, `0` idle redraws, shutdown bersih.

## 5. Penyebab Probe Tauri/Xvfb Hitam & Batasan Yang Tersisa

- Probe desktop Tauri sebelumnya menghasilkan piksel hitam karena `tauri.conf.json` (`decorations: false, transparent: true`) + `globals.css` (`background-color: transparent !important`) pada Xvfb tanpa compositor.
- **Gerbang yang masih terbuka sebelum Phase 6B-1:**
  1. Persetujuan visual eksplisit dari owner atas [kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip](../kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip).
  2. Pengujian desktop Tauri/native pada lingkungan compositor fisik (Windows/macOS/Wayland) serta perbandingan RAM runtime Tauri vs Lutara.
  3. Integrasi perubahan cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`) menunggu rilis Lutara berikutnya.
  4. Alur tulis ROM, file dialog nyata, undo/redo, docking/pop-out multi-window, dan hardware ECU tetap ditunda ke Phase 6B-1 s/d 6B-4.
