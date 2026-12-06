# Panduan Lengkap Migrasi `kiviTuner` dari Tauri 2 + React ke Rune

Dokumen ini memetakan **arsitektur penuh, inventaris aset, 311 endpoint Tauri IPC, modul frontend, pipeline build/packaging, risiko dependensi, dan alur migrasi bertahap** untuk memindahkan UI desktop `kiviTuner` dari stack **Tauri 2 + React 18 + Zustand + Tailwind CSS** ke **Rune** (`github.com/anomalyco/rune`).

---

## 1. Snapshot Inventaris Codebase `kiviTuner` Saat Ini

Berdasarkan audit langsung terhadap workspace `kiviTuner`:

| Lapisan | Lokasi | Bahasa / Stack | Volume Kode | Status Migrasi ke Rune |
|---|---|---|---|---|
| **Core ECU Engine (13 crates)** | `crates/kivi-*` | Rust murni (bebas Tauri) | **145.796** baris `src/` (**216.650** termasuk `tests/`) | **100% Dipertahankan** (tanpa rewrite) |
| **Tauri Shell & Command Glue** | `src-tauri/src/` (`48` file) | Rust + `tauri 2.0` + `tokio` | **24.252** baris `.rs` (`311` `#[tauri::command]`) | **Diekstrak** ke `crates/kivi-app` (hapus `tauri::*`) |
| **Frontend UI** | `src/` (`344` file) | TypeScript + React 18 + Zustand + Tailwind | **128.530** baris `.ts`/`.tsx` | **Porting / Dedup** ke `crates/kivi-rune` + `crates/kivi-theme` |
| **Installer & Packaging** | `crates/kivi-win-setup`, `packaging/linux/`, `src-tauri/{windows,macos,linux}` | Rust (`tao`/`wry`/`windows`), Python (GTK3), NSIS | `kivi-win-setup`: **2.679** baris `.rs`; `kivituner-setup`: **2.820** baris `.py` | **Dipertahankan** dengan penyesuaian target binary |

### Rincian 13 Workspace Crates (`crates/`)
Semua crate di bawah ini **tidak bergantung pada Tauri atau browser** dan dapat langsung dipakai oleh Rune:

1. `crates/kivi-core` (`3.668` baris): `MemoryMap`, `UndoHistory`, decoding `u8..i32`/`f32` LE/BE, affine scaling, hashing (`sha2`, `md-5`, `sha1`), `ingest`.
2. `crates/kivi-defs` (`15.707` baris): parser/exporter `.xdf` (termasuk `INCLUDE`, `MERGE`, `SYNCGROUP`, `XDFLOOKUPTABLE`, `XDFPATCH`), `.a2l`, DAMOS, `.kp`, `.ini`, `.adx`, bulk edit, AST bitwise.
3. `crates/kivi-checksum` (`13.967` baris): `55` engine OEM (`26 Full`, `16 Partial`, `13 Experimental`), `multi_ecu`, `xdf_checksum`, `custom_plugin`, `external_dll`.
4. `crates/kivi-scanner` (`54.561` baris): `Blind Auto V3`, `blind_v2`, `code_xref` Mini-Ghidra priors, `ecu_fingerprint`, `dtc_table_scan`, `limiter_scan`, `rule_distiller`.
5. `crates/kivi-diff` (`743` baris): binary diff beralamat (*address-gated diff*) antar ROM.
6. `crates/kivi-formats` (`3.172` baris): `.vbf`, `.sgo`/`.frf`/`.odx`, `.ols`, Intel HEX, Motorola S19, `bmw_spdaten`, `gm_e92_rle`, `phf`, `bcb`.
7. `crates/kivi-physics` (`3.112` baris): kalkulator injektor, VE, torque, airflow, boost, transient, rescaling.
8. `crates/kivi-telemetry` (`2.712` baris): `.adx` framing/scripting, histogram hit tracing, Auto-Tune filtering.
9. `crates/kivi-project` (`402` baris): `.kiviproj` bundle, delta `Commit`, `SavepointManager`, `MapAnnotation`.
10. `crates/kivi-protocol` (`10.187` baris): OBD-II codec, UDS/K-Line/KW1281, Speeduino/MegaSquirt INI serial driver, datalog playback.
11. `crates/kivi-flashing` (`34.744` baris): `Device`, `KernelSession`, J2534 FFI, OpenPort 2.0, ELM327, DoIP, SocketCAN, Ostrich 2.0, `BusFlightRecorder`, `RecoveryJournalManager`, `seed_key_registry` (`12/12` `verified_for_live_hardware: false`).
12. `crates/kivi-j2534-bridge` (`142` baris): binary bridge 32-bit (`kivi-j2534-bridge-x86.exe`) lewat NDJSON IPC untuk DLL J2534 x86 dari host 64-bit.
13. `crates/kivi-win-setup` (`2.679` baris): installer Windows standalone dengan payload `KIVIPKG1`.

---

## 2. Arsitektur Target: Dari Dual-Runtime Tauri ke Single-Process Rune

### Sebelum (Tauri 2)
```text
React 18 + Zustand (src/) ──[JSON / IPC invoke + Events]──► src-tauri/ (AppState + Window/Menu/Updater)
        │                                                            │
   WebView2 / WKWebView / WebKitGTK                          13 crates/kivi-*
```

### Sesudah (Rune + `kivi-app`)
```text
crates/kivi-rune (AppSpec, shared_window, rune-kit, Shape/Compositor)
        │  (Direct Rust &S / &mut S + Live<f32> + Waker — Zero IPC / Zero JSON)
        ▼
crates/kivi-app (AppState, FlashEngineState, TelemetryManager, DatalogManager, workspace_session, updater)
        │
        ▼
crates/kivi-* (13 engine Rust murni) + kivi-j2534-bridge (out-of-process Win32 DLL IPC)
```

Keuntungan arsitektural langsung:
- **Menghilangkan serialisasi JSON** untuk `read_rom_window` (paging 4 KiB hex), `get_waveform_buckets`, `extract_map_matrix`, dan `sync_workspace_maps` antar-jendela.
- **Satu sumber kebenaran (*single source of truth*):** `src/stores/*` tidak lagi menyimpan salinan matrix/ROM/tab yang harus disinkronkan dengan `AppState` di `src-tauri`.
- **Menghapus kebutuhan `WEBVIEW_LOW_MEM_ARGS`** di `src-tauri/src/window_manager.rs` & `tauri.conf.json` karena tidak ada proses browser/WebView2.
- **Detached windows berbagi memori langsung:** `App::shared_window` / `Tx::open_shared_window` berbagi state `S` dengan sinkronisasi wake otomatis.

---

## 3. Inventaris Lengkap Aset `kiviTuner` & Strategi Porting ke Rune

### 3.1. Tipografi & Font (`src/styles/fonts.css`, `tailwind.config.ts`)

| Aset Saat Ini | Lokasi / Definisi | Catatan Teknis Rune | Aksi Migrasi |
|---|---|---|---|
| **Google Sans Variable** | `node_modules/@fontsource-variable/google-sans/files/*.woff2` (4 file di `fonts.css`: `latin` + `latin-ext`, `normal` + `italic`) | **KRITIS:** `rune-text` mem-parsing font lewat `skrifa::FontRef::from_index` dan `fontique::Collection::register_fonts`, yang **hanya menerima format SFNT mentah (`.ttf` / `.otf`)** — **bukan `.woff2`**. | Ekstrak/unduh `.ttf` variable (`GoogleSans-Variable.ttf`, plus italic jika dipakai), letakkan di `crates/kivi-theme/assets/fonts/`, dan muat via `include_bytes!`. |
| **JetBrains Mono** | Dideklarasikan di `--kivi-font-mono` (`globals.css`), saat ini mengandalkan font sistem / fallback | Rune menyediakan slot `families: (sans, mono)` di `AppSpec::families`. Di native, `"ui-monospace"` memakai font mono OS, tetapi menyertakan `.ttf` membuat tampilan hex & tabel konsisten lintas Windows/Linux/macOS. | Bundel `JetBrainsMono-Regular.ttf` dan `JetBrainsMono-Medium.ttf` (OFL-1.0) ke `crates/kivi-theme/assets/fonts/`. |

**Contoh konfigurasi di `crates/kivi-theme` (mengikuti pola `themes/opencode` di Rune):**
```rust
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/GoogleSans-Variable.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
];
pub const FAMILIES: (&str, &str) = ("Google Sans", "JetBrains Mono");
```
> **Tips ukuran binary:** Karena `AppSpec::fonts` sudah diisi font sendiri, matikan default feature `embedded-fonts` pada `rune-text` (bila dikonfigurasi langsung) atau biarkan `AppSpec::fonts` menimpa default `Inter` bawaan Rune (~1.25 MB).

---

### 3.2. Tema Warna, Shadow, Motion, & Scrollbar (`src/styles/globals.css`)

#### Pemetaan Token Warna (`Carbon Dark` & `Lab Light`)

| Token CSS `kiviTuner` | Carbon Dark (`dark`) | Lab Light (`light`) | Target di `rune_kit::Kit` / `rune::Theme` |
|---|---|---|---|
| `--kivi-bg` | `#0A0D12` | `#F4F6F9` | `Palette::bg_base` / background jendela |
| `--kivi-surface` | `#11161F` | `#FFFFFF` | `Palette::surface_base` / panel & card |
| `--kivi-elevated` | `#181F2B` | `#E9EEF5` | `Palette::surface_raised` / popover & toolbar |
| `--kivi-border` | `#243044` | `#CBD5E1` | `Palette::border_weak` |
| `--kivi-border-strong` | `#334155` | `#64748B` | `Palette::border_strong` |
| `--kivi-ink` | `#F1F5F9` | `#0F172A` | `Palette::text_strong` |
| `--kivi-secondary` | `#B6C2D4` | `#334155` | `Palette::text_base` |
| `--kivi-muted` | `#94A3B8` | `#475569` | `Palette::text_weak` |
| `--kivi-accent` / `--kivi-accent-fg` | `#38BDF8` / `#06131F` | `#0369A1` / `#FFFFFF` | `Palette::accent` / `StateColors` |
| `--kivi-ok` | `#4ADE80` | `#166534` | `Callout` / badge sukses checksum |
| `--kivi-warn` | `#FBBF24` | `#92400E` | `Callout` / badge partial / experimental |
| `--kivi-danger` | `#F87171` | `#B91C1C` | `Callout` / alert write-lock / fail-closed |
| `--kivi-backdrop-rgb` | `6 9 14` (alpha `0.62`) | `15 23 42` (alpha `0.62`) | Scrim modal `Dialog` |

> Rune menghitung interpolasi warna dan gradien dalam **premultiplied OKLab** dan mendukung `Theme::from_value(...)` (JSON) serta `Kit::from_palette(...)`. Untuk hasil paling presisi dengan desain `kiviTuner`, bangun `kivi_theme::kit(dark: bool)` langsung dari struct `Kit` (`Palette`, `Elevation`, `Type`, `Radius`, `Motion`, `Glyphs`, `Metrics`) agar token semantic seperti `kivi-window-shadow` / `kivi-panel-shadow` / `kivi-menu-shadow` terjaga identik.

#### Pemetaan Animasi CSS, Reduced Motion, & Scrollbar
- **`@keyframes` di `globals.css`** (`kiviWindowIn/Out` 180/120 ms, `kiviPopIn/Out` 160/110 ms, `kiviSheetIn/Out` 170/120 ms, `kiviSlideLeft/Right` 170/120 ms, `kiviTabIn` 135 ms): diganti dengan `Spring::new(duration, bounce)`, `El::transition_motion`, `Transition`, dan `motion::SNAPPY` dari `rune-motion`.
- **`@media (prefers-reduced-motion: reduce)`**: ditangani otomatis oleh Rune (`REDUCED_FADE` & `Cx::reduced_motion()`).
- **`*::-webkit-scrollbar` (8 px rounded thumb)**: dipetakan ke `rune_kit::ScrollBarStyle` (`.scroll_bar(&k)` / `.scroll_bars_xy(&k)`).
- **`tabular-nums`**: aktifkan fitur tabular numerals pada `TextStyle` di sel `HeatmapTable`, `HexdumpView`, dan `StatusBar` supaya kolom angka heksadesimal & RPM tidak bergeser saat berubah.

---

### 3.3. Ikonografi: 129 Lucide Icons + 5 Inline `<svg>` + Brand SVG

#### A. 129 Ikon `lucide-react` yang Dipakai di `src/`
Sumber mentah SVG sudah ada lokal di `node_modules/lucide-react/dist/esm/icons/*.js`. Gunakan generator Python (meniru `themes/opencode/tools/icons.py` di Rune) untuk mengekstrak tepat **129 ikon** berikut menjadi `pub static ...: rune::Icon` di `crates/kivi-theme/src/icons.rs`:

```text
Activity, AlertTriangle, ArrowDownUp, ArrowLeftRight, ArrowUpDown, BatteryCharging,
BatteryWarning, Bike, Binary, BookOpen, Bookmark, Box, Cable, Calculator, Check,
CheckCircle2, CheckSquare, ChevronDown, ChevronLeft, ChevronRight, ChevronUp,
ChevronsDownUp, ChevronsUpDown, Circle, ClipboardList, ClipboardPaste, Clock, Columns,
Command, Compass, Copy, CornerDownLeft, Cpu, Crosshair, Disc, Download, Droplets,
ExternalLink, Eye, FileCheck, FileCode, FileCode2, FileText, Filter, Flame,
FlipHorizontal, FlipVertical, Folder, FolderOpen, FolderPlus, FolderTree, Footprints,
Gauge, GitBranch, GitCommit, GitCompare, GitMerge, Grid, Hand, HardDrive,
HardDriveDownload, HardDriveUpload, HelpCircle, Info, KeyRound, Keyboard, Layers,
Lightbulb, LineChart, Link2, Loader2, Lock, Maximize2, Menu, Minus, Moon,
MousePointer, Move, MoveVertical, PanelRight, PanelTop, Pause, Pencil, Percent,
PictureInPicture2, Pin, PinOff, Play, Plug, Plus, PlusCircle, Power, PowerOff,
Radar, Redo2, RefreshCw, Repeat, RotateCcw, RotateCw, Ruler, Save, Search, Send,
Settings2, ShieldAlert, ShieldCheck, Sliders, SlidersHorizontal, Snowflake, Sparkles,
Spline, Square, Sun, Table2, Terminal, Thermometer, ToggleLeft, Trash2, Undo2,
Upload, Usb, Wand2, WifiOff, Wind, Wrench, X, Zap, ZoomIn, ZoomOut
```

Catatan penting dari `crates/rune-text/src/icon.rs`:
- `rune::Icon` mendukung subset SVG (`path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `g`, `transform`, `clipPath`, `stroke-linecap`, `stroke-linejoin`, `opacity`). Semua ikon Lucide (yang memakai `viewBox="0 0 24 24"`, `stroke="currentColor"`, `stroke-width="2"`) kompatibel langsung dengan `Icon { name, view: 24.0, body }`.
- Untuk ikon beranimasi putar (`Loader2` spinner), gunakan `rune_kit::Spinner` / `Loader` atau `El::live_rotation`.

#### B. 5 File dengan Inline `<svg>` Khusus di `src/`

| File Sumber (`src/`) | Ukuran / `viewBox` | Fungsi Visual | Strategi Porting di Rune |
|---|---|---|---|
| `src/components/telemetry/SupercarCluster.tsx` | `0 0 360 226` (gauge arc RPM/boost) & `0 0 480 44` (sparkline) | Dashboard gauge & grafik mini telemetri live | Render lewat `rune::canvas` / `Shape` (`Path` + `stroke_svg`) yang diikat ke `Live<f32>` (update 120 Hz tanpa rebuild `view`). Opsional tambah pass `rune-fx` untuk efek jarum/glow. |
| `src/components/editor/heatmap/CurveProfileChart.tsx` | Dinamis `0 0 ${width} ${height}` | Grafik kurva 1D interaktif + handle drag | `rune_kit::LineChart` untuk tampilan dasar atau `rune::canvas` + `Shape` + `.on_drag(...)` untuk drag titik kurva & tooltip koordinat. |
| `src/components/modals/TutorialCutoutArt.tsx` | `0 0 560 270` | Ilustrasi vektor tutorial interaktif | Konversi ke `Icon::svg("tutorial-...", include_str!(...))` atau helper `Shape` Rust. |
| `src/components/modals/HowToUseModal.tsx` | 2× `0 0 24 16` | Ikon ilustrasi kecil di panduan | Konversi ke `Icon::svg` di `kivi-theme/src/icons.rs`. |
| `src/components/layout/WindowTrafficLights.tsx` | 3× `0 0 8 8` (close/min/max) | Tombol window frame kustom | **macOS:** gunakan native `Chrome { full_size_content: true, traffic_lights: Some((14.0, 14.0)), drag_regions: true }`. **Windows/Linux:** pakai 3 `rune::Icon` 8×8 atau `Titlebar` native. |

#### C. Aset Branding, Installer, & Packaging OS

| Kategori | File Aset di `kiviTuner` | Nasib Setelah Migrasi ke Rune |
|---|---|---|
| **Ikon App & Web** | `public/favicon.svg` (monogram KT `1024×1024`), `public/icon-192.png`, `src-tauri/icons/{32x32.png, 128x128.png, 128x128@2x.png, icon.icns, icon.ico, icon.png, icon.svg}` | **Dipertahankan penuh.** Dipakai oleh: (1) `kivi-win-setup` (`128x128.png` + `icon.ico`), (2) `scripts/mac-app --icon src-tauri/icons/icon.icns`, (3) paket Linux `.deb`/`.AppImage`, (4) taskbar/window icon Windows/Linux via `WindowOptions`, dan (5) `Icon::svg` untuk logo KT di `AboutModal` & titlebar. |
| **Windows Installer** | `crates/kivi-win-setup/`, `src-tauri/windows/{header.bmp, sidebar.bmp, installer-hooks.nsh}`, `scripts/packaging/build_win_payload.py`, `src-tauri/tauri.windows-x64.conf.json` (`kivi-j2534-bridge-x86.exe`) | **Dipertahankan.** `kivi-win-setup` sudah merupakan installer dark native standalone berformat `KIVIPKG1`. Cukup ubah `build_win_payload.py` agar mengemas `kivituner-rune.exe` + `kivi-j2534-bridge-x86.exe` (tidak butuh WebView2 bootstrapper lagi!). |
| **Linux Installer & MIME** | `src-tauri/linux/wizard-banner.{png,svg}`, `packaging/linux/{com.kivituner.app.desktop, deb-desktop.hbs, deb-postinst.sh, deb-prerm.sh, deb-postrm.sh, kivituner-mime.xml, kivituner-setup}` | **Dipertahankan.** Tinggal arahkan binary target di `.desktop` dan `kivituner-setup` ke executable Rune (serta hapus dependensi `libwebkit2gtk-4.1` dari paket `.deb`/`.rpm`!). |
| **macOS Bundle** | `src-tauri/macos/{dmg-background.png, Entitlements.plist}` | **Dipertahankan** untuk DMG/notarization rilis; untuk iterasi dev lokal bisa memakai `scripts/mac-app` milik Rune. |

### 3.4. Aset Data & Konfigurasi (`crates/*/data`, `schemas/`, `src-tauri/*.json`)

| Aset | Lokasi | Ukuran | Penanganan di Rune |
|---|---|---|---|
| **Chip Database** | `crates/kivi-flashing/data/batronix_chips.csv` | `392 KB` | Tetap `include_bytes!` di `kivi-flashing` (nol perubahan). |
| **Blind V3 Rulepack** | `crates/kivi-scanner/data/rulepack_v3_distilled.json` | `765 KB` | Tetap `include_str!` di `kivi-scanner` (nol perubahan). |
| **Schema Definisi** | `schemas/kivi-def-1.json` | `3.8 KB` | Tetap di `schemas/` untuk validasi `.kivi.json`. |
| **Session & Blob AppData** | `workspace_session/{history.json, blobs/<sha256>.bin}` | Dinamis | Migrasi lookup direktori dari `tauri::Manager::path().app_data_dir()` ke `rune_core::dirs::AppDirs::new("com.kivituner.app")` (atau override `RUNE_DIRS_ROOT` saat testing!). |
| **Tauri Configs** | `src-tauri/tauri.conf.json`, `capabilities/default.json`, `tauri.updater.conf.json` | `~4.5 KB` | Tidak dipakai lagi saat runtime Rune; nilai metadata (`identifier = "com.kivituner.app"`, asosiasi ekstensi `.kiviproj`/`.xdf`/`.ols`, URL updater GitHub) dipindah ke `AppSpec`, `App::on_open_files`, konstanta Rust, dan manifest paket OS. |

---

## 4. Pemetaan 311 Tauri Commands, Zustand Stores, & Hooks

### 4.1. Eliminasi Redundansi `src/lib/` vs. `crates/kivi-*`
Sebelum menulis ulang kode TypeScript ke Rust, **jangan memporting modul `src/lib/` yang fungsinya sudah ada di `crates/`**:

| Folder / File di `src/` | Status Saat Migrasi | Alasan |
|---|---|---|
| `src/lib/bridge/*` (`16` file), `src/lib/tauriBridge.ts`, `src/lib/windowControlsBridge.ts` | **Hapus** | Lapisan IPC Tauri tidak dibutuhkan lagi. |
| `src/lib/xdf/*` (`5` file) & `src/lib/xdfParser.ts` | **Hapus (kecuali fallback web murni jika diperlukan)** | `crates/kivi-defs` sudah mem-parsing/mengekspor XDF penuh secara jauh lebih lengkap dan aman. |
| `src/lib/classifier/*` (`6` file) | **Hapus / pakai `kivi-scanner`** | `kivi-scanner` (`map_classifier`, `ecu_fingerprint`, `rule_distiller`) sudah punya implementasi kanonik di Rust. |
| `src/lib/crypto/hashes.ts` | **Hapus** | `kivi_core::hash::compute_hashes` sudah ada di Rust. |
| `src/stores/*` (`10` file) | **Konsolidasi ke `KiviAppState` (Rust)** | `useMapStore`, `useWorkspaceTabsStore`, `useCorrelationStore`, `useTelemetryStore`, `useThemeStore`, `useUpdateStore` digabung ke struct state utama `S` di Rune (`AppSpec`). |
| `src/lib/surface3d*`, `crosshairModel.ts`, `searchSyntax.ts`, `hexdumpModel.ts`, `mapTreeModel.ts`, `deltaLedgerModel.ts` | **Port ke Rust** (di `crates/kivi-app` atau `crates/kivi-rune`) | Ini murni logika tampilan/interaksi editor yang belum ada di `crates/kivi-*`. |

### 4.2. Pemetaan 311 `#[tauri::command]` ke `kivi-app` + Rune

| Modul Asal (`src-tauri/src/`) | Jumlah Command | Target di Arsitektur Rune | Pola Eksekusi |
|---|---|---|---|
| `commands/window_io/` (`load_bin_raw`, `read_rom_window`, `patch_map_cells`, `sync_workspace_maps`, `get_waveform_buckets`, `undo_rom_edit`, dll.) | **28** | `kivi-app::session` | **Panggilan memori langsung** (`&mut AppState`). Tidak perlu IPC paging 4 KiB atau transfer bytes base64/header lagi. |
| `commands/rom.rs` + `rom_*.rs` | **19** | `kivi-app::rom` | Langsung ke `MemoryMap` & `kivi-defs`. |
| `commands/definitions.rs` | **21** | `kivi-app::definitions` | Langsung ke `kivi-defs` & `kivi-checksum`. |
| `commands/analysis.rs` | **13** | `kivi-app::analysis` | Langsung ke `kivi-diff` & `kivi-core`. |
| `commands/formats.rs` | **25** | `kivi-app::formats` | Langsung ke `kivi-formats`. |
| `commands/project.rs` | **10** | `kivi-app::project` | Langsung ke `kivi-project`. |
| `commands/scanner.rs` & `scanner_v3.rs` | **33** | `kivi-app::scanner` | Jalankan `blind_v3` di `rune::task::spawn`, kirim progress lewat `crossbeam`/`std::sync::mpsc` + `Waker` (bukan Tauri `Channel`), hentikan via `scan_generation` `AtomicU64`. |
| `commands/smart_import*.rs` | **7** | `kivi-app::smart_import` | Panggil `kivi-scanner`/`kivi-defs`/`kivi-formats` langsung; dialog file pakai `rune::file_dialog` (`Tx::pick_file` / `Tx::pick_files`). |
| `commands/ecu_tools.rs` & `external_dll.rs` | **39** | `kivi-app::ecu_tools` | Panggilan sinkron/worker pool (`sweep_blind_checksums_stream` pakai worker + `Waker`). |
| `commands/telemetry.rs` + `telemetry_manager.rs` + `datalog_manager.rs` + `adx_driver.rs` | **22** | `kivi-app::telemetry` + `Live<f32>` | Thread polling serial/OBD mengisi `Arc<Mutex<TelemetrySnapshot>>` + `Live<f32>` untuk gauge & membangunkan UI via `Waker`. |
| `flash_commands/*`, `flash_diag.rs`, `flash_stream.rs` | **54** | `kivi-app::flash` | Jalankan di thread background (`tokio` / `task::spawn`) dengan `Waker` untuk progres `dump_ecu_stream` & `flash_ecu_workspace_stream`. |
| `catalogue_commands.rs` | **9** | `kivi-app::catalogue` | Query in-memory langsung. |
| `toolkit.rs` | **16** | `kivi-app::toolkit` | Panggil `kivi-physics` langsung. |
| `crash_diagnostics.rs` | **2** | `kivi-app::crash` | Panic hook tetap jalan, lokasi log pakai `AppDirs::logs()`. |
| `updater.rs` | **4** | `kivi-app::updater` | Pertahankan `reqwest` + `SHA256SUMS.txt` + `kivi-updater` spawn; hapus `tauri-plugin-updater` & emit progress diganti `Atomic*`/`mpsc` + `Waker`. |
| `workspace_session.rs` | **3** | `kivi-app::session_store` | Path dari `AppDirs::data()`, save pada `App::on_close_request` / `App::on_quit`. |
| `window_manager.rs` | **5** | `rune` (`App::shared_window` / `Tx::open_shared_window`) | **Digantikan penuh** oleh multi-window Rune yang berbagi state `&S`. |
| `native_menu.rs` | **0** cmd (event) | `rune` (`App::menu` & `Tx::popup_menu`) | `NATIVE_MENU_IDS` dipetakan langsung ke `MenuItem::with_action(...)`. |
| `commands/mod.rs` (`get_workspace_revisions_cmd`) | **1** | Hapus / `AtomicU64` internal | Tidak perlu polling revisi lintas IPC; cukup `Tracked<T>` / `Derived<T>` di state Rune. |

*(Total `311` `#[tauri::command]` di seluruh `src-tauri/src/` tercakup semuanya.)*

---

## 5. Pemetaan Komponen UI (`src/components/` → Rune & `rune-kit`)

### 5.1. Shell & Navigasi Utama
| Komponen `kiviTuner` | Padanan di Rune / `rune-kit` | Catatan Implementasi |
|---|---|---|
| `KiviMenuBar.tsx` + `native_menu.rs` | `App::menu` (macOS global menu bar) + `rune_kit::shell::Toolbar` / `Menu` (Win/Linux) | `Chrome { full_size_content: true, traffic_lights, drag_regions: true }` + `.window_drag()` untuk titlebar custom. |
| `ActivityRail.tsx` | `col()` + `rune_kit::IconButton` + `Tooltip` | Rail vertikal kiri (48 px) beralih antara Explorer, Scanner, Toolkit, Catalogue, Flash, Telemetry. |
| `WorkspaceTabBar.tsx` + `HorizontalScrollStrip.tsx` | `rune_kit::shell::TabStrip` (dengan `TabGroup`, drag reorder, dan tear-out) | Mendukung banyak tab per ROM dokumen dan perpindahan tab ke jendela terpisah. |
| `DetachedWorkspaceWindow.tsx` & `FloatingWindow.tsx` | `Tx::open_shared_window(SharedWindowSpec)` | Tidak lagi butuh `?window=tab` atau duplikasi DOM; jendela baru merender view atas state `S` yang sama. |
| `SplitResizeHandle.tsx` | `rune_kit::shell::SplitView` / `SplitPane` | Handle drag 180–440 px untuk `MapTreeSidebar` & right dock (`ScannerDrawer` / `InspectorSidebar`). |
| `MapTreeSidebar.tsx` | `rune_kit::Tree` + `TextInput` (search) + `SegmentedControl` (`All \| Defs \| Blind \| Custom`) | `rune_kit::Tree` sudah tervirtualisasi (50k node ~0.4 ms), tinggal sambungkan filter `searchSyntax` & ikon kategori. |
| `CommandPalette.tsx` (`Ctrl+K`) | `rune_kit::Dialog` + `Combobox` / `PopupList` | Fuzzy filter virtual untuk semua aksi menu, map, dan command. |
| `StatusBar.tsx` | `rune_kit::shell::Toolbar` / `row()` bawah | Menampilkan status checksum (`Full`/`Partial`/`Experimental`), ECU fingerprint, `rom_revision`, dan kursor aktif. |

### 5.2. Editor ECU Inti (`src/components/editor/` — Bagian Terberat)
Keempat komponen ini **tidak tersedia jadi di `rune-kit`** dan harus dibangun sebagai widget khusus di `crates/kivi-rune/src/editors/`:

1. **`HeatmapTable.tsx` + `heatmap/*` (Grid 2D + Edit Inline + Sync):**
   - **Struktur:** Pakai `rune_kit::Table` (`frozen_columns` untuk header Y-axis RPM/Load, `sticky` header X-axis) atau grid custom berbasis `El::virtual_rows` + `ScrollView`.
   - **Pewarnaan Heatmap:** Hitung warna RGB/OKLab per sel di Rust (menggunakan LUT palet yang sudah ada di `heatmapEditorModel.ts`) dan pasang via `.fill(cell_color)`.
   - **Edit Inline & Keyboard Navigation:** State machine `rune::machine` untuk mode *Navigate* vs *Editing* (arrow keys, `Enter`, `F2`, seleksi rentang `Shift+Arrow`/drag, `+`/`-`/`*`/`%`, `Copy`/`Paste` lewat `rune::clipboard`, dan konfirmasi `SYNCGROUP`).
2. **`Surface3DView.tsx` + `surface3dCanvasRenderer.ts` (3D Mesh Surface):**
   - **Opsi A (Paling Cepat — Paritas 1:1):** Porting `lib/surface3d` (`buildQuads`, rotasi proyeksi, wireframe ghost baseline) langsung ke `rune::canvas` / `Shape` (`Path` terisi & stroke).
   - **Opsi B (Paling Optimal — GPU Mesh 120 FPS):** Buat `Compositor` (`crates/rune/src/compose.rs`) + render pass `wgpu` dengan depth buffer untuk menggambar surface 3D & ghost wireframe asli di GPU, lengkap dengan HUD overlay `El::anchored` untuk tombol `Camera`, `Layers`, `Zoom`.
3. **`HexdumpView.tsx` + `HexdumpToolbar.tsx`:**
   - Pakai `El::virtual_rows` (satu baris = 16 byte offset `0x...` + 16 sel hex + kolom ASCII, font `JetBrains Mono` `tabular-nums`) yang membaca **langsung `&[u8]` dari `MemoryMap` di memori** (nol alokasi ulang saat scroll!).
   - Highlight range untuk map aktif, diff bytes, dan `Create Map (K)` via drag selection.
4. **`KiviWaveform.tsx` & `CurveProfileChart.tsx`:**
   - `KiviWaveform`: gambar bucket min/max byte ROM via `rune::canvas` atau `Pixels` buffer dengan scrubber viewport.
   - `CurveProfileChart`: `rune_kit::LineChart` untuk mode read-only atau `rune::canvas` dengan `.on_drag` untuk menarik titik kurva `1xN` / `Nx1`.
5. **`ScalarFlagEditor.tsx`:**
   - Bangun cepat dengan `rune_kit::Field`, `NumberField`/`TextInput`, `Switch`, `Select` (untuk `XDFLOOKUPTABLE`).

### 5.3. Telemetry, Flashing, & Modals
- **`SupercarCluster.tsx`:** Kombinasi `rune::Shape` (arc RPM/boost/AFR) + `rune_kit::RollingText` (angka digital) yang membaca `Live<f32>` — update jarum dan angka pada 60–120 Hz tanpa memicu `view()`.
- **`BinDiffModal.tsx` & `MultiRomCompareModal.tsx`:** Manfaatkan `rune_kit::diff::DiffView` untuk diff teks/list definisi dan `Table` virtual untuk diff byte beralamat dari `kivi-diff`.
- **`ReleaseNotesView.tsx` & `HowToUseModal.tsx`:** Pakai `rune_kit::Markdown` (fitur `markdown`, sudah mendukung tabel GFM & code highlight via `rune-highlights`).
- **`CalibrationWorkbenchModal.tsx` (10 sub-tab), `FlashPanel.tsx`, `EngineeringToolkit.tsx`, `CataloguePanel.tsx`:** Porting bertahap memakai `SegmentedControl` (`.as_tabs()`), `Table`, `Select`, `Button`, `Callout`, dan `Dialog`.

---

## 6. Alur Migrasi Bertahap (6 Fase — Pola *Strangler Fig*)

Agar `kiviTuner` tidak pernah rusak di tengah jalan, lakukan migrasi secara **paralel** sementara versi Tauri tetap berjalan:

### Fase 0 — Setup Workspace & Fondasi Aset
1. Pastikan toolchain **Rust `1.99.1`** (sesuai `repos/rune/rust-toolchain.toml`).
2. Buat folder/crate baru tanpa menyentuh `src-tauri`:
   - `crates/kivi-theme` (tema Carbon Dark/Lab Light, konversi `.ttf` Google Sans & JetBrains Mono, serta 129 `rune::Icon` dari `lucide-react`).
   - `crates/kivi-rune` (binary UI Rune baru).
3. **Salin seluruh `[patch.crates-io]` dari `rune/Cargo.toml` ke `Cargo.toml`** dengan `rev` commit `dev` yang sama persis (`winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga`, `accesskit_windows`, `accesskit_macos`, `accesskit_atspi_common`, `accesskit_unix`).
4. Verifikasi kompatibilitas dependency workspace:
   - `windows = "0.62"` sudah seragam antara `kivi-win-setup` dan `rune`.
   - `miniz_oxide` (`0.8` di `kivi-formats`/`kivi-scanner` vs `0.9` di `rune`) dapat di-upgrade ke `0.9` atau dibiarkan berdampingan oleh Cargo.
   - Uji build awal: `cargo check -p kivi-theme -p kivi-rune` dan pastikan **nol** warning `Patch ... was not used`.

### Fase 1 — Ekstraksi `crates/kivi-app` (Memutus Ketergantungan Tauri)
1. Buat `crates/kivi-app` dan pindahkan logika non-UI dari `src-tauri/src/`:
   - `AppState`, `FlashEngineState`, `TelemetryManager`, `DatalogManager`, `adx_driver`, `workspace_session` (ganti `app_data_dir` ke `rune_core::dirs::AppDirs::new("com.kivituner.app")`), `updater`, `crash_diagnostics`, `toolkit`, `catalogue_commands`, serta seluruh fungsi `*_inner` di `commands/*` dan `flash_commands/*`.
2. Ganti primitive event Tauri (`tauri::ipc::Channel`, `Emitter::emit`) menjadi trait/callback agnostik atau `std::sync::mpsc::Sender` + abstraksi `WakeSink` (`Fn() + Send + Sync`) yang di Tauri memanggil `app.emit(...)` dan di Rune memanggil `waker.wake()`.
3. Ubah `src-tauri` menjadi wrapper tipis yang memanggil `kivi-app`, lalu pastikan **seluruh test existing di `src-tauri/tests/` dan `crates/*` tetap hijau**.

### Fase 2 — Kerangka Rune, Persistence, & Explorer/Hex Dasar
1. Implementasikan `KiviRuneState` di `crates/kivi-rune` yang membungkus `Arc<kivi_app::AppState>` + state UI lokal (tab aktif, filter tree, seleksi sel, state modal).
2. Hubungkan lifecycle Rune:
   - `setup`: pasang `Waker` ke background channels (`scanner`, `flash`, `telemetry`, `updater`) & muat `workspace_session` dari `AppDirs`.
   - `on_open_files`: tangani buka `.bin`/`.xdf`/`.kiviproj`/`.ols` dari OS file association.
   - `on_close_request`: simpan sesi + prompt bila ada perubahan ROM belum tersimpan (`dirty`).
3. Bangun shell utama: `Chrome` + `Toolbar`/`App::menu` + `ActivityRail` + `MapTreeSidebar` (`rune_kit::Tree`) + `WorkspaceTabBar` (`TabStrip`) + `HexdumpView` (`virtual_rows`) + `ScalarFlagEditor` + `StatusBar`.
4. Tambahkan scene headless awal (`--snap`, `--tree`) untuk memverifikasi layout Dark & Light theme.

### Fase 3 — Editor Berat & Visualisasi GPU
1. Bangun `HeatmapTable` (navigasi keyboard, selection range, math operations, `SYNCGROUP`, copy/paste, edit inline).
2. Port `CurveProfileChart` dan `KiviWaveform`.
3. Port `Surface3DView` (mulai dari `rune::canvas` untuk paritas cepat dengan `surface3dCanvasRenderer.ts`, lalu opsional tingkatkan ke shader `wgpu` via `Compositor`).
4. Port `RomMemoryMapBar`/`View` dan `BinDiffModal` (`rune_kit::diff::DiffView`).

### Fase 4 — Multi-Window, Live Telemetry 120 Hz, & Hardware Flasher
1. Implementasikan pop-out tab & tool windows (`telemetry`, `flash`, `toolkit`, `catalogue`, `diff`, `workbench`) memakai `Tx::open_shared_window`.
2. Hubungkan `TelemetryManager` + `DatalogManager` ke `SupercarCluster` menggunakan `Live<f32>` sehingga gauge berputar mulus tanpa view commit.
3. Port `FlashPanel`, `MotoDiagnosticsSubtab`, `UdsServiceSubtab`, `RawTerminalSubtab`, `DifferentialFlashPreview`, serta pertahankan integrasi `kivi-j2534-bridge-x86.exe` (via `kivi-flashing`) dan seluruh safety gate *fail-closed* Seed-Key.

### Fase 5 — Modals, Workbench, Updater, & Packaging
1. Port seluruh modal (`CalibrationWorkbenchModal` + 10 sub-tab, `EngineeringToolkit`, `CataloguePanel`, `AutoTuneReviewModal`, `ExportChecksumModal`, `SmartImportConfirmationModal`, `MapPropertiesModal`, `AboutModal`, `ShortcutsModal`, `HowToUseModal`, `UpdateModal` + `Markdown` release notes).
2. Sambungkan `kivi-app::updater` ke `kivi-updater` / relaunch.
3. Perbarui script packaging:
   - `scripts/packaging/build_win_payload.py` (kemas binary Rune + `kivi-j2534-bridge-x86.exe` ke `kivi-win-setup`).
   - `packaging/linux/` (`.desktop`, MIME, `.deb`/`.AppImage` **tanpa `libwebkit2gtk-4.1`**).
   - `scripts/mac-app` + `Entitlements.plist` + DMG.
   - `.github/workflows/build-desktop.yml`.

### Fase 6 — Pengujian End-to-End, Audit Performa, & Cutover
1. Buat skrip uji headless Rune (`--script`, `--snap`, `--tree`, `--trace`) menggantikan/melengkapi pengujian `happy-dom` UI.
2. Jalankan `scripts/app-audit` dari Rune untuk memastikan startup cepat (`on_ready` untuk scan recent/update, nol alokasi berlebih di steady frame, idle 0% CPU).
3. Verifikasi uji regresi ECU (`cargo test` semua `crates/kivi-*` & `crates/kivi-app`).
4. Setelah paritas fitur 100% tercapai, arsipkan/hapus `src/` dan `src-tauri/` serta `node_modules/`.

---

## 7. Checklist Risiko & Gotcha Penting

- **Status Pre-Release Rune:** Pin ke commit `dev` tertentu (`rev = "<sha>"`) dan gunakan `scripts/check_rune_pins.py` agar 9 `[patch.crates-io]` tidak pernah meleset. Jangan upgrade `rev` di tengah sprint fitur tanpa branch terpisah.
- **Konversi Font `.woff2` → `.ttf`:** Jangan lupa langkah ini di Fase 0; jika `Google Sans Variable` tetap `.woff2`, `rune-text` gagal mendaftarkannya dan diam-diam jatuh ke font fallback.
- **Target Web Preview (`npm run dev`):** Saat ini `kiviTuner` memakai `vite` untuk preview browser tanpa hardware. Di Rune, target `wasm32` bersifat **eksperimental** dan fitur `hot` / `native-file-dialog` akan memicu `compile_error!` pada `wasm32` (`crates/rune/src/lib.rs`). Jika masih butuh versi browser, pisahkan feature flag `desktop` vs `web` di `kivi-rune` dan pagari `kivi-flashing` / `tokio-serial` / `AppDirs` dengan `#[cfg(not(target_arch = "wasm32"))]`.
- **Invarian Keamanan Flashing:** Pastikan ekstraksi ke `kivi-app` tidak mengubah satu pun guard `verified_for_live_hardware: false`, Write Lock, maupun hard-block `AFR Auto-Tune Apply`.
- **Linux System Libraries:** Pengguna Linux tidak perlu lagi menginstal `libwebkit2gtk-4.1`, namun tetap membutuhkan `libxkbcommon-dev` dan `libwayland-dev` saat kompilasi (serta `libudev` untuk transport serial/OpenPort).
