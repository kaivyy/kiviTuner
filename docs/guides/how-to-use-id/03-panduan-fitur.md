# Bagian E: Panduan Lengkap Setiap Fitur kiviTuner

---

## 1. Smart Open / Import, Verifikasi Pasangan & Compatibility Grade

1. Buka `File -> Smart Open / Import...` (`Ctrl+Shift+O`) atau jatuhkan file (`.bin`, `.rom`, `.ori`, `.mpc`, `.hex`, `.s19`, `.0pa`, `.vbf`, `.phf`, `.sgo`, `.frf`/`.odx`, `.xdf`, `.a2l`, `.dam`, `.kp`, `.ols`, `.xml`, `.ini`, `.kiviproj`, `.csv`) langsung ke area dropzone. Kontainer *sparse* multi-segmen (`.hex`/`.s19`/`.vbf`/`.sgo`/`.frf`) menampilkan peringatan eksplisit saat celah alamat diisi `0xFF` atau melewati batas rekonstruksi flat (`32 MiB` / `64 MiB`).
2. Saat ROM dan definisi dimuat bersamaan, kiviTuner menjalankan:
   - **Pair Verification:** Memeriksa apakah setiap alamat peta di definisi menghasilkan nilai halus (`Smooth`), konstan (`Flat Constant`), kosong (`Blank 0xFF`), acak/kode mesin (`Noisy / Code`), memiliki sumbu tak monoton (`Axis Invalid`), atau melewati ukuran ROM (`Out of Bounds`).
   - **ECU Identity Reconciliation & Provenance:** Mengidentifikasi keluarga ECU, arsitektur MCU (`code_xref`), serta mengevaluasi **Compatibility Grade (`A–F`)** dan diagnostik **Evidence Provenance Drawer**. Status `Conflict` atau `Unknown` menahan kandidat keluarga yang bertentangan agar tidak tampil sebagai terkonfirmasi; kontainer terenkripsi (seperti `.rwd` Honda HDS) dilaporkan sebagai `EncryptedUnsupported` tanpa dekripsi paksa.
3. Jika terjadi ketidakcocokan, konflik identitas generasi ECU, atau file `.xdf` memerlukan kata sandi, **Smart Import Confirmation Modal** akan menahan penerapan definisi agar Anda dapat memilih: membatalkan (`Cancel`), pindah ke `Discovery Scanner`, atau tetap memuat definisi secara diagnostik (*Force Apply*).

---

## 2. Map Explorer, Mode Simple/Advanced, Rekonsiliasi & Coupled Maps

- **Mode Pemula (`Simple`) & Pencarian Lanjut (`Adv`):** Secara default Map Explorer terbuka dalam mode **Simple** yang bersih (kotak pencarian nama/folder/alamat hex, satu tombol **`Filters`** popover, dan penghitung peta terfilter). Klik **`Simple / Adv`** untuk mengaktifkan bantuan sintaks kueri boolean (`AND`, `OR`, `NOT`, tanda minus `-idle`, kutip frasa, prefiks `cat:`, `kind:` termasuk `kind:2d`/`kind:1d`/`kind:1x1`, `unit:`, `addr:`, `source:`, `status:`).
- **Popover `Filters` & Ringkasan Filter Aktif:** Klik **`Filters`** untuk memilih sumber (**All / Defs / Blind / Custom**), dimensi (**2D / 1D / 1x1**), filter **Status & Review** (*Issues Only*, *Conflicts*, *Stale Verification*, *Auto Drafts*, *Modified Only*, *Verified OK*), kotak **Only maps with edited ROM bytes**, serta **Visibility Level** (`All` / `<= Lv` / `= Lv 0-10`). Lencana aktif dan tombol **`Reset`** satu klik mereset seluruh filter seketika.
- **Identitas Kanonik, Anti-Duplikat & Resolusi Konflik Multi-Sumber:** Memuat XDF, A2L, DAMOS, ECU XML, KP, INI, `.kivi.json`, maupun Blind V3 di workspace yang sama menggabungkan sumber yang kompatibel ke satu identitas kanonik (`wmap:...`) dan mencatat perbedaan layout/scaling/axis sebagai lencana **Conflict**. Di dock kanan `Inspector -> Sources & Conflicts`, Anda dapat menyalin `Canonical Key`, memeriksa status verifikasi berbasis revisi (`Stale` otomatis saat byte/sumbu berubah, lengkap tombol `Re-verify Workspace`), membandingkan seluruh sumber terpasang, serta menyelesaikan konflik secara eksplisit (`Use <sumber>` atau `Keep Alternate`).
- **Navigasi Keyboard & Aksi Per Peta:** Gunakan panah `Up/Down/Left/Right` + `Enter` pada pohon (`role="tree"`), sorot baris untuk memunculkan tombol hover (`Split Pane`, `Map Properties`, `Hapus`), atau klik **`Unload`** untuk melepas definisi eksternal sambil menjaga ROM dan peta `Blind`/`Custom` tetap utuh. Item dengan gembok kuning menandakan **`Read-Only` (`baseflags 0x02`)**.
- **Coupled Maps (`Inspector` dock kanan):** Hubungkan peta *Master* ke *Slave* paralel (misalnya menyelaraskan koreksi antar bank) dengan mode pengikatan di bagian `Coupled Maps`.

---

## 3. Editor 2D Heatmap Matrix, Kurva 1D & Axis Rescale

![Editor Heatmap Matrix 2D dan Split 3D](assets/layout_split3d_1440x900_dark.png)

- **Edit Nilai & Matematika Sel:** Pilih satu sel atau seret area blok, lalu gunakan toolbar atau shortcut:
  - `+` / `-` (`Fine Step`), `PageUp` / `PageDown` (`Coarse Step`), atau tombol `LSB`.
  - `=` (`Set Fixed Value`), `%` / `P` (`Scale Percentage`), `Paste Special` (`Add`, `Multiply`, `Raw Hex`).
  - `S` (`Smooth 3x3`), `I` (`Bilinear 2D`), `H` (`Horizontal`), `V` (`Vertical`), `O` (`Outer Linear`), `C` (`Cubic Catmull-Rom`).
  - `Flip H`, `Flip V`, `Mirror`, `Transpose` (`Swap X/Y`), serta **`Axis Rescale`** untuk menyusun ulang breakpoint sumbu X/Y.
- **Tampilan Angka & Palet Warna:** Pilih `Engineering`, `Raw Hex`, `Raw Dec`, `Delta vs Base`, atau `% Delta vs Base` serta 4 palet (`Classic`, `Thermal`, `Spectrum`, `Mono`).
- **Kurva 1D (`CurveProfileChart`):** Otomatis tampil di atas grid 1xN untuk melihat profil kurva *Live* terhadap garis referensi *Stock*.
- **Sync Group & Hit Trail:** Jika peta tergabung dalam `Sync Group`, aplikasi meminta konfirmasi sebelum propagasi ke peer. Aktifkan **`Hit Trail`** saat terhubung ke telemetry untuk menyorot sel yang dilewati mesin.

---

## 4. Editor Scalar 1x1 & Sakelar Bitmask Flag (`ScalarFlagEditor`)

![Editor Scalar Constant 1x1](assets/editor_scalar_1440x900_dark.png)

- **1x1 Scalar Constant:** Parameter seperti limiter RPM menampilkan input angka terkalibrasi, langkah `-/+`, `Raw Hex`, `Raw Dec`, `Binary`, serta garis **Stock Baseline** & persentase delta.
- **1x1 Bitmask Flag & Lookup Table:** Bila definisi memakai `XDFFLAG` / `bit_mask` / lookup table, tampil **Flag Mask Switch** khusus per bit dan dropdown preset **`Lookup`** (flag `0x04` menonaktifkan ketik angka bebas agar hanya pilihan sah yang terpakai).

---

## 5. Surface 3D Mesh View (`Split 3D` & `Full 3D`)

- Putar kamera (`Left Click + Drag`), pan (`Right/Middle/Shift+Drag`), zoom (`Scroll`), ganti sudut cepat (`Iso`, `Top`, `Side`, `Front`), ubah mode render (`Mesh`, `Wireframe`, `Bars`), tampilkan **Cage** dan **Ghost Stock Overlay**.
- Aktifkan **`Drag Z Vertex`** (atau tahan `Alt+Drag`) untuk menarik puncak/cekungan peta langsung secara grafis di 3D.

---

## 6. Hexdump Pro & Inspector Change Ledger

![Tampilan Hexdump Pro dan Inspector Sidebar](assets/dock_inspector_1440x900_dark.png)

- Atur lebar kata (`8b`, `16b`, `32b`, `F32`), format (`Hex`/`Dec`), signedness (`±`), Live Scale (`* Factor + Offset`), dan lebar kolom (`8B`..`32B` atau `W`/`M`).
- **Edit & Pencarian:** Cari byte hex (`DE AD`), pola wildcard bertopeng (`DE ?? 10`), atau teks ASCII (`"BOSCH"`), aktifkan **`Diff`** untuk menyorot perubahan, atau klik-ganda sel mana pun untuk edit byte langsung (masuk ke `Change Ledger` & riwayat Undo persisten saat restart).
- **Promosi Peta Manual (`Create Map` / `K`):** Sorot blok byte di grid hex lalu tekan `K` atau **`Create Map (K)`** untuk langsung menjadikannya definisi tabel tanpa XDF.
- **Inspector Change Ledger, Savepoints & Map Annotations:** Di dock kanan `Inspector`:
  - Klik baris klaster byte di `Change Ledger` untuk langsung melompat ke alamatnya di Hex Viewer.
  - Catat snapshot versi terkompresi di `Project Versions`, simpan/muat proyek `.kiviproj`, buat **`Quick Savepoints`** instan lengkap tombol `Restore` dan **`HTML Report`** *(khusus build desktop)*, serta simpan catatan teknis per peta di bagian **`Map Annotation`** (`Save Note`).

---

## 7. 2D Binary Waveform Explorer

![2D Binary ROM Waveform Explorer](assets/layout_waveform_1440x900_dark.png)

- Mode visualisasi biner cepat untuk mengenali peta secara visual dari pola gelombang byte meskipun tanpa file XDF.
- Atur **8-Bit / 16-Bit** (`B`), **LE / BE** (`E`), dan **Pitch** (`[` / `]`, misal 8/12/16/20/32 byte). Seret rentang mencurigakan menggunakan tool **Select Range** (`Shift+Drag`), lalu klik **`Extract Map`** di toolbar atas viewport untuk mempromosikannya ke Map Explorer.

---

## 8. ECU Firmware Memory Map & Code XREF (`Memory Map`)

![ECU Firmware Memory Map](assets/layout_memory_map_1440x900_dark.png)

- Memetakan komposisi ROM menjadi **Executable Code**, **Calibration Zones** (mapped vs unmapped), **Boot / Checksum**, **Encrypted / Compressed**, dan **Blank (0xFF)**.
- Gunakan filter tab `All / Calibration / Code / Boot / High Entropy / Blank` pada tabel `Structural Segments` (10 baris per halaman / ukuran kustom) beserta tombol pintas `Hex` dan `Wave`.
- Di bagian bawah (khusus build desktop), **Code & Cross-Reference Explorer** menampilkan blok firmware, referensi silang kode, dan deteksi zona RSA.

---

## 9. Discovery Scanner (`ScannerDrawer`) & Calibration Workbench (`Ctrl+Shift+W`)

- **ROM Discovery Scanner (dock kanan):** Memuat 3 tab pemindaian: **Auto-Scan V3**, **Heuristics** (`Strict`/`Balanced`/`Aggressive`), dan **16-bit Win**. Di `Auto-Scan V3`, atur opsi 1D/8-bit/32-bit/`Include Flat`, beri status review **Confirm** / **Reject** (`ManualReviewed`, tersimpan otomatis di sesi workspace & `.kiviproj`), lihat kecocokan silang dengan definisi aktif (**Blind-to-Definition Cross-Match**), lalu impor kandidat tervalidasi tanpa duplikat ke `Map Explorer` atau ekspor definisi ke `.xdf`/`.kivi.json`/`.ini`/`.kp`/`.xml`. Progress dan hasil `Auto-Scan V3` tetap tersimpan saat panel ROM Discovery ditutup-buka kembali dan berbagi cache dengan tab `Auto-Scan` di `Calibration Workbench` selama ROM aktif tidak diganti.
- **Calibration Workbench (6 Tab):**

| Tab | Fungsi Utama |
| --- | --- |
| `Auto-Scan` | Blind Auto V3 uncapped (`max_tables=None`) untuk ECU modern besar (2–8 MiB) |
| `A2L / DAMOS / XDF` | Import file `.xdf`/`.a2l`/DAMOS/`.ols`/`.xml` (EcuFlash `<include>`, RomRaider `<ecus><ecu_struct>`, DQ250)/`.ini`/`.kp` (`0x83`/v1–v3; catatan: A2L & DAMOS berstatus baca-saja), merge definisi, XDF Include/Merge, ekspor `.xdf`/`.xml`/`.ini`/`.kp`/`.ols` (`.ols` khusus desktop), cek referensi sirkular, Batch Tools |
| `Similar & Migration` | Mencari alamat peta yang berpindah (*migrated maps*) antar versi software ECU berbeda |
| `Auto Checksums` | **`Auto-Detect Moto (10)`**, **`Auto-Detect All OEM (56)`**, **`Blind Checksum Sweep`**, diagnostik jujur (`PartialReadMissingDescriptors` / `UnsupportedFamily`), **External Checksum Plugins (PE32 statis / CLI JSON)**, **Bosch EDC17 TriCore CRC-32C**, **XDF `<XDFCHECKSUM>`**, & **Custom JSON Plugin** |
| `Edit & Scaling` | Operasi matriks dan pemecah faktor/offset persamaan kalibrasi |
| `ECU Tools` | Fingerprint & Rekonsiliasi Identitas ECU (`Confirmed`/`Tentative`/`Conflict`/`Unknown`) + Decoder VIN, **OEM Seed/Key Calculator** *(12 algoritma — offline only; `0/12` teruji ECU fisik)*, **Motorcycle Write-Boundary Guard**, Ekspor & **Inspeksi Segmen Sparse `.hex`/`.s19` (pengungkapan span & celah `0xFF`)**, **Verify EOF CRC32**, **BSL Multi-BIN Stacker (`.bsl`)**, **Partial-Read BIN Merger**, Stock Hash Registry Check, **Ostrich 2.0 EPROM Emulator**, dan **12-Domain Multi-ECU Capability Matrix** |

![Tab Auto Checksums (56 OEM Engines)](assets/modal_workbench_checksums_1440x900_dark.png)

> [!CAUTION]
> **Status Validasi Seed-Key (`SecurityAccess`) — Belum Teruji di Hardware ECU Fisik (`0 / 12`):**
> - Seluruh **12 algoritma Seed-Key** yang tampil pada `ECU Tools` (`verified_for_live_hardware: false`) hanya diverifikasi secara offline/unit test (baru `vag_sa2` yang memiliki *known-answer vector* eksternal; `bosch_edc16` berlabel simulasi, dan `honda_shindengen_rom` / `honda_shindengen_recovery` membaca signature langsung dari ROM workspace aktif).
> - Sesi flashing fisik (*live transport write / SecurityAccess unlock*) **diblokir secara fail-closed** sebelum pengiriman frame sampai validasi bangku fisik selesai didokumentasikan.

> [!WARNING]
> **Batas Keselamatan Ostrich 2.0 Real-Time EPROM Emulator (`ECU Tools`):**
> - **Tujuan Eksklusif:** Hanya digunakan untuk emulator soket **SRAM EPROM eksternal Moates Ostrich 2.0** (bank `0..7` x `64 KB`, baud `921600 8N1`) — **BUKAN** untuk memprogram (*flashing*) memori flash ECU melalui port OBD, J2534, K-Line, CAN, UDS, atau DoIP.
> - **Syarat & Proteksi Target:** Backend selalu menolak port kosong, baud selain `921600`, alamat/ukuran di luar batas `64 KB` (`0x0000..0xFFFF`), dan **wajib memeriksa identitas `'V'` (`HW 10/20`, ID `'O'`)** sebelum mengirim perintah tulis/verifikasi bank SRAM. Perangkat serial non-Ostrich (seperti ELM327 atau adaptor K-Line) akan gagal aman (*fail closed*) tanpa menerima paket `'W'`.
> - **Alur Didukung:** `Probe Emulator` -> `Upload Active ROM` -> `Verify Bank` pada build Desktop (`ExperimentalUntested` — belum divalidasi dengan unit hardware fisik Ostrich 2.0). Mode browser akan menolak koneksi serial dengan pesan desktop-only.

---

## 10. Engineering Toolkit (12 Kalkulator & Parser)

![Engineering Toolkit 12 Tab](assets/modal_toolkit_1440x900_dark.png)

Dibuka dari tombol **`Toolkit`** di kanan atas toolbar viewport (seluruh perhitungan bersifat *read-only*, membutuhkan build desktop):
- **Fueling & Airflow:** `Fuel pulse`, `Air mass`, `Throttle flow`, `Rescale` (injektor).
- **Ignition & Torque:** `Spark timing`, `Torque`, `Transients`.
- **Boost & Fuel:** `Chemistry` (blend bahan bakar / kompresor).
- **Diagnostics & Flash:** `Sensor`, `Flash chip`, `Hit map`, `DTC` (termasuk **`Lookup Details (.tsv)`** & unggah kamus **`UserDTC.tsv`** kustom secara offline).

---

## 11. Binary Diff Engine & Multi-ROM Compare (2–4 ROM)

![Binary ROM Difference Analyzer](assets/modal_bindiff_1440x900_dark.png)

- **Binary Diff (`Ctrl+B`):** Muat file `.bin` pembanding (atau bongkar/kemas kontainer `.vbf` dialek sederhana), atur filter boolean/prefix (`AND/OR/NOT`, `addr:`), tinjau **Differential Sector & Flash Silicon Preview** (rencana sektor hapus/tulis JEDEC termasuk peringatan celah `Am29F400BT` tanpa menyentuh kabel fisik), lihat statistik delta byte, lompat ke Waveform, atau ekstrak blok delta menjadi definisi tabel.
- **Multi-ROM Map Compare (`File -> Reference Slots -> Compare Open ROM Tabs...` atau `Inspector -> Compare Multi-ROM`):** Buka 2–4 file `.bin` lewat tab strip atas, pilih peta aktif + donor di dropdown, sorot sel berbeda (`Select Differences`), dan salin sel terpilih (`Copy Selected`) maupun seluruh tabel (`Copy Full Table`).

---

## 12. Live Telemetry 20Hz, Datalogger, Reference Super-Catalogue & AFR Auto-Tune

![ECU Live Telemetry dan Datalogger](assets/modal_telemetry_1440x900_dark.png)

![AFR Auto-Tune Assistant dalam Mode Aman Terkunci](assets/modal_autotune_1440x900_dark.png)

- **ECU Live Telemetry (`Acquisition & ECU -> Telemetry Dashboard (20Hz)`):** Pantau RPM (`ARC`/`TRACK` cluster), TPS, MAP, AFR, Ignition Adv, Injector PW, BATT, ECT, IAT, Peak RPM, status MIL/Limp/Fault, grafik tren 100 frame terakhir, rekaman datalog (`F9` saat ECU terhubung, menyertakan metadata `# simulated: true|false` di CSV), **Z-Histogram** konsisten dari Rust (`compute_z_histogram`), ekspor `.csv`/`.xdl`, serta **Import CSV/XDL Playback** lengkap dengan tombol Play/Pause/Seek/Speed/Loop.
- **Reference Super-Catalogue (`Connection & Session -> Reference Catalogue…`):** Katalog offline read-only dengan **15.752 entri** di 5 tab (`ECU Families`, `Vehicles`, `Memory Chips` + pencari kode Mfr/Dev JEDEC, `Flasher Capabilities`, `Reference Modules`; membutuhkan desktop app).
- **AFR Auto-Tune Assistant (`Live Telemetry & Auto-Tune -> AFR Auto-Tune Assistant`):** Menghitung dan menampilkan statistik rekomendasi sel dari histori/playback AFR, tetapi pada **v0.1.11** tombol `Review & Apply` tetap **dibekukan secara keras (*Hard-Blocked*) di semua 6 compatibility grades** untuk mencegah modifikasi otomatis yang tidak terverifikasi.

---

## 13. ECU Read & Flash + Kokpit Diagnostik 5 Sub-Tab

![Flash Panel Dibuka ke Tab Diagnostics](assets/modal_flash_from_read_ecu_id_1440x900_dark.png)

1. **Bagian Koneksi & Safety Matrix (Bagian Atas):** Pilih **Auto-Detect & Connect Cable** atau buka pengaturan manual (**J2534**, **OpenPort 2.0**, **ELM327 USB/BT/Wi-Fi**, **Raw K-Line**, **SocketCAN**, **DoIP**). Panel **Hardware Safety Matrix & Bus Flight Recorder** menampilkan status kunci tulis (`Live Write Locked`) dan perekam frame bus.
2. **Tab `Read & Flash ROM`:** Memilih preset ukuran ROM atau preset batas proteksi ECU motor, meninjau **Differential Sector & Flash Silicon Preview**, memilih protokol sesi (`UDS Standard`, `Honda Keihin`, `Honda Shindengen`, `RAM Kernel`), membaca dump standar maupun **UDS `0x23`**, dan melakukan **Write Flash** (hanya aktif di build desktop dengan adapter hardware non-simulator setelah seluruh prasyarat checklist terpenuhi + konfirmasi **`FLASH`**).
3. **Tab `Diagnostics (ELM327 / OBD)` (Langsung Terbuka via Menu `Read ECU ID`):** Terdiri dari 5 sub-tab:
   - **`Overview & DTCs`:** Scan modul `0x7E0..0x7E7` + CAN 29-bit, baca VIN/baterai, baca/hapus DTC, Readiness, Freeze Frame, dan Reset ECU (`0x11`).
   - **`Live OBD PIDs`:** Memindai PID sensor Mode `01` dan tes monitor Mode `06`.
   - **`UDS Service & Active Tests`:** Berpindah sesi `0x10`, membaca DID `0x22`, menjalankan `RoutineControl 0x31` & kontrol aktuator `0x2F` (selalu klik `Return Control to ECU (0x00)` seusai pengujian).
   - **`Motorcycle Lab`:** Diagnostik Honda 4-pin (`Table 11/73/74/60`), Euro 5 CAN, Yamaha K-Line, Kawasaki KDS, Suzuki SDS, lengkap dengan **Modified DLC Pinout Guide**.
   - **`Raw Terminal`:** Mengirim perintah hex/AT mentah langsung ke antarmuka.

---

## 14. Panduan Interaktif, Updates & About (`Help`)

- **`How to Use`:** Panduan interaktif 8 bab dwibahasa (**English** / **Bahasa Indonesia**) lengkap dengan tombol pengalih bendera SVG di bilah judul jendela (tersimpan di `kivituner-howto-lang`), banner peringatan keamanan, ilustrasi terlokalisasi, & pencarian kata kunci.
- **`Keyboard Shortcuts...` (`F1`):** Daftar pencarian 58 pintasan dalam 6 kategori.
- **Check for Updates...:** Memeriksa tag rilis GitHub terbaru, menampilkan Release Notes terformat, dan memfasilitasi unduhan installer bertanda tangan pada aplikasi desktop.
- **`About kiviTuner`:** Menampilkan versi aktif, mode runtime, ringkasan ROM aktif, SHA-256, tombol pengecekan pembaruan, serta **`Crash Diagnostics -> Export Diagnostic Bundle`** (log panic bebas-PII dalam `app_data_dir/crashes/`, maksimum 20 berkas).

---

## 15. Profil Opt-In Virtual Simulator vs Fitur Direncanakan (*Backend-Only*)

- **Virtual ECU Simulator (`virtual_simulator` Opt-In Terisolasi):** Di `Telemetry Dashboard` / `Driver Profile`, pengguna desktop dapat memilih profil *opt-in* eksplisit **`virtual_simulator`** (`virtual_simulator`, `:dyno`, `:street`, `:low_battery`) untuk menguji gauge 20Hz dan histogram tanpa ECU fisik. Setiap frame simulasi ditandai `is_simulated: true` (header `# simulated: true` pada CSV), menampilkan banner peringatan kuning **`SIMULATED BENCH DATA — NO PHYSICAL ECU`**, serta **memblokir Read Flash / UDS `0x23` / Write Flash secara paksa** di Rust (`guard_physical_flash_against_simulator`) maupun React (`FlashPanel.tsx`).
- **Fitur Backend-Only / Direncanakan (*Post-Release*):** Beberapa mesin domain lanjutan di pustaka Rust belum diekspos ke GUI pada **v0.1.11**, meliputi kalkulator fisika lanjutan (`boost` PID, `stage2`, `multi_cylinder`, `supercar` VVT, `motorsport` boost-by-gear) serta protokol flashing fisik berisiko tinggi yang belum lolos uji hardware (`VAG TP 2.0`, `CAN-FD ISO 15765-2`, `ECU 4-Partition Cloning / TPROT`, `DBW Adaptations`). Seluruh item tersebut dinonaktifkan/tidak ditampilkan secara aman di GUI rilis ini.
