# Bagian D: Jendela, Tab Multi-ROM, Pop-Out & Pintasan Keyboard

---

## 1. Mengelola Dokumen Multi-ROM & Tab Workspace

1. **Multi-ROM Strip (Baris Atas `ROMS`):**
   - Klik **`+ Open ROM`** untuk membuka lebih dari satu file ROM secara paralel (maksimal 4 slot untuk perbandingan di `Multi-ROM Map Compare`).
   - Setiap dokumen ROM di strip ini **terisolasi penuh**: riwayat Undo/Redo, status `Modified (*N)`, dan hasil verifikasi checksum masing-masing ROM tidak saling tertimpa saat Anda berpindah tab.
2. **Workspace Tabs:**
   - Mengklik peta di `Map Explorer` membuka atau mengaktifkan tab peta tersebut di Workspace Tab Bar.
   - Setiap tab memiliki kontrol:
     - **Pin (`Pin` icon):** Mengunci tab agar tidak tergeser oleh pembersihan otomatis saat membuka banyak peta.
     - **Detach (`Detach` icon):** Mengubah tab menjadi **Floating Window** melayang di dalam ruang kerja utama.
     - **Pop Out (`ExternalLink` icon / tombol `Pop Out` di viewport):** Pada build desktop Tauri, membuka tab tersebut di **jendela OS mandiri** yang tersinkronisasi *real-time* lewat `workspaceSyncBridge`.
     - **Close (`X` atau `Ctrl+W`):** Menutup tab aktif.
3. **Split Workspace (`Split` button / `View -> Toggle Split Workspace`):**
   - Bila minimal ada 2 tab terbuka, klik **`Split`** di kanan Tab Bar untuk membagi viewport menjadi **Pane Kiri & Pane Kanan** (misal mengedit `Main Fuel Table` di kiri sambil memantau `Hex Viewer` atau `Ignition Table` di kanan).
   - Geser garis pemisah tengah (*Resize Handle*) atau gunakan tombol panah saat garis fokus untuk menyesuaikan proporsi split secara presisi.

---

## 2. Floating Windows, Minimize Pills & Rute Jendela Standalone

Alat seperti `Calibration Workbench`, `Engineering Toolkit`, `ECU Read & Flash`, `ECU Live Telemetry & Diagnostics`, `Reference Super-Catalogue`, `Binary ROM Difference Analyzer`, `AFR Auto-Tune Assistant`, `How to Use`, `Keyboard Shortcuts`, `About`, dan `Software Updates` berjalan di dalam **`FloatingWindow`** fleksibel:

- **Minimize (`-`):** Jendela dilipat sementara ke Status Bar bawah sebagai tombol pill biru (`Restore ...`). Klik pill di Status Bar untuk membuka jendela kembali tanpa kehilangan state form.
- **Maximize / Restore (`+`):** Memperluas modal agar penuh di ruang kerja.
- **Pin on Top (`Pin` icon):** Menahan jendela tetap berada di lapisan teratas.
- **Tutup cepat:** Tekan tombol silang merah di kiri atas header modal atau tombol **`Esc`**.

Pada build desktop Tauri, jendela-jendela ini juga dapat diakses langsung lewat parameter URL internal (`?window=<id>`):

| Parameter URL Standalone | Jendela / Konten yang Dibuka |
| --- | --- |
| `?window=telemetry` | `ECU Live Telemetry & Diagnostics` |
| `?window=flash` | `ECU Read & Flash` (Flash & Diagnostics Cockpit) |
| `?window=toolkit` | `Engineering Toolkit` (12 Tab Kalkulator) |
| `?window=catalogue` | `Reference Super-Catalogue` (15.752 entri) |
| `?window=diff` | `Binary ROM Difference Analyzer` |
| `?window=workbench` | `Calibration Workbench` (6 Tab) |
| `?window=autotune` | `AFR Auto-Tune Assistant` |
| `?window=guide` | `How to Use kiviTuner` (Panduan Interaktif) |
| `?window=shortcuts` | `Keyboard Shortcuts Cheatsheet` |
| `?window=about` | `About kiviTuner` |
| `?window=updater` | `Software Updates` |
| `?window=tab&tabId=...&kind=...` | Jendela tab editor terpisah (`map-table`, `map-3d`, `map-split`, `hex`, `waveform`) |

### Perbedaan Menu Bar Antar-OS (Web, Windows, Linux vs macOS)

- **Web Preview, Windows (`WebView2`), & Linux (`WebKitGTK`):** Menggunakan bilah menu dalam-jendela React (`KiviMenuBar`) berisi 7 menu cascading lengkap (otomatis terlipat menjadi tombol `Menu` di lebar `< 768px`) beserta kontrol jendela adaptif OS di desktop (Windows menampilkan ikon vektor murni Minimize/Maximize/Close di kanan atas; Linux & macOS menampilkan traffic light lebih besar di kiri atas).
- **macOS (`WKWebView`):** Menyembunyikan menu dalam-jendela (`hideInWindowMenus = true`) dan memakai **Native OS Top Menu Bar** (`build_macos_menu`) dengan **48 ID aksi** terverifikasi 1:1 terhadap dispatcher frontend (`File`, `Edit`, `Definition`, `View`, `Reverse`, `ECU`, `Window`, `Help`) serta pintasan `Cmd` (`⌘`) native via `keyboardPlatform.ts`. Aksi tingkat lanjut yang tidak ada di menu top bar macOS (mis. radio `Cell Display Mode`, `Palette`, `Driver Profile`, atau `Import/Export INI/KP`) tetap tersedia penuh melalui Toolbar editor, Activity Rail, dan `Command Palette` (`Cmd+K`).

### Preferensi & Reset Pengaturan Workspace

- **Penyimpanan Lokal Otomatis:** Tema (**Carbon Dark** / **Lab Light**), preset layout, sensitivitas scanner, lebar panel Explorer/Inspector, rasio split, crosshair sync, dan riwayat *Recent ROMs* tersimpan otomatis di penyimpanan lokal aplikasi (tidak ada dialog terpisah bernama `Settings`; seluruh preferensi langsung diatur dari Menu Bar `View` / toolbar).
- **Reset Pengaturan:** Pilih **`Help -> Reset Workspace Settings`** untuk memulihkan layout ke `standard`, `Engineering Values`, palet `classic`, sensitivitas `balanced`, crosshair sync aktif, serta mengosongkan daftar *Recent ROMs*.

---

## 3. Daftar Lengkap Pintasan Keyboard (`ShortcutsModal` — Tekan `F1`)

> **Multi-OS (`keyboardPlatform.ts`):** Di macOS, semua modifier `Ctrl` dan `Alt` pada daftar di bawah otomatis menjadi **`Cmd` (`⌘`)** dan **`Option` (`⌥`)** — baik di dalam aplikasi maupun di dialog `Keyboard Shortcuts` (`F1`) dan `How to Use`.

![Jendela Keyboard Shortcuts Cheatsheet](assets/modal_shortcuts_1440x900_dark.png)

### Navigasi & Workspace (`Navigation & Workspace`)

| Tombol | Fungsi |
| --- | --- |
| `Ctrl+Shift+O` | **Smart Open / Import** — memuat `.bin`, `.hex`, `.s19`, `.vbf`, `.xdf`, `.a2l`, `.dam`, `.kp`, `.ols`, `.csv`, `.kiviproj` |
| `Ctrl+O` | **Open Binary ROM** — membuka pemilih file biner utama |
| `Ctrl+D` | **Load XDF Definition** — memuat definisi XDF overlay |
| `Ctrl+K` | **Command Palette** — membuka pencari cepat aksi & semua peta (bekerja walau kursor berada di dalam kotak ketik) |
| `Ctrl+W` | **Close Active Tab** — menutup tab workspace aktif |
| `Ctrl+Shift+W` | **Calibration Workbench** — membuka jendela 6-tab Calibration Workbench |
| `Ctrl+S` | **Save Modified ROM** — menyimpan citra biner yang sudah diedit |
| `Ctrl+Shift+S` | **Save As...** — menyimpan revisi baru lewat Export Checksum Guard |
| `Ctrl+Z` | **Undo Calibration Edit** — membatalkan perubahan terakhir |
| `Ctrl+Y` / `Ctrl+Shift+Z` | **Redo Calibration Edit** — menerapkan kembali edit yang di-Undo |
| `Ctrl+Shift+C` | **Commit Project Snapshot** — menyimpan checkpoint delta bernama di riwayat proyek |
| `Ctrl+Alt+Z` | **Rollback Changes** — memulihkan seluruh byte ke kondisi stok awal |
| `Ctrl+B` | **Binary Diff Engine** — membuka penganalisis selisih biner |
| `Ctrl+F` | **Heuristic Map Scanner** — menjalankan auto-scan peta di dock kanan |
| `Ctrl+\` | **Toggle Split 2D+3D View** — beralih tampilan 2D dengan Split 2D+3D |
| `F1` | **Keyboard Shortcuts** — membuka panduan pintasan keyboard |
| `Esc` | **Close / Cancel** — menutup modal/menu flyout teratas, membatalkan drag/edit, atau menghapus seleksi sel |

### Editor Matriks Heatmap 2D (`2D Heatmap Matrix`)

| Tombol | Fungsi |
| --- | --- |
| `Arrow Keys` | Menggeser kursor sel aktif |
| `Shift + Arrow Keys` | Memperluas blok seleksi multi-sel |
| `Ctrl+A` | Memilih seluruh sel tabel aktif |
| `Ctrl+C` / `Ctrl+V` | Menyalin / menempel blok nilai TSV antar sel atau program spreadsheet |
| `Ctrl+Shift+V` | Membuka **Paste Special** (Tambah / Kali / Raw Hex) |
| `Enter` | Memulai pengeditan angka langsung (*inline edit*) pada sel fokus |
| `+` / `-` | Menaikkan / menurunkan sel terpilih sebesar **Fine Step** |
| `PageUp` / `PageDown` | Menaikkan / menurunkan sel terpilih sebesar **Coarse Step** |
| `%` (atau `P`) | Membuka dialog **Scale Percentage** untuk blok terpilih |
| `=` | Membuka dialog **Set Fixed Value** untuk blok terpilih |
| `*` | Membuka dialog **Paste Special (Multiply)** cepat |
| `S` | Menerapkan **Smooth 3x3** pada area terpilih |
| `I` | **Bilinear 2D Interpolation** |
| `H` | **Horizontal Interpolation** (kiri ke kanan per baris) |
| `V` | **Vertical Interpolation** (atas ke bawah per kolom) |
| `O` | **Outer Linear Interpolation** dari nilai tepi luar |
| `C` | **Cubic Catmull-Rom Interpolation** |
| `Delete` / `Backspace` | **Revert Selection to Stock** (mengembalikan sel terpilih ke nilai ROM asli) |

### Tampilan Surface 3D (`3D Surface View`)

| Input / Tombol | Fungsi |
| --- | --- |
| `Left Click + Drag` | Memutar kamera mengitari mesh (`Yaw` & `Pitch`) |
| `Right Click + Drag` / `Middle` / `Shift+Drag` | Menggeser posisi pandang kamera (*Pan*) |
| `Scroll Wheel` | Memperbesar / memperkecil zoom kamera 3D |
| `Alt + Drag` (atau tombol Drag Mode) | Menarik ketinggian vertex sumbu Z pada area terpilih langsung di mesh 3D |
| `+` / `-` / `%` / `Arrow Keys` | Mengubah nilai Z sel terpilih dari dalam tampilan 3D |
| `R` | Reset kamera ke preset Isometric |
| `T` | Preset sudut atas (*Top-Down*) |
| `S` | Preset profil samping (*Side Profile*) |
| `F` | Preset profil depan (*Front Profile*) |

### 2D Binary Waveform (`2D Waveform`)

| Input / Tombol | Fungsi |
| --- | --- |
| `[` / `]` | Mengurangi / menambah lebar **Pitch** (jumlah byte per baris pindaian) |
| `B` | Berpindah antara mode **8-Bit** dan **16-Bit** |
| `E` | Berpindah endianness **Little Endian (LE)** dan **Big Endian (BE)** |
| `Shift + Drag` | Menandai rentang alamat biner untuk ekstraksi kandidat peta (`Extract Map`) |
| `Ctrl + Scroll` | Memperbesar / memperkecil amplitudo resolusi waveform |
| `Double Click` | Mengunci inspeksi offset biner & nilai mentah |
| `Esc` | Menghapus blok seleksi rentang waveform |

### Hexdump Pro (`Hex Viewer`)

| Tombol | Fungsi |
| --- | --- |
| `W` / `M` | Mempersempit / memperlebar jumlah kolom byte per baris (`8B`..`32B`) |
| `F` / `Shift+F` | Melompat ke blok **Candidate / Potential Map** berikutnya / sebelumnya |
| `K` | **Create Map from Selection** — membuat definisi peta baru langsung dari rentang byte yang disorot |

### Navigasi Pohon Map Explorer (`Map Explorer Tree`)

| Tombol | Fungsi |
| --- | --- |
| `ArrowDown` / `ArrowUp` | Pindah fokus ke folder atau peta berikutnya / sebelumnya |
| `ArrowRight` / `ArrowLeft` | Buka / tutup folder aktif atau kembali ke folder induk |
| `Enter` / `Space` | Buka peta terpilih di editor atau buka-tutup folder |
| `Double-click Divider` | Reset lebar panel Map Explorer (`264px`, rentang `180-520px`) atau Inspector (`280px`) |

### Akuisisi & Datalogging (`Acquisition`)

| Tombol | Fungsi |
| --- | --- |
| `F9` | **Toggle Datalog Recording** — memulai / menghentikan rekaman datalog (aktif **hanya saat status ECU terhubung (`Connected`)** di build desktop; menampilkan notifikasi peringatan bila belum terhubung atau berjalan di browser) |
