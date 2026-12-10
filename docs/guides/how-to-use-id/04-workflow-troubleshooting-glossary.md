# Bagian F, G & H: Workflow End-to-End, Troubleshooting Nyata, Safety Limits & Glosarium

---

## Bagian F: Contoh Workflow End-to-End

### Workflow 1: Pemula: Buka ROM + XDF, Edit Aman, Periksa Checksum & Save As

> **Catatan Pintasan:** Di macOS, ganti `Ctrl` pada langkah di bawah menjadi `Cmd` (`⌘`).

1. **Siapkan Backup:** Salin file ROM `.bin` asli ke folder aman terpisah sebelum mengedit apa pun.
2. **Muat File Sekaligus:** Tekan `Ctrl+Shift+O` (`File -> Smart Open / Import...`) lalu pilih file `.bin` beserta `.xdf` pasangannya.
3. **Verifikasi Kecocokan & Saring Peta:** Periksa banner **`Verified`** di Map Explorer. Dalam mode **Simple** bawaan, ketik kata kunci (misal `fuel`), atau buka tombol **`Filters`** untuk menyaring berdasarkan Sumber, Dimensi (`2D`/`1D`/`1x1`), Status, dan Visibility Level tanpa sintaks kueri rumit. Bila ada beberapa file definisi di workspace yang berbeda isi, periksa lencana **`Conflict`** lalu selesaikan lewat panel `Inspector -> Sources & Conflicts`.
4. **Edit Terkendali:** Buka tabel target di Map Explorer (misal `Main Fuel Table`), pilih blok sel, lalu gunakan `+` / `-` atau `Smooth 3x3` (`S`) dan periksa bentuk permukaannya lewat tombol **`Split 3D`** (`Ctrl+\`).
5. **Tinjau Perubahan:** Buka panel `Inspector` di kanan dan cek **`Change Ledger`** serta **`Undo / Redo`** di Status Bar bawah.
6. **Perbaiki Checksum & Ekspor Terpisah:**
   - Pada aplikasi **Desktop**, buka `Calibration Workbench` (`Ctrl+Shift+W`) -> tab `Auto Checksums` -> **`Auto-Detect All OEM (56)`** dan perbaiki blok checksum jika validasinya bertanda `INVALID`. *(Periksa apakah engine bertier `Full` atau `Partial`.)*
   - Pilih `File -> Save As...` (`Ctrl+Shift+S`). Di jendela **Export Checksum Modal**, klik `Verify Checksum` atau `Fix Checksum & Export`, lalu simpan dengan nama baru (misal `edited_stage1.bin`) agar file asli tetap utuh.

### Workflow 2: Reverse Engineering ROM Tanpa File XDF (Blind V3 + Waveform + Hex)

1. Muat ROM via `Ctrl+O` (`File -> Open ROM...`).
2. Buka **`Memory Map`** dari toolbar viewport untuk mengenali area *Executable Code*, *Blank (0xFF)*, dan *Unmapped Calibration*.
3. Untuk mencari peta secara visual, pindah ke tab **`Waveform`**, tekan `[` / `]` hingga pola repetitif tampak rapi, lalu tahan `Shift + Drag` dan klik **`Extract Map`**.
4. Atau klik ikon **Heuristic Auto-Scanner** di Activity Rail (`Ctrl+F`), pindah ke tab **`Auto-Scan V3`**, jalankan scan, lalu tinjau hasil peta terklasifikasi beserta tingkat kepercayaannya (`MapConfirmationBadge` & `Provenance Drawer`).
5. Untuk mempromosikan area manual dari grid biner, buka **`Hex Viewer`**, atur kolom dengan `W`/`M`, blok rentang byte, lalu tekan **`K`** (`Create Map (K)`).
6. Simpan definisi buatan Anda via `Definition (XDF) -> Import / Export Definitions -> Export as XDF (.xdf)` atau `Save .kivi.json`.

### Workflow 3: Pengujian Offline Datalog CSV Replay & Inspeksi Diagnostik

1. Tanpa kabel ECU sekalipun, buka `Acquisition & ECU -> Live Telemetry & Auto-Tune -> Telemetry Dashboard (20Hz)`.
2. Di panel `Datalogger Recording & Export`, klik **`Import CSV/XDL`** dan pilih log `.csv` contoh untuk memutar ulang pembacaan RPM, TPS, AFR, MAP, serta mengecek grafik tren.
3. Saat terhubung dengan kabel diagnostik ELM327 / OpenPort / K-Line di **aplikasi desktop**, pilih `Acquisition & ECU -> Connection & Session -> Read ECU ID` untuk langsung mendarat di tab `Diagnostics (ELM327 / OBD)` -> `Overview & DTCs`, lalu tekan `Scan All ECUs` atau pindah ke `Motorcycle Lab` / `UDS Service & Active Tests`.

---

## Bagian G: Troubleshooting & Pesan Error Nyata Aplikasi

Tabel ini disusun dari pesan error aktual yang dikeluarkan oleh kode frontend & backend **kiviTuner**:

| Gejala / Pesan Error Nyata di Layar | Penyebab | Langkah Penyelesaian |
| --- | --- | --- |
| *"This requires the desktop application. The browser build has no flash engine."* (atau *"The reference catalogue needs the desktop application."* / *"All calculations are read-only..."* dengan notice `no-backend`) | Aplikasi dijalankan melalui **Web Preview browser** (tanpa runtime Rust/Tauri desktop), sehingga hardware flashing, diagnostik OBD, 56 engine checksum penuh, Toolkit backend, dan Super-Catalogue tidak aktif. | Jalankan aplikasi binary desktop native **kiviTuner** (Linux `.AppImage`/`.deb`, Windows installer, atau macOS `.app`/`.dmg`) yang menyertakan `Rust Core`. |
| Notifikasi peringatan saat menekan `F9`: *"Connect an ECU first before starting datalog recording (Acquisition & ECU)."* (atau menu `Start Datalog` abu-abu) | Anda menekan pintasan `F9` sementara belum ada ECU berstatus `Connected`. | Sambungkan profil driver yang valid di `Acquisition & ECU -> Driver Profile` -> `Connection & Session -> Connect` pada aplikasi desktop terlebih dahulu. |
| Status bar / modal menunjukkan **`CKSUM: Mismatch [UNVERIFIED]`** atau *"Browser mode validates Keihin 8-bit checksums only"* | Byte kalibrasi baru saja diedit sehingga checksum berubah, atau Anda berada di browser preview memakai ROM non-Keihin. | Di desktop: buka `Calibration Workbench -> Auto Checksums -> Auto-Detect All OEM (56)` atau `XDF <XDFCHECKSUM>` untuk memperbaiki checksum sebelum ekspor. |
| Banner kuning di Editor: *"X axis breakpoints: Legacy XDF axis without verified provenance metadata — breakpoints loaded read-only; ROM axis editing disabled until verified."* | File `.xdf` mendefinisikan sumbu secara statis/embedded tanpa metadata provenance pengaman untuk penulisan sumbu ke ROM. | Sumbu dikunci read-only agar tidak merusak alamat memori salah. Anda tetap aman mengedit sel Z, atau lengkapi definisi alamat sumbu yang terverifikasi. |
| Kotak editor menolak pengubahan nilai + lencana kuning **`Read-Only`** di toolbar & Explorer | Peta ditandai terkunci oleh file definisi (`baseflags 0x02` / `read_only: true`). | Sengaja diblokir untuk keamanan parameter sensitif. Anda tetap bisa menyalin nilai; buka `Map Properties` hanya jika benar-benar yakin ingin melepas centang Read-Only. |
| Kotak scalar menolak ketikan angka bebas (`Lookup Only`) | Flag `0x04` (`Disable Arbitrary Input`) aktif bersama **Value Lookup Table** (nilai yang sah hanya pilihan label tertentu). | Pilih opsi yang sah melalui dropdown **Lookup** agar tidak menulis angka di luar spesifikasi ECU. |
| Modal **`Auto-Tune Apply Hard-Blocked (Phase 1D.3 Safety Policy)`** / tombol `Review & Apply` tidak dapat diklik | Kebijakan keamanan bawaan mengunci penulisan otomatis AFR Auto-Tune di seluruh 6 compatibility grades (`A–F` / `exact_verified_match` hingga `incompatible_definition`). | Tidak dapat di-bypass dari UI. Gunakan hasil analisa di Auto-Tune sebagai acuan angka, lalu edit tabel target secara manual & terkontrol di Heatmap. |
| Pesan di **`Smart Import Confirmation Modal`**: *"Identity Conflict"*, *"Identity Unknown"*, *"Noisy / Code"*, atau *"Def Signature: Mismatch"* | Definisi `.xdf`/`.a2l` tidak cocok dengan keluarga ECU / generasi ROM yang terbuka (berisiko merusak kode program jika dipaksa edit). | Klik `Cancel` lalu muat definisi `.xdf` yang sesuai nomor software/hardware ECU Anda, atau klik `Open Scanner` (`Blind Auto V3`). |
| Peringatan *"Sparse multi-segment container..."* / *"gap B filled with 0xFF"* / *"exceeds 32 MiB flat assembly cap"* saat membuka `.hex`/`.s19`/`.0pa`/`.vbf`/`.sgo`/`.frf` | Berkas kontainer berisi blok memori tidak berurutan (memiliki celah alamat) atau span alamatnya melampaui batas buffer datar tunggal `32/64 MiB`. | Periksa rincian segmen & base address lewat `ECU Tools -> Inspect .hex/.s19`; untuk kalibrasi parsial, gunakan **`Partial-Read BIN Merger`** atau pastikan definisi alamat sesuai dengan base cluster utama. |
| Diagnostik **`EncryptedUnsupported`** (`.rwd` Honda HDS / XDF biner `05 22 97 00`), **`PartialReadMissingDescriptors`**, atau **`UnsupportedFamily`** pada Checksum / Import | Payload terenkripsi oleh vendor, file merupakan pembacaan OBD parsial yang tidak memuat header deskriptor checksum lengkap, atau keluarga ECU belum memiliki verifier OEM tepercaya. | kiviTuner sengaja tidak mengembalikan status `OK` palsu. Gunakan gambar full-bench `.bin`, definisi tidak terenkripsi, atau serahkan penandatanganan akhir ke flasher OEM/bench berlisensi. |
| Penulisan Flash ditolak oleh **`Write-Boundary Guard`** / pesan blok bootloader | Rentang alamat yang akan ditulis menyentuh sektor bootloader terproteksi pada profil ECU sepeda motor, atau tombol konfirmasi `FLASH` & safety checklist belum lengkap. | Pilih preset kalibrasi yang aman (*writable calibration range*), lengkapi seluruh syarat checklist + tegangan bangku stabil (`12.6–13.8 V`), dan cek panduan *Hardware Bench Validation*. |
| Pesan saat menutup XDF: `Unload Defs` terasa seperti menutup proyek? | Tidak; tombol `Unload Definitions (Keep ROM)` hanya melepaskan overlay definisi eksternal dan memulihkan peta `Blind`/`Custom` (termasuk kandidat Blind V3 yang sempat naik kelas saat direkonsiliasi). | Buka menu **`Filters -> Source (All / Defs / Blind / Custom)`** atau `Definition (XDF) -> Load XDF...` bila ingin memuat definisi baru tanpa menutup ROM. |

---

## Bagian H: Batas Keamanan Operasional & Glosarium ECU Tuning

### Matriks Batas Keamanan Fitur (`v0.1.15`)

| Sub-Sistem | Status Implementasi Saat Ini | Ketentuan Keselamatan Wajib |
| --- | --- | --- |
| **Editing ROM Offline & Undo Ledger** | Produksi Siap (`Full`) | Selalu simpan backup ROM stok sebelum mengedit; gunakan `File -> Save As...` (`Ctrl+Shift+S`). |
| **Auto Checksums (`56` Engine OEM)** | `25 Full`, `17 Partial`, `14 Experimental` | Mesin `Partial` tidak dapat membuat ulang tanda tangan RSA/TPROT OEM; selalu cek status `flasher_may_be_required`. |
| **AFR Auto-Tune Assistant** | Dibatasi *Read-Only Diagnostic* | **Diblokir penuh untuk Apply otomatis** di semua 6 grade kompatibilitas. |
| **Seed-Key (`SecurityAccess`)** | 12 algoritma offline (`0/12` teruji fisik) | Semua 12 algoritma berstatus **`verified_for_live_hardware: false`** (belum diuji di ECU fisik; `bosch_edc16` simulasi); penulisan & unlock live diblokir *fail-closed* hingga validasi bench fisik selesai. |
| **Live ECU Flashing** | Gated di Desktop Binary | Wajib memakai J2534/OpenPort/SocketCAN/DoIP/FTDI K-Line (bukan ELM327), catu daya stabil (`>= 12.6 V`), mengetik `FLASH`, dan memverifikasi post-write `0` mismatch. |
| **Ostrich 2.0 EPROM Emulator** | Gated di Desktop (`921600`, `'V'` probe) | Hanya untuk soket **SRAM eksternal**, terisolasi total dari jalur OBD/flasher; backend menolak payload kosong, overflow > `64 KB`, baud salah, serta perangkat non-Ostrich (`'V'` mismatch) sebelum menulis. |

### Glosarium Ringkas

> Seluruh istilah di bawah ini juga tersedia langsung di dalam aplikasi lewat jendela **Cara Menggunakan kiviTuner -> tab Kamus Istilah** maupun kolom pencarian panduan.

- **ROM / BIN / ORI (`Binary Image`):** Salinan mentah seluruh memori program & kalibrasi ECU.
- **Definition (`XDF` / `A2L` / `DAMOS` / `.kivi.json` / `.kp` / `.ols` / `.ini`):** File peta alamat yang menerjemahkan byte mentah menjadi tabel 2D, kurva 1D, skalar 1x1, dan satuan teknik (RPM, ms, derajat). `A2L` (ASAP2) dan `DAMOS` adalah format definisi standar otomotif.
- **SREC / Intel HEX / VBF / PHF / FRF / RWD:** Format kontainer firmware pabrik (Motorola S-Record `.s19`/`.srec`, Intel `.hex`, kontainer berblok `.vbf`/`.phf`/`.sgo`/`.frf`/`.odx`). File `.rwd` terenkripsi hanya membuka inspeksi header dan ditandai `EncryptedUnsupported`.
- **Canonical Map Identity & Conflict Resolution (`Conflict`):** Kunci kanonik deterministik (`wmap:...`) menyamakan alamat fisik, dimensi, tipe data, endianness, dan stride antarformat definisi tanpa duplikat. Status `Conflict` muncul saat 2 sumber definisi berbeda arti di alamat yang sama (*Map Source Conflict*) atau identitas ECU definisi bentrok dengan arsitektur/ukuran ROM (*Identity Conflict*, berbeda dengan `Unknown`). Selesaikan lewat `Inspector -> Sources & Conflicts`.
- **Stale Verification Stamp (`Stale`):** Penanda verifikasi berbasis revisi (`rom_revision`, `maps_revision`) yang otomatis berubah menjadi **`Stale`** ketika byte ROM, sumbu, atau sumber aktif peta dimodifikasi; klik `Re-verify Workspace` untuk memeriksa ulang.
- **VisLevel (`Visibility Level 0-10`):** Tingkat kompleksitas parameter bawaan XDF untuk menyembunyikan parameter internal tingkat lanjut dari pencarian awal kecuali dinaikkan di `Filters`.
- **Heuristic & Blind Auto V3 (`Auto-Scan V3`):** Algoritma pemindai statistik & struktural yang menemukan kandidat tabel & sumbu langsung dari pola biner mentah tanpa membutuhkan XDF, lengkap dengan review `Confirm/Reject` per SHA-256 ROM.
- **ROM Memory Map, High Entropy & Code XREF:** Peta tata letak visual ROM yang memisahkan blok *Executable Code*, *Calibration Zones*, *Boot/Pointers*, area acak *High Entropy* (terkompresi/terenkripsi/kunci, bukan tabel polos), serta penelusuran instruksi kode perujuk (`Code XREF`) dan zona *RSA/Sig*.
- **2D Waveform (`Pitch [ / ]`) & Endianness (`LE/BE`):** Grafik sinyal byte mentah dengan lebar baris *Pitch* yang digeser hingga pola tabel sejajar; *Endianness* mengatur urutan byte angka multi-byte (*Little Endian* vs *Big Endian*, `8b/16b/32b/F32`).
- **Provenance & Compatibility Grade (`A-F`):** Jejak bukti kecocokan antara ROM, identifikasi MCU, sumbu tabel, dan definisi sebelum diizinkan untuk penyuntingan.
- **Calibration Workbench (`Ctrl+Shift+W`, 6 Tab):** Pusat kerja terpadu berisi tab `Auto-Scan`, `A2L / DAMOS / XDF`, `Similar & Migration` (*porting* peta antar revisi software), `Auto Checksums`, `Edit & Scaling`, dan `ECU Tools` (*HEX/SREC Inspect*, *BSL Multi-BIN Stacker*, *TriCore CRC*, *Ostrich 2.0*).
- **Engineering Toolkit (`12` Kalkulator):** Kumpulan 12 alat hitung tuning (*Fuel pulse*, *Air mass*, *Throttle flow*, *Spark timing*, *Torque*, *Sensor*, *DTC*) yang selalu *read-only*.
- **Scalar 1x1 vs Bitmask Flag & Value Lookup (`0x04`):** Parameter tunggal (`1x1`). *Scalar* mengatur nilai numerik (mis. *Rev Limit*), sedangkan *Bitmask Flag* menjadi sakelar bit ON/OFF. Jika terhubung *Value Lookup* ber-flag `0x04` (*Lookup-Only*), ketikan angka bebas dikunci ke opsi label valid saja.
- **Checksum (`SUM` / `CRC-16 ARC` / `CRC-32`) & RSA/TPROT:** Nilai penguji integritas memori di dalam ROM (tersedia 56 engine OEM bertier `Full`, `Partial`, `Experimental` serta *Export Checksum Guard*). Engine `Partial` memperbaiki CRC kalibrasi namun tidak menandatangani ulang tanda tangan kriptografi *RSA/TPROT*.
- **Sync Group & Coupled Maps:** Mekanisme untuk menjaga keselarasan nilai saat sebuah mesin/ECU memiliki lebih dari satu salinan tabel yang sama (mis. Bank 1 & Bank 2).
- **Change Ledger (`Delta vs Base`) & Savepoints:** Daftar klaster byte yang berubah dibandingkan file stok awal saat dibuka beserta titik simpan cepat.
- **Fine Step, Coarse Step & LSB:** Besaran perubahan angka per satu ketukan `+`/`-` (halus), `PageUp`/`PageDown` (kasar), atau 1 satuan unit mentah terkecil (`LSB`).
- **ARC & TRACK Cockpit Mode:** Dua mode tampilan kluster *Telemetry 20Hz* (lengkung *ARC* vs bar horizontal *TRACK*).
- **UDS (`0x10` / `0x22` / `0x2F` / `0x31`) & Protocol Firewall:** Layanan diagnostik modern (Sesi `0x10`, DID `0x22`, Routine `0x31`, Aktuator `0x2F` dengan wajib klik *Return Control 0x00*); *Raw Terminal* dijaga *Protocol Firewall* agar perintah hex berisiko tidak dikirim ke bus kendaraan.
- **Seed-Key (`UDS 0x27`):** Mekanisme otentikasi tanya-jawab ECU sebelum penghapusan memori atau *reprogramming*; seluruh 12 engine bawaan berstatus bench/simulasi dan diblokir *fail-closed* di ECU fisik.
- **Differential Flash Preview (`JEDEC`), Write-Boundary Guard & BSL:** Perencana read-only yang memeriksa sektor fisik chip NOR flash (`JEDEC ID`) yang berubah, sementara *Write-Boundary Guard* mencegah penulisan OBD menyentuh area *bootloader* (`BSL` = mode bangku bench penuh untuk pemulihan).
- **Ostrich 2.0 & Virtual Bench Simulator:** `Ostrich 2.0` adalah emulator chip EPROM pada soket **SRAM** (`921600 baud`, terpisah dari OBD/J2534); sedangkan `Virtual Bench Simulator` adalah profil data telemetry sintetis (`:dyno`/`:street`/`:low_battery`) yang otomatis mengunci Read/Flash fisik.

---

### FAQ Singkat

**T: Mengapa tombol `Run Auto-Scan V3`, `Flash ECU`, `Toolkit`, atau `Reference Catalogue` menampilkan peringatan kuning di browser?**  
J: Anda membuka antarmuka web (`Web Preview`). Semua mesin pindai biner berat, 56 engine checksum penuh, 15.752 entri katalog, kalkulator backend, dan komunikasi kabel kendaraan berada di dalam aplikasi desktop native kiviTuner (`Rust Core`).

**T: Apakah aman membuka definisi XDF yang tidak pasti untuk mencoba melihat isi ROM?**  
J: Ya selama Anda memeriksa dialog **`Smart Import Confirmation`**. Jika statusnya `Mismatch`, `Identity Conflict`, atau `Noisy / Code`, batalkan penerapannya atau gunakan hanya untuk inspeksi baca (*Force Apply*), jangan menyimpan atau melakukan flashing dengan definisi yang salah alamat.

**T: Bagaimana cara membuka jendela seperti Telemetry atau How to Use di layar terpisah?**  
J: Pada build desktop, klik tombol **Pop Out** (ikon panah keluar di tab editor atau pojok kanan atas judul Floating Window). Jendela terpisah akan terbuka dan terus tersinkron dengan dokumen utama.
