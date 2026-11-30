/**
 * Structured workflow guide chapters and search/navigation helpers for the
 * interactive "How to Use kiviTuner" tutorial window.
 */

export type TutorialSceneId =
  | 'workspace'
  | 'explorer'
  | 'tables'
  | 'scalar-flag'
  | 'hex-reverse'
  | 'diff-checksum'
  | 'telemetry-ecu'
  | 'diag-moto-uds';

export interface TutorialCallout {
  pin: number;
  label: string;
  detail: string;
}

export interface TutorialShortcut {
  keys: string[];
  action: string;
}

export interface TutorialChapter {
  id: TutorialSceneId;
  index: number;
  shortTitle: string;
  title: string;
  subtitle: string;
  menuPath: string;
  figureCaption: string;
  figureAriaLabel: string;
  shortcuts: TutorialShortcut[];
  callouts: TutorialCallout[];
  steps: string[];
  tip: string;
  keywords: string[];
}

export const TUTORIAL_CHAPTERS: readonly TutorialChapter[] = [
  {
    id: 'workspace',
    index: 1,
    shortTitle: 'Mulai Cepat',
    title: 'Mulai Cepat & Navigasi Workspace',
    subtitle: 'Buka file ROM BIN, muat definisi XDF, lalu atur panel kerja utama dan tema.',
    menuPath: 'File -> Open ROM... / Definition (XDF) -> Load XDF...',
    figureCaption: 'Potongan atas Menu Bar Tahoe, Activity Rail kiri, dan Workspace Tab Bar.',
    figureAriaLabel:
      'Ilustrasi potongan workspace utama KiviTuner berisi Menu Bar, indikator Checksum, Activity Rail, dan tab peta.',
    shortcuts: [
      { keys: ['Ctrl', 'O'], action: 'Buka file ROM BIN' },
      { keys: ['Ctrl', 'D'], action: 'Muat file definisi XDF' },
      { keys: ['Ctrl', 'K'], action: 'Command Palette' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Menu Bar, Checksum & Update Pill',
        detail: 'Menampung 7 menu utama (termasuk Help -> Check for Updates...), indikator Checksum (SUM1.0 / TWOSCOMP1.0 / ONESCOMP1.0), Def Signature, dan Delta byte aktif.',
      },
      {
        pin: 2,
        label: 'Activity Rail Kiri',
        detail: 'Beralih cepat ke Map Explorer, Inspector, Discovery Scanner, Hex, Waveform, jendela pop-out OS terpisah, dan tema Dark/Light.',
      },
      {
        pin: 3,
        label: 'Workspace Tabs, Split View & Tab Pop-Out',
        detail: 'Kelola multi-dokumen ROM dengan status checksum per tab, Split View/Split 3D responsif, impor smart batch (.bin, .ori, .phf, .xdf, .csv, .adx, .a2l, .ini), serta lepas tab ke floating/OS window tersinkron.',
      },
    ],
    steps: [
      'Pilih File -> Open ROM... (Ctrl+O) atau jatuhkan file via Smart Import untuk memuat .bin, .ori, .rom, Intel HEX, Motorola S19, VBF, atau Ford PHF sekaligus identifikasi keluarga ECU.',
      'Pilih Definition (XDF) -> Load XDF... (Ctrl+D), definisi CSV/TSV, atau .kivi.json; peta XDF dimuat sebagai lensa Defs tanpa menghapus peta Blind atau Custom yang sudah ada, dan bisa dilepas kapan saja lewat Unload Definitions (Keep ROM).',
      'Gunakan ROM Discovery Scanner di dock kanan untuk Blind Auto V3 pada ROM aktif (serta Learn Rules from Defs atau Save .xdf/.ols), atau buka Reverse Engineer -> Calibration Workbench untuk merge XDF Include/Merge, porting lintas ROM, Checksum Workbench 55 Engine OEM, dan inspeksi akuisisi .adx.',
      'Klik tombol detach di Workspace Tab Bar untuk memisahkan tab ke floating/OS window mandiri, atau tekan Ctrl+K (Command Palette) untuk perintah cepat.',
    ],
    tip: 'Setiap dokumen ROM di tab bar menyimpan status dan riwayat checksum masing-masing secara terpisah; mengekspor ulang .xdf tetap mempertahankan header, lookup table, sync group, vislevel, dan lock Read-Only.',
    keywords: ['open', 'rom', 'bin', 'ori', 'phf', 'xdf', 'include', 'merge', 'csv', 'adx', 'signature', 'tema', 'dark', 'light', 'command palette', 'workspace', 'multi-rom', 'tab', 'update'],
  },
  {
    id: 'explorer',
    index: 2,
    shortTitle: 'Map Explorer',
    title: 'Folder Map Explorer, Filter Boolean, Visibility & Kandidat Peta',
    subtitle: 'Cari dengan operator boolean, saring Visibility Level 0-10, pantau ikon Read-Only Lock, dan kelola definisi.',
    menuPath: 'Sidebar Kiri (Map Explorer) / Definition (XDF) -> Create New... / Calibration Workbench -> Batch Tools',
    figureCaption: 'Potongan sidebar Map Explorer dengan filter boolean/prefix, filter Visibility Level, folder lipat bertingkat, dan Candidate Regions.',
    figureAriaLabel:
      'Ilustrasi potongan Map Explorer menampilkan kolom pencarian boolean, filter dimensi, filter vislevel, ikon gembok Read-Only, pohon folder peta, dan Candidate Regions.',
    shortcuts: [
      { keys: ['Ctrl', 'F'], action: 'Jalankan Structural / Heuristic Scan' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Cari Boolean, Chip Sumber & Filter Vis / Dimensi',
        detail: 'Mendukung kueri AND, OR, NOT, tanda minus (-term), kutip frasa, prefix cat:, kind:, unit:, addr:, chip sumber (All / Defs / Blind / Custom + tombol Unload Defs), filter dimensi 2D/1D/1x1, dan Visibility Level (All / <=Lv / =Lv 0-10).',
      },
      {
        pin: 2,
        label: 'Ikon Read-Only Lock & Def Signature Badge',
        detail: 'Menandai parameter terkunci (baseflags 0x02) dengan ikon gembok serta menampilkan status verifikasi isi peta dan Def Signature ROM.',
      },
      {
        pin: 3,
        label: 'Batch Tools, Metadata XDF & Candidate Regions',
        detail: 'Gunakan Batch Tools di Definitions Tab untuk menggeser alamat/endian/signed/vislevel massal dan mengecek siklus referensi persamaan/link axis.',
      },
    ],
    steps: [
      'Ketik pencarian langsung atau sintaks boolean (contoh: (fuel OR ign) NOT idle unit:deg) untuk menyaring folder Map Explorer seketika.',
      'Pilih filter Visibility (All / <=Lv / =Lv) untuk menyembunyikan parameter kalibrasi tingkat lanjut atau menyaring level visibilitas 0-10.',
      'Klik ikon pensil pada peta (Map Properties) untuk mengatur Unique ID, Visibility Level, Fine/Coarse Step, Value Lookup Ref ID, opsi Read-Only, dan Disable Arbitrary Input.',
      'Buka Definitions Tab untuk menjalankan Batch Tools (Shift Address / Set Visibility / Set Endian) serta Check Circular Refs pada persamaan atau axis link.',
    ],
    tip: 'Klik ikon Split pada item peta di Explorer untuk menaruh peta pembanding independen di panel kedua; item Read-Only tetap aman untuk disalin tetapi terkunci dari modifikasi.',
    keywords: ['explorer', 'folder', 'filter', 'boolean', 'and', 'or', 'not', 'vislevel', 'visibility', 'readonly', 'lock', '2d', '1d', '1x1', 'candidate', 'potential maps', 'kategori', 'xdf', 'bulk edit'],
  },
  {
    id: 'tables',
    index: 3,
    shortTitle: 'Tabel & Kurva',
    title: 'Edit Tabel 2D, Kurva 1D, Sync Group & Surface 3D',
    subtitle: 'Atur Fine/Coarse Step, sinkronkan grup peta (Sync Group), serta haluskan dan inspeksi Surface 3D.',
    menuPath: 'Edit & Table Math / Toolbar Workspace (2D Table, Split 3D, Full 3D)',
    figureCaption: 'Potongan Heatmap Matrix 2D beserta toolbar step Fine/Coarse, lencana Sync/Read-Only, dan pratinjau Surface 3D.',
    figureAriaLabel:
      'Ilustrasi potongan editor tabel 2D Heatmap lengkap dengan sel warna, seleksi blok, kontrol step, lencana Sync Group, dan Surface 3D.',
    shortcuts: [
      { keys: ['+'], action: 'Naikkan sel sebesar Fine Step' },
      { keys: ['PageUp'], action: 'Naikkan sel sebesar Coarse Step' },
      { keys: ['S'], action: 'Smooth 3x3 area terpilih' },
      { keys: ['I'], action: 'Interpolasi Bilinear 2D' },
      { keys: ['Ctrl', '\\'], action: 'Split 3D (2D + Surface 3D)' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Fine/Coarse Step, Read-Only & Sync Group',
        detail: 'Tombol +/- dan PageUp/PageDown mengikuti definisi Fine/Coarse Step; Sync Group memperbarui peta bank paralel otomatis setelah konfirmasi.',
      },
      {
        pin: 2,
        label: 'Toolbar Table Math (+, -, %, =, S, I, Outer)',
        detail: 'Tambah/kurang, skala persen, Smooth 3x3, Bilinear/Horizontal/Vertical/Outer/Cubic, Flip/Mirror/Transpose, dan Rescale Axis terserialisasi anti race-condition.',
      },
      {
        pin: 3,
        label: 'Surface 3D HUD & Kurva 1D Terkalibrasi',
        detail: 'Kontrol mengambang Camera (Iso/Top/Front/Side), Layers, legenda warna, serta grafik kurva 1D dengan overlay garis stok.',
      },
    ],
    steps: [
      'Pilih peta 2D/1D di Map Explorer; bila parameter terhubung ke Sync Group, dialog konfirmasi akan muncul sebelum edit perdana disebar ke seluruh peer (atau pilih Always Auto-Sync).',
      'Seret kursor pada sel Heatmap lalu gunakan dropdown Step Size (Fine/Coarse Step), tombol +/- atau LSB, serta PageUp/PageDown.',
      'Untuk persamaan sel XDF kompleks, mesin evaluasi mendukung operator AND (&), OR (|), XOR (^), NOR (!|), NAND (!&), fungsi IF/CASE/LOOKUP, serta pemisah koma maupun titik koma (;).',
      'Tekan Split 3D atau Full 3D (Ctrl+\\) untuk melihat bentuk permukaan kalibrasi dan mendeteksi puncak/cekungan ekstrem sebelum menyimpan ROM.',
    ],
    tip: 'Peta yang ditandai Read-Only (baseflags 0x02) otomatis menonaktifkan semua kontrol ubah sel di UI maupun store sehingga byte kalibrasi sensitif tidak berubah tanpa sengaja.',
    keywords: ['tabel', 'heatmap', '2d', '3d', 'surface', 'kurva', '1d', 'smooth', 'interpolasi', 'math', 'sync group', 'fine step', 'coarse step', 'readonly', 'lsb'],
  },
  {
    id: 'scalar-flag',
    index: 4,
    shortTitle: 'Scalar 1x1 & Flag',
    title: 'Editor Scalar 1x1, Value Lookup & Sakelar Bitmask Flag',
    subtitle: 'Pilih opsi Value Lookup Table, kunci input bebas (Lookup Only), atur konstanta skalar, dan switch bitflag.',
    menuPath: 'Map Explorer -> Filter 1x1 / Definition (XDF) -> Create 1x1 Scalar / Bitmask Flag',
    figureCaption: 'Potongan ScalarFlagEditor dengan dropdown Value Lookup, Decimal, Raw Hex, Binary, dan sakelar bitmask.',
    figureAriaLabel:
      'Ilustrasi potongan Scalar dan Bitmask Flag Editor menampilkan dropdown Value Lookup Table, nilai desimal, hex, biner, delta baseline, serta tombol bit.',
    shortcuts: [
      { keys: ['Ctrl', 'Z'], action: 'Undo perubahan terakhir' },
      { keys: ['Ctrl', 'Y'], action: 'Redo perubahan' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Value Lookup Selector & Lookup-Only Mode',
        detail: 'Jika parameter menautkan XDFLOOKUPTABLE/VALUELOOKUPREF, dropdown opsi tampil otomatis; flag 0x04 mengunci input bebas agar hanya pilihan lookup yang sah yang dipakai.',
      },
      {
        pin: 2,
        label: 'Nilai Terkalibrasi, Raw Hex & Sakelar Bitmask',
        detail: 'Representasi Engineering, Raw Hex, Binary, Step +/- Fine (Shift untuk Coarse), dan klik individual bitmask tersinkron otomatis.',
      },
      {
        pin: 3,
        label: 'Baseline Delta, Sync Guard & Grid View',
        detail: 'Pantau selisih stok, proteksi Read-Only, konfirmasi Sync Group jika tergabung dalam bank paralel, serta tombol Grid View satu klik.',
      },
    ],
    steps: [
      'Klik filter 1x1 di Map Explorer atau buat parameter baru melalui Create 1x1 Scalar / Create Bitmask Flag.',
      'Jika parameter terhubung ke Lookup Table, pilih preset label di dropdown Lookup (saat Lookup Only aktif, input angka bebas otomatis dikunci demi keamanan).',
      'Untuk skalar numerik bebas, ketik nilai langsung, gunakan tombol -/+ (tahan Shift untuk Coarse Step), atau tulis Raw Hex secara presisi.',
      'Untuk flag biner, klik tombol Flag Mask Switch atau kotak Bit individual, dan gunakan tombol Revert Stock untuk memulihkan nilai awal.',
    ],
    tip: 'Gunakan fitur Check Float Roundtrip / Map Properties untuk memastikan nilai skalar maupun persamaan terbalik menulis byte mentah secara konsisten.',
    keywords: ['scalar', '1x1', 'bitmask', 'flag', 'switch', 'bit', 'hex', 'binary', 'grid view', 'lookup', 'lookup only'],
  },
  {
    id: 'hex-reverse',
    index: 5,
    shortTitle: 'Hex Pro & Ledger',
    title: 'Hexdump Pro & Change Ledger',
    subtitle: 'Inspeksi byte mentah 8b/16b, navigasi kandidat peta, dan pantau setiap perubahan ROM.',
    menuPath: 'Tab Workspace -> Hex / Inspector Sidebar -> Change Ledger (vs Original)',
    figureCaption: 'Potongan Hexdump Pro toolbar, sorotan Diff & Potential Maps, Data Inspector, dan Change Ledger.',
    figureAriaLabel:
      'Ilustrasi potongan Hexdump Pro menampilkan kontrol 8b 16b Hex Dec, Diff hijau, kandidat peta amber, Data Inspector, dan Change Ledger.',
    shortcuts: [
      { keys: ['W'], action: 'Persempit kolom Hex' },
      { keys: ['M'], action: 'Perlebar kolom Hex' },
      { keys: ['F'], action: 'Lompat ke Potential Map berikut' },
      { keys: ['Shift', 'F'], action: 'Potential Map sebelumnya' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Kontrol 8b/16b, Hex/Dec & Diff',
        detail: 'Atur lebar kata, format angka, jumlah kolom 8B..32B, dan sorot hijau byte yang berubah.',
      },
      {
        pin: 2,
        label: 'Navigasi < Maps > & Promote Map',
        detail: 'Lompat ke blok amber hasil Auto-Scan lalu pilih rentang byte untuk dijadikan peta lewat Promote Map.',
      },
      {
        pin: 3,
        label: 'Inspector Change Ledger',
        detail: 'Daftar klaster byte termodifikasi terhadap ROM asli; klik baris mana saja untuk melompat ke alamatnya di Hex.',
      },
    ],
    steps: [
      'Buka tab Hex di Workspace Tab Bar (atau lepas ke jendela terpisah) maupun tekan ikon Hex di Activity Rail.',
      'Gunakan tombol 8b/16b/32b/f32, Hex/Dec, serta Factor/Offset, klik-ganda sel hexdump untuk edit byte langsung dengan Undo/Redo penuh, serta tombol -/+ kolom (atau hotkey W / M) agar pola struktur tabel terlihat jelas.',
      'Aktifkan tombol Diff untuk menandai byte yang berbeda dari ROM stok, dan tekan F / Shift+F untuk menelusuri Potential Maps.',
      'Klik awal lalu Shift+Klik akhir rentang byte di hex grid dan tekan Create Map (K) atau Promote Map untuk langsung membuat definisi tabel meski tanpa file XDF.',
    ],
    tip: 'Data Inspector di bagian bawah Hex viewer otomatis membaca nilai BE/LE u8, i8, u16, i16, u32, i32, hingga f32 pada kursor aktif.',
    keywords: ['hex', 'hexdump', 'hex editor', '8b', '16b', 'diff', 'promote map', 'change ledger', 'inspector', 'waveform'],
  },
  {
    id: 'diff-checksum',
    index: 6,
    shortTitle: 'Diff & Checksum',
    title: 'Binary Diff, Checksum & Simpan ROM',
    subtitle: 'Bandingkan revisi file biner, perbaiki checksum OEM, lalu simpan tanpa menimpa stok.',
    menuPath: 'Reverse Engineer -> Binary Diff Engine / Checksum & Integrity / File -> Save As...',
    figureCaption: 'Potongan tabel Binary Diff Engine bersama status verifikasi Checksum dan opsi Save As.',
    figureAriaLabel:
      'Ilustrasi potongan modal Binary Diff, kartu Verifikasi Checksum OEM, dan menu File Save As.',
    shortcuts: [
      { keys: ['Ctrl', 'B'], action: 'Buka Binary Diff Modal' },
      { keys: ['Ctrl', 'Shift', 'C'], action: 'Commit snapshot delta' },
      { keys: ['Ctrl', 'Alt', 'Z'], action: 'Rollback ke ROM original' },
      { keys: ['Ctrl', 'S'], action: 'Simpan ROM aktif' },
      { keys: ['Ctrl', 'Shift', 'S'], action: 'Save As salinan baru' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Binary Diff & Pencarian Boolean',
        detail: 'Bandingkan ROM aktif dengan file pembanding, saring blok memakai kueri AND/OR/NOT, serta ekstrak perubahan menjadi tabel baru.',
      },
      {
        pin: 2,
        label: '55 Engine OEM, Export Guard & Plugin Eksternal',
        detail: 'Mendukung 55 engine native (BMW MSS52/MSS54/ME7.2, Ford SID208/SID209, Volvo M4.4, Saab T5/T7, MED17/EDC17), XDF, JSON Custom Plugin, Blind Sweep, serta inspeksi statis DEV###.dll & CLI JSON.',
      },
      {
        pin: 3,
        label: 'Commit Snapshot, Undo & Save As',
        detail: 'Simpan checkpoint delta (Ctrl+Shift+C), rollback (Ctrl+Alt+Z), dan ekspor via konfirmasi Export Checksum Guard agar stok original tetap aman.',
      },
    ],
    steps: [
      'Buka Reverse Engineer -> Binary Diff Engine -> Open Diff Modal (Ctrl+B), lalu ketik filter boolean/prefix untuk menyaring region ROM yang berbeda atau ekstrak menjadi definisi peta baru.',
      'Buka Calibration Workbench -> tab Checksums, jalankan Auto-Detect All OEM (51) atau saring katalog per tier (Full / Partial / Experimental) serta cek note proteksi RSA/TPROT.',
      'Untuk ROM khusus, gunakan tab External Checksum Plugins (scan statis PE32 DEV###.dll + CLI JSON), Custom JSON Checksum Plugin, Blind Checksum Sweep, atau XDF <XDFCHECKSUM>.',
      'Saat memilih File -> Save As... (Ctrl+Shift+S), Export Checksum Modal memverifikasi integritas ROM secara sinkron sebelum file ditulis ke disk atau diteruskan ke Flash ECU.',
    ],
    tip: 'Plugin DLL terkompresi UPX atau yang mengunci otentikasi host tidak pernah di-bypass; selalu utamakan engine native kiviTuner atau CLI JSON lintas-OS agar aman saat menyimpan dan flashing.',
    keywords: ['diff', 'binary diff', 'search', 'boolean', 'checksum', 'auto-fix', '51 oem', 'mss54', 'sid209', 'volvo', 'm4.4', 'trionic', 'med17', 'edc17', 'plugin', 'dev023', 'export guard', 'commit', 'rollback', 'save', 'save as', 'revert', 'stock', 'oem'],
  },
  {
    id: 'telemetry-ecu',
    index: 7,
    shortTitle: 'Telemetry & Kabel',
    title: 'Live Telemetry RPM, Adapter Multi-Transport & Flash ECU',
    subtitle: 'Pantau RPM bergaya cockpit, pilih koneksi USB/Bluetooth/Wi-Fi/K-Line/OpenPort2/J2534, serta read/flash ECU ROM.',
    menuPath: 'Acquisition & ECU -> Live Telemetry & Auto-Tune / Flash ECU',
    figureCaption: 'Potongan panel Telemetry Dashboard (ARC/TRACK), koneksi Auto-Baud/Wi-Fi/K-Line, serta Read & Flash ROM.',
    figureAriaLabel:
      'Ilustrasi potongan kluster RPM Live Telemetry dan panel koneksi ELM327 USB Bluetooth Wi-Fi, OpenPort 2.0, dan Read Flash ECU.',
    shortcuts: [
      { keys: ['F9'], action: 'Mulai rekaman Datalog' },
      { keys: ['Esc'], action: 'Tutup jendela aktif teratas' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Supercar Cluster (ARC / TRACK)',
        detail: 'Menampilkan RPM, shift LED bar, gear, kecepatan, TPS, dan status AFR lewat ELM327 USB, Bluetooth SPP, atau Wi-Fi.',
      },
      {
        pin: 2,
        label: 'Multi-Transport & Probe Clone',
        detail: 'Auto-baud 38400/115200/9600 bps, 13 profil bus mobil dan motor, Wi-Fi TCP 192.168.0.10:35000, serta Raw K-Line FTDI.',
      },
      {
        pin: 3,
        label: 'Floating Multi-Window & Read/Flash',
        detail: 'Read dan Flash ROM lewat OpenPort 2.0, SAE J2534 (+ bridge 32-bit), SocketCAN ISO-TP, DoIP, atau Raw K-Line.',
      },
    ],
    steps: [
      'Buka Acquisition & ECU -> Driver Profile untuk memilih obd2:auto (USB/Bluetooth SPP), ini_serial, obd2_wifi, atau adx_serial (.adx stream), lalu sambungkan Telemetry Dashboard (20Hz).',
      'Gunakan mode ARC atau TRACK dan muat sample/CSV datalog untuk menguji replay grafik serta review Auto-Tune sebelum menyambung kendaraan.',
      'Buka Calibration Workbench -> ECU Tools (Multi-ECU 12-Domain Capability Matrix) untuk mengecek status dukungan parsing, checksum, diagnosa, dan status offline physical flashing.',
      'Jika memakai dongle ELM327 murah pada tab Flash ECU / Diagnostics, tekan Probe Clone untuk memeriksa dukungan perintah ATSH, ATCAF0, dan ATTP5 terlebih dahulu.',
    ],
    tip: 'Adapter ELM327 (USB, Bluetooth SPP, maupun Wi-Fi) dikunci untuk diagnosa & telemetry. Selalu cek 12-Domain Capability Matrix sebelum mencoba koneksi bench atau kendaraan.',
    keywords: ['telemetry', 'rpm', 'arc', 'track', 'adx', 'capability', 'matrix', 'multi-ecu', 'elm327', 'bluetooth', 'wifi', 'auto-baud', 'probe', 'flash', 'openport', 'j2534', 'socketcan', 'k-line', 'window'],
  },
  {
    id: 'diag-moto-uds',
    index: 8,
    shortTitle: 'Diagnostik & Motor',
    title: 'Kokpit Diagnostik Multi-ECU, UDS Active Test & Motor',
    subtitle: 'Scan 54+ PID OBD-II, kamus DTC, scanner multi-ECU, servis UDS 0x10/0x22/0x31/0x2F, serta kabel modifikasi Honda/Yamaha/Kawasaki/Suzuki.',
    menuPath: 'Acquisition & ECU -> Flash ECU -> Tab Diagnostics (5 Sub-Tab)',
    figureCaption: 'Potongan 5 sub-tab Diagnostics Cockpit: Overview & DTCs, Live PIDs, UDS Service/Active Test, Motorcycle Lab, dan Raw Terminal.',
    figureAriaLabel:
      'Ilustrasi kokpit diagnostik 5 sub-tab menampilkan Multi-ECU Scanner, UDS Routine dan IOControl, Motorcycle Lab beserta panduan pinout kabel modifikasi, dan Raw Terminal.',
    shortcuts: [
      { keys: ['Enter'], action: 'Kirim perintah di Raw Terminal' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Overview, Multi-ECU & 54+ Live PIDs',
        detail: 'Scan 0x7E0 sampai 0x7E7 dan CAN 29-bit, baca Mode 02 Freeze Frame, I/M Readiness, Mode 0A/06, serta lookup kamus DTC offline.',
      },
      {
        pin: 2,
        label: 'UDS Session, Reset & Active Tests',
        detail: 'Masuk Session 0x10, baca DID 0x22, jalankan RoutineControl 0x31 dan IOControl 0x2F lengkap tombol Return Control to ECU (0x00).',
      },
      {
        pin: 3,
        label: 'Motorcycle Lab, Pinout & Raw Terminal',
        detail: 'Baca live sensor, kode kedip Honda 4-pin (Table 11/73/74/60), Yamaha/KDS/SDS, panduan pinout DLC modifikasi, dan konsol AT/OBD hex.',
      },
    ],
    steps: [
      'Masuk ke tab Diagnostics di panel Flash ECU, lalu tekan Scan All ECUs (0x7E0-0x7E7) di sub-tab Overview & DTCs untuk memilih ECU target, membaca baterai/VIN, DTC, Readiness, serta Freeze Frame.',
      'Buka sub-tab Live OBD PIDs untuk memindai seluruh sensor Mode 01 yang didukung ECU dan memantau hasil tes monitor Mode 06.',
      'Gunakan sub-tab UDS Service & Active Tests untuk berpindah sesi 0x10, membaca DID 0x22, atau menjalankan adaptasi 0x31 / aktuator 0x2F (selalu klik Return Control to ECU 0x00 setelah uji selesai).',
      'Untuk motor, buka sub-tab Motorcycle Lab, pilih Honda 4-pin K-Line, Euro 5 CAN, Yamaha, KDS, atau SDS, cocokkan pengkabelan modifikasi dengan Modified DLC Pinout Guide, lalu cek respon mentah lewat sub-tab Raw Terminal jika diperlukan.',
    ],
    tip: 'Dongle ELM327 v2.1 murah yang gagal Probe ATTP5 tetap berjalan di mobil/motor Euro 5 CAN, sedangkan motor Honda 4-pin (wakeup 70ms/120ms) dan Yamaha/KDS/SDS K-Line sebaiknya memakai kabel Raw K-Line FTDI KKL 409.1 atau Tactrix OpenPort 2.0.',
    keywords: ['diagnostik', 'multi-ecu', 'dtc', 'freeze frame', 'readiness', 'pid', 'uds', '0x31', '0x2f', 'active test', 'motor', 'honda', 'yamaha', 'kawasaki', 'kds', 'suzuki', 'sds', 'pinout', 'kabel modifikasi', 'terminal', 'raw', 'euro5'],
  },
];

/** Filters tutorial chapters across title, subtitle, menu path, steps, tip, and keywords (supports multi-term space-separated matching). */
export function filterTutorialChapters(
  chapters: readonly TutorialChapter[],
  query: string
): TutorialChapter[] {
  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  if (tokens.length === 0) return [...chapters];

  return chapters.filter((ch) => {
    const haystack = [
      ch.shortTitle,
      ch.title,
      ch.subtitle,
      ch.menuPath,
      ch.tip,
      ...ch.keywords,
      ...ch.steps,
      ...ch.callouts.map((c) => `${c.label} ${c.detail}`),
    ]
      .join(' ')
      .toLowerCase();
    return tokens.every((tok) => haystack.includes(tok));
  });
}

/** Resolves previous or next chapter ID within the provided ordered list. */
export function resolveAdjacentChapterId(
  chapters: readonly TutorialChapter[],
  currentId: TutorialSceneId,
  delta: -1 | 1
): TutorialSceneId | null {
  const idx = chapters.findIndex((c) => c.id === currentId);
  if (idx < 0) return null;
  const next = chapters[idx + delta];
  return next ? next.id : null;
}
