# Panduan Lengkap Enhancement `kiviTuner` di Tauri 2 Menggunakan Logic & Crate Rune serta Pola Arsitektur Slint

Dokumen ini merangkum hasil audit teknis langsung terhadap **Rune** (upstream Rune repository) dan **Slint** (upstream Slint repository), lalu memetakannya menjadi **cetak biru enhancement konkret untuk `kiviTuner`** tanpa membuang stack **Tauri 2 + React 18 + Zustand** yang sudah berjalan.

> **Hubungan dengan dokumen lain:**
> - Jika memilih **migrasi total UI dari Tauri/WebView ke Rune**, lihat [rune-migration-guide.md](./rune-migration-guide.md).
> - Jika memilih **bertahan di Tauri 2 sambil mengadopsi keunggulan teknis Rune & Slint**, gunakan panduan ini.
>
> [!NOTE]
> **Status Implementasi (`v0.1.15`):** Cetak biru inti pada dokumen ini sudah diimplementasikan dan diperluas dengan temuan dari `wry` (`0.58.2`), **Slint**, **Rune**, **GPUI**, **egui**, dan **Floem** — termasuk **Paged CoW `4 KiB` `MemoryMap`** (`flat_cache` lazy via `OnceLock`, `read_window_vec`, `diff_bytes_against`), **region-scoped `dirty_ranges`** end-to-end (backend `coalesce_dirty_ranges` + `commit_patch_transaction_locked`, promosi cache matriks disjoint, preservasi baseline hexdump & skip fetch waveform di luar region), **lazy `BoundedDatalogBuffer`** + `shrink_to_fit` saat kembali `Idle`, **kontrol memori OS WebView lintas-platform** (`webview_memory.rs` + `DomainMemoryGauges` di `procwatch.rs`), **kontrol jendela adaptif OS** (`WindowTrafficLights.tsx` + `windowControlsBridge.ts`) & **pemetaan pintasan `Cmd`/`Ctrl` (`keyboardPlatform.ts`)**, **`serialize_workspace_vbf`** & fallback ROM backend di `train_blind_rules_from_defs_cmd`, **Browser CoW `Uint8Array`** dedup + identity short-circuit, **siklus hidup canvas `0x0`** + `Surface3DScratchPool` + `BoundedEffectCache` (LRU-16 + reset DPR), serta **virtualisasi `useVirtualRows`** dan indeks definisi **O(1)** (`buildWorkspaceMapMatchIndex`). Lihat [maintenance-and-enhancement.md#5-runtime-performance-architecture--future-code-maintenance-guardrails](./maintenance-and-enhancement.md#5-runtime-performance-architecture--future-code-maintenance-guardrails) untuk aturan maintenance kode baru.

---

## 1. Kepatuhan Lisensi & Strategi Adopsi

Sebelum mengambil kode atau algoritma dari kedua repositori referensi, perhatikan perbedaan lisensi terhadap [Cargo.toml](../../Cargo.toml#L12) (`license = "GPL-3.0-or-later"`):

| Sumber Referensi | Lisensi Sumber | Aturan Pakai di `kiviTuner` (`GPL-3.0-or-later`) | Strategi yang Disarankan |
|---|---|---|---|
| **Rune** (`procwatch`, `rune-motion`, `rune-core`, `rune-kit`, `rune`) | **MIT** (`rune/Cargo.toml#L211`) | Kompatibel penuh dengan `GPL-3.0-or-later`. | Crate mandiri seperti `procwatch` dan `rune-motion` boleh dipakai langsung sebagai dependency / vendored crate (dengan mempertahankan copyright MIT), sementara algoritma dari `rune-core` / `rune-kit` / `rune` dapat di-port langsung ke Rust atau TypeScript. |
| **Slint** (`internal/core/*`, `internal/backends/testing/*`, `examples/wgpu_texture/*`) | **GPL-3.0-only** OR `LicenseRef-Slint-*` (`slint/internal/core/graphics/boxshadowcache.rs#L2`) | **Jangan copy-paste kode Slint mentah** jika ingin menjaga lisensi `kiviTuner` tetap `GPL-3.0-or-later` (bukan turun ke `GPL-3.0-only`). | Terapkan **adopsi pola arsitektur & struktur data secara clean-room** (tulis ulang implementasi asli di Rust/TS `kiviTuner`). |

---

## 2. Audit Baseline `kiviTuner` Saat Ini

Agar enhancement tepat sasaran dan tidak mengulang optimasi yang sudah ada, berikut pemetaan kondisi aktual `kiviTuner`:

### 2.1 Optimasi yang Sudah Ada (Pertahankan)

1. **Raw Binary IPC untuk Payload Byte Besar:**
   - [window_io/mod.rs](../../src-tauri/src/commands/window_io/mod.rs#L48-L224) sudah menggunakan `tauri::ipc::Request<'_>` dan `tauri::ipc::Response::new(bytes)` pada endpoint panas (`load_bin_raw`, `save_bin_raw`, `read_rom_window`, `get_waveform_buckets`).
   - [scanner.rs](../../src-tauri/src/commands/scanner.rs#L700) dan [analysis.rs](../../src-tauri/src/commands/analysis.rs#L726-L758) juga memakai `tauri::ipc::Request<'_>`.
2. **Streaming Event via `tauri::ipc::Channel`:**
   - [scanner.rs](../../src-tauri/src/commands/scanner.rs#L331), [scanner_v3.rs](../../src-tauri/src/commands/scanner_v3.rs#L628), [ecu_tools.rs](../../src-tauri/src/commands/ecu_tools.rs#L299), dan [flash_stream.rs](../../src-tauri/src/flash_stream.rs#L69-L341) sudah memakai `Channel<T>` alih-alih event broadcast global.
3. **Pembatasan Footprint Chromium/WebView2 & Profil Kompilasi:**
   - [tauri.conf.json](../../src-tauri/tauri.conf.json#L24) menyetel `additionalBrowserArgs` (`--renderer-process-limit=2`, `--disk-cache-size=16777216`, `--js-flags=--optimize-for-size`, menonaktifkan fitur browser non-esensial), dan [window_manager.rs](../../src-tauri/src/window_manager.rs#L195) meneruskannya via `WEBVIEW_LOW_MEM_ARGS` ke jendela tool.
   - [Cargo.toml](../../Cargo.toml#L27-L44) sudah membatasi penggunaan RAM linker saat dev (`debug = 0`, `codegen-units = 16`) sambil mengompilasi `kivi-scanner` dengan `opt-level = 3`.

### 2.2 Bottleneck & Celah yang Tersisa

| Area | Lokasi Saat Ini | Masalah / Batasan Saat Ini | Enhancement Pengganti |
|---|---|---|---|
| **IPC Matriks & Telemetry** | [rom.rs](../../src-tauri/src/commands/rom.rs#L86-L99), [telemetry.rs](../../src-tauri/src/commands/telemetry.rs#L177-L181) | `extract_map_matrix` & `extract_original_map_matrix` mengembalikan `Result<Vec<Vec<f64>>, String>` (serialisasi JSON nested array); `get_latest_telemetry` masih berbasis command pull/polling. | Binary `tauri::ipc::Response` (`Float64Array`) + `Channel` terkompresi/coalesced + model delta sel. |
| **Tree Filtering Sidebar** | [mapTreeModel.ts](../../src/components/editor/mapTreeModel.ts#L1-L70), [MapTreeSidebar.tsx](../../src/components/workspace/MapTreeSidebar.tsx#L19-L35) | Pemfilteran berantai (`filterMapTree`, `filterMapTreeByParamType`, `filterMapTreeBySource`, `filterMapTreeByVisibility`) membangun/menyaring objek tree `MapFolderNode` bersarang berulang kali. | Pola `TreeMeta` Rune (`Shown { Hidden, Path, Match }` + flat `Visible`) & `ModelChangeListener` Slint. |
| **Canvas & Telemetry Rendering** | [surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts#L37-L65), [waveformCanvasRender.ts](../../src/components/waveform/waveformCanvasRender.ts#L4-L45), [SupercarCluster.tsx](../../src/components/telemetry/SupercarCluster.tsx) | Menggambar ulang keseluruhan mesh/waveform di main thread setiap kali crosshair/hover/drag berubah; belum ada layer statis cache, dirty bounding-box redraw, `BoxShadowCache`, atau fisika spring analitik bebas-FPS. | `Spring`/`Decay` (`rune-motion`), dirty-rect & static-layer offscreen (`PartialRenderer` / `render::damaged`), `BoxShadowCache`, `OffscreenCanvas`/WebGL2. |
| **Concurrency, State Guard & Memori** | `AppState`, [crash_diagnostics.rs](../../src-tauri/src/crash_diagnostics.rs), `crates/kivi-flashing` | Guard revisi/generasi tersebar di masing-masing modul; belum ada metrik RSS/FD/per-thread di support bundle; alokasi temporary besar (scan/XDF/diff) di Linux `glibc` tidak di-trim saat idle. | `procwatch`, `Latest<T>`, `Attempt`/`Seq` + `Effects<E>`, `Tracked<T>`, guarded `malloc_trim(0)`. |
| **Multi-Monitor Window & Windows DLL** | [window_manager.rs](../../src-tauri/src/window_manager.rs#L169-L206) | Tool window dibuat via `.center()` sebelum pengguna memindahkannya (berisiko resize lintas-DPI); belum ada panduan eksplisit `LOAD_LIBRARY_SEARCH_SYSTEM32` & loopback MCP introspection untuk E2E testing. | Pola `vendor/winit.patch` Rune (DPI-aware initial position + `LOAD_LIBRARY_SEARCH_SYSTEM32`) & opt-in `KIVI_MCP_PORT` ala Slint. |

---

## 3. Arsitektur Target `kiviTuner` (Tauri 2 Enhanced)

```mermaid
flowchart TB
    subgraph FE["Frontend React + TypeScript (src/)"]
        Tree["Flat Visible Tree<br/>(Shown: Hidden/Path/Match + Model Deltas)"]
        Motion["Closed-Form Spring & Decay<br/>(Port rune-motion ke TS)"]
        Canvas["2-Layer Canvas / WebGL2 Offscreen<br/>(Static Layer Cache + Dirty Rects + ShadowCache)"]
        Store["Zustand Stores<br/>(Incremental Patching + TypedArray Views)"]
        Tree --> Store
        Motion --> Canvas
        Store --> Canvas
    end

    subgraph IPC["Lapisan IPC Tauri 2"]
        BinIPC["tauri::ipc::Request / Response<br/>(ROM bytes, Matrix f64 binary, Waveform buckets)"]
        Chan["tauri::ipc::Channel<br/>(Scan progress, Flash progress, Telemetry stream)"]
        Delta["Granular Delta Events<br/>(CellPatch / RowChanged / RowAdded / Reset)"]
    end

    subgraph BE["Backend Rust (src-tauri/ + crates/kivi-*)"]
        Latest["Latest&lt;T&gt; Worker Pool (max 4 threads)<br/>(Debounce + Attempt/Seq stale drop)"]
        Machine["Pure Step Machines<br/>(Attempt + Seq + inline Effects&lt;E&gt;)"]
        MemTrim["Guarded malloc_trim(0) at Rest<br/>(Linux glibc, 30s cooldown, off-UI thread)"]
        Watch["procwatch Diagnostics<br/>(RSS, Peak, FDs, per-thread CPU, Buffer Gauge)"]
        MCP["Opt-In Debug MCP Endpoint<br/>(KIVI_MCP_PORT loopback introspection)"]
        Engines["13 Pure Rust Crates (crates/kivi-*)"]

        Latest --> Engines
        Machine --> Engines
        Engines --> Watch
        Engines --> MemTrim
        MCP -. dev/test only .-> Watch
    end

    FE <-->|"Zero-JSON Binary & Delta"| IPC
    IPC <--> BE
```

---

## 4. Katalog Enhancement dari Rune (upstream Rune repository)

### R1. `procwatch` → Telemetry Memori Internal, File Descriptor & Per-Thread CPU

- **Sumber di Rune:** `rune/crates/procwatch/src/lib.rs#L56-L66`, `rune/crates/procwatch/Cargo.toml#L1-L28`
- **Mengapa cocok:** `procwatch` berlisensi `MIT` dan **hanya memiliki 1 dependency (`libc`)**, tanpa menarik graf UI Rune sedikit pun.
- **Primitif yang disediakan:**
  - `procwatch::usage()` & `procwatch::snapshot()` → mengembalikan `Snapshot` berisi `pid`, `footprint`, `footprint_peak`, `resident`, `cpu_s`, `fds`, `threads: Vec<Thread>`, `heap: Option<alloc::Heap>`, dan `gauges`.
  - `Snapshot::unaccounted` → selisih memori proses yang belum terjelaskan oleh heap yang tercatat (sangat krusial untuk mendeteksi kebocoran di driver/FFI/WebView host).
  - `procwatch::Gauge` → penghitung byte eksplisit untuk buffer non-heap atau buffer domain (mis. ROM buffer, XDF AST, histogram cache). Pada build release tanpa fitur `release-gauges`, overhead-nya dapat dibuat nol.
  - `procwatch::watch` & `procwatch::serve` → opsional loopback JSON endpoint untuk profiling live.
- **Target di `kiviTuner`:**
  - [src-tauri/Cargo.toml](../../src-tauri/Cargo.toml) + [crash_diagnostics.rs](../../src-tauri/src/crash_diagnostics.rs#L43-L60).
- **Rancangan Integrasi:**
  1. Tambahkan field opsional `runtime_health` pada `DiagnosticSupportBundle` / `DiagnosticWorkspaceMeta` di `crash_diagnostics.rs` yang diisi oleh `procwatch::snapshot()` saat mengekspor support bundle (pastikan tetap melewati scrubber PII sebelum ditulis ke disk).
  2. Daftarkan `Gauge` statik untuk ukuran total dokumen ROM terbuka (`AppState::documents`), buffer hasil scan V3, dan buffer datalog recorder di `datalog_manager.rs`.
  3. Pantau `fds` sebelum dan sesudah sesi serial/J2534/OpenPort untuk memastikan handle port tidak pernah bocor saat disconnect mendadak.

---

### R2. `rune-motion` (`Spring`, `VelocityTracker`, `Decay`) → Animasi 3D & Gauge Bebas Frame-Drop

- **Sumber di Rune:** `rune/crates/rune-motion/src/spring.rs#L10-L12`, `rune/crates/rune-motion/src/lib.rs`, `rune/crates/rune-motion/Cargo.toml#L10-L16`
- **Mekanisme di Rune:**
  - Parameter pegas tidak ditulis dalam konstanta stiffness/damping mentah yang sulit di-tuning, melainkan dalam parameter ergonomis `(duration, bounce)`:
    - $\omega = \frac{2\pi}{\text{duration}}$
    - $k = \omega^2$ (untuk massa unit $m = 1$)
    - $\zeta = 1 - \text{bounce}$ jika $\text{bounce} \ge 0$, atau $\zeta = \frac{1}{1 + \text{bounce}}$ jika $\text{bounce} < 0$ (*overdamped*)
    - $c = 2\zeta\omega$
  - Evaluasi menggunakan **solusi analitik closed-form** terhadap `elapsed_sec`, sehingga posisi dan kecepatan di $t$ selalu akurat meski `requestAnimationFrame` sempat melompat dari 16ms ke 40ms saat IPC berat berjalan.
  - Saat target berubah di tengah animasi (*retargeting*), kecepatan analitik saat itu dipertahankan ke segmen baru agar gerakan tidak tersentak (*no snap*).
- **Target di `kiviTuner`:**
  - Porting helper ~60 baris TypeScript di bawah `src/lib/` untuk dipakai oleh [Surface3DView.tsx](../../src/components/editor/Surface3DView.tsx) (transisi antar `CAMERA_PRESETS` + *flick momentum* orbit lewat `Decay` + `VelocityTracker`) dan komponen telemetry [SupercarCluster.tsx](../../src/components/telemetry/SupercarCluster.tsx) (pergerakan jarum smooth ketika frame OBD-II datang di frekuensi rendah 10–30 Hz sementara layar berjalan 60–144 Hz).

---

### R3. `Latest<T>` → Debounced Latest-Wins Worker Pool (Anti-Stale IPC & Hemat Thread)

- **Sumber di Rune:** `rune/crates/rune-core/src/latest.rs#L16-L140`
- **Mekanisme di Rune:**
  - Seluruh instansi `Latest<T>` di proses berbagi **satu pool worker terbatas (maksimal 4 thread)** yang otomatis exit setelah 10 detik idle (*no thread-per-request explosion*).
  - Mendukung `debounce(Duration)`: bila user mengetik query search terus-menerus, task di pool bangun setelah jeda tanpa memicu pekerjaan baru per keystroke (`Condvar` + flag `driven` pada `Slot<T>`).
  - Setiap permintaan diberi nomor urut `Seq` / `Attempt`. Apabila request lebih baru masuk atau `cancel()` dipanggil saat worker sedang bekerja, hasil pekerjaan lama **dibuang** ketika kembali ke `Slot<T>` dan **tidak pernah menimpa hasil terbaru**.
  - `request_if_changed(key, ...)` melewati eksekusi jika kunci input tidak berubah.
- **Target di `kiviTuner`:**
  - Operasi analisis CPU-bound di `src-tauri`: pencarian/filter definisi besar, preview smoothing ([analysis.rs](../../src-tauri/src/commands/analysis.rs)), dan kandidat mirip/address-matching di [scanner.rs](../../src-tauri/src/commands/scanner.rs) / [scanner_v3.rs](../../src-tauri/src/commands/scanner_v3.rs).
- **Keuntungan Konkret:** Mengganti logika pembatalan ad-hoc atau spawn `tokio::task::spawn_blocking` tanpa batas dengan satu pola `Latest<T>` menjamin UI tidak pernah menerima data matriks/scan basi ketika user mengganti tab atau mengetik filter cepat.

---

### R4. `rune::machine` (`Attempt`, `Seq`, `Effects<E>`) → State Machine Protokol & Flasher Murni

- **Sumber di Rune:** `rune/crates/rune-core/src/machine.rs#L52-L152`
- **Mekanisme di Rune:**
  - `Attempt(pub u32)` & `Seq(u32)` berperan sebagai *fencing token* monolitik untuk memisahkan sesi aktif dari callback I/O atau timer lama.
  - Fungsi transisi ditulis sebagai **fungsi murni**: `step(state, event) -> Effects<E>`.
  - `Effects<E>` menyimpan 0, 1, atau 2 efek secara **inline di stack** (`None`, `One(E)`, `Two(E, E)`) dan hanya mengalokasikan `Vec` bila $\ge 3$ efek (`Many(Vec<E>)`).
- **Target di `kiviTuner`:**
  - `crates/kivi-flashing` & `crates/kivi-protocol` (aliran UDS `Seed-Key -> Erase -> TransferData -> Verify -> Reset`), [flash_stream.rs](../../src-tauri/src/flash_stream.rs), dan guard eksekusi eksternal di [external_dll.rs](../../src-tauri/src/commands/external_dll.rs).
- **Keuntungan Konkret:**
  - Karena `step()` tidak melakukan I/O langsung (hanya mengembalikan daftar `Effects<E>` ke driver async/J2534), **seluruh jalur abort, timeout, retry, dan stale-packet rejection** bisa diuji deterministik dalam unit test cepat tanpa hardware ECU asli — sambil mempertahankan seluruh guard keselamatan *fail-closed* `kiviTuner`.

---

### R5. Guarded `malloc_trim(0)` Saat Idle di Linux

- **Sumber di Rune:** `rune/crates/rune/src/window/state/heap_trim.rs#L40-L51`
- **Mekanisme di Rune:**
  - Di Linux `glibc`, buffer sementara berukuran besar (multi-MB) yang sudah di-`free()` sering tidak otomatis dikembalikan oleh allocator ke kernel (`VmRSS` tetap bengkak).
  - Rune melakukan probe awal sekali menggunakan `mallinfo2` / `mallinfo` dengan `PROBE_SIZE = 32 * 1024` (fallback `PROBE_FALLBACK_SIZE = 4 * 1024 * 1024`) untuk memverifikasi perilaku trimming, lalu hanya memanggil `libc::malloc_trim(0)` di **luar thread UI** ketika sistem sedang istirahat dan minimal jeda `TRIM_MIN_GAP = Duration::from_secs(30)` telah lewat.
- **Target di `kiviTuner`:**
  - Tambahkan modul khusus `#[cfg(all(target_os = "linux", target_env = "gnu"))]` di `src-tauri` yang dipicu via `tokio::task::spawn_blocking` pada kondisi tenang: setelah menutup dokumen ROM, setelah selesai `scanner_v3`, atau setelah membandingkan dua BIN besar.

---

### R6. `Tracked<T>` → Dependency Tracking Halus Per Region ROM

- **Sumber di Rune:** `rune/crates/rune-core/src/tracked.rs`
- **Mekanisme di Rune:**
  - Setiap slot diberi ID dan nomor versi; konteks thread-local (`VERSIONS`, `RECORDING`, `READS`) mencatat sel mana saja yang dibaca selama satu pass evaluasi. Saat ada mutasi di salah satu slot, hanya evaluator yang membaca ID tersebut yang dianggap kotor (*dirty*).
- **Target di `kiviTuner`:**
  - Saat ini `AppState` melacak revisi secara global (`rom_revision`, `maps_revision`). Dengan mengadaptasi tracking per region alamat ROM (``rune/crates/rune-kit/src/tree.rs`, `rune/crates/rune-kit/src/tree/meta.rs`
- **Mekanisme di Rune:**
  - Menyimpan struktur datar `Visible { rows, row_of }` sehingga komponen list virtual hanya membaca irisan `[first_visible..last_visible]` dalam $O(1)$.
  - Menyimpan status visibilitas 3-keadaan `Shown { Hidden, Path, Match }`:
    - `Match`: node cocok dengan kata kunci / filter saat ini.
    - `Path`: node adalah kategori/folder induk yang tidak cocok teksnya, tetapi wajib tetap tampil karena memiliki turunan `Match`.
    - `Hidden`: tidak tampil.
- **Target di `kiviTuner`:**
  - [mapTreeModel.ts](../../src/components/editor/mapTreeModel.ts) & [MapTreeSidebar.tsx](../../src/components/workspace/MapTreeSidebar.tsx).
  - Menggantikan pemfilteran multi-pass bertingkat (`filterMapTree`, `filterMapTreeByParamType`, `filterMapTreeBySource`, `filterMapTreeByVisibility`) dengan **satu pass tunggal** di atas flat node table yang menghasilkan `Visible` index + flag `Shown` (`Hidden | Path | Match`). Hasilnya dipasangkan ke DOM virtualizer sehingga sidebar berisi ribuan node XDF + Blind V3 tetap terasa instan saat mengetik.

---

### R8. Hardening Startup Windows, DLL Hijacking & Multi-Monitor DPI

- **Sumber di Rune:** Penjelasan patch `vendor/winit.patch` & `vendor/wgpu-hal.patch` di `rune/Cargo.toml#L107-L136`
- **Tiga Teknik Praktis yang Bisa Dipakai di `kiviTuner`:**
  1. **Pemuatan System DLL Aman (`LOAD_LIBRARY_SEARCH_SYSTEM32`):** Saat memuat DLL sistem Windows (`uxtheme.dll`, `user32.dll`, `shcore.dll`, `ntdll.dll`, dsb.), selalu gunakan `LoadLibraryExA/W` dengan `LOAD_LIBRARY_SEARCH_SYSTEM32`. Ini mencegah pencarian DLL di direktori kerja / folder `.bin`/`.xdf` pengguna (mencegah DLL planting & memotong I/O lookup). Terapkan pada FFI/Windows helper di `crates/kivi-flashing`, `crates/kivi-j2534-bridge`, maupun chrome helper Windows.
  2. **Posisi Awal Monitor Target sebelum `.build()` Window:** Rune mencatat bahwa window yang dibuat langsung di koordinat layar target akan *"born at that display's scale instead of crossing to it and being resized"*. Pada [window_manager.rs](../../src-tauri/src/window_manager.rs#L188-L200), `open_tool_window` saat ini memakai `.center()`. Untuk setup multi-monitor (mis. layar laptop HiDPI + monitor bengkel 1080p), hitung posisi monitor tempat jendela utama atau kursor berada dan berikan `.position(x, y)` sebelum `.build()` agar jendela tool tidak berkedip resize DPI saat muncul.
  3. **Hindari Kerja Berat Sebelum Frame Pertama (`Pre-warm` vs `OnReady`):** Tunda task non-kritis di [lib.rs](../../src-tauri/src/lib.rs#L44-L56) / startup JS — seperti pemindaian recent projects [workspace_session.rs](../../src-tauri/src/workspace_session.rs) dan pengecekan update [updater.rs](../../src-tauri/src/updater.rs) — sampai frame pertama UI tampil.

---

### R9. `render::damaged` (`Retained` + `MAX_RECTS = 4`) & `clip.wgsl` (`CONTINUOUS_K`)

- **Sumber di Rune:** `rune/crates/rune/src/render/damaged.rs#L1-L72`, `rune/crates/rune/src/shaders/clip.wgsl`
- **Mekanisme di Rune:**
  - `render::damaged` menahan frame terakhir di tekstur `Retained`, membatasi damage rect (`MAX_RECTS = 4`), menggambar ulang hanya bagian kotor via scissor (`KeptDraw::Partial`), dan mem-blit ke target drawable tanpa filtering maupun blending via `BLIT_WGSL` ketika target tidak mendukung `COPY_DST` (contoh eksplisit di komentar kode Rune: **WebGL2 canvas targets**).
  - `clip.wgsl` mendefinisikan konstanta `CONTINUOUS_K = 1.52866483` untuk kurva squircle kontinu analitik (`sd_continuous`, `sd_rounded`, `ramp`).
- **Manfaat di `kiviTuner`:** Menjadi pola referensi langsung apabila [surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts) atau [waveformCanvasRender.ts](../../src/components/waveform/waveformCanvasRender.ts) ditingkatkan ke WebGL2/WebGPU `<canvas>` agar pergerakan crosshair tidak me-render ulang seluruh scene.

---

## 5. Katalog Enhancement dari Slint (upstream Slint repository) — Clean-Room Pattern Reuse

> **Pengingat:** Seluruh item pada Bagian 5 ditulis ulang dari nol mengikuti arsitektur internal `kiviTuner` (bukan menyalin kode `GPL-3.0-only` Slint).

### S1. `PartialRenderer` + `CachedRenderingData` → Pemisahan Static Cache & Dirty Bounding-Box Canvas

- **Referensi Arsitektur Slint:** `slint/internal/core/partial_renderer.rs#L44-L47` (`CachedRenderingData { cache_index, cache_generation }`, `PartialRenderer::compute_dirty_regions`, `PartialRenderer::filter_item`).
- **Cara Mengadopsi di `kiviTuner`:**
  1. **Untuk `Surface3DView` ([surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts#L37-L65)):**
     - Pisahkan menjadi 2 kanvas bertumpuk atau offscreen cache + foreground canvas:
       - **Layer Statis (`MeshCache` dengan token `(matrixRev, baseMatrixRev, cameraKey, renderMode, activePalette, showCage, showGhost, width, height, dpr)`):** Menggambar grid cage, label sumbu, `renderBaseMatrix` ghost wireframe, dan quad mesh 3D hanya bila kamera/matriks/tema berubah.
       - **Layer Dinamis (Overlay):** Menggambar crosshair sel (`activeCorrelatedCell`), hover highlight (`hoveredCell`), dan kotak seleksi (`selectedRange`) dengan terlebih dulu me-blit ulang irisan bounding box lama & baru dari `MeshCache` via `ctx.drawImage(offscreenMesh, sx, sy, sw, sh, dx, dy, dw, dh)` sebelum menggambar crosshair baru!
  2. **Untuk `KiviWaveform` ([waveformCanvasRender.ts](../../src/components/waveform/waveformCanvasRender.ts#L4-L45)):**
     - Caching waveform `windowBuckets` + penanda `detectedCandidates` + `diffRegions` berdasarkan `(viewOffset, zoom, pitch, romRevision, width, height, dpr)` di offscreen canvas, sementara `dragState` seleksi/pan digambar tipis di atasnya saat pointer digeser.

---

### S2. `BoxShadowCache` → Bounded LRU Offscreen Shadow/Glow Cache

- **Referensi Arsitektur Slint:** `slint/internal/core/graphics/boxshadowcache.rs#L16-L60` (`MAX_CACHED_SHADOWS = 16`, `last_used` LRU counter, `window_scale_factor_tracker` yang otomatis memanggil `clear()` saat `scale_factor` berubah).
- **Cara Mengadopsi di `kiviTuner`:**
  - Pada visualisasi 2D Canvas berfrekuensi tinggi (jarum gauge / indikator / tooltip overlay), jangan menghitung `ctx.shadowBlur` atau gradient radial berat pada setiap frame `requestAnimationFrame`.
  - Bangun kelas TypeScript kecil `BoundedEffectCache` (batas `MAX_ENTRIES = 16` dengan timestamp LRU `lastUsed`) yang menyimpan hasil render `OffscreenCanvas` / `HTMLCanvasElement` berparameter `(width, height, radius, color, blur)` dalam satuan piksel fisik, dan otomatis membersihkan cache ketika `window.devicePixelRatio` berubah.

---

### S3. Composable Model Adapters & `ModelChangeListener` Delta Events

- **Referensi Arsitektur Slint:** `slint/internal/core/model/adapters.rs#L214-L891` (`MapModel<M, F>`, `FilterModel<M, F>`, `SortModel<M, F>`) dan `slint/internal/core/model/model_peer.rs#L158-L163` (`ModelChangeListener`: `row_changed`, `row_added`, `row_removed`, `reset`).
- **Masalah di `kiviTuner` Saat Ini:**
  - Ketika user mengedit beberapa sel di `HeatmapTable.tsx`, memperbarui metadata satu map, atau menstreaming datalog, pembaruan state sering memicu re-evaluasi array penuh di React/Zustand (`useMapStore`, `useTelemetryStore`).
- **Cara Mengadopsi di `kiviTuner`:**
  - Definisikan kontrak delta terpadu antara backend Rust (`src-tauri`) dan store frontend (`src/stores/`):
    ```ts
    export type TableModelDelta =
      | { kind: 'cell_changed'; mapId: string; row: number; col: number; value: number; romRevision: number }
      | { kind: 'row_changed'; rowIndex: number }
      | { kind: 'rows_added'; startIndex: number; count: number }
      | { kind: 'rows_removed'; startIndex: number; count: number }
      | { kind: 'reset'; romRevision: number };
    ```
  - Terapkan indeks terpetakan (*mapping array*) seperti `FilterModel` / `SortModel`: bila hanya status checksum/revisi satu map berubah (`row_changed`), komponen daftar/tabel cukup memperbarui baris yang bersangkutan tanpa menjalankan ulang `sort()` atau `filter()` pada ratusan map lain.

---

### S4. Embedded Opt-In Debug MCP Server (`SLINT_MCP_PORT`)

- **Referensi Arsitektur Slint:** `slint/internal/backends/testing/mcp_server.rs#L14-L16` (build feature `mcp`, environment variable `SLINT_MCP_PORT=8080`, tool `list_windows`, `get_window_properties`, `get_element_tree`).
- **Cara Mengadopsi di `kiviTuner`:**
  - Tambahkan modul debug-only di `src-tauri` di balik Cargo feature `dev-mcp` (tidak aktif pada build rilis produksi secara default) dan env var `KIVI_MCP_PORT=127.0.0.1:<port>`:
    - `kivi_get_state`: membaca `rom_revision`, `maps_revision`, jumlah map aktif, status checksum, serta snapshot `procwatch`.
    - `kivi_list_windows`: daftar `WebviewWindow` aktif beserta ukuran/posisi/DPI scale factor.
    - `kivi_eval_blind_v3_status`: status & statistik progres scanner tanpa menyentuh DOM React.
  - **Keamanan:** Bind **eksklusif ke `127.0.0.1`**, batasi di balik `#[cfg(feature = "dev-mcp")]`, dan **dilarang keras** mengekspos operasi destruktif seperti live ECU flash write atau bypassing safety gates `verified_for_live_hardware`.

---

### S5. `wgpu_texture` Hybrid Offscreen GPU Composition

- **Referensi Arsitektur Slint:** `slint/examples/wgpu_texture/lib.rs` (rendering 3D custom di pipeline `wgpu::Texture` terpisah, lalu dikomposisikan ke permukaan UI utama).
- **Padanan Praktis untuk Tauri 2 di `kiviTuner`:**
  - **Jalur Web (`OffscreenCanvas` + WebGL2/WebGPU dalam Web Worker):** Pindahkan proyeksi vertex, shading, dan rasterisasi mesh [surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts) dari main UI thread ke `Worker` menggunakan `canvas.transferControlToOffscreen()`. Event hover/keyboard React tidak akan pernah terblokir meski matrix 3D berukuran besar diputar terus-menerus.
  - **Jalur Rust Raw-Tile (opsional jika dataset >10 juta titik):** Karena `kiviTuner` sudah memakai `tauri::ipc::Response` di [window_io/mod.rs](../../src-tauri/src/commands/window_io/mod.rs#L216-L224), Rust dapat me-rasterisasi tile RGBA/WebP atau bucket GPU offscreen langsung di backend lalu mengirim raw `Uint8Array` ke `<canvas>` via `ImageData`/`createImageBitmap` tanpa bottleneck JS.

---

## 6. Enhancement Native Tauri 2 yang Melengkapi Rune & Slint

Agar adopsi pola Rune dan Slint tidak tersumbat oleh jalur IPC browser, pasangkan dengan 3 perbaikan native Tauri 2 berikut:

1. **Ubah `extract_map_matrix` & `extract_original_map_matrix` ke Binary IPC (`tauri::ipc::Response`):**
   - Saat ini [rom.rs](../../src-tauri/src/commands/rom.rs#L86-L99) mengembalikan `Result<Vec<Vec<f64>>, String>` (serialisasi/deserialisasi JSON angka float per sel).
   - Tambahkan pendamping biner (mis. `extract_map_matrix_raw`) memakai `tauri::ipc::Response::new(bytes)` dengan header ringkas little-endian `[rows: u32, cols: u32, ...cells: f64[]]`. Di sisi React (`tauriBridge`), langsung bungkus `ArrayBuffer` hasil `invoke` ke `new DataView(buf)` & `new Float64Array(buf, 8)` (**nol parsing JSON**, nol alokasi ratusan array sementara).
2. **Ganti Polling `get_latest_telemetry` dengan `Channel` Terjadwal (Coalesced Push):**
   - Saat ini [telemetry.rs](../../src-tauri/src/commands/telemetry.rs#L177-L181) menyediakan `get_latest_telemetry`. Jika frontend menanyakan command ini lewat interval `setInterval`, setiap tick memicu alokasi request-response IPC bolak-balik walau belum ada frame baru.
   - Ubah menjadi `tauri::ipc::Channel<TelemetryBatch>` (mengirim hanya saat `TelemetryManager` menerima frame baru, dan menggabungkan frame jika UI tertinggal) seperti pola yang sudah berhasil dipakai pada [flash_stream.rs](../../src-tauri/src/flash_stream.rs#L69).
3. **Verifikasi CSP Saat Menambah Worker / WebGL Blob (`tauri.conf.json`):**
   - [tauri.conf.json](../../src-tauri/tauri.conf.json#L28) menetapkan `csp`: `"default-src 'self'; script-src 'self'; ... img-src 'self' data: blob:; connect-src 'self' ipc: http://ipc.localhost"`.
   - Jika nanti memindahkan `Surface3DView` / `KiviWaveform` ke Web Worker (`OffscreenCanvas`), pastikan worker dimuat sebagai module lokal `'self'` (atau tambahkan `worker-src 'self'` pada CSP) sehingga tidak memerlukan `'unsafe-eval'` maupun melonggarkan kebijakan keamanan Tauri.

---

## 7. Matriks Dampak & Target File di `kiviTuner`

| ID | Enhancement | Inspirasi Utama | Target File di `kiviTuner` | Kompleksitas | Estimasi Dampak |
|---|---|---|---|---|---|
| **E1** | `procwatch` diagnostics | Rune (`crates/procwatch`) | [src-tauri/Cargo.toml](../../src-tauri/Cargo.toml), [crash_diagnostics.rs](../../src-tauri/src/crash_diagnostics.rs) | **Rendah** | Visibilitas penuh RSS, FD leak, dan unaccounted memory di support bundle. |
| **E2** | Guarded `malloc_trim(0)` Linux | Rune (`heap_trim.rs`) | `src-tauri/src/` (modul baru `heap_trim.rs`), [lib.rs](../../src-tauri/src/lib.rs) | **Rendah** | Mengembalikan arena heap Linux pasca-scan/diff besar tanpa stutter UI. |
| **E3** | DLL `LOAD_LIBRARY_SEARCH_SYSTEM32` & DPI Initial Position | Rune (`Cargo.toml` vendor notes) | [window_manager.rs](../../src-tauri/src/window_manager.rs), `crates/kivi-flashing`, `crates/kivi-j2534-bridge` | **Rendah** | Keamanan pemuatan DLL sistem Windows & bebas flash resize pop-out multi-monitor. |
| **E4** | Closed-Form `Spring` & `Decay` | Rune (`crates/rune-motion`) | `src/lib/` (baru), [Surface3DView.tsx](../../src/components/editor/Surface3DView.tsx), [SupercarCluster.tsx](../../src/components/telemetry/SupercarCluster.tsx) | **Rendah** | Kamera 3D & jarum cluster mulus konsisten di 60Hz–144Hz. |
| **E5** | Binary Matrix IPC (`Response`) + Telemetry `Channel` | Tauri 2 native (`window_io/mod.rs`) | [rom.rs](../../src-tauri/src/commands/rom.rs), [telemetry.rs](../../src-tauri/src/commands/telemetry.rs), `src/lib/bridge/` | **Menengah** | Hilangnya bottleneck JSON `Vec<Vec<f64>>` dan polling idle telemetry. |
| **E6** | `Latest<T>` Worker Pool + `Attempt`/`Seq` + `Effects<E>` | Rune (`latest.rs`, `machine.rs`) | [scanner_v3.rs](../../src-tauri/src/commands/scanner_v3.rs), [analysis.rs](../../src-tauri/src/commands/analysis.rs), `crates/kivi-flashing` | **Menengah** | Bebas race-condition cancel/disconnect, batasan max-4 worker thread, flasher mudah dites. |
| **E7** | Flat `Visible` Tree (`Shown`) + Delta `ModelChangeListener` | Rune (`tree/meta.rs`) + Slint (`adapters.rs`) | [mapTreeModel.ts](../../src/components/editor/mapTreeModel.ts), [MapTreeSidebar.tsx](../../src/components/workspace/MapTreeSidebar.tsx), [useMapStore.ts](../../src/stores/useMapStore.ts) | **Menengah** | Filter instan untuk ribuan node & zero full-recompute saat 1 sel berubah. |
| **E8** | Static Layer Cache + Dirty Rects + `BoxShadowCache` + `OffscreenCanvas` | Slint (`PartialRenderer`, `BoxShadowCache`) + Rune (`damaged.rs`) | [surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts), [waveformCanvasRender.ts](../../src/components/waveform/waveformCanvasRender.ts), [HeatmapTable.tsx](../../src/components/editor/HeatmapTable.tsx) | **Menengah–Tinggi** | Crosshair & drag seleksi 60–120 FPS meski mesh/waveform padat; shadow/glow tidak dihitung ulang tiap frame. |
| **E9** | Region `Tracked<T>` & Opt-In Dev MCP (`KIVI_MCP_PORT`) | Rune (`tracked.rs`) + Slint (`mcp_server.rs`) | `src-tauri/src/AppState` & modul opsional `dev_mcp.rs` | **Menengah** | Checksum/diff terisolasi per region offset & E2E debugging deterministik tanpa DOM scraping. |

---

## 8. Roadmap Eksekusi & Checklist Verifikasi (5 Fase)

Agar risiko regresi terhadap editor maupun prosedur ECU flashing nol, jalankan secara bertahap:

### Fase 1 — Quick Wins Backend & Observability (E1, E2, E3)
1. Pasang `procwatch` di `src-tauri` dan tampilkan ringkasan metrik (`footprint`, `resident`, `fds`, `unaccounted`) di support bundle [crash_diagnostics.rs](../../src-tauri/src/crash_diagnostics.rs). **Ini wajib dikerjakan duluan** supaya semua fase berikutnya punya garis ukur (*baseline telemetry*) objektif.
2. Tambahkan helper guarded `malloc_trim(0)` Linux (`TRIM_MIN_GAP = 30s`, `PROBE_SIZE = 32 KiB`, off-UI thread).
3. Audit seluruh loader DLL sistem Windows (`LOAD_LIBRARY_SEARCH_SYSTEM32`) dan ubah pembuatan pop-out di [window_manager.rs](../../src-tauri/src/window_manager.rs) agar menerima koordinat layar target sebelum `.build()`.
4. **Verifikasi:** Bandingkan metrik `procwatch::snapshot()` (`resident`, `footprint_peak`, `fds`) sebelum & sesudah membuka/menutup ROM + menjalankan `Blind Auto V3`; pastikan tidak ada peningkatan `fds` setelah beberapa kali siklus open/close serial port atau tool window.

### Fase 2 — Jalur Data Cepat & Fisika Motion (E4, E5)
1. Implementasikan binary `extract_map_matrix_raw` (`tauri::ipc::Response` `Float64Array`) berdampingan dengan wrapper bridge tanpa memutus kompatibilitas test JSON lama.
2. Migrasikan pembacaan telemetry UI dari polling `get_latest_telemetry` ke stream `tauri::ipc::Channel`.
3. Porting rumus `Spring(duration, bounce)` dan `Decay` (`rune-motion`) ke TS lalu hubungkan ke `Surface3DView` & `SupercarCluster`.
4. **Verifikasi:** Ukur durasi transfer matriks besar (mis. 64×64 atau tabel besar berulang) via performance mark JS; cek konsistensi animasi kamera 3D di throttle 30/60 FPS vs 120 FPS.

### Fase 3 — State Machine & Worker Pool Anti-Stale (E6)
1. Ekstrak pola `Latest<T>` (worker pool max-4 + `Attempt`/`Seq` + debounce) untuk request search/smoothing/analysis berat di `src-tauri`.
2. Refaktor sub-alur kritis di `crates/kivi-flashing` / `crates/kivi-protocol` menjadi `step(state, event) -> Effects<E>` dengan `Attempt` token sambil menjaga seluruh invariant keamanan (`verified_for_live_hardware: false`, Write Lock, `AFR Auto-Tune Apply` hard-block) tetap tidak berubah.
3. **Verifikasi:** Tambahkan unit test urutan event basi (*out-of-order response*, rapid cancel/disconnect mid-flash, timeout packet dari attempt lama) dan jalankan seluruh `cargo test` di workspace.

### Fase 4 — Flat Tree Virtualization & Delta Model (E7, E9-Tracking)
1. Ubah pipeline filter [mapTreeModel.ts](../../src/components/editor/mapTreeModel.ts) menjadi flat `Visible` index + status `Shown { Hidden, Path, Match }`.
2. Tambahkan event delta granular (`cell_changed`, `row_changed`, `rows_added`, `rows_removed`, `reset`) pada pembaruan map & datalog di store Zustand.
3. Lengkapi dengan region byte tracking (`Tracked<T>`) di `AppState` agar checksum region / preview hanya mengevaluasi range map yang berubah.
4. **Verifikasi:** Benchmark ketikan filter di [MapTreeSidebar.tsx](../../src/components/workspace/MapTreeSidebar.tsx) dengan 1.000+ node map + kandidat blind-scan (`< 16 ms` budget frame).

### Fase 5 — Two-Layer Canvas, Shadow Cache, `OffscreenCanvas` & Dev MCP (E8, E9-MCP)
1. Terapkan layer statis + dirty-rect redraw (`MeshCache` / `WaveformCache`) dan `BoundedEffectCache` (LRU 16 entri + reset saat `devicePixelRatio` berubah) pada [surface3dCanvasRenderer.ts](../../src/components/editor/surface3d/surface3dCanvasRenderer.ts) & [waveformCanvasRender.ts](../../src/components/waveform/waveformCanvasRender.ts).
2. Evaluasi pemindahan rasterisasi mesh `Surface3DView` ke `OffscreenCanvas` dalam Web Worker (`worker-src 'self'` di CSP [tauri.conf.json](../../src-tauri/tauri.conf.json#L28)).
3. Tambahkan endpoint dev-only `#[cfg(feature = "dev-mcp")]` (`KIVI_MCP_PORT`) di `src-tauri` untuk inspeksi `AppState` + `procwatch` saat pengujian otomatis.
4. **Verifikasi:** Ukur *main-thread long tasks* (>50 ms) pada DevTools Performance saat menggeser crosshair telemetry di atas `Surface3DView` dan `KiviWaveform`, serta pastikan build rilis standar tanpa feature `dev-mcp` tidak membuka socket loopback apa pun.
