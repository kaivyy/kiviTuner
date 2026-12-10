# Bagian B & C: Antarmuka Utama & Referensi Lengkap Menu Bar

---

## Bagian B: Struktur Antarmuka Utama kiviTuner

Tampilan kerja kiviTuner dibagi menjadi **7 komponen visual utama** yang tetap konsisten baik dalam tema gelap (**Carbon Dark**) maupun tema terang (**Lab Light**):

![Workspace Utama Saat Peta Fuel 16x16 Dibuka](assets/workspace_heatmap_1440x900_dark.png)

| Area | Lokasi di Layar | Fungsi Utama |
| --- | --- | --- |
| **1. Top Menu Bar (`main-window-menubar`)** | Baris paling atas layar (`32px`) | Kontrol jendela adaptif OS di desktop (ikon vektor murni di kanan untuk Windows; traffic light kiri pada macOS & Linux) dengan bar bebas-garis pemisah dan bayangan OS lembut, ikon/nama `kiviTuner v0.1.15`, 7 menu cascading (atau tombol `Menu` di layar sempit `< 768px`), pill status **Checksum** (`CS: CHK / OK / PART / BAD`), jumlah **Deltas**, nama file ROM aktif, dan pill **Update** bila rilis baru tersedia. |
| **2. Multi-ROM Strip (`WorkspaceTabBar` Atas)** | Tepat di bawah Menu Bar saat ada ROM terbuka | Daftar dokumen ROM terbuka (bisa membandingkan beberapa file `.bin` sekaligus; di macOS juga tersinkron dengan menu top bar OS bawaan untuk berpindah antar-ROM). Setiap dokumen menyimpan tanda bintang perubahan belum tersimpan dan status checksum terpisah, serta tombol **`+ Open ROM`**. |
| **3. Workspace Tab Bar** | Tepat di bawah ROM Strip | Tab aktif seperti `2D Waveform`, `Main Fuel Table`, `Hex Viewer`, `ROM Memory Map` yang **terisolasi per dokumen ROM** (tab bawah dan tab terlepas tidak tercampur saat berpindah antar ROM). Setiap tab memiliki ikon **Pin**, **Detach** (jendela melayang), **Pop Out** (jendela OS terpisah di desktop), **Close (`X`)**, serta tombol **`Split`** dan **`Ctrl+K`**. |
| **4. Activity Rail (Kiri) / `MobileBottomNav` (Layar `< 768px`)** | Sisi paling kiri (`44px`) pada desktop; bar bawah pada jendela sempit | Tombol cepat ke **Map Explorer**, **Heuristic Auto-Scanner**, **Hex Viewer**, **2D Waveform**, **ROM Memory Map**, **Calibration Workbench (`Ctrl+Shift+W`)**, **Hardware ECU Flash**, **Binary Diff**, **Inspector Panel**, **Command Palette (`Ctrl+K`)**, dan **Theme Switch (Dark/Light)**. *(Otomatis dapat digulir vertikal jika tinggi jendela pendek seperti `560px`.)* |
| **5. Panel Dock Kiri (`MapTreeSidebar`) & Kanan (`Inspector` / `Scanner`)** | Mengapit viewport tengah (`180-520px` kiri, `220-480px` kanan; seret resize handle) | **Map Explorer (kiri):** mode **Simple** untuk pemula (kotak pencarian bebas jargon, tombol **`Filters`** popover untuk Sumber/Dimensi/Status/Modified/Visibility Level, serta toggle **`Simple / Adv`** untuk operator boolean & prefiks `cat:`/`kind:`/`source:`/`status:`), status kanonik tunggal (`Verified`, `Stale`, `Conflict`, `Auto Draft`), navigasi keyboard pohon (`Arrow`), dan `Candidate Regions`. **Inspector / Scanner (kanan):** panel **`Sources & Conflicts`** (salin Canonical Key, riwayat revisi verifikasi, resolusi konflik sumber ganda), **Map Annotation**, **Project Versions (`.kiviproj`)**, **Quick Savepoints & HTML Report** *(khusus desktop)*, Coupled Maps, Checksum Health, Change Ledger, dan 3 tab Auto-Scanner. |
| **6. Main Viewport Toolbar & Canvas (`WorkspaceViewport`)** | Area tengah utama | Strip mode preset tampilan (**`2D Table`**, **`Split 3D`**, **`Split Wave`**, **`Full Waveform`**, **`Full 3D`**, **`Memory Map`**), tombol **`Pop Out`**, tombol **`Toolkit`** (`Engineering Toolkit` 12 kalkulator), tombol kondisional **`Extract Map`**, dan kanvas editor aktif. |
| **7. Status Bar Bawah (`StatusBar`)** | Baris terbawah layar (`26px`) | Indikator **Ready**, nama peta aktif, status **ECU** (`Disconnected` / `Live (RPM)`), **pill Restore** untuk Floating Window yang di-minimize, nama/ukuran/SHA ROM, status checksum + coverage, tombol borderless **Undo/Redo**, mode runtime (`Desktop` / `Web`), tampilan aktif, jumlah `Diffs`, dan `Pitch`. |

---

## Bagian C: Referensi Lengkap Menu Bar (100% Sesuai Kode Aktual)

Pada layar berlebar `>= 1536px` (`2xl`), label menu tampil penuh; pada lebar sedang (`768px–1535px`) menu dipendekkan (`File`, `Edit`, `XDF`, `View`, `Reverse`, `ECU`, `Help`); dan pada layar minimal `< 768px` seluruh menu diakses dari tombol **`Menu`** di kiri atas.

### 1. Menu `File`

![Dropdown Menu File](assets/menu_file_1280x800_dark.png)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan & Syarat Aktif |
| --- | --- | --- | --- |
| `Smart Open / Import...` | — | `Ctrl+Shift+O` | Memilih satu atau banyak file sekaligus (`.bin`, `.rom`, `.hex`, `.s19`, `.xdf`, `.a2l`, `.dam`, `.kp`, `.ols`, `.ini`, `.xml`, `.vbf`, `.kiviproj`, `.csv`). Otomatis mendeteksi identitas ECU & memvalidasi kecocokan definisi. |
| `Open ROM...` | — | `Ctrl+O` | Memuat gambar ROM biner utama ke workspace. |
| `Recent ROMs` | Daftar ROM terakhir / `Clear Recent ROMs` | — | Membuka cepat ROM yang pernah dimuat dan tetap tersimpan antarsesi (termasuk pemulihan riwayat kerja otomatis di aplikasi desktop setelah ditutup atau diperbarui). Menampilkan `No recent ROMs yet` (nonaktif) bila kosong. |
| `Reference Slots` | `Compare Against ROM File...`, `Compare Open ROM Tabs...`, `Clear References` | — | `Compare Against ROM File...` membuka `Binary ROM Difference Analyzer` (`BinDiffModal`); `Compare Open ROM Tabs...` membuka perbandingan multi-dokumen (`MultiRomCompareModal`, aktif saat ada ROM terbuka); `Clear References` menghapus daftar blok diff aktif. |
| `Save` | — | `Ctrl+S` | Menyimpan ROM termodifikasi (tergantung status checksum Export Guard). Nonaktif bila belum ada ROM termuat. |
| `Save As...` | — | `Ctrl+Shift+S` | Menyimpan ROM termodifikasi sebagai file baru melalui konfirmasi `Export Checksum Modal`. Nonaktif bila belum ada ROM termuat. |
| `Export CSV / Deltas...` | — | — | Mengekspor nilai peta aktif atau delta perubahan ke `.csv`. Nonaktif bila belum ada ROM termuat. |
| `Export Calibration Report...` | — | — | Mengekspor laporan kalibrasi Markdown (di desktop diproses oleh mesin Rust `export_tuning_report_cmd`, sedangkan HTML tersedia di `Inspector -> Quick Savepoints -> HTML Report`; mode browser memakai fallback Markdown lokal). Nonaktif bila belum ada ROM termuat. |
| `Close ROM` | — | — | Menutup dokumen ROM aktif. Nonaktif bila belum ada ROM termuat. |

### 2. Menu `Edit & Table Math` (`Edit`)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan & Syarat Aktif |
| --- | --- | --- | --- |
| `Undo` | — | `Ctrl+Z` | Mengembalikan 1 langkah perubahan byte/sel terakhir. Nonaktif bila `undo_count == 0`. |
| `Redo` | — | `Ctrl+Y` | Mengulang langkah perubahan yang baru di-Undo (`Ctrl+Shift+Z` juga didukung). Nonaktif bila `redo_count == 0`. |
| `Project History` | `Commit Project...`, `Rollback Changes`, `View Delta Ledger` | `Ctrl+Shift+C`, `Ctrl+Alt+Z` | Membuat checkpoint snapshot delta, mengembalikan seluruh perubahan ke ROM baseline awal, atau membuka tab `Inspector -> Change Ledger`. |
| `Clipboard Special` | `Copy Selection`, `Paste`, `Paste & Add`, `Paste & Multiply`, `Paste Raw Hex` | `Ctrl+C`, `Ctrl+V` | Menyalin dan menempel matriks sel pada tabel 2D Heatmap yang sedang aktif (termasuk penjumlahan, pengalian faktor, atau penulisan raw hex). |
| `Selection Tools` | `Select All`, `Invert Selection`, `Clear Selection` | `Ctrl+A`, `Esc` | Memilih semua sel tabel, membalik pilihan, atau membersihkan blok seleksi pada Heatmap yang aktif. |
| `Cell Math & Scaling` | `Add Constant`, `Subtract Constant`, `Scale Percentage`, `Set Fixed Value` | `+`, `-`, `%`, `=` | Membuka dialog matematika sel untuk mengubah area blok terpilih sekaligus. |
| `Smooth 3x3` | — | `S` | Menghaluskan transisi sel terpilih dengan filter rata-rata berbobot 3x3. |
| `Interpolate` | `Bilinear 2D`, `Horizontal`, `Vertical` | `I`, `H`, `V` | Mengisi nilai tengah antar batas tepi secara bilinear 2D, horizontal per baris, atau vertikal per kolom. |

### 3. Menu `Definition (XDF)` (`XDF`)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan & Syarat Aktif |
| --- | --- | --- | --- |
| `Load XDF...` | - | `Ctrl+D` | Membuka pemilih file definisi `.xdf` / `.xml`. Definisi baru direkonsiliasi secara non-destruktif berdasarkan identitas kanonik tanpa menghapus peta **Blind** atau **Custom**; perbedaan tipe/scaling memunculkan lencana **Conflict** di Explorer dan Inspector. |
| `Unload Definitions (Keep ROM)` | — | — | Melepas seluruh definisi XDF aktif sambil menjaga file ROM serta peta `Blind` / `Custom` tetap utuh. Nonaktif bila belum ada definisi XDF/checksum/patch termuat. |
| `Verify Definitions Against ROM` | — | — | Menguji kehalusan data tabel, rentang alamat, dan sumbu XDF terhadap byte ROM saat ini. Nonaktif bila `!romLoaded`. |
| `Auto-Port Definitions...` | — | — | Membuka `Calibration Workbench` untuk porting/migrasi definisi lintas versi ROM. Nonaktif bila `!romLoaded`. |
| `Save .kivi.json` | — | — | Menyimpan seluruh peta & metadata aktif sebagai paket definisi `.kivi.json`. |
| `Import / Export Definitions` | `Export as XDF (.xdf)`, `Export as .kivi.json`, `Export as ECU INI (.ini)`, `Export as KP Map Pack (.kp)`, `Import .kivi.json` | — | Ekspor/impor definisi ke format lintas tool secara lossless (mempertahankan header, lookup table, sync group, vislevel, dan lock Read-Only). |
| `Create New...` | `Create New Table 2D/3D`, `Create 1D Axis`, `Create 1x1 Scalar`, `Create Bitmask Flag` | — | Membuka `Map Properties` modal dengan preset dimensi sesuai jenis parameter baru. |
| `XDF Header & Properties...` | — | — | Mengedit properti peta terpilih lewat `Map Properties`, atau membuka `Calibration Workbench` bila belum ada peta terpilih. |

### 4. Menu `View & Workspace` (`View`)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan |
| --- | --- | --- | --- |
| `Layout Presets` | `Standard 2D`, `Split 2D+3D`, `Split 2D+Waveform`, `Full Waveform`, `Full 3D`, `ROM Memory Map` | `Ctrl+\` (`Split 2D+3D`) | Mengatur mode tampilan area kerja tengah (radio button mengikuti state aktif). |
| `Cell Display Mode` | `Engineering Values`, `Raw Hex`, `Raw Dec`, `Delta vs Base`, `% Delta vs Base` | — | Memilih format tampilan angka di sel Heatmap 2D. |
| `Heatmap Color Palette` | `Classic Tuner`, `Thermal Ramp`, `Spectrum Gradient`, `Monochrome` | — | Mengganti skema warna gradasi peta Heatmap & Surface 3D. |
| `Toggle Split Workspace` | — | — | Membelah viewport utama untuk menampilkan 2 tab workspace berdampingan (bila tersedia >= 2 tab). |
| `Command Palette...` | — | `Ctrl+K` | Membuka palet perintah cepat dan pencarian peta by nama/kategori/alamat hex. |
| `Switch to Lab Light Theme` / `Carbon Dark Theme` | — | — | Berganti tema terang / gelap dan tersimpan otomatis di `localStorage`. |
| `Reset Layout` | — | — | Mengembalikan preset `standard`, menutup split pane, serta mereset lebar Map Explorer dan Inspector ke ukuran standar. |

### 5. Menu `Reverse Engineer` (`Reverse`)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan |
| --- | --- | --- | --- |
| `Extract Map from Waveform` | — | — | Mengonversi rentang byte yang diblok di 2D Waveform menjadi definisi peta baru di Map Explorer. |
| `Heuristic Map Scanner` | `Run Auto-Scan`, `Sensitivity` (`Strict` / `Balanced` / `Aggressive`), `Clear Scan Results` | `Ctrl+F` (`Run`) | Menjalankan pemindaian struktur tabel heuristik, mengatur sensitivitas deteksi, atau membersihkan kandidat hasil pindaian. |
| `Binary Diff Engine` | `Open Diff Modal`, `Compare Against Reference ROM...`, `Compare Open ROM Tabs (Multi-ROM)...`, `Extract All Diffs to Maps` | `Ctrl+B` (`Modal`) | `Compare Against Reference ROM...` membuka `Binary Diff Modal` untuk pembanding file eksternal; `Compare Open ROM Tabs (Multi-ROM)...` membuka `Multi-ROM Compare` antar tab ROM aktif; dan `Extract All Diffs to Maps` mengekstrak seluruh region `Table2D` yang berbeda menjadi definisi peta. |
| `Checksum & Integrity` | `Verify Checksum`, `Auto-Fix Checksum` | - | Memeriksa dan memperbaiki checksum ROM aktif (desktop menggunakan 56 engine OEM + XDF; browser hanya Keihin 8-bit). |
| `Calibration Workbench` | — | `Ctrl+Shift+W` | Membuka jendela 6 tab (Auto-Scan, A2L/DAMOS/XDF, Similar & Migration, Auto Checksums, Edit & Scaling, ECU Tools). |

### 6. Menu `Acquisition & ECU` (`ECU`)

| Item Menu | Submenu / Aksi | Pintasan | Keterangan & Syarat Aktif |
| --- | --- | --- | --- |
| `Driver Profile` | `OBD-II Auto (Serial / Bluetooth SPP)`, `INI / Speeduino / rusEFI Serial`, `OBD-II ELM327 Wi-Fi`, `ADX Serial Definition Stream`, `SAE J2534 PassThru (Offline)` | — | Memilih profil antarmuka hardware ECU aktif. |
| `Connection & Session` | `Connect (Fast Init 10400 bps)`, `Disconnect`, `Read ECU ID`, `Reference Catalogue…` | — | Menyambung/memutus ECU, **`Read ECU ID`** langsung membuka `Flash Panel` ke tab **`Diagnostics (ELM327 / OBD)`**, dan **`Reference Catalogue…`** membuka katalog 15.752 entri (desktop-only). |
| `Live Telemetry & Auto-Tune` | `Telemetry Dashboard (20Hz)`, `Live Crosshair Sync` (checkbox), `AFR Auto-Tune Assistant` | — | Membuka kluster instrumen 20Hz, mengaktifkan pelacakan posisi sel hidup (*hit crosshair*), atau membuka jendela review AFR Auto-Tune (*Apply terkunci safety*). |
| `Datalogging` | `Start Datalog`, `Stop Datalog`, `Export CSV Log...` | `F9` (`Start`) | Memulai/menghentikan rekaman log ECU (menu dan pintasan `F9` menjaga syarat agar hanya berjalan saat ECU terhubung) serta mengekspor rekaman ke CSV. |
| `Hardware Flash / Dump` | `Read Flash (Dump ROM)`, `Write Flash to ECU`, `Multi-ECU Calibration Workbench...` | — | Membuka jendela `ECU Read & Flash` langsung ke tab `Read & Flash ROM` atau membuka `Calibration Workbench`. |

### 7. Menu `Help`

| Item Menu | Submenu / Aksi | Pintasan | Keterangan |
| --- | --- | --- | --- |
| `How to Use` | — | — | Membuka jendela tutorial interaktif dwibahasa **English / Bahasa Indonesia** dengan tombol pengalih bendera SVG di header (`kivituner-howto-lang`), 8 bab, banner batas keamanan, ilustrasi terlokalisasi, & kotak pencarian. |
| `Keyboard Shortcuts...` | — | `F1` | Membuka panduan 58 pintasan keyboard yang dapat difilter menurut kategori maupun dicari cepat. |
| `Reset Workspace Settings` | — | — | Mereset layout, mode tampilan sel (`engineering`), palet (`classic`), sensitivitas scanner (`balanced`), crosshair sync (`on`), dan daftar Recent ROMs. |
| `Check for Updates...` | — | — | Memeriksa rilis terbaru di GitHub dan membuka jendela `Software Updates` beserta catatan rilis (`ReleaseNotesView`) serta penanda installer desktop. |
| `About kiviTuner` | - | - | Menampilkan versi aplikasi (`v0.1.15`), mode runtime (`Desktop` / `Web Preview`), nama/ukuran/SHA-256 ROM aktif, jumlah peta, dan status keluarga checksum. |

> **Catatan Pintasan macOS:** Kombinasi `Ctrl` / `Alt` pada tabel menu di bawah otomatis memetakan modifier utama ke `Cmd` (`⌘`) dan `Option` (`⌥`) saat berjalan di macOS (`keyboardPlatform.ts`).
