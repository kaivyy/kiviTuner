import { TUTORIAL_CHAPTERS_EN, type HowToUseLanguage } from './howToUseI18n.ts';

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
    menuPath: 'File -> Smart Open / Import... / Open ROM... / Definition (XDF) -> Load XDF...',
    figureCaption: 'Menu Bar utama, indikator Checksum, Activity Rail kiri, dan Workspace Tab Bar.',
    figureAriaLabel:
      'Ilustrasi workspace utama kiviTuner berisi Menu Bar, indikator Checksum, Activity Rail, dan tab peta.',
    shortcuts: [
      { keys: ['Ctrl', 'O'], action: 'Buka file ROM BIN' },
      { keys: ['Ctrl', 'Shift', 'O'], action: 'Smart Open / Import' },
      { keys: ['Ctrl', 'D'], action: 'Muat file definisi XDF' },
      { keys: ['Ctrl', 'K'], action: 'Command Palette' },
      { keys: ['F1'], action: 'Daftar Pintasan' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Menu Bar, Checksum & Update Pill',
        detail: 'Memuat 7 menu utama (File, Edit, XDF, View, Reverse, ECU, Help), pill CS: CHK / OK / PART / BAD, jumlah Delta aktif, serta status rilis v0.1.10.',
      },
      {
        pin: 2,
        label: 'Activity Rail Kiri & Toolkit',
        detail: 'Akses cepat Map Explorer, Scanner, Hex Viewer, 2D Waveform, ROM Memory Map, Workbench, Flash Panel, Binary Diff, Inspector, Command Palette, dan tombol Toolkit (12 kalkulator tuning) di toolbar atas viewport.',
      },
      {
        pin: 3,
        label: 'Workspace Tabs, Smart Import & Provenance',
        detail: 'Kelola multi-dokumen ROM dengan status checksum per tab, Split View/Split 3D responsif, dialog Smart Import Confirmation + Evidence Provenance (Grade kompatibilitas), serta lepas tab via Pop Out atau Detach.',
      },
    ],
    steps: [
      'Pilih File -> Open ROM... (Ctrl+O) atau File -> Smart Open / Import... (Ctrl+Shift+O) untuk memuat .bin, .ori, .rom, Intel HEX, Motorola S19, VBF, .kiviproj, atau bundle .xdf/.a2l/.ini/.kp sekaligus deteksi keluarga ECU.',
      'Jika definisi mengalami mismatch, konflik identitas ECU, atau butuh kata sandi XDF, Smart Import Confirmation Modal menampilkan tabel verifikasi dan Evidence Provenance sebelum definisi diterapkan.',
      'Buka Discovery Scanner di dock kanan untuk Blind Auto V3 pada ROM aktif, atau Reverse Engineer -> Calibration Workbench untuk porting peta, Checksums 55 Engine OEM, dan Similarity.',
      'Gunakan tombol Pop Out / Detach di tab bar atau buka Shortcuts (F1) serta Command Palette (Ctrl+K) untuk berpindah alat dengan cepat.',
    ],
    tip: 'Setiap dokumen ROM di tab bar menyimpan status dan riwayat checksum masing-masing secara terpisah; mengekspor ulang .xdf tetap mempertahankan header, lookup table, sync group, vislevel, dan lock Read-Only.',
    keywords: ['open', 'rom', 'bin', 'ori', 'phf', 'xdf', 'include', 'merge', 'csv', 'adx', 'signature', 'tema', 'dark', 'light', 'command palette', 'workspace', 'multi-rom', 'tab', 'update', 'smart import', 'provenance', 'toolkit', 'memory map', 'shortcuts', 'f1'],
  },
  {
    id: 'explorer',
    index: 2,
    shortTitle: 'Map Explorer',
    title: 'Map Explorer Simple & Advanced, Popover Filter, Rekonsiliasi & Coupled Maps',
    subtitle: 'Cari peta dengan mudah di mode Simple, buka Filter terstruktur, atau aktifkan kueri Adv, kelola konflik sumber di Inspector, dan navigasi dengan keyboard.',
    menuPath: 'Sidebar Kiri (Map Explorer -> Filters / Simple|Adv) / Inspector -> Sources & Conflicts',
    figureCaption: 'Sidebar Map Explorer dengan tombol Filters, mode Simple/Adv, status kanonik, folder lipat bertingkat, dan Candidate Regions.',
    figureAriaLabel:
      'Ilustrasi Map Explorer menampilkan pencarian pemula, tombol Filters, toggle Simple/Adv, ikon gembok Read-Only, pohon folder peta, dan Candidate Regions.',
    shortcuts: [
      { keys: ['Ctrl', 'F'], action: 'Jalankan Heuristic Map Scanner' },
      { keys: ['Up', 'Down'], action: 'Navigasi pohon peta (Enter membuka peta)' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Mode Simple/Adv & Popover Filters',
        detail: 'Default Simple bebas jargon dengan kotak cari dan tombol Filters (Sumber All/Defs/Blind/Custom, Dimensi 2D/1D/1x1, Status Conflicts/Stale/Modified/Verified, serta Visibility Level 0-10). Mode Adv mengaktifkan bantuan kueri AND/OR/NOT dan prefiks cat:/kind:/unit:/addr:/source:/status:.',
      },
      {
        pin: 2,
        label: 'Rekonsiliasi Multi-Sumber & Inspector Sources & Conflicts',
        detail: 'Definisi XDF/A2L/DAMOS/XML/.kivi.json dan Blind V3 direkonsiliasi ke Canonical Key tunggal. Klik peta untuk melihat semua sumber, status Stale revisi, tombol Re-verify Workspace, dan tombol resolusi konflik di panel Inspector.',
      },
      {
        pin: 3,
        label: 'Blind Auto V3, Review Manual & Candidate Regions',
        detail: 'Jalankan Auto-Scan V3 di Scanner dock, kelola review Confirm/Reject manual per SHA-256 ROM, latih aturan kustom, ekspor .xdf/.ols/.kivi.json, atau bandingkan 2-4 ROM via Compare Multi-ROM.',
      },
    ],
    steps: [
      'Gunakan mode Simple bawaan untuk mencari nama peta/folder/offset 0x, atau klik Filters guna menyaring Sumber, Dimensi (2D/1D/1x1), Status (Conflicts/Stale/Modified), dan Visibility Level (0-10).',
      'Aktifkan toggle Simple -> Adv saat memerlukan kueri presisi seperti kind:2d AND cat:fuel atau status:conflict unit:deg.',
      'Jika ada lencana Conflict atau Stale Check, buka panel Inspector -> Sources & Conflicts untuk menyalin Canonical Key, menjalankan Re-verify Workspace, atau memilih sumber aktif secara eksplisit.',
      'Gunakan tombol Arrow + Enter di pohon Map Explorer untuk menelusuri peta cepat, sorot baris untuk ikon Split/Properties/Hapus, atau klik Unload untuk melepas definisi sambil mempertahankan ROM serta peta Blind/Custom.',
    ],
    tip: 'Mengedit byte ROM atau sumbu secara otomatis menandai stamp verifikasi peta terdampak sebagai Stale agar pemeriksaan lama tidak menyesatkan; klik Split di baris hover untuk membandingkan dua peta berdampingan.',
    keywords: ['explorer', 'folder', 'filter', 'filters', 'simple', 'advanced', 'boolean', 'and', 'or', 'not', 'vislevel', 'visibility', 'readonly', 'lock', '2d', '1d', '1x1', 'candidate', 'potential maps', 'kategori', 'xdf', 'conflict', 'stale', 'canonical', 'reconcile', 'coupled', 'multi-rom', 'kiviproj', 'blind v3', 'unload', 'provenance'],
  },
  {
    id: 'tables',
    index: 3,
    shortTitle: 'Tabel & Kurva',
    title: 'Edit Tabel 2D, Kurva 1D, Sync Group, Toolkit & Surface 3D',
    subtitle: 'Atur Fine/Coarse Step, sinkronkan grup peta (Sync Group), inspeksi Surface 3D, dan hitung kalibrasi di Engineering Toolkit.',
    menuPath: 'Edit & Table Math / Toolbar Viewport (2D Table, Split 3D, Full 3D, Toolkit)',
    figureCaption: 'Heatmap Matrix 2D beserta toolbar step Fine/Coarse, lencana Sync/Read-Only, dan pratinjau Surface 3D.',
    figureAriaLabel:
      'Ilustrasi editor tabel 2D Heatmap lengkap dengan sel warna, seleksi blok, kontrol step, lencana Sync Group, dan Surface 3D.',
    shortcuts: [
      { keys: ['+'], action: 'Naikkan sel sebesar Fine Step' },
      { keys: ['PageUp'], action: 'Naikkan sel sebesar Coarse Step' },
      { keys: ['S'], action: 'Smooth 3x3 area terpilih' },
      { keys: ['I'], action: 'Interpolasi Bilinear 2D' },
      { keys: ['O'], action: 'Outer Linear Interpolation' },
      { keys: ['C'], action: 'Cubic Catmull-Rom' },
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
        label: 'Toolbar Table Math (+, -, %, =, S, I, O, C) & Rescale',
        detail: 'Tambah/kurang, skala persen (P), Smooth 3x3, Bilinear/Horizontal/Vertical/Outer/Cubic, Flip/Mirror/Transpose, dan Rescale Axis terserialisasi anti race-condition.',
      },
      {
        pin: 3,
        label: 'Surface 3D HUD, Kurva 1D & Engineering Toolkit',
        detail: 'Kontrol Camera (Iso/Top/Front/Side), Render Mode (Mesh/Wireframe/Bars), geser vertex Z dengan Alt+Drag, serta tombol Toolkit di kanan atas untuk 12 kalkulator Fuel Pulse hingga DTC (membutuhkan desktop app).',
      },
    ],
    steps: [
      'Pilih peta 2D/1D di Map Explorer; bila parameter terhubung ke Sync Group, dialog konfirmasi akan muncul sebelum edit perdana disebar ke seluruh peer (atau pilih Always Auto-Sync).',
      'Seret kursor pada sel Heatmap lalu gunakan dropdown Step Size (Fine/Coarse Step), tombol +/- atau LSB, serta PageUp/PageDown (tekan Delete/Backspace untuk revert sel).',
      'Untuk persamaan sel XDF kompleks, mesin evaluasi mendukung operator AND (&), OR (|), XOR (^), NOR (!|), NAND (!&), fungsi IF/CASE/LOOKUP, serta pemisah koma maupun titik koma (;).',
      'Buka Split 3D / Full 3D (Ctrl+\\) untuk mengecek puncak kurva dengan Alt+Drag Z-vertex, atau klik Toolkit di toolbar atas viewport untuk kalkulasi Fuel pulse, Air mass, Throttle flow, Rescale, Spark timing, Torque, Sensor, dan DTC.',
    ],
    tip: 'Peta Read-Only (baseflags 0x02) otomatis menonaktifkan semua kontrol ubah sel di UI maupun store. Engineering Toolkit selalu read-only dan tidak pernah menulis ke ROM.',
    keywords: ['tabel', 'heatmap', '2d', '3d', 'surface', 'kurva', '1d', 'smooth', 'interpolasi', 'math', 'sync group', 'fine step', 'coarse step', 'readonly', 'lsb', 'toolkit', 'kalkulator', 'rescale', 'outer', 'cubic'],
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
    shortTitle: 'Hex, Wave & MemMap',
    title: 'Hexdump Pro, 2D Waveform, ROM Memory Map & Change Ledger',
    subtitle: 'Inspeksi byte 8b/16b/32b/f32, geser Pitch Waveform, petakan segmen firmware/RSA, dan lacak Change Ledger.',
    menuPath: 'Activity Rail -> Hex / Waveform / Memory Map & Inspector -> Change Ledger',
    figureCaption: 'Hexdump Pro toolbar, sorotan Diff & Potential Maps, Data Inspector, dan Change Ledger.',
    figureAriaLabel:
      'Ilustrasi Hexdump Pro menampilkan kontrol 8b 16b 32b F32 Hex Dec, Diff hijau, kandidat peta, Data Inspector, dan Change Ledger.',
    shortcuts: [
      { keys: ['W'], action: 'Persempit kolom Hex' },
      { keys: ['M'], action: 'Perlebar kolom Hex' },
      { keys: ['F'], action: 'Lompat ke Potential Map berikut' },
      { keys: ['K'], action: 'Create Map dari seleksi Hex' },
      { keys: ['['], action: 'Kurangi Pitch 2D Waveform' },
      { keys: [']'], action: 'Tambah Pitch 2D Waveform' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Kontrol 8b/16b/32b/F32, Diff & Wildcard',
        detail: 'Atur lebar kata, format Hex/Dec, faktor/offset tampilan langsung, jumlah kolom 8B..32B, pencarian byte (termasuk wildcard DE ?? 10) maupun ASCII, serta sorot Diff terhadap baseline.',
      },
      {
        pin: 2,
        label: '2D Waveform & ROM Memory Map',
        detail: 'Di tab Waveform gunakan [ / ] untuk pitch, B/E untuk 8/16-bit & LE/BE, lalu blok area untuk Extract Map; di Memory Map pantau segmen Code/Calibration/Encrypted, Code XREF, blok firmware, dan zona RSA.',
      },
      {
        pin: 3,
        label: 'Inspector Change Ledger & Create Map (K)',
        detail: 'Di Hex Viewer, atur 8b/16b/32b/F32, Scan/Create Map (K), dan di Inspector manfaatkan Change Ledger, Map Annotation, Quick Savepoints, serta ekspor Calibration/HTML Report.',
      },
    ],
    steps: [
      'Buka tab Hex Viewer, 2D Waveform, atau ROM Memory Map dari Activity Rail maupun View -> Layout Presets.',
      'Di Hex Viewer, atur 8b/16b/32b/F32, Hex/Dec, serta kolom (W / M), klik-ganda sel untuk edit byte dengan Undo/Redo, lalu tekan K atau klik Create Map (K) pada rentang terpilih untuk promosi menjadi definisi peta.',
      'Di 2D Binary Waveform, gunakan Pitch ([ / ]), toggle 8/16-bit (B) dan Endian LE/BE (E), lalu tarik Select Range dan tekan Extract Map untuk menyalin kandidat ke Map Explorer.',
      'Di ROM Memory Map, saring Structural Segments (All / Calibration / Code / Boot / High Entropy / Blank), muat ulang Code XREF Explorer, dan gunakan Inspector -> Change Ledger untuk memeriksa setiap klaster byte yang berubah.',
    ],
    tip: 'Data Inspector di bagian bawah Hex viewer otomatis membaca nilai BE/LE u8, i8, u16, i16, u32, i32, hingga f32 pada kursor aktif.',
    keywords: ['hex', 'hexdump', 'hex editor', '8b', '16b', 'diff', 'wildcard', 'masked search', 'create map', 'promote map', 'change ledger', 'inspector', 'waveform', 'memory map', 'xref', 'rsa', 'pitch'],
  },
  {
    id: 'diff-checksum',
    index: 6,
    shortTitle: 'Diff & Checksum',
    title: 'Binary Diff, Multi-ROM Compare, Checksum 55 Engine & Save',
    subtitle: 'Bandingkan revisi biner dan 2-4 ROM terbuka, perbaiki 55 Engine Checksum OEM, lalu simpan via Export Checksum Guard.',
    menuPath: 'Reverse Engineer -> Binary Diff / Checksum & Integrity / File -> Save As...',
    figureCaption: 'Binary Diff Engine bersama status verifikasi Checksum dan opsi Save As.',
    figureAriaLabel:
      'Ilustrasi modal Binary Diff, Verifikasi Checksum 55 OEM, dan menu File Save As.',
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
        label: 'Binary Diff, Sector Silicon Preview & Multi-ROM',
        detail: 'Bandingkan ROM aktif dengan file pembanding (Ctrl+B beserta VBF) lengkap dengan pratinjau blok sektor JEDEC & peringatan celah (mis. Am29F400BT), atau bandingkan hingga 4 tab ROM terbuka lewat Compare Open ROM Tabs.',
      },
      {
        pin: 2,
        label: '55 Engine OEM, Export Guard & Plugin Eksternal',
        detail: 'Mendukung 55 engine native (Full, Partial, dan Experimental termasuk BMW MSS52/MSS54/MSS60, Ford SID208/SID209, Volvo M4.4, Saab T5/T7, MED17/EDC17/MG1), XDF Checksum, JSON Plugin, Blind Sweep, dan inspeksi statis DLL tanpa eksekusi langsung.',
      },
      {
        pin: 3,
        label: 'Commit Snapshot, Undo & Export Guard',
        detail: 'Simpan checkpoint delta (Ctrl+Shift+C), rollback (Ctrl+Alt+Z), dan ekspor lewat konfirmasi Export Checksum Guard agar stok original tetap aman.',
      },
    ],
    steps: [
      'Buka Reverse Engineer -> Binary Diff Engine -> Open Diff Modal / Compare Against Reference ROM (Ctrl+B) untuk memilih file pembanding, atau pilih Compare Open ROM Tabs (Multi-ROM) bila 2-4 dokumen ROM terbuka.',
      'Buka Calibration Workbench -> Auto Checksums, jalankan Auto-Detect All OEM (55) atau Auto-Detect Moto, periksa tier coverage (Full / Partial / Experimental) dan catatan RSA/TPROT.',
      'Untuk ROM khusus, gunakan panel External Checksum Plugins (scan statis PE32 + CLI JSON), Custom JSON Checksum Plugin, Blind Checksum Sweep, XDF <XDFCHECKSUM>, Merger BIN parsial, maupun ekspor ECU XML yang aman karakter.',
      'Saat memilih File -> Save As... (Ctrl+Shift+S), Export Checksum Modal memverifikasi integritas ROM terlebih dahulu, sementara Calibration Workbench menyediakan Similarity, Check Stock Registry, serta emulator Ostrich 2.0 (khusus soket SRAM, bukan OBD/J2534).',
    ],
    tip: 'Plugin DLL terkompresi UPX atau yang mengunci otentikasi host tidak pernah di-bypass; selalu utamakan engine native kiviTuner atau CLI JSON lintas-OS agar aman saat menyimpan dan flashing.',
    keywords: ['diff', 'binary diff', 'search', 'boolean', 'checksum', 'auto-fix', '55 oem', 'mss54', 'sid209', 'volvo', 'm4.4', 'trionic', 'med17', 'edc17', 'plugin', 'dev023', 'export guard', 'commit', 'rollback', 'save', 'save as', 'revert', 'stock', 'oem', 'multi-rom', 'ostrich', 'similarity'],
  },
  {
    id: 'telemetry-ecu',
    index: 7,
    shortTitle: 'Telemetry, Katalog & Flash',
    title: 'Live Telemetry 20Hz, Katalog 15.752 Entri, Auto-Tune & Flash ECU',
    subtitle: 'Pantau RPM bergaya cockpit, cari di Reference Super-Catalogue, pahami batas aman Auto-Tune, serta kelola Read & Flash ECU.',
    menuPath: 'Acquisition & ECU -> Driver Profile / Connection & Session / Live Telemetry & Auto-Tune / Hardware Flash / Dump',
    figureCaption: 'Panel Telemetry Dashboard (ARC/TRACK), koneksi multi-transport, dan antarmuka Read & Flash ROM.',
    figureAriaLabel:
      'Ilustrasi kluster RPM Live Telemetry dan panel koneksi ELM327 USB Bluetooth Wi-Fi, OpenPort 2.0, serta Read Flash ECU.',
    shortcuts: [
      { keys: ['F9'], action: 'Mulai/hentikan Datalog saat ECU terhubung' },
      { keys: ['Esc'], action: 'Tutup jendela aktif teratas' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Telemetry 20Hz & Replay CSV/XDL',
        detail: 'Menampilkan RPM, shift LED bar, gear, kecepatan, TPS, MAP, dan AFR lewat 5 profil driver, plus Datalog Recorder (F9 aktif hanya bila ECU Connected) dan Playback CSV.',
      },
      {
        pin: 2,
        label: 'Reference Super-Catalogue & Auto-Tune Safety Lock',
        detail: 'Katalog read-only berisi 15.752 entri (ECU Families, Vehicles, Memory Chips + JEDEC Lookup, Flasher Capabilities, Modules). Di AFR Auto-Tune Assistant, Apply dikunci di seluruh 6 compatibility grade pada versi ini untuk keamanan.',
      },
      {
        pin: 3,
        label: 'Batas Keamanan Read/Flash & Seed-Key',
        detail: 'Read/Flash lewat OpenPort 2.0, SAE J2534, SocketCAN, DoIP, atau Raw K-Line menuntut konfirmasi kata FLASH dan cek keselamatan; seluruh 12 algoritma Seed-Key berstatus verified_for_live_hardware: false (belum pernah diuji pada ECU hardware fisik dan diblokir fail-closed untuk penulisan live).',
      },
    ],
    steps: [
      'Pilih profil di Acquisition & ECU -> Driver Profile (obd2:auto, ini_serial, obd2_wifi, adx_serial, atau j2534), lalu buka Connection & Session -> Connect atau Telemetry Dashboard (20Hz). Pada Web Preview tanpa desktop app, koneksi perangkat keras dinonaktifkan secara aman.',
      'Gunakan Import CSV/XDL di Telemetry Dashboard untuk replay log, atau pilih profil opt-in virtual_simulator (:dyno, :street, :low_battery) dengan banner SIMULATED BENCH DATA - NO PHYSICAL ECU yang mengunci Read/Flash fisik secara otomatis. Buka Connection & Session -> Reference Catalogue pada desktop app untuk referensi katalog.',
      'Buka Live Telemetry & Auto-Tune -> AFR Auto-Tune Assistant untuk meninjau rekomendasi sel secara read-only; tombol Review & Apply tetap diblokir oleh kebijakan keamanan Phase 1D.3 di semua grade kompatibilitas.',
      'Untuk flashing pada build desktop, buka Hardware Flash / Dump -> Read Flash atau Write Flash, pasang adapter fisik (ELM327 hanya untuk baca/diagnostik), tinjau Differential Sector & Silicon Preview, selesaikan cek prasyarat Hardware Safety Matrix, ketik konfirmasi FLASH, dan verifikasi hasilnya sebelum mematikan kunci kontak.',
    ],
    tip: 'Pintasan F9 hanya dapat memulai rekaman datalog setelah status ECU di Status Bar berubah menjadi Connected. Pada browser preview, fitur hardware & Seed-Key fisik tidak tersedia.',
    keywords: ['telemetry', 'rpm', 'arc', 'track', 'adx', 'capability', 'matrix', 'multi-ecu', 'elm327', 'bluetooth', 'wifi', 'auto-baud', 'probe', 'flash', 'differential sector', 'virtual_simulator', 'openport', 'j2534', 'socketcan', 'k-line', 'window', 'catalogue', 'katalog', 'jedec', 'autotune', 'seed-key'],
  },
  {
    id: 'diag-moto-uds',
    index: 8,
    shortTitle: 'Diagnostik & Motor',
    title: 'Kokpit Diagnostik Multi-ECU, UDS Active Test & Motorcycle Lab',
    subtitle: 'Scan PID OBD-II, kamus DTC, scanner multi-ECU, servis UDS 0x10/0x22/0x31/0x2F, dan Motorcycle Lab.',
    menuPath: 'Acquisition & ECU -> Connection & Session -> Read ECU ID (Tab Diagnostics -> 5 Sub-Tab)',
    figureCaption: '5 sub-tab Diagnostics Cockpit: Overview & DTCs, Live OBD PIDs, UDS Service & Active Tests, Motorcycle Lab, dan Raw Terminal.',
    figureAriaLabel:
      'Ilustrasi kokpit diagnostik 5 sub-tab menampilkan Multi-ECU Scanner, UDS Routine dan IOControl, Motorcycle Lab beserta panduan pinout kabel modifikasi, dan Raw Terminal.',
    shortcuts: [
      { keys: ['Enter'], action: 'Kirim perintah di Raw Terminal' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Overview, Multi-ECU Scanner & Live OBD PIDs',
        detail: 'Klik Acquisition & ECU -> Connection & Session -> Read ECU ID untuk langsung membuka sub-tab Overview & DTCs: scan 0x7E0..0x7E7 + CAN 29-bit, Freeze Frame Mode 02, Readiness, DTC offline, dan Live OBD PIDs.',
      },
      {
        pin: 2,
        label: 'UDS Session, Reset & Active Tests',
        detail: 'Masuk Session 0x10, baca DID 0x22, jalankan RoutineControl 0x31 dan IOControl 0x2F lengkap tombol Return Control to ECU (0x00).',
      },
      {
        pin: 3,
        label: 'Motorcycle Lab, Pinout & Raw Terminal',
        detail: 'Baca live sensor, kode Honda 4-pin (Table 11/73/74/60), Euro 5 CAN, Yamaha/KDS/SDS, Modified DLC Pinout Guide, dan konsol AT/OBD hex.',
      },
    ],
    steps: [
      'Pilih Acquisition & ECU -> Connection & Session -> Read ECU ID untuk membuka Flash Panel langsung pada tab Diagnostics -> Overview & DTCs (membutuhkan aplikasi desktop + adapter terpasang).',
      'Tekan Scan All ECUs (0x7E0-0x7E7) untuk memilih modul target, membaca tegangan baterai/VIN, DTC, I/M Readiness, dan Freeze Frame, atau buka Live OBD PIDs untuk memindai sensor Mode 01 serta Mode 06.',
      'Gunakan sub-tab UDS Service & Active Tests untuk berpindah sesi 0x10, membaca DID 0x22, atau menguji aktuator 0x2F (selalu klik Return Control to ECU 0x00 setelah selesai).',
      'Untuk sepeda motor, buka Motorcycle Lab, cocokkan kabel DLC pada Modified DLC Pinout Guide, lalu pantau frame mentah di Raw Terminal bila perlu.',
    ],
    tip: 'Dongle ELM327 v2.1 yang gagal Probe tetap berjalan pada bus Euro 5 CAN, sedangkan motor Honda 4-pin K-Line (wakeup 70ms/120ms) dan Yamaha/KDS/SDS lebih stabil memakai kabel Raw K-Line FTDI atau OpenPort 2.0.',
    keywords: ['diagnostik', 'multi-ecu', 'dtc', 'freeze frame', 'readiness', 'pid', 'uds', '0x31', '0x2f', 'active test', 'motor', 'honda', 'yamaha', 'kawasaki', 'kds', 'suzuki', 'sds', 'pinout', 'kabel modifikasi', 'terminal', 'raw', 'euro5', 'read ecu id'],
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

/** Returns all 8 workflow guide chapters in the selected language. */
export function getTutorialChapters(lang: HowToUseLanguage): readonly TutorialChapter[] {
  return lang === 'id' ? TUTORIAL_CHAPTERS : TUTORIAL_CHAPTERS_EN;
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
