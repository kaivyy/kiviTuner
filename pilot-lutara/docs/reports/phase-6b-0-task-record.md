# Catatan kerja Phase 6B-0

| Checkpoint | Bukti |
| --- | --- |
| Baseline | `migration/lutara` bersih di `e2e9c43f2348f28e5f774761d27f218081453e36`. Produksi `main` di `f25511810163dbcf82f96327cab5e9a30da5e8c6`. Lutara tag dev.6 menunjuk ke `cc7b01b6098dad8f437432ad83c913a2018fe020`. |
| Refaktor | Pindahkan state aplikasi ke `app.rs`, komposisi ke `shell.rs`, token ke `theme.rs`, dan sisakan data, rendering serta pengujian di pemilik masing-masing. Ganti tab demo dan kartu statistik pipeline dengan hierarki proyek ROM. |
| Audit visual | Telaah source React, CSS, panduan, dan capture Chromium baru pada 1280 × 800. Percobaan Tauri/Xvfb menghasilkan jendela 10 × 10 dengan peringatan WebKitGTK, tanpa frame aplikasi yang bisa dibandingkan. |
| Koreksi | Uji awal mendeteksi scope `KeyValue` berulang. Ganti dengan key tetap unik dan tambahkan pengujian resize, overlay, fokus, proteksi DataGrid dan skala 125%. |
| Compiler | Pemanggilan awal `+stable` memilih Rust 1.99.1 dan gagal pada deklarasi minimum. Uji diagnostik awal memakai `--ignore-rust-version`. Pasang Rust 1.100.1 berdampingan dan pilihnya dengan `KIVI_PILOT_TOOLCHAIN` untuk gerbang resmi. Rustup juga menjalankan pembaruan dirinya saat instalasi. Toolchain default tetap ada. |
| Visual | Periksa capture awal dan perbaiki ruang label ROM, jarak panel, area tab, dialog dan kolom ASCII. Verifikasi PNG hasil perbaikan pada 1280 × 800 dan profil compact. |
| Regresi | Gerbang dev.6, 16 tes pilot, 54 tes backend, Clippy dan release lulus. Uji Xvfb pada 100% dan 125%, pengulangan delapan capture dark, dan tiga pasangan pengukuran release selesai. |
| Isolasi | Arsip bukti mentah tetap di direktori lokal yang diabaikan Git. Komit ditinjau berdasarkan path. Paket visual hanya membawa PNG pilihan, indeks, dan checksum. |

Lihat [laporan kualifikasi](phase-6b-0-ui-parity-qualification.md)
untuk hasil akhir dan status penerimaan. Tidak ada perubahan pada pin
registry, root lockfile, workspace produksi, website atau rilis dev.6.
