# Phase 6B-0B · Kualifikasi paritas visual dan workspace

**Keputusan.** Implementasi dan kualifikasi Linux CPU untuk pilot baca-saja
lulus. Milestone tetap parsial sampai pemilik meninjau capture dan perbedaan
desktop yang tersisa. Persiapan Phase 6B-1 tetap menunggu gerbang yang berlaku.

## Baseline dan perubahan produksi

| Repositori | Awal | Hasil |
| --- | --- | --- |
| kiviTuner `migration/lutara` | `461db68fff218dfea2df45dbe61e79a8e7eb79a5`, working tree bersih | Source dalam paket visual `2e0adab1c3c4d4f29a2c4ab7e9e44e9091a3d06c` |
| kiviTuner `main` | `f25511810163dbcf82f96327cab5e9a30da5e8c6` | Komit, aplikasi Tauri, source backend, dan metadata produksi tetap sama |
| Lutara `dev` | `b888f246a4cff2287d54eae4cd3d3a00bfd287e9` | Sinkronisasi roadmap dan checklist lokal. Rilis dev.6 tetap di `cc7b01b` |
| Lutara Web `main` | `fb404de0` | Tetap pada checkpoint yang sama |

Manifest dan kedua lockfile cocok SHA-256 baseline. Profil Linux tetap
`=0.1.0-dev.6`, default features mati, fitur `desktop-cpu, visualization`.
Graph hasil resolusi identik dengan 6B-0, yaitu 140 paket aktif,
135 eksternal. Lockfile memuat 245 paket. Tidak ada dependency baru,
override framework, GPU stack aktif, atau runtime browser dalam pilot.
`#![forbid(unsafe_code)]` berlaku pada crate pilot.

Shell fixed tabs, rail teks, highlight Hex berlebihan, dan panel Inspector
permanen digantikan. Bukti, cache, target, dan produk Tauri historis
dipertahankan. Penyimpanan untuk scope pengembangan sekitar 29,05 GB
setelah capture. Folder bukti mencakup iterasi awal dan final, sedangkan
target produksi Tauri yang telah ada berada di luar hitungan itu.

## Audit dan visual

Rujukan memakai `KiviMenuBar`, `ActivityRail`, `MapTreeSidebar`,
`WorkspaceTabBar`, `HeatmapRow`, `HexdumpView`, `HexdumpToolbar` dan
`KiviWaveform`, ditambah token CSS serta panduan produksi. Capture 6B-0
memperlihatkan dropdown berbingkai, rail teks, grid linear dan Inspector
selalu tampil. Implementasi berikut mengikuti hierarki kiviTuner:

| Area | Implementasi native dan batas |
| --- | --- |
| Menu dan rail | Menu tujuh grup dengan palette chrome lokal, logo, versi, status CRC, delta dan ROM. Rail ikon 16 px punya nama aksesibel dan tombol tema di bawah. Perintah yang belum didukung dinonaktifkan. Chevron dan mekanisme pembukaan standar dev.6 tetap terlihat. |
| Explorer dan dokumen | Pencarian nama, grup atau alamat; filter kategori, collapse, dan pilihan map. Sample ROM, ROM tanpa definisi, dan ROM dengan definisi memakai state eksplisit. Tab muncul ketika view dibuka. Inspector tertutup secara default. |
| Matrix | `DataGridSource` dengan posisi row-major, sumbu ordinal, mode stock/comparison dan raw/engineering, heatmap klasik, dan amber untuk perubahan. Main Fuel 8 × 12 memakai offset 0x0400 dan skala backend yang sama dengan fixture React. Mode Cells mempertahankan daftar lama. |
| Hex | `HexView` read-only, goto, pencarian 1–16 byte, pitch 8/16, diff, ASCII adaptif, interpretasi U8/U16/U32/F32 dan BE/LE. Rendering memakai caret dan range aktual. Hex/Dec mengubah readout interpretasi. |
| Waveform | ROM aktual secara offline, rentang awal 0–1024 dan 8-bit; mode 16-bit BE; pan dan zoom tombol. Min/max per bin mempertahankan spike, dengan paling banyak 384 bin dan 16 KiB input per view. Replay emulator tetap sebagai view terpisah. |
| Desain | Carbon Dark dan Lab Light, rail 44 px, Explorer 264 px, panel sekunder opsional. Iterasi tangkapan memperbaiki kontras heatmap, lebar kolom matrix, posisi footer Hex dan alignment empty state. Font native masih Liberation Sans. |

Probe Tauri dimulai melalui Xvfb dan DBus dengan Vite localhost, software GL
dan DMA-BUF WebKit dimatikan per proses. Pemeriksaan 10 detik menemukan
window utama viewable 1280 × 800 dengan visual depth 32 dan window helper
10 × 10. Capture root dan capture yang menargetkan window utama sama-sama
hitam. Peringatan konfigurasi memori WebKitGTK tetap muncul. Bukti ini
mempersempit masalah di luar pemilihan window helper atau capture terlalu
awal, tetapi belum memisahkan transparansi/compositor dari inisialisasi
WebKit. Tidak ada perubahan pada source produksi untuk probe.

Paket visual membandingkan keterbacaan, struktur, dan data pada 1280 × 800,
compact 640 × 480, dan expanded 1440 × 900. React Chromium benar-benar
memuat ROM stock 64 KiB dan empat definisi sintetis melalui handler yang
ada. Pasangan Hex membuka offset 0x0400. Pasangan waveform memakai ROM dan
range 0–1024 yang sama. Font, cara menampilkan trace, jumlah row terlihat,
chrome dan status verifikasi berbeda. Referensi menu berasal dari capture
panduan historis. Dialog keselamatan native disajikan tersendiri.
Probe Tauri hitam ditempatkan di folder kegagalan, terpisah dari capture
React dan Lutara.

[Inventaris paritas](../PARITY.md) · [Token dan density](../DESIGN.md) ·
[Ledger framework](../MIGRATION.md#phase-6b-0b-feedback)

## Pengujian dan performa

Gerbang `KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`
lulus dengan **20 tes pilot dan 54 tes backend**. Format, Clippy
`-D warnings`, dan build release lulus. Relink release final 5,30 s.
Oracle CPU dan dua pengulangan suite menangkap **12 frame dark identik
byte demi byte**. Tes mencakup seleksi map, filter dan pencarian melalui
dispatch, tab, tema, resize, offset dan caret, safety dan decimation.

Xvfb membuktikan menu keyboard membuka matrix native, resize fisik ke
640 × 480, dan window pada skala X11 1,25 dengan target 1500 × 950.
Dua jendela kandidat mencatat nol frame tambahan selama masing-masing
lima detik idle dan mengembalikan state window saat shutdown. Run skala 1
mencatat satu thread dan RSS/PSS 17.424/12.644 KiB setelah resize dan aksi
input. Skala 1,25 mencatat 22.784/17.546 KiB pada window lebih besar.
Observasi pertama dari launcher sekitar 50 ms dengan polling kasar.

Tiga pasang benchmark release headless 1200 × 760 memakai fixture sama,
Rust 1.100.1 dan target build yang sama. Konten yang digambar berubah.
Angka dalam mikrodetik, median dan rentang.

| View | Rakit scene 6B-0 → 6B-0B | Raster hangat 6B-0 → 6B-0B | Frame tetap 6B-0 → 6B-0B |
| --- | --- | --- | --- |
| Matrix / Maps | 2.217 → 1.833 [1.799–1.834] | 3.804 → 2.865 [2.695–3.013] | 237 → 189 [187–190] |
| Hex | 2.446 → 3.525 [3.509–3.538] | 4.467 → 3.842 [3.704–4.040] | 292 → 206 [205–213] |
| Waveform | 975 [972–983] | 1.594 [1.579–1.716] | 90 [89–91] |
| Replay | 2.878 → 3.925 [3.916–3.961] | 1.650 → 1.834 [1.757–1.841] | 130 → 152 [151–152] |
| Safety | 659 → 2.313 [2.310–2.314] | 1.096 → 1.003 [895–1.054] | 81 → 85 [85–87] |

Waveform merupakan view baru. Chrome, kontrol dan teks menambah pekerjaan
rakit scene Hex, Replay dan Safety. Pengukuran tidak mengatribusikan seluruh
delta ke satu fungsi. Benchmark reload tidak mengukur idle native.

- Frame pertama headless 8.483 → 8.675 µs. Perpindahan Maps → Safety
  1.849 → 1.941 µs.
- Median RSS/HWM 12.960 → 13.232 KiB dan PSS 10.613 → 10.971 KiB.
  Binary stripped 6.789.904 → 6.874.080 B (+84.176 B, 1,24%).
- Glyph cache 414 entri / 19.641 B dengan satu eviksi pada suite.
  Batas Lutara tetap 512 entri / 256 KiB.
- Paket `kiviTuner-Lutara-Phase6B0B-Visual-Parity.zip` berisi 55 file,
  5.578.893 B. SHA-256
  `518fada6e799c169dd66ce8b430ecbf47b7e55e7cfb9d37860dfc8f85566bf83`.
  `INDEX.md` dan manifest memberi ukuran piksel, metode capture, pasangan,
  source commit dan dependency pin. Bukti mentah lokal berada di
  `docs/migration/phase-6b-0b-evidence/`.

Pemeriksaan awal resource sempat menolak preflight 8 GiB. Run supervised
kemudian lulus preflight untuk tes dan build. Pemeriksaan incremental
terakhir hanya membangun ulang crate pilot pada target hangat dengan satu
job, offline dan timeout 80 s saat RAM tersedia sekitar 8,33 juta KiB.
Tidak ada perubahan konfigurasi host atau pembersihan cache.

## Checklist, rollback, dan urutan

- [x] Shell, rail, explorer, tab, matrix, Hex dan waveform baca-saja.
- [x] Tema light/dark, layout compact/expanded, capture dan pasangan nyata.
- [x] Backend, main, kedua lockfile, dan pin publik dev.6 dipertahankan.
- [x] Regresi, benchmark berbatas, isolasi fitur dan sinkronisasi roadmap.
- [ ] Persetujuan visual pemilik, paritas Tauri desktop dan pengukuran
  workload yang setara. Menu hover-switch, shortcut lengkap dan tooltip
  tetap terbuka. Native menubar dev.6 mempertahankan chevron.
- [ ] Workflow produksi untuk import, advanced workspace/split, interaksi
  langsung pada plot, dan kontrol desktop lengkap. Pilot membuka fixture
  sintetis, bukan file produksi. Windows, macOS dan Linux fisik tetap
  mengikuti gerbang platform yang terpisah.

Rollback dengan revert komit checkpoint pada cabang migrasi atau pakai
`461db68fff218dfea2df45dbe61e79a8e7eb79a5` sebagai anchor checkout
tersendiri. Pin dan lockfile tetap sama. Setelah review yang berlaku,
lanjutkan 6B-1 untuk shadow RAM, history, dirty state, diff transaksional
dan revert atomik pada data terisolasi. Lanjutkan 6B-2 untuk XDF/BIN besar,
6B-3 untuk split/docking, dan 6B-4 untuk benchmark Tauri–Lutara yang setara.
4D Gallery & Lab tetap tertunda. Gerbang fisik Phase 5, EXP-6 dan
kematangan rilis Phase 7 tetap terbuka.
