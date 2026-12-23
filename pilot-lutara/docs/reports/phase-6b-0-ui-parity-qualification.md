# Phase 6B-0 · Kualifikasi Native UI Parity & Design System

## Lingkup dan keputusan

Pilot independen kini memakai hierarki antarmuka kiviTuner untuk enam tampilan
baca-saja. Cakupan paritas desktop penuh tetap terbuka. Persetujuan visual
pemilik menunggu tinjauan paket. Phase 6B-1, Gallery & Lab, eksperimen perangkat
dan penulisan ECU berada di luar checkpoint ini.

| Dimensi | Status |
| --- | --- |
| Implementasi | Shell responsif, dua tema, navigasi menu dan tab, metadata ROM, DataGrid, HexView, replay, status dan dialog batas sesi. |
| Kualifikasi teknis | Lihat hasil pengujian dan capture di bawah. |
| Visual pemilik | Menunggu persetujuan. |
| Platform fisik | Belum diuji. Lingkup Linux di bawah hanya CPU headless dan Xvfb. |
| Performa dan energi | Pengukuran CPU Linux yang dibatasi pada fixture. GPU fisik, energi dan pembandingan desktop Tauri tetap terbuka. |
| Lisensi dan produksi | Pin dev.6 dan aset kiviTuner yang sudah ada. Font native menggunakan font lokal yang telah dipakai pilot. Kesiapan rilis produksi tetap terpisah. |

## Baseline dan penyimpanan

- Baseline migrasi `e2e9c43f2348f28e5f774761d27f218081453e36`, produksi
  `f25511810163dbcf82f96327cab5e9a30da5e8c6`.
- Lutara `v0.1.0-dev.6` menunjuk ke `cc7b01b6098dad8f437432ad83c913a2018fe020`.
  Website tetap di `fb404de0`.
- Kerapian dipusatkan pada source pilot. Shell tab demo, palet lama dan
  kartu metadata internal digantikan. Artefak lama dan file produksi
  dipertahankan. Ukuran alokasi awal pilot 147.456 B.
- Root `Cargo.lock` SHA-256
  `20eedbffc50ea295b07a4d15a5b6b7da931eb2f92f81dd6010f20db04ada13e2`.
  Lock pilot
  `4ce3d130be4d8bc92fd83eb825caaec49071915696ca1c9e7ff67bdb265c7b07`.
  Kedua manifest dan metadata produksi diperiksa terpisah.
- Build menggunakan satu job, lockfile, cache lokal dan mode offline.
  Rust 1.100.1 dipasang berdampingan setelah pemeriksaan awal memilih
  1.99.1. Pengecualian versi hanya digunakan pada diagnosis awal.
  Binary baseline dan kandidat mencatat Rust 1.100.1 (`20ddd0171`).
  Build release yang mengompilasi dependensi memakan 6 m 53 d. Rakit ulang
  setelah iterasi visual memakai cache build.

## Audit visual dan arsitektur

Source `App.tsx`, `KiviMenuBar`, `ActivityRail`, `WorkspaceTabBar`,
`MapTreeSidebar`, `InspectorSidebar`, `WorkspaceViewport` dan `StatusBar`
menetapkan hierarki menu, panel, tab, area kerja dan status.
`styles/globals.css`, `styles/fonts.css`, konfigurasi Tailwind, dan
`useThemeStore` menetapkan Carbon Dark, Lab Light, tipografi dan token status.
Simple/Adv pada browser mengubah cara pencarian Explorer. Pilot membawa
densitas ringkas dan menyisakan pencarian serta docking lanjutan.
[Token aktual](../DESIGN.md) · [Inventaris paritas](../PARITY.md)

| Tampilan | Cakupan native |
| --- | --- |
| Overview | Proyek ROM sintetis, ukuran, cakupan definisi, CRC, hash, selisih dan jumlah replay. |
| Config & Definitions | Empat definisi keyed, kategori, dimensi, tipe dan offset. |
| Calibration Maps | DataGrid baca-saja dengan nilai stock/komparasi dan delta dari adapter backend. |
| Hex Inspector | Offset, heksadesimal, ASCII pada ruang cukup, highlight dan state inspeksi. |
| Telemetry Replay | Seri deterministik dan heatmap aktivitas replay emulator. |
| Safety Scope | Sumber data, batas sesi, status koneksi dan penolakan operasi write. |

`app.rs` memiliki state dan routing. `shell.rs` memakai API publik
`Column::shell`, `Row::menu_bar`, `Row::tabs`, `Row::status_bar` dan
`Overlay::dialog`. `views.rs` memasang tampilan aktif. Saat berpindah atau
merelayout grid, aplikasi mengambil state publik dari ekspor hierarki.
Hex menggunakan snapshot semantik mandiri. Tidak ada cache global, loop
polling atau lapisan IPC baru. `fixture.rs` serta pemrosesan backend
`kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry` tetap dipakai.

Kandidat tetap `=0.1.0-dev.6` dengan `desktop-cpu` dan `visualization`
serta default features nonaktif. Graph Linux memuat 140 paket aktif (135
eksternal dan 5 lokal). Lockfile memuat 245 paket (240 registry). Enam
paket Lutara dalam graph consumer memakai versi registry yang sama. Graph
aktif tidak memuat wgpu, Tauri, Wry atau WebKitGTK. Cabang native memakai chrome OS dan font lokal.
Browser mempunyai chrome frameless, menu platform dan Google Sans WOFF2.
Grid native saat ini menunjukkan daftar sel, sedangkan produksi mempunyai
editor matriks, split dan 3D. Gap tersebut tidak membutuhkan fork atau
penggantian pin untuk checkpoint ini.

## Visual dan batas platform

Paket `kiviTuner-Lutara-Phase6B0-Visual-Parity.zip` memuat capture native,
referensi React dan dokumentasi, serta contact sheet dan manifest.
Capture Chromium berasal dari source React dalam mode browser. Percobaan
Tauri/WebKitGTK di Xvfb menghasilkan jendela 10 × 10 dan peringatan
konfigurasi memori WebKit, tanpa frame yang layak dibandingkan.
Capture yang disimpan dari panduan memiliki metadata ukuran dan asal.
React Chromium juga menampilkan Hex dan waveform dengan ROM 64 KiB
yang identik menurut SHA-256. Posisi byte awal, definisi yang dimuat, dan
kontrol yang tersedia berbeda. Iterasi visual native mengoreksi label ROM
yang terpotong, padding panel, lebar tab, dialog satu baris yang melampaui
batas, dan kolom ASCII. Review memakai PNG asli tanpa pengubahan piksel.
Komposisi, hierarki warna dan toolbar dapat dibandingkan. Perbedaan
data, font, rasterizer, chrome, dan workflow mencegah persyaratan
pixel equality atau klaim paritas desktop menyeluruh.

Windows dan macOS fisik, Linux X11 DRI3 dan Wayland, clipboard Wayland,
IME IBus/Fcitx5, Orca/AT-SPI, pergantian DPI monitor, recovery device,
DX12, Metal dan `dispatch 0.2.0` tetap terbuka. Tidak ada akses hardware
yang digunakan. Perbandingan GPU tidak dijalankan pada profil CPU ini.

## Pengujian, performa dan penyimpanan akhir

`KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`
lulus. **16 tes pilot dan 54 tes domain** lulus. Format, Clippy dengan
`-D warnings`, dan build release lulus. Rakit ulang release dari cache
pada source akhir selesai dalam 4,01 d. Delapan capture dark, termasuk
menu dan dialog, berulang identik byte demi byte. Oracle CPU menghasilkan
piksel yang sama dengan jalur incremental yang sudah dipriming.

Tiga pasangan eksekusi release pada fixture dan viewport CPU yang sama
(1200 × 760). Nilai di tabel memakai median dan rentang sampel, dalam µs.
Komposisi dan jumlah piksel yang dicat berubah dengan shell.

| Tampilan | Rakit scene sebelum → sesudah | Render hangat sebelum → sesudah | Frame tetap sebelum → sesudah |
| --- | --- | --- | --- |
| overview | 3,720 [3,674–3,724] → 3,266 [3,240–3,311] | 1,959 [1,944–2,114] → 1,169 [1,164–1,375] | 92 [92–92] → 122 [118–128] |
| config | 1,471 [1,466–1,487] → 915 [909–920] | 1,556 [1,530–1,886] → 1,081 [1,066–1,118] | 99 [99–103] → 86 [85–86] |
| maps | 1,947 [1,920–1,963] → 2,190 [2,188–2,194] | 4,782 [4,714–4,934] → 3,675 [3,642–3,810] | 201 [200–204] → 237 [229–239] |
| hex | 3,825 [3,805–3,853] → 2,445 [2,431–2,465] | 5,566 [5,466–5,608] → 4,505 [4,407–4,599] | 211 [210–216] → 294 [290–298] |
| telemetry | 4,158 [4,134–4,231] → 2,867 [2,854–2,881] | 1,583 [1,421–1,698] → 1,687 [1,621–1,688] | 109 [106–113] → 135 [130–139] |
| safety | 1,014 [1,004–1,035] → 658 [653–666] | 1,257 [1,197–1,417] → 1,136 [1,043–1,283] | 75 [74–75] → 82 [81–85] |

- Perpindahan Maps → Safety **1.911 → 1.930 µs**. Layout baru
  **170–268 µs** berdasarkan median per tampilan. Frame pertama headless
  kandidat **8.491 µs** (rentang 8.489–8.822). Baseline tidak mengukur
  interval startup headless yang sama.
- RSS/HWM median **12.672 → 12.884 KiB**. PSS median
  **10.672 → 10.839 KiB**. Binary stripped **6.689.824 → 6.789.904 B**
  (+100.080 B, sekitar 1,5%). Binary release utuh
  **9.342.152 → 9.468.968 B**.
- Frame ulang yang dipriming **82–294 µs**. Hex bertambah 83 µs dan
  Maps 36 µs pada median. Scene komposit membawa lebih banyak node dan
  chrome; biaya refresh manual ini berbeda dari idle. Raster hangat Hex
  turun dari 5.566 ke 4.505 µs. Probe belum memisahkan biaya setiap
  operasi hash atau paint.
- Cache glyph **508 entri / 25.863 B** pada probe, dengan 508 rasterisasi
  dan 0 eviksi. Batas yang tetap berlaku 512 entri / 256 KiB.
- Xvfb CPU mempresentasikan 1200 × 760, resize 640 × 480, fokus keyboard,
  serta 1500 × 950 pada skala X11 1,25. Kedua jendela kandidat mencatat
  0 frame tambahan pada jendela idle 5 detik. Resize dan Tab menghasilkan
  tiga frame total pada run skala 1. Shutdown melepas state window.
  Hanya satu thread proses pada sampel sebelum keluar. Startup native
  terpantau sekitar 50 ms pada dua run kandidat. Sampling proses dan
  kondisi startup membuat angka itu observasi kasar, tanpa kesimpulan
  percepatan terhadap Tauri. Skala glyph dinamis monitor fisik tetap terbuka.
- Scope penyimpanan pengembangan yang disupervisi mencatat **28.405.366.784 B**
  setelah capture mentah, sebelum arsip akhir. Scope berisi repositori
  Lutara, cache Cargo dan toolchain, target pengembangan serta bukti pilot.
  Target produksi Tauri yang sudah ada ditangani terpisah. Tidak ada
  pembersihan target atau bukti historis. RAM tersedia sekitar 10,76 GB
  pada preflight pengukuran akhir dan disk sekitar 141,25 GB.
- Paket visual **4.863.171 B** terverifikasi, termasuk setiap isi dalam
  manifest SHA-256. SHA-256 paket
  `5c8a9766c25edb3bf9f15103dce22c743b03dd228d79e0adc961d542bd2a0bfd`.
  Capture utama berlabel `native-dark/03-maps.png`,
  `native-light/04-hex.png`, `native-dark/08-scope-dialog.png` dan
  `xvfb/focus.png`. Bukti lokal dipertahankan di
  `docs/migration/phase-6b-0-evidence/`.

## Checklist kualifikasi

- [x] Audit source dan runtime React, serta probe Tauri/Xvfb yang tercatat.
- [x] Token dan shell native, enam tampilan baca-saja, adapter backend lama.
- [x] Privasi fixture, pin dev.6, manifest dan lockfile, source produksi.
- [x] Kualifikasi Linux CPU, determinisme, resize, fokus, efisiensi terukur.
- [x] Capture aktual, indeks, inventaris paritas dan pemilik gap.
- [x] Roadmap dan checklist Phase 6B disinkronkan. Gallery & Lab tetap tertunda.
- [ ] Frame Tauri/WebKitGTK desktop yang dapat dibandingkan dan benchmark
  workload produksi yang setara.
- [ ] Owner visual acceptance, workflow lintas platform dan paritas editor.

Komit source kiviTuner terakhir dalam paket
`f2e0074b7f23442da7d33d2a7d5ed37f792d17ea` pada `migration/lutara`.
`main` produksi tetap `f255118`. Pembaruan roadmap/checklist Lutara berada
di `dev`, dengan checkpoint dokumentasi `8c8ba7d`. Tidak ada patch framework
untuk membuat pilot bekerja di luar API dev.6.

## Rollback dan urutan berikutnya

Revert komit checkpoint pada `migration/lutara` atau reproduksi
`e2e9c43f2348f28e5f774761d27f218081453e36` pada checkout terpisah.
Pin, lockfile, dan produksi `main` tetap menjadi titik pemulihan.

- [ ] Tinjau paket visual dan terima/hash referensi yang sesuai.
- [ ] **6B-1** Hubungkan transaksi shadow RAM pada sintetis atau file
  terisolasi. Uji validasi, undo/redo, dirty state, diff dan revert atomik
  sebelum perubahan workflow lebih luas.
- [ ] **6B-2** Uji XDF/BIN besar, indeks, pencarian dan virtualisasi.
- [ ] **6B-3** Lanjutkan split, docking dan workspace profesional.
- [ ] **6B-4** Ukur Tauri dan Lutara dengan workload setara serta uji rollback.

[Rencana migrasi kumulatif](../MIGRATION.md) · [Catatan kerja](phase-6b-0-task-record.md)
