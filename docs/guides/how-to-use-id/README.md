# Panduan Penggunaan kiviTuner (v0.1.14) - Bahasa Indonesia

Dokumen ini adalah panduan pengguna resmi **kiviTuner v0.1.14** yang disusun langsung berdasarkan implementasi aplikasi desktop (**Rust + Tauri v2 + React**) maupun mode pratinjau browser (**Web Preview**).

Seluruh nama menu, tombol, tab, pintasan keyboard, dan pesan error dalam panduan ini mempertahankan **label UI bahasa Inggris aslinya** agar mudah dicocokkan langsung dengan layar aplikasi.

---

## Daftar Isi Panduan (Bagian A–H)

1. **[Halaman Ini — Bagian A: Pengenalan Aplikasi, Mode Runtime & Batas Keamanan Nyata](#bagian-a-pengenalan-aplikasi--kapabilitas-nyata)**
2. **[01 — Antarmuka Utama & Referensi Lengkap Menu Bar (Bagian B & C)](01-antarmuka-dan-menu.md)**
   - Mengenal setiap area layar utama, Activity Rail, Workspace Tab Bar, Map Explorer, Inspector, Discovery Scanner, Status Bar, dan Floating/Pop-out Windows.
   - Tabel lengkap seluruh 7 menu utama (`File`, `Edit & Table Math`, `Definition (XDF)`, `View & Workspace`, `Reverse Engineer`, `Acquisition & ECU`, `Help`) termasuk syarat aktif/nonaktifnya.
3. **[02 — Panduan Jendela, Tab Multi-ROM & Pintasan Keyboard (Bagian D)](02-workspace-dan-pintasan.md)**
   - Mengelola hingga multi-dokumen ROM sekaligus, Split Workspace, Detach & Pop-Out ke jendela terpisah (`?window=...`), serta tabel 58 pintasan keyboard terverifikasi.
4. **[03 — Panduan Lengkap Setiap Fitur Kalibrasi, Reverse Engineering & ECU (Bagian E)](03-panduan-fitur.md)**
   - Panduan langkah demi langkah untuk 2D Heatmap Matrix, 1D Curve, 1x1 Scalar & Bitmask Flag, 3D Surface View, Hexdump Pro, 2D Binary Waveform, ROM Memory Map & Code XREF, Smart Import + Compatibility Grade & Provenance, Blind Auto V3 Discovery Scanner, Calibration Workbench (6 Tab), Engineering Toolkit (12 Kalkulator), Binary Diff Engine, Multi-ROM Compare, Auto Checksums (56 Engine OEM + Plugin), Live Telemetry 20Hz & Datalogger, AFR Auto-Tune Assistant, Reference Super-Catalogue (15.752 entri), ECU Read & Flash + 5 Sub-Tab Diagnostics, serta Software Updates.
5. **[04 — Workflow End-to-End, Troubleshooting Nyata, Safety Limits & Glosarium (Bagian F, G & H)](04-workflow-troubleshooting-glossary.md)**
   - Contoh alur kerja pemula hingga reverse engineering tanpa XDF, daftar troubleshooting berdasarkan pesan error aplikasi aktual, dan glosarium lengkap istilah ECU tuning.

---

## Bagian A: Pengenalan Aplikasi & Kapabilitas Nyata

**kiviTuner** adalah aplikasi meja kerja (*calibration & reverse-engineering workbench*) untuk membaca, menganalisis, memvisualisasikan, memverifikasi integritas checksum, mengedit, dan membandingkan citra firmware **ECU** kendaraan (mobil maupun sepeda motor).

![Tampilan Utama kiviTuner Saat Kosong](assets/main_empty_1440x900_dark.png)

### Perbedaan Mode Desktop (Rust Tauri) vs Web Preview

| Kemampuan | Aplikasi Desktop (`Rust Core`) | Mode Browser (`Web Preview`) |
| --- | --- | --- |
| Muat ROM biner (`.bin`, `.rom`, `.ori`, `.hex`, `.s19`, `.0pa`, `.vbf`, `.phf`, `.sgo`, `.frf`/`.odx`, `.kiviproj`) | Tersedia penuh (termasuk pengungkapan segmen *sparse* `0xFF` & batas `32/64 MiB`; `.rwd` berstatus `EncryptedUnsupported` inspeksi header) | Tersedia (parsing `.bin`/`.hex`/`.s19`/`.kiviproj` lokal) |
| Muat & edit definisi peta (`.xdf`, `.a2l`, `.dam`, `.xml` EcuFlash/RomRaider/DQ250, `.ini`, `.kp`, `.kivi.json`) | Parser native penuh (`<include>`, `<ecus><ecu_struct>`, `.kp 0x83`, `A2L`/`DAMOS` baca-saja, diagnostik error XML eksplisit) | `.xdf`, `.csv`, `.kivi.json` lokal; `.a2l`/DAMOS/`.kp`/`.ols` butuh desktop |
| Editor 2D Heatmap, Kurva 1D, Scalar/Flag, Surface 3D, Hexdump Pro, Waveform | Tersedia penuh | Tersedia penuh |
| ROM Memory Map (Segmen Struktural) & Code XREF | Penuh + Mini-Ghidra Code XREF | Estimasi tata letak lokal (`Browser`) |
| Discovery Scanner (`Heuristic`, `Blind Auto V3`, `16-bit Win`) | Mesin `kivi-scanner` V3 penuh | Fallback terbatas; Auto-Scan V3 penuh butuh desktop |
| Checksum Verifikasi & Perbaikan | **56 Engine OEM Native** (`Full` / `Partial` / `Experimental`), XDF, CLI JSON/DLL | **Hanya validasi/perbaikan Keihin 8-bit** saat penanda cocok (OEM lain ditandai `Unverified`) |
| Engineering Toolkit (12 Tab Kalkulator) & Reference Super-Catalogue (15.752 entri) | Tersedia penuh | Menampilkan pesan aman: *membutuhkan desktop app* |
| Hardware ECU Connect, Telemetry 20Hz Live, OBD/UDS Diagnostics, Motorcycle Lab, Read/Flash ROM | Tersedia penuh jika adapter & driver terpasang | Dinonaktifkan aman (*"This requires the desktop application. The browser build has no flash engine."*) |

### Batas Keamanan Operasional Penting (`v0.1.14`)

> [!IMPORTANT]
> Sebelum bekerja pada ECU fisik atau file kendaraan pelanggan, pahami 5 batasan nyata pada versi **v0.1.14**:
> 1. **AFR Auto-Tune Apply Diblokir Permanen (Safety Policy Phase 1D.3):** Tab/jendela `AFR Auto-Tune Assistant` hanya bersifat **read-only / peninjauan diagnostik**. Tombol `Review & Apply` dikunci untuk seluruh **6 compatibility grades** sehingga rekomendasi AFR tidak dapat menulis langsung ke ROM atau ECU secara otomatis.
> 2. **12 Algoritma Seed-Key Belum Terverifikasi di Hardware Fisik (`0 / 12` Live-Verified):** Seluruh 12 algoritma `SecurityAccess Seed/Key` internal masih berstatus **`verified_for_live_hardware: false`** (**belum pernah diuji pada hardware ECU fisik**; `bosch_edc16` & `calculate_kds_key` berstatus placeholder simulasi, dan baru `vag_sa2` yang terverifikasi vector eksternal offline). Penulisan live & unlock `SecurityAccess` di transport fisik diblokir *fail-closed* hingga ada pembuktian validasi bangku fisik (*hardware bench validation*).
> 3. **Adapter ELM327 Hanya untuk Baca/Diagnostik:** Dongle ELM327 (USB, Bluetooth SPP, maupun Wi-Fi) diblokir dari penulisan (*flashing*) ROM karena keterbatasan buffering & timing protokol. Gunakan **OpenPort 2.0**, **SAE J2534**, **SocketCAN**, **DoIP**, atau **Raw K-Line FTDI** yang tervalidasi untuk transfer firmware.
> 4. **Checksum `Partial` Tidak Menandatangani RSA/TPROT OEM (`EncryptedUnsupported` / `PartialReadMissingDescriptors`):** Dari **56** engine OEM, sebanyak **25 engine** bertier `Full` (perbaikan checksum penuh offline), **17 engine** bertier `Partial` (memperbaiki CRC/ADD kalibrasi, namun tanda tangan digital RSA-512/1024/2048 atau TPROT tetap membutuhkan flasher bench/OEM), dan **14 engine** bertier `Experimental` (masih menunggu validasi hardware silikon fisik). Pembacaan parsial tanpa deskriptor (`PartialReadMissingDescriptors`), keluarga belum didukung (`UnsupportedFamily`), serta paket terenkripsi (`.rwd` / XDF `05 22 97 00`) ditolak atau dilaporkan jujur alih-alih memberi status `OK` palsu.
> 5. **Rekonsiliasi Identitas ECU (`Conflict` / `Unknown`):** Jika penanda teks di ROM bertentangan dengan arsitektur ISA / ukuran file (`Conflict`) atau tidak cukup bukti (`Unknown`), antarmuka menahan tampilan keluarga raw sebagai identitas terkonfirmasi dan menampilkan banner konflik.
