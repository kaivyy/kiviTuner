import { registerTutorialChapters } from './howToUseRegistry.ts';
import type { TutorialChapter } from './howToUseTypes.ts';

export const TUTORIAL_CHAPTERS_ID: readonly TutorialChapter[] = [
  {
    id: 'workspace',
    index: 1,
    shortTitle: 'Mulai Cepat',
    title: 'Mulai Cepat, Multi-ROM Tabs, Smart Import & Mode Aplikasi',
    subtitle: 'Buka file ROM BIN, muat definisi XDF/A2L, bedakan Desktop App vs Web Preview, dan atur panel kerja.',
    menuPath: 'File -> Smart Open / Import... / Open ROM... / Definition (XDF) -> Load XDF...',
    figureCaption: 'Menu Bar utama, indikator Checksum, Activity Rail kiri, dan Workspace Tab Bar.',
    figureAriaLabel:
      'Ilustrasi workspace utama kiviTuner berisi Menu Bar, indikator Checksum, Activity Rail, dan tab peta.',
    shortcuts: [
      { keys: ['Ctrl', 'O'], action: 'Buka file ROM BIN' },
      { keys: ['Ctrl', 'Shift', 'O'], action: 'Smart Open / Import' },
      { keys: ['Ctrl', 'D'], action: 'Muat file definisi XDF' },
      { keys: ['Ctrl', 'Shift', 'W'], action: 'Buka Calibration Workbench' },
      { keys: ['Ctrl', 'K'], action: 'Command Palette' },
      { keys: ['F1'], action: 'Daftar Pintasan' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Menu Bar, Checksum & Update Checker',
        detail: 'Memuat 7 menu utama (File, Edit, XDF, View, Reverse, ECU, Help), pill CS: CHK / OK / PART / BAD, jumlah Delta aktif, serta pemeriksa pembaruan rilis.',
      },
      {
        pin: 2,
        label: 'Activity Rail Kiri & Engineering Toolkit',
        detail: 'Akses cepat Map Explorer, Scanner, Hex Viewer, 2D Waveform, ROM Memory Map, Calibration Workbench (6 tab), Flash Panel, Binary Diff, Inspector, dan tombol Toolkit (12 kalkulator tuning) di toolbar atas.',
      },
      {
        pin: 3,
        label: 'Multi-ROM Tabs, Smart Import & Provenance',
        detail: 'Kelola multi-dokumen ROM dengan status checksum per tab, Split View/Split 3D responsif, dialog Smart Import Confirmation + Evidence Provenance (Grade A-F), serta lepas tab via Pop Out atau Detach.',
      },
    ],
    steps: [
      'Pilih File -> Open ROM... (Ctrl+O) atau Smart Open / Import... (Ctrl+Shift+O) untuk memuat .bin, .ori, .rom, .phf, Intel HEX, Motorola S19/SREC, VBF, .kiviproj, atau definisi .xdf/.a2l/.damos/.ini/.kp sekaligus deteksi keluarga ECU.',
      'Jika definisi mengalami mismatch, Identity Conflict, atau butuh kata sandi XDF, Smart Import Confirmation menampilkan tabel verifikasi dan Evidence Provenance sebelum definisi diterapkan.',
      'Gunakan Reverse Engineer -> Calibration Workbench (Ctrl+Shift+W) untuk mengakses 6 tab rekayasa terpusat: Auto-Scan, A2L/DAMOS/XDF, Similar & Migration, Auto Checksums, Edit & Scaling, dan ECU Tools.',
      'Pahami batas mode: Web Preview browser bisa mengedit ROM & XDF lokal, sedangkan 56 engine checksum OEM, Auto-Scan V3 penuh, Super-Catalogue, Toolkit backend, dan Flash/OBD membutuhkan aplikasi Desktop native.',
    ],
    tip: 'Setiap dokumen ROM di tab bar menyimpan status dan riwayat checksum masing-masing; tombol Pop Out / Detach dapat memisahkan editor ke jendela mengambang (F1 untuk Pintasan, Ctrl+K untuk Command Palette).',
    keywords: ['open', 'rom', 'bin', 'ori', 'phf', 'srec', 's19', 'xdf', 'a2l', 'damos', 'include', 'merge', 'csv', 'adx', 'signature', 'tema', 'dark', 'light', 'command palette', 'workspace', 'multi-rom', 'tab', 'update', 'smart import', 'provenance', 'calibration workbench', 'workbench', 'toolkit', 'memory map', 'shortcuts', 'desktop', 'web preview', 'f1'],
    termIds: ['rom-bin', 'xdf-a2l-damos', 'srec-hex-vbf', 'provenance-grade', 'calibration-workbench'],
  },
  {
    id: 'explorer',
    index: 2,
    shortTitle: 'Map Explorer',
    title: 'Map Explorer Simple & Adv, Filters, Konflik Sumber & Blind Auto V3',
    subtitle: 'Cari peta dengan mudah di mode Simple, pahami Conflict dan Stale, serta kelola temuan Heuristic / Blind Auto V3.',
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
        label: 'Mode Simple/Adv & Popover Filters (VisLevel)',
        detail: 'Default Simple bebas jargon dengan kotak cari dan tombol Filters (Sumber All/Defs/Blind/Custom, Dimensi 2D/1D/1x1, Status Conflicts/Stale/Modified/Verified, serta Visibility Level 0-10). Mode Adv mengaktifkan operator AND/OR/NOT dan prefiks seperti cat: atau status:.',
      },
      {
        pin: 2,
        label: 'Canonical Key, Conflict & Status Stale',
        detail: 'Definisi XDF/A2L/DAMOS/ECU XML/.kivi.json dan Blind V3 disatukan lewat Canonical Key tunggal. Jika dua sumber tidak sepakat di alamat yang sama muncul lencana Conflict untuk dipilih di Inspector -> Sources & Conflicts.',
      },
      {
        pin: 3,
        label: 'Heuristic Scanner, Blind Auto V3 & Review Manual',
        detail: 'Scanner heuristik & Auto-Scan V3 memindai ROM mentah tanpa XDF untuk menemukan kandidat peta 2D/1D, lengkap dengan tombol Confirm/Reject per SHA-256 ROM, latih aturan kustom, dan ekspor .xdf/.ols/.kivi.json.',
      },
    ],
    steps: [
      'Gunakan mode Simple bawaan untuk mencari nama peta/folder/offset 0x, atau klik Filters guna menyaring Sumber, Dimensi (2D/1D/1x1), Status (Conflicts/Stale/Modified), dan VisLevel (0-10).',
      'Aktifkan toggle Simple -> Adv saat memerlukan kueri presisi seperti kind:2d AND cat:fuel atau status:conflict unit:deg.',
      'Jika ada lencana Conflict atau Stale Check, buka panel Inspector -> Sources & Conflicts untuk menyalin Canonical Key, menjalankan Re-verify Workspace, atau memilih sumber aktif secara eksplisit.',
      'Gunakan tombol Arrow + Enter di pohon Map Explorer untuk menelusuri peta cepat, atau klik Unload Defs untuk melepas definisi eksternal sambil tetap mempertahankan ROM serta peta Blind/Custom.',
    ],
    tip: 'Mengedit byte ROM atau sumbu otomatis menandai pemeriksaan lama sebagai Stale agar tidak menyesatkan; klik Split di baris hover untuk membandingkan dua peta berdampingan.',
    keywords: ['explorer', 'folder', 'filter', 'filters', 'simple', 'advanced', 'boolean', 'and', 'or', 'not', 'vislevel', 'visibility', 'readonly', 'lock', '2d', '1d', '1x1', 'candidate', 'potential maps', 'kategori', 'xdf', 'conflict', 'stale', 'canonical', 'reconcile', 'coupled', 'multi-rom', 'kiviproj', 'heuristic', 'blind v3', 'unload', 'provenance'],
    termIds: ['conflict', 'canonical-key', 'stale', 'vislevel', 'heuristic', 'blind-v3'],
  },
  {
    id: 'tables',
    index: 3,
    shortTitle: 'Tabel & Kurva',
    title: 'Edit Tabel 2D, Kurva 1D, Sync Group, Toolkit & Surface 3D',
    subtitle: 'Atur Fine/Coarse Step, sinkronkan peta bank paralel (Sync Group), inspeksi Surface 3D, dan hitung kalibrasi di Engineering Toolkit.',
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
        detail: 'Tombol +/- dan PageUp/PageDown mengikuti ukuran langkah Fine/Coarse Step; Sync Group memperbarui peta bank silinder paralel otomatis setelah konfirmasi.',
      },
      {
        pin: 2,
        label: 'Toolbar Table Math (+, -, %, =, S, I, O, C) & Axis Rescale',
        detail: 'Tambah/kurang, skala persen (P), Smooth 3x3, Bilinear/Horizontal/Vertical/Outer/Cubic, Flip/Mirror/Transpose, dan Rescale Axis (breakpoint X/Y + opsi resample nilai Z).',
      },
      {
        pin: 3,
        label: 'Surface 3D HUD, Kurva 1D & Engineering Toolkit',
        detail: 'Kontrol Camera (Iso/Top/Front/Side), Render Mode (Mesh/Wireframe/Bars), geser vertex Z dengan Alt+Drag, serta tombol Toolkit di kanan atas untuk 12 kalkulator tuning read-only (butuh desktop app).',
      },
    ],
    steps: [
      'Pilih peta 2D/1D di Map Explorer; bila parameter terhubung ke Sync Group, dialog konfirmasi akan muncul sebelum edit perdana disebar ke seluruh peer (atau pilih Always Auto-Sync).',
      'Seret kursor pada sel Heatmap lalu gunakan Step Size (Fine/Coarse Step), +/- atau LSB, serta PageUp/PageDown (tekan Delete/Backspace untuk revert sel ke stok).',
      'Klik Edit Axes untuk mengubah breakpoint X/Y secara linear atau per sel di Axis Rescale Dialog, dengan opsi melakukan resampling otomatis pada nilai Z.',
      'Buka Split 3D / Full 3D (Ctrl+\\) untuk mengecek puncak kurva dengan Alt+Drag Z-vertex, atau klik Toolkit untuk 12 kalkulator Fuel pulse, Air mass, Throttle flow, Spark timing, Torque, Sensor, dan DTC.',
    ],
    tip: 'Peta Read-Only (baseflags 0x02) otomatis menonaktifkan semua kontrol ubah sel di UI maupun store. Engineering Toolkit selalu bersifat read-only dan tidak pernah menulis ke ROM.',
    keywords: ['tabel', 'heatmap', '2d', '3d', 'surface', 'kurva', '1d', 'smooth', 'interpolasi', 'math', 'sync group', 'fine step', 'coarse step', 'readonly', 'lsb', 'toolkit', 'engineering toolkit', 'kalkulator', 'rescale', 'axis', 'outer', 'cubic'],
    termIds: ['sync-group', 'fine-coarse-lsb', 'smooth-interp', 'axis-rescale', 'engineering-toolkit'],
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
        detail: 'Jika parameter menautkan XDFLOOKUPTABLE/VALUELOOKUPREF, dropdown preset tampil otomatis; flag 0x04 mengunci input bebas agar hanya pilihan label yang sah yang ditulis.',
      },
      {
        pin: 2,
        label: 'Nilai Terkalibrasi, Raw Hex & Sakelar Bitmask',
        detail: 'Representasi Engineering, Raw Hex, Binary, Step +/- Fine (Shift untuk Coarse), dan klik individual bitmask (8/16/32-bit) tersinkron otomatis.',
      },
      {
        pin: 3,
        label: 'Delta vs Base, Sync Guard & Grid View',
        detail: 'Pantau selisih stok (Delta), proteksi Read-Only, konfirmasi Sync Group jika tergabung dalam bank paralel, serta tombol Grid View satu klik.',
      },
    ],
    steps: [
      'Klik filter 1x1 di Map Explorer atau buat parameter baru melalui Definition -> Create 1x1 Scalar / Create Bitmask Flag.',
      'Jika parameter terhubung ke Lookup Table, pilih preset label di dropdown Lookup (saat Lookup Only aktif, input angka bebas otomatis dikunci demi keamanan).',
      'Untuk skalar numerik bebas, ketik nilai langsung, gunakan tombol -/+ (tahan Shift untuk Coarse Step), atau tulis Raw Hex secara presisi.',
      'Untuk flag biner, klik tombol Flag Mask Switch atau kotak Bit individual, dan gunakan tombol Revert Stock untuk memulihkan nilai awal.',
    ],
    tip: 'Gunakan fitur Check Float Roundtrip di Map Properties untuk memastikan nilai skalar maupun persamaan terbalik menulis byte mentah secara konsisten.',
    keywords: ['scalar', '1x1', 'bitmask', 'flag', 'switch', 'bit', 'hex', 'binary', 'grid view', 'lookup', 'lookup only', 'read-only', 'delta'],
    termIds: ['scalar-bitmask', 'value-lookup', 'read-only', 'delta-base'],
  },
  {
    id: 'hex-reverse',
    index: 5,
    shortTitle: 'Hex, Wave & MemMap',
    title: 'Hexdump Pro, 2D Waveform, ROM Memory Map & Change Ledger',
    subtitle: 'Inspeksi byte 8b/16b/32b/F32, geser Pitch Waveform, baca peta struktur ROM/Entropy/Code XREF, dan lacak Change Ledger.',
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
        label: 'Kontrol 8b/16b/32b/F32, Wildcard & Endianness',
        detail: 'Atur lebar kata, format Hex/Dec, faktor tampilan langsung, kolom 8B..32B, pencarian wildcard (DE ?? 10) maupun ASCII, serta pantau nilai Little/Big Endian di Data Inspector.',
      },
      {
        pin: 2,
        label: '2D Waveform & ROM Memory Map (Entropy & XREF)',
        detail: 'Di Waveform geser Pitch ([ / ]), ubah 8/16-bit (B) & LE/BE (E), lalu Extract Map. Di ROM Memory Map audit blok Executable Code, Calibration Zones, Boot/Pointers, High Entropy, Blank 0xFF, Code XREF, dan zona RSA/Sig.',
      },
      {
        pin: 3,
        label: 'Change Ledger, Savepoints & Create Map (K)',
        detail: 'Inspector -> Change Ledger merinci setiap klaster byte yang berubah beserta tombol Jump Hex, Map Annotation, Quick Savepoints, dan ekspor Calibration/HTML Report.',
      },
    ],
    steps: [
      'Buka tab Hex Viewer, 2D Waveform, atau ROM Memory Map dari Activity Rail maupun View -> Layout Presets.',
      'Di Hex Viewer, atur 8b/16b/32b/F32, Hex/Dec, serta kolom (W / M), klik-ganda sel untuk edit byte dengan Undo/Redo, lalu tekan K (Create Map) pada rentang terpilih.',
      'Di 2D Binary Waveform, geser Pitch ([ / ]) sampai baris tabel repetitif sejajar rapi, atur 8/16-bit (B) dan LE/BE (E), lalu tarik Select Range dan klik Extract Map.',
      'Di ROM Memory Map, saring Structural Segments (All / Calibration / Code / Boot & Pointers / High Entropy / Blank), muat Code XREF & RSA/Sig Explorer, lalu klik segmen untuk melompat ke Hex.',
    ],
    tip: 'Area High Entropy biasanya berisi firmware terkompresi, payload terenkripsi, atau kunci kriptografi (bukan tabel kalibrasi polos); gunakan Data Inspector untuk membaca u8/i8/u16/i16/u32/i32/f32 BE/LE secara langsung.',
    keywords: ['hex', 'hexdump', 'hex editor', '8b', '16b', 'diff', 'wildcard', 'masked search', 'create map', 'promote map', 'change ledger', 'inspector', 'waveform', 'memory map', 'xref', 'code xref', 'entropy', 'high entropy', 'endian', 'rsa', 'pitch'],
    termIds: ['memory-map', 'high-entropy', 'code-xref', 'waveform-pitch', 'endianness', 'change-ledger'],
  },
  {
    id: 'diff-checksum',
    index: 6,
    shortTitle: 'Diff, Workbench & CS',
    title: 'Binary Diff, Calibration Workbench (6 Tab), Checksum 56 Engine & Save',
    subtitle: 'Bandingkan 2-4 ROM, gunakan 6 tab Calibration Workbench, perbaiki Checksum/CRC 56 Engine OEM, dan ekspor aman.',
    menuPath: 'Reverse Engineer -> Binary Diff / Calibration Workbench (Ctrl+Shift+W) / File -> Save As...',
    figureCaption: 'Binary Diff Engine bersama status verifikasi Checksum dan opsi Save As.',
    figureAriaLabel:
      'Ilustrasi modal Binary Diff, Verifikasi Checksum 56 OEM, dan menu File Save As.',
    shortcuts: [
      { keys: ['Ctrl', 'B'], action: 'Buka Binary Diff Modal' },
      { keys: ['Ctrl', 'Shift', 'W'], action: 'Buka Calibration Workbench' },
      { keys: ['Ctrl', 'Shift', 'C'], action: 'Commit snapshot delta' },
      { keys: ['Ctrl', 'Alt', 'Z'], action: 'Rollback ke ROM original' },
      { keys: ['Ctrl', 'S'], action: 'Simpan ROM aktif' },
      { keys: ['Ctrl', 'Shift', 'S'], action: 'Save As salinan baru' },
    ],
    callouts: [
      {
        pin: 1,
        label: 'Binary Diff, Sector Silicon Preview & Multi-ROM',
        detail: 'Bandingkan ROM aktif dengan file pembanding (Ctrl+B beserta VBF) lengkap dengan pratinjau blok sektor JEDEC (mis. Am29F400BT), atau bandingkan hingga 4 tab ROM lewat Compare Open ROM Tabs.',
      },
      {
        pin: 2,
        label: '56 Engine OEM Checksums (CRC/SUM), RSA/TPROT & Export Guard',
        detail: 'Mendukung 56 engine native (Full, Partial, Experimental termasuk BMW MSS52/MSS54/MSS60, Ford SID208/SID209, Volvo M4.4, Saab T5/T7, MED17/EDC17/MG1), CRC-16 ARC/CCITT/CRC-32, XDF <XDFCHECKSUM>, CLI JSON Plugin, serta status RSA/TPROT.',
      },
      {
        pin: 3,
        label: 'Calibration Workbench (6 Tab) & Ostrich 2.0',
        detail: 'Calibration Workbench menggabungkan Auto-Scan, A2L/DAMOS/XDF, Similar & Migration porting peta, Auto Checksums, Edit & Scaling/Scripts, dan ECU Tools (BSL Multi-BIN Stacker, TriCore CRC, Ostrich 2.0 SRAM socket).',
      },
    ],
    steps: [
      'Buka Reverse Engineer -> Binary Diff (Ctrl+B) untuk melihat delta blok vs file pembanding, atau pilih Compare Open ROM Tabs (Multi-ROM) bila 2-4 dokumen ROM terbuka untuk menyalin nilai peta dari ROM donor.',
      'Buka Calibration Workbench (Ctrl+Shift+W): gunakan tab A2L/DAMOS/XDF untuk impor definisi lanjutan, Similar & Migration untuk mem-porting peta antar revisi software, atau Auto Checksums (56 OEM + Moto).',
      'Periksa tier coverage Checksum (Full / Partial / Experimental) serta catatan RSA/TPROT; untuk ROM khusus manfaatkan tab ECU Tools (HEX/SREC Inspect, BSL Multi-BIN Stacker, TriCore CRC, Ostrich 2.0 SRAM 921600 baud).',
      'Saat memilih File -> Save As... (Ctrl+Shift+S), Export Checksum Modal memverifikasi integritas ROM terlebih dahulu agar Anda dapat Fix Checksum & Export tanpa menimpa file stok asli.',
    ],
    tip: 'Engine bertier Partial memperbaiki CRC/ADD blok kalibrasi tetapi tidak dapat menandatangani ulang RSA/TPROT OEM (sering masih perlu koreksi flasher). Plugin DLL ber-UPX/otentikasi host diblokir aman; utamakan engine native atau CLI JSON.',
    keywords: ['diff', 'binary diff', 'search', 'boolean', 'checksum', 'crc', 'crc16', 'crc32', 'auto-fix', '56 oem', 'mss54', 'sid209', 'volvo', 'm4.4', 'trionic', 'med17', 'edc17', 'plugin', 'dev023', 'export guard', 'commit', 'rollback', 'save', 'save as', 'revert', 'stock', 'oem', 'multi-rom', 'ostrich', 'similarity', 'calibration workbench', 'workbench', 'bsl', 'rsa', 'tprot'],
    termIds: ['calibration-workbench', 'checksum-crc', 'rsa-tprot', 'similarity-migration', 'ostrich-2'],
  },
  {
    id: 'telemetry-ecu',
    index: 7,
    shortTitle: 'Telemetry, Katalog & Flash',
    title: 'Live Telemetry 20Hz (ARC/TRACK), Katalog 15.752 Entri & Flash ECU',
    subtitle: 'Pantau RPM mode ARC/TRACK, cari di Super-Catalogue, pahami batas Auto-Tune, Seed-Key, Differential JEDEC & Write-Boundary Guard.',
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
        label: 'Telemetry 20Hz (ARC / TRACK) & Replay CSV/XDL',
        detail: 'Menampilkan RPM, shift LED bar, gear, kecepatan, TPS, MAP, AFR, ECT, dan IAT dalam mode tampilan ARC (lengkung) atau TRACK (garis lurus) lewat 5 profil driver, plus Datalog F9 (butuh ECU Connected) dan Playback CSV.',
      },
      {
        pin: 2,
        label: 'Reference Super-Catalogue & Auto-Tune Lock',
        detail: 'Katalog read-only berisi 15.752 entri (ECU Families, Vehicles, Memory Chips + JEDEC Lookup, Flasher Capabilities, Modules). Di AFR Auto-Tune Assistant, Apply dikunci di seluruh 6 compatibility grade demi keselamatan.',
      },
      {
        pin: 3,
        label: 'Differential JEDEC, Write-Boundary & 0/12 Seed-Key Lock',
        detail: 'Read/Flash lewat OpenPort 2.0, SAE J2534, SocketCAN, DoIP, atau Raw K-Line meninjau pratinjau sektor JEDEC (Differential Flash Preview Read-Only), Write-Boundary Guard anti sentuh bootloader, konfirmasi FLASH, serta memblokir live seluruh 12 Seed-Key yang masih bench-only.',
      },
    ],
    steps: [
      'Pilih profil di Acquisition & ECU -> Driver Profile (obd2:auto, ini_serial, obd2_wifi, adx_serial, atau j2534), lalu buka Connection & Session -> Connect atau Telemetry Dashboard (20Hz). Pada Web Preview browser, hardware I/O dinonaktifkan aman.',
      'Gunakan Import CSV/XDL untuk replay log, atau pilih opt-in virtual_simulator (:dyno, :street, :low_battery) dengan banner SIMULATED BENCH DATA - NO PHYSICAL ECU yang mengunci Read/Flash fisik otomatis.',
      'Buka Live Telemetry & Auto-Tune -> AFR Auto-Tune Assistant hanya untuk peninjauan angka read-only; tombol Review & Apply tetap diblokir di semua grade kompatibilitas.',
      'Sebelum Read/Write di aplikasi desktop: siapkan backup stok, periksa Differential Sector & Silicon Preview (JEDEC ID), patuhi Write-Boundary Guard (BSL untuk pemulihan penuh), selesaikan Hardware Safety Matrix, lalu ketik FLASH.',
    ],
    tip: 'Pintasan F9 hanya dapat memulai rekaman datalog setelah Status Bar menunjukkan Connected. Jangan pernah mencoba flashing lewat ELM327 karena ELM327 khusus Read/Diagnostik saja.',
    keywords: ['telemetry', 'rpm', 'arc', 'track', 'afr', 'tps', 'map', 'ect', 'iat', 'adx', 'capability', 'matrix', 'multi-ecu', 'elm327', 'bluetooth', 'wifi', 'auto-baud', 'probe', 'flash', 'differential sector', 'virtual_simulator', 'openport', 'j2534', 'socketcan', 'k-line', 'bsl', 'write-boundary', 'window', 'catalogue', 'katalog', 'jedec', 'autotune', 'seed-key'],
    termIds: ['arc-track', 'afr-tps-map', 'seed-key', 'differential-jedec', 'write-boundary-bsl', 'virtual-simulator'],
  },
  {
    id: 'diag-moto-uds',
    index: 8,
    shortTitle: 'Diagnostik & Motor',
    title: 'Kokpit Diagnostik Multi-ECU, UDS Active Test, Motorcycle Lab & Firewall',
    subtitle: 'Scan PID OBD-II & DTC, servis UDS 0x10/0x22/0x31/0x2F, Motorcycle Lab pinout, serta Protocol Firewall di Raw Terminal.',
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
        detail: 'Klik Read ECU ID untuk membuka Overview & DTCs: scan 0x7E0..0x7E7 + CAN 29-bit, decode VIN, Freeze Frame Mode 02, I/M Readiness, kamus DTC, dan 54+ Live OBD PIDs.',
      },
      {
        pin: 2,
        label: 'UDS Session, DID, Routine & IO Active Tests',
        detail: 'Masuk Session 0x10, baca DID 0x22, jalankan RoutineControl 0x31 dan uji aktuator IOControl 0x2F yang wajib diakhiri dengan klik Return Control to ECU (0x00).',
      },
      {
        pin: 3,
        label: 'Motorcycle Lab, DLC Pinout & Protocol Firewall',
        detail: 'Baca live sensor, Honda 4-pin (Table 11/73/74/60), Euro 5 CAN, Yamaha/KDS/SDS, Modified DLC Pinout Guide, dan konsol Raw Terminal yang dilindungi Protocol Firewall dari frame hex berbahaya.',
      },
    ],
    steps: [
      'Pilih Acquisition & ECU -> Connection & Session -> Read ECU ID pada aplikasi desktop dengan adapter terpasang untuk membuka tab Diagnostics -> Overview & DTCs.',
      'Tekan Scan All ECUs (0x7E0-0x7E7) untuk memilih modul target, membaca tegangan baterai/VIN, DTC, I/M Readiness, dan Freeze Frame, atau buka Live OBD PIDs untuk memindai sensor Mode 01 & Mode 06.',
      'Gunakan UDS Service & Active Tests secara hati-hati (0x10 Session, 0x22 DID, 0x31 Routine, 0x2F Actuator) dan selalu klik Return Control to ECU (0x00) sebelum melepas kabel.',
      'Untuk sepeda motor, buka Motorcycle Lab dan cocokkan kabel pada Modified DLC Pinout Guide; bila mengirim frame mentah di Raw Terminal, Protocol Firewall otomatis mencegat perintah berisiko.',
    ],
    tip: 'Dongle ELM327 v2.1 yang gagal Probe tetap bisa berjalan pada bus Euro 5 CAN, sedangkan motor Honda 4-pin K-Line (wakeup 70ms/120ms) dan Yamaha/KDS/SDS jauh lebih stabil memakai kabel Raw K-Line FTDI atau OpenPort 2.0.',
    keywords: ['diagnostik', 'multi-ecu', 'dtc', 'freeze frame', 'readiness', 'pid', 'did', 'uds', '0x31', '0x2f', 'active test', 'motor', 'honda', 'yamaha', 'kawasaki', 'kds', 'suzuki', 'sds', 'pinout', 'kabel modifikasi', 'terminal', 'raw', 'protocol firewall', 'firewall', 'euro5', 'read ecu id', 'j2534', 'doip', 'socketcan'],
    termIds: ['obd-pid-dtc', 'uds-services', 'protocol-firewall', 'kline-j2534-doip'],
  },
];

registerTutorialChapters('id', TUTORIAL_CHAPTERS_ID);
