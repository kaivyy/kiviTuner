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
- Inventaris forensik lengkap seluruh `92` berkas `.tsx`, `8` store, `12` tool window (`window_manager.rs`), `9` menu macOS (`native_menu.rs`), dan `7` menu desktop (`menuModel.ts`) di [UI_AUDIT_INVENTORY.md](../UI_AUDIT_INVENTORY.md).
- Spesifikasi geometri hidup di [VISUAL_SPEC.md](../VISUAL_SPEC.md) (`1440x900`, `1280x800`, `640x480`, `1920x1080`).
- `37` ikon vektor SVG stroke yang di-cache via `OnceLock` (dipangkas ke `15` fungsi aktif di `src/icons.rs` untuk zero dead-code warnings) dan logo `16x16` (`assets/kivi-mark-16.rgba`, `1024 B`).
- Sistem desain Carbon Dark dan Lab Light dengan **semua pasangan kontras utama lulus WCAG AA >= 4.5:1** (diuji otomatis di `src/tests.rs`).
- Cakupan workspace penuh: Menubar (`32px`), ROM strip (`38px`), Tab bar (`40px`, inline close/pin/split + `Ctrl+K`), Activity Rail (`44px`) / Mobile Bottom Nav (`46px` di `<768px`), Map Explorer (`264px`, `Simple`/`Adv`, search, filter, badge `2D/1D/1x1/BIT`), Viewbar (`40px`, `2D Table`, `Split 3D`, `Split Wave`, `Waveform`, `Full 3D`, `Memory Map`), Split Pane, Right Dock eksklusif (`Inspector` dan `Map Scanner`), dan Status Bar (`26px`).
- Seluruh **15 modal melayang** dengan layer `Stack` + scrim (diperbarui penuh mengikuti review owner atas fidelitas jendela sekunder): Command Palette, Engineering Toolkit (`12` tab kalkulator pure Rust + grid input 3 kolom + hasil hitung real-time), Binary ROM Difference Analyzer (`4` kartu KPI, filter hitungan, pencarian, pratinjau sektor diferensial), Calibration Workbench (`6` tab: `Auto-Scan` dengan 5 checkbox + kandidat, `A2L / DAMOS / XDF`, `Similar & Migration`, `Auto Checksums`, `Edit & Scaling` dengan Conversion Solver, `ECU Tools`), Live Telemetry `SupercarCluster` (kokpit lebar 3 kolom, 16 shift LED miring, bezel tapal kuda terbuka, flank arc TPS/MAP, tachometer `36` segmen mode `ARC` & `24` segmen mode `TRACK`, 6 annunciator diagnostik, oscilloscope buffer `100` frame, toolbar datalogger read-only, skenario `Dyno`/`Street`/`Idle`/`Fault`), ECU Read & Flash (kartu kabel/J2534, matriks keamanan + ikon gembok, mode `Read & Flash ROM | Diagnostics (ELM327 / OBD)`, semua aksi tulis/kirim `disabled`), Reference Super-Catalogue (`5` tab + input JEDEC), Map Properties (form 2 kolom lengkap), Multi-ROM Compare (matriks delta berdampingan), Keyboard Shortcuts Cheatsheet (pencarian + `7` tab kategori dengan jumlah + grid kartu 2 kolom), How To Use (`EN/ID`, `8` bab + `Glossary` + diagram potongan workspace), About kiviTuner (kartu info 7 baris + 2 tile kapabilitas + diagnostik), Smart Open, Export Checksum Guard, dan Session Safety Scope.
- Penyempurnaan generik di cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`): `HexStyle::font_family`, `GridStyle::font_family`, `Overlay::hide_chevron`, dan `Overlay::min_width` + `2` unit test baru (`110/110` test `lutara-ui` lulus).

## 2. Validasi Visual & Perbaikan Poles (Step B2 + Follow-Up Jendela Sekunder)

`40` render PNG lossless dibuat via `--dump-review` (`lutara-review-png/`) dan dibandingkan berdampingan dengan `34` referensi Chromium React `v0.1.16` (`react-refs/`), termasuk sheet paritas berdampingan baru `sheet-06-secondary-windows-parity.png`. Inspeksi visual memperbaiki `11` cacat workspace awal ditambah poles menyeluruh pada seluruh jendela sekunder:
1. Kontras teks tab aktif dan peta terpilih di tema Light maupun Dark (`ButtonVariant::Ghost` + `foreground` eksplisit).
2. Overlap footer `cursor_info` dengan Data Inspector pada Hex View (digabung ke satu footer 2 baris bersih).
3. Pemotongan sudut tabel `kPa \ RPM` (dilebarkan ke `78px`, label `kPa/RPM`).
4. Pemotongan vertikal peta terbawah (`Torque Envelope Cap`) di Explorer `1280x800` (dirapikan sehingga ke-7 peta tampil utuh).
5. Teks kosong Explorer terpotong di lebar `264px` (diringkas).
6. Badge `Cranking Fuel Curve` (`1x12`) diperbaiki dari `2D` menjadi `1D`.
7. Skala dan posisi kamera proyeksi 3D isometrik diperbesar (`0.44 -> 0.58`) agar mengisi `Split 3D` dan `Full 3D` secara proporsional.
8. Pemotongan baris bawah di Command Palette dan penambahan subtabel kategori + shortcut chip ala React.
9. Label kapital dan statistik `MAX DELTA` / `MEAN DELTA` lengkap di 4 kartu ringkasan BIN Diff.
10. Rekonstruksi penuh `Live Telemetry` dari tampilan kartu bertumpuk menjadi kokpit 3 kolom `SupercarCluster` (`ARC` & `TRACK` + skenario `Fault`).
11. Logo `32x32` di layar Empty Workspace dipusatkan dan status bar/menubar menyembunyikan CRC/deltas palsu saat ROM belum dimuat.
12. Perbaikan parameter `bordered_card(..., padding, radius)` dari `(0, 0)` menjadi `(10, 6)` / `(8, 6)` sehingga seluruh kartu modal memiliki sudut membulat dan padding simetris.
13. Penyesuaian lebar modal (`Telemetry` `1040x720`, `Shortcuts` `920`, `HowToUse` `980`, `About` `520`, `Catalogue` `900`), ikon gembok di Safety Matrix Flash, dan mini ilustrasi heatmap + kurva pada diagram `How To Use`.

## 3. Paket Review Visual

- Arsip: `/root/kiviTuner/kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (untracked, tidak di-commit ke Git)
- Ukuran: `15,318,815 B` (`14.61 MiB`)
- SHA-256: `5c0611b79aad1ca9ccfa5fced959ebc330ecd017b32c7a21a72c0b29c8734e3c`
- Verifikasi manifest internal: `SHA256SUMS_VERIFIED=80 files` (`81` total file di ZIP termasuk `SHA256SUMS`)
  - `6` contact sheet resolusi tinggi (`sheet-01` s/d `sheet-06`, sudah diinspeksi visual)
  - `40` PNG full-res Lutara (`1280x800`, `1440x900`, `1920x1080`, `640x480`, `1.25x`, `1.5x`, `2.0x`) + tangkapan workspace sebelumnya
  - `34` PNG referensi Chromium React `v0.1.16`
  - `README-REVIEW.txt`, `SHA256SUMS`

## 4. Hasil Pengujian & Tolok Ukur Performa

### Gerbang Verifikasi
- `RUSTUP_HOME=/root/.rustup CARGO_HOME=/root/.cargo KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: **PASS**
  - `6` paket `lutara*` terverifikasi dari `crates.io` pada versi `0.1.0-dev.6`
  - `16/16` test `pilot-lutara` **PASS** (`0` warning, mencakup 15 modal, guard `Flash`/`Diagnostics`, interaksi `Telemetry`, `Toolkit` 12 tab, `Workbench` 6 tab, dan `Shortcuts`)
  - `clippy --all-targets -- -D warnings`: **0** warning
  - `54/54` test domain non-regresi **PASS** (`12` `kivi-checksum`, `18` `kivi-core`, `20` `kivi-defs`, `4` `kivi-telemetry`)
- Protected files (`Cargo.lock`, `Cargo.toml`, `.gitignore`, `src/`, `src-tauri/`, `pilot-lutara/Cargo.toml`, `pilot-lutara/Cargo.lock`): **0 diff**
- Cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`): `cargo fmt --check` **PASS**, `110/110` test `lutara-ui --lib` **PASS** (`0.34s`).

### Perbandingan Release (Median 3 Run vs Baseline 6B-0B)

| Metrik | Sebelum (6B-0B) | 6B-0C Awal (`e61b92e`) | 6B-0C Follow-Up | Delta vs 6B-0B |
| --- | ---: | ---: | ---: | ---: |
| Binary release stripped | `6,899,920 B` (`6.58 MiB`) | `7,286,344 B` (`6.95 MiB`) | `7,517,368 B` (`7.17 MiB`) | `+8.9%` |
| Binary release unstripped | N/A | `10,011,344 B` (`9.55 MiB`) | `10,253,808 B` (`9.78 MiB`) | - |
| `pilot_first_frame_us` | `9,010 us` | `14,187 us` | `14,063 us` | `+5.05 ms` (4 font face) |
| `VmRSS` (median) | `13,392 KiB` (`13.08 MiB`) | `15,328 KiB` (`14.97 MiB`) | `15,344 KiB` (`14.98 MiB`) | `+1.91 MiB` |
| `VmHWM` (median) | `13,392 KiB` (`13.08 MiB`) | `16,252 KiB` (`15.87 MiB`) | `16,484 KiB` (`16.10 MiB`) | `+3.02 MiB` |
| `PSS` (median) | `11,290 KiB` (`11.03 MiB`) | `13,303 KiB` (`12.99 MiB`) | `13,285 KiB` (`12.97 MiB`) | `+1.95 MiB` |
| `inc_tab_us` (median, Full) | `2,025 us` | `6,120 us` | `5,790 us` | `+3.77 ms` |
| `glyph_cache` | `417` / `19,326 B` / `evictions=1` | `143` / `5,955 B` / `evictions=8` | `143` / `5,955 B` / `evictions=8` | bounded |

Data mentah `bench-after-{1,2,3}.txt`:
- Run 1: `first=14034`, `rss=15344`, `hwm=16484`, `pss=13285`, `inc_tab=5790`
- Run 2: `first=14106`, `rss=15428`, `hwm=16616`, `pss=13287`, `inc_tab=5821`
- Run 3: `first=14063`, `rss=15208`, `hwm=16008`, `pss=13215`, `inc_tab=5782`

### Live Xvfb Native Window Smoke (`--trace`)
- **`1.0x` (`1280x800`):** `redraws=1 submissions=1 presentation_requests=1 render_us=3125 convert_us=3289 present_us=7`, `0` idle redraws, shutdown bersih.
- **`1.25x` (`1600x1000`):** `redraws=1 submissions=1 presentation_requests=1 render_us=5240 convert_us=5116 present_us=6`, `0` idle redraws, shutdown bersih.

## 5. Penyebab Probe Tauri/Xvfb Hitam & Batasan Yang Tersisa

- Probe desktop Tauri sebelumnya menghasilkan piksel hitam karena `tauri.conf.json` (`decorations: false, transparent: true`) + `globals.css` (`background-color: transparent !important`) pada Xvfb tanpa compositor.
- **Gerbang yang masih terbuka sebelum Phase 6B-1:**
  1. Persetujuan visual eksplisit dari owner atas [kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip](../../../kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip).
  2. Pengujian desktop Tauri/native pada lingkungan compositor fisik (Windows/macOS/Wayland) serta perbandingan RAM runtime Tauri vs Lutara.
  3. Integrasi perubahan cabang terisolasi `lutara` `feat/phase6b0c-ui-ergonomics` (`ae32c27`) menunggu rilis Lutara berikutnya.
  4. Alur tulis ROM, file dialog nyata, undo/redo, docking/pop-out multi-window, dan hardware ECU tetap ditunda ke Phase 6B-1 s/d 6B-4.

## 6. Tindak Lanjut Modularisasi, Dokumentasi, Scrim Menubar, Map Explorer & Gaya Borderless Tauri

- **Organisasi docs `pilot-lutara/`:** Seluruh `11` berkas `.md` lepas dipindahkan dari root ke `pilot-lutara/docs/` (`5` berkas arsitektur/spesifikasi) dan `pilot-lutara/docs/reports/` (`6` laporan), menyisakan hanya `README.md` di root (`0` tautan relatif rusak).
- **Modularisasi kode:**
  - `/root/lutara` `dev` (`cc90346`): seluruh `12` berkas `.rs` di atas `1.500` baris dipecah menjadi submodul bersih (`0` berkas `> 1.500` baris, terbesar `platform.rs` `1.375` baris).
  - `pilot-lutara/src/`: dipecah menjadi `37` berkas `.rs` yang seluruhnya `< 1.000` baris (terbesar `fixture.rs` `967` baris); `badge_chip` dipindah ke `theme.rs` dan helper modal dideduplikasi di `modals/chrome.rs`.
  - Catatan transparan: `17` berkas backend Tauri lama di `/root/kiviTuner/crates/` masih `> 1.500` baris (`11` tabel data kendaraan statis di `kivi-flashing/src/vehicle_catalogue/`, `3` di `kivi-scanner`, `1` di `kivi-checksum`, `2` di `kivi-defs`) dan sengaja tidak diubah karena di luar cakupan pilot UI.
- **Perbaikan bug garis bayangan hitam menubar:** `Button` scrim yang kolaps di `y=0..28` diganti `Custom::new("scrim", ...)` layar penuh di `shell/mod.rs`. Lapisan gelap hanya digambar saat modal terbuka; menu flyout memakai penangkap klik transparan sehingga menubar bersih. Tes regresi memeriksa kesamaan piksel `y=14` dan klik tutup di `(700, 16)` serta `(640, 400)`.
- **Redesign Map Explorer & gaya borderless Tauri:** `shell/explorer.rs` disesuaikan dengan `MapTreeSidebar.tsx` (header + count + `+` read-only, search, `Filters`/`Simple`/`Adv` + tombol expand/collapse all aktif, pil dimensi disembunyikan di mode `Simple`, banner `Verified (7/7)`, pohon rata kiri dengan ikon folder cyan/amber, titik hijau, ikon gembok amber, ukuran `RxC` rata kanan tanpa kotak `[2D]`/`[BIT]`). Strip chrome, tab tidak aktif, ikon rail tidak aktif, menu flyout (`elevation: 14`, `TextAlign::Start`, `Button::shortcut(...)`), modal (`elevation: 16`), pil status/menubar, dan toolbar `TOOLS` dibuat tanpa border 4 sisi.
- **Hasil verifikasi terbaru (median 3 run release):**
  - `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: PASS (`16/16` pilot, `54/54` domain, `0` peringatan Clippy/rustfmt).
  - Ukuran biner stripped: `7.531.472 B`.
  - First frame: `14.498 us`; `inc_tab_us`: `6.224 us`; `VmRSS`: `15.664 KiB`; `VmHWM`: `16.688 KiB`; `Pss`: `13.566 KiB`.
  - Xvfb `--trace`: `1.0x` (`1280x800`) `render_us=3019`, `convert_us=3278`, `present_us=6`, `0` idle redraw; `1.25x` (`1600x1000`) `render_us=5088`, `convert_us=5175`, `present_us=6`, `0` idle redraw.
  - Paket ulasan terbaru: `kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (`14.298.541 B`, SHA-256 `d07d52149c853295af4c5c1781f947b5f20fea12237322ecba2fd0c5bedfc7f6`, `81` berkas, `unzip -t` OK).

## 7. Penyelarasan Font Google Sans & JetBrains Mono (OFL-1.1)

- **Aset ter-bundle (`pilot-lutara/assets/fonts/`):** `GoogleSans-Regular.ttf` (`68.640 B`), `GoogleSans-Bold.ttf` (`68.688 B`), `JetBrainsMono-Regular.ttf` (`106.676 B`), `JetBrainsMono-Bold.ttf` (`109.396 B`), dan [OFL-NOTICES.txt](../../assets/fonts/OFL-NOTICES.txt). Total ~`353 KiB`, tertanam lewat `include_bytes!` tanpa ketergantungan `/usr/share/fonts/...` di Linux (override runtime `KIVITUNER_PILOT_FONT` tetap tersedia).
- **Integrasi & tes:** `FONT_SANS = "Google Sans"` dan `FONT_MONO = "JetBrains Mono"` di `src/theme.rs`; tes `bundled_google_sans_and_jetbrains_mono_load_with_distinct_bold_weights` memastikan kedua famili dimuat dan bobot Regular vs Bold menghasilkan hash piksel berbeda.
- **Verifikasi terbaru (median 3 run release):**
  - `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: PASS (`17/17` pilot, `54/54` domain, `0` peringatan Clippy/rustfmt).
  - Biner stripped: `7.883.728 B` (`+352 KiB` untuk 4 TTF tertanam).
  - First frame: `13.783 us`; `inc_tab_us`: `7.125 us`; `VmRSS`: `15.004 KiB` (`-660 KiB` dibanding pemuatan Liberation sistem); `VmHWM`: `16.352 KiB`; `Pss`: `12.864 KiB`.
  - Xvfb `--trace`: `1.0x` `render_us=2964`, `convert_us=3258`, `present_us=6`, `0` idle redraw; `1.25x` `render_us=5511`, `convert_us=5422`, `present_us=7`, `0` idle redraw.
  - Paket ulasan terbaru: `kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (`14.906.588 B`, SHA-256 `b742d89fb5c22f6f46bab41fda46fce3eaabcfdaa13e3c941edc1d44fb49b823`, `81` berkas, `unzip -t` OK).


## 8. Audit Border Tauri, Redesign Tab ROM/Workspace, Poles How To Use & Cakupan 12/12 ToolWindowKind

- **Audit border Tauri (`KiviMenuBar.tsx`, `WorkspaceTabBar.tsx`, `ActivityRail.tsx`, `DockDrawerAside.tsx`, `StatusBar.tsx`, `globals.css`):**
  - Chrome atas terpadu (`menu_bar` + `rom_strip` + `tab_bar`) berbagi `k.surface` tanpa garis horizontal pemisah di antaranya.
  - Hanya `2` `Separator` horizontal `1px` di desktop (di bawah `tab_bar` dan di atas `status_bar`; `3` di mode compact), ditambah pemisah vertikal `1px` tunggal (`sep_rail`, `sep_exp`, `sep_dock`).
  - Akar masalah border tipis pada panel tanpa border diatasi: `lutara-ui 0.1.0-dev.6` menjepit `border_width` ke `1..=6` dan memakai `border_subtle` saat `border: None`, sehingga `panel`, `badge_chip`, `modal_surface`, tab tidak aktif, dan bab panduan tidak aktif kini menetapkan `border: Some(fill)` secara eksplisit.
- **Redesign `rom_strip` dan `tab_bar` (`src/shell/chrome.rs`):**
  - `rom_strip`: label `ROMS`, kartu tab aktif `synthetic-pilot.bin 64 KiB` (`*119` chip delta, `1px k.border`, garis bawah cyan `2px`), dan `+ Open ROM` dikelompokkan rapat di kiri.
  - `tab_bar` (`42px`): ikon jenis view, tab aktif `k.bg` + `1px k.border` + garis bawah cyan/amber `2px`, tab tidak aktif tanpa border dengan tinggi dan baseline identik (`30px`), tombol `pin` dan `x` terintegrasi di dalam pil, serta `Split` + `Ctrl+K` di sisi kanan. Padding vertikal `Row::spacing` dinolkan agar tidak memotong garis bawah `2px`.
- **Poles `How To Use` & penutupan `12/12` `ToolWindowKind` (`17` modal total):**
  - `src/modals/guide.rs`: bab `1..8` rata kiri tanpa border untuk item tidak aktif, bab aktif `k.accent_tint` + `1px k.accent_border`, margin luar `12px`, pin diagram `(1)(2)(3)` + 3 kartu callout tanpa teks terpotong, `Glossary` EN/ID dengan filter kategori (`All`, `Formats`, `Reverse`, `Editing`, `ECU`), dan footer `Esc Close`.
  - `src/modals/autotune.rs` (`41-modal-autotune.png`): replika read-only aman `AutoTuneReviewModal.tsx` (banner kebijakan read-only, chip alasan penolakan, filter interaktif, checkbox approve untuk 5 baris eligible, tombol `Review & Apply (Locked)` disabled).
  - `src/modals/updater.rs` (`42-modal-updater.png`): replika offline read-only `UpdateModal.tsx` (lebar `620px`, kartu versi `v0.1.16`, banner offline & catatan preservasi utuh tanpa terpotong, catatan rilis, tombol `Check Again` disabled).
- **Verifikasi terbaru (`39` berkas `.rs` `< 1.000` LOC, terbesar `fixture.rs` `967` LOC, `28` ikon):**
  - `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: PASS (`17/17` pilot, `54/54` domain, `0` peringatan Clippy/`fmt`).
  - Biner stripped: `7.960.352 B`.
  - Median 3 run `--headless-bench`: `pilot_first_frame_us=13.359 us` (`[13359, 13272, 13371]`), `inc_tab_us=5.531 us` (`[5531, 5508, 5573]`), `VmRSS=15.028 KiB`, `VmHWM=16.352 KiB`, `Pss=12.963 KiB`.
  - Xvfb `--trace`: `1.0x` (`1280x800`) `render_us=3047`, `convert_us=3204`, `present_us=6`, `redraws=1` (`0` idle redraw); `1.25x` (`1600x1000`) `render_us=5324`, `convert_us=5112`, `present_us=6`, `redraws=1` (`0` idle redraw).
  - Suite visual: `42` PNG Lutara, `33` referensi React, `6` contact sheet (`sheet-05` memuat `41`/`42`, `sheet-06` 5 baris mencakup paritas React vs Lutara `How To Use`).
  - Paket ulasan: `kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (`15.712.690 B`, SHA-256 `b3b8cb3c00ddcdde50dd6a653f23abf2aa56f62e07f7ddcc2b8013bcc75d6c01`, `83` berkas, `zipfile.testzip()` OK).


## 9. Interaktivitas 3D Surface Penuh & Poles Workspace 2D, Split, Waveform, Scalar, Memory Map

- **Engine 3D modular (`src/surface3d/{math,render,mod}.rs`) + pointer/wheel `run_cpu_windows` (`src/app/pointer.rs`):**
  - Proyeksi Euler Yaw-then-Pitch identik dengan Tauri `src/lib/surface3d.ts`, normalisasi pita `1D -> 2xN`, pencahayaan relief Lambertian (`[0.72, 1.18]`), calibration cage adaptif kamera (lantai + dinding belakang + grid Z + label sumbu anti-tumpuk), CAD base skirt walls, dan Base ROM ghost wireframe opsional.
  - Interaksi nyata tanpa idle redraw (`0` redraw saat hover biasa): drag orbit, mode pan bebas (`[hand]`), wheel zoom, klik-tanpa-drag untuk memilih titik vertex (jarum cyan + pil readout kiri atas), popover `Camera Angle` & `3D Surface Options` (`Mesh`/`Solid`/`Wire`, `Cage`/`Ghost`/`Scale`, 4 palet, `Z-Scale`), serta kapsul zoom/reset kanan bawah.
- **Poles seluruh view workspace utama:**
  - Viewbar (`src/shell/chrome.rs`): tray pil `k.bg` cekung dengan ikon di 6 mode + `Separator` bawah `1px` + `Pop Out` (disabled) & `Toolkit`; pemisah vertikal `1px` bersih untuk tab split pane.
  - `Split 3D` (berdampingan horizontal dengan `split_3d_handle` yang bisa digeser, fallback vertikal di `<760px`) dan `Split Wave` (vertikal dengan `split_wave_handle`).
  - `2D Table` (`src/matrix.rs`) dalam satu bingkai `Card` utuh dengan `DataGrid` tanpa border ganda; `Scalar/Flag` diekstrak ke `src/scalar.rs` (badge `Read-Only`, `RAW HEX` cyan, ikon `rotate_ccw`).
  - `Waveform` (`src/waveform.rs`) dalam satu bingkai `Card` dengan `Pitch - 16 +`, mode `[Select|Pan]` (drag pan + wheel zoom), dan 5 tombol ikon kotak simetris; `Memory Map` (`src/memory_map.rs`) memakai `Custom::graphic` swatch `8x8`, tombol `Re-analyze` (disabled), serta ikon pada tombol `Hex`/`Wave`.
- **Verifikasi terbaru (`43` berkas `.rs` `< 1.000` LOC, terbesar `fixture.rs` `967` LOC, `40` ikon):**
  - `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`: PASS (`18/18` pilot incl. tes orbit/pan/wheel/pick 3D + resize `Split 3D` + wheel waveform, `54/54` domain, `0` peringatan Clippy/`fmt`).
  - Biner stripped: `8.080.696 B`.
  - Median 3 run `--headless-bench`: `pilot_first_frame_us=13.828 us`, `inc_tab_us=5.888 us`, `VmRSS=15.160 KiB`, `VmHWM=16.560 KiB`, `Pss=12.981 KiB`.
  - Xvfb `--trace`: `1.0x` `render_us=3604`, `convert_us=3398`, `present_us=9`, `redraws=1`; `1.25x` `render_us=5209`, `convert_us=5204`, `present_us=7`, `redraws=1` (`0` idle redraw).
  - Paket ulasan: `kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (`16.540.342 B`, SHA-256 `8c79674adbe158c82c042fd48fa81f96ca88bd5f4b5436410cde6f32899a0f91`, `85` berkas, `zipfile.testzip()` OK).
