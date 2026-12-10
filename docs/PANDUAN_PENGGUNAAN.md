# Panduan Penggunaan Aplikasi KasirHPP (`PANDUAN_PENGGUNAAN.md`)

| Informasi Dokumen | Keterangan |
| :--- | :--- |
| **Nama Aplikasi** | **KasirHPP** |
| **Versi Dokumen** | `1.0.0` |
| **Target Platform** | Smartphone & Perangkat POS Mobile Android (Orientasi Portrait) |
| **Arsitektur Kerja** | 100% Offline-First (SQLite Lokal + Enkripsi AES-256-GCM) |
| **Model Lisensi** | Gratis (Single Owner-Operator) & Pro (Multi-Role Pemilik + Staf Kasir) |

---

## 1. Pengenalan Sistem & Arsitektur Kerja

**KasirHPP** adalah aplikasi kasir mobile (*Point of Sale*), kalkulator Harga Pokok Penjualan (HPP) riil berbasis resep, dan sistem pembukuan akuntansi otomatis yang dirancang khusus untuk pelaku UMKM di layar smartphone vertikal (*portrait*).

### 1.1 Keunggulan Utama Sistem
1. **Berjalan 100% Offline Tanpa Kuota Internet:** Seluruh pencatatan transaksi kasir, perhitungan HPP, nota belanja bahan, biaya operasional harian, hingga laporan keuangan diproses langsung di dalam memori perangkat menggunakan mesin database **SQLite (WAL Mode)**. Aplikasi tetap beroperasi penuh meskipun perangkat berada dalam Mode Pesawat (*Airplane Mode*).
2. **Perhitungan HPP Riil Dinamis (Bahan Baku + Biaya Pembuatan):** Setiap produk jual terhubung langsung dengan komposisi resep bahan baku dan biaya pembuatan per satuan (misalnya biaya gas, listrik masak, atau upah pembuatan per 1 porsi *Roti Bakar*). Ketika harga beli bahan baku naik pada nota belanja terbaru, sistem otomatis menghitung ulang HPP riil dan memberi peringatan apabila margin keuntungan menipis.
3. **Pembukuan Ganda (*Double-Entry*) Otomatis:** Pemilik usaha tidak perlu memahami istilah debit/kredit akuntansi secara manual. Setiap transaksi penjualan, pembelian bahan baku, maupun pengeluaran operasional harian otomatis dijurnal ke dalam buku besar sehingga laporan **Laba Rugi**, **Arus Kas**, dan **Neraca** selalu seimbang dan siap dilihat kapan saja.
4. **Migrasi Perangkat Tanpa Kehilangan Data:** Seluruh isi database, resep, riwayat transaksi, dan pengaturan printer dapat diekspor menjadi satu berkas cadangan terenkripsi (`.khpp.bak`) dan dipulihkan di HP baru dalam hitungan detik tanpa perlu mengulang proses *setup* awal.

### 1.2 Perbedaan Paket Gratis (*Free*) dan Paket *Pro*

| Fitur & Hak Akses | Paket Gratis (*Free Tier*) | Paket *Pro* (*Pro Tier*) |
| :--- | :--- | :--- |
| **Transaksi POS Kasir & Cetak Struk** | Tidak Terbatas | Tidak Terbatas |
| **Kalkulator HPP Riil & Resep Produk** | Tidak Terbatas | Tidak Terbatas |
| **Input Nota Belanja Bahan & Biaya Operasional** | Tidak Terbatas | Tidak Terbatas |
| **Laporan Laba Rugi, Arus Kas & Neraca** | Lengkap + Export PDF/CSV | Lengkap + Export PDF/CSV |
| **Export & Import Database Terenkripsi (`.khpp.bak`)** | Lengkap (100% Utuh) | Lengkap (100% Utuh) |
| **Jumlah Pengguna & Pembagian Peran** | 1 Akun Pemilik (*Owner-Operator*) | 1 Pemilik + Hingga 10 Akun Kasir |
| **Pembatasan Akses Layar Kasir** | Tidak Berlaku (Akses Penuh) | Aktif (Kasir tidak bisa melihat HPP, nota modal, & Neraca) |

---

## 2. Kebutuhan Perangkat & Panduan Instalasi Awal

### 2.1 Spesifikasi Perangkat yang Disarankan
- **Sistem Operasi:** Android 10.0 atau versi lebih baru (mendukung arsitektur `arm64-v8a` / `armeabi-v7a`).
- **Kapasitas Penyimpanan:** Minimal 100 MB ruang kosong untuk aplikasi dan pertumbuhan database transaksi jangka panjang.
- **Orientasi Layar:** Portrait (vertikal), optimal pada lebar layar `360dp` hingga `430dp`.
- **Printer Struk (Opsional):** Printer thermal Bluetooth Classic (`SPP`) atau Bluetooth Low Energy (`BLE`) ukuran kertas **58mm** (32 karakter) atau **80mm** (48 karakter) yang mendukung perintah standar **ESC/POS**.

### 2.2 Langkah Instalasi Aplikasi (File `.apk`)
1. Unduh berkas instalasi resmi **`KasirHPP-v1.0.0.apk`** ke smartphone Android Anda.
2. Ketuk berkas `.apk` tersebut melalui aplikasi *File Manager* atau notifikasi unduhan.
3. Jika muncul peringatan keamanan Android (*"Instal aplikasi yang tidak dikenal"*), pilih **Setelan** lalu aktifkan izin **Izinkan dari sumber ini**, kemudian ketuk **Instal**.
4. Setelah instalasi selesai, buka aplikasi **KasirHPP**.

### 2.3 Panduan Setup Awal (*Onboarding* 4 Langkah)
Saat pertama kali membuka aplikasi, Anda akan disambut oleh layar **Setup Awal Bisnis**. Tersedia dua jalur:
- **Jalur A — Pengguna Lama / Pindah HP:** Ketuk tombol **Pulihkan dari File Backup (`.khpp.bak`)** di bagian atas layar pertama untuk langsung memuat seluruh data usaha dari HP lama Anda tanpa mengisi formulir apa pun.
- **Jalur B — Setup Usaha Baru:** Ikuti 4 langkah singkat berikut:
  1. **Identitas Usaha:** Masukkan **Nama Toko/Usaha**, **Alamat**, **Nomor Telepon**, **Catatan Kaki Struk** (contoh: *"Terima kasih atas kunjungan Anda"*), dan pilih lebar kertas printer (**58mm** atau **80mm**).
  2. **Saldo Awal Kas & Rekening:** Masukkan saldo **Kas Tunai (Laci Kasir)** dan **Saldo Rekening Bank / QRIS** yang saat ini dimiliki usaha sebagai modal awal pembukuan (nilai ini otomatis dicatat ke akun Neraca agar laporan langsung seimbang).
  3. **Keamanan Akun Pemilik:** Buat **Nama Pemilik** dan **6 digit PIN Keamanan**. Anda juga dapat mengaktifkan opsi **Buka Kunci Sidik Jari / Biometrik** jika perangkat mendukung.
  4. **Konfirmasi & Mulai:** Ketuk **Selesai & Masuk ke Aplikasi** untuk membuka ruang kerja utama.

### 2.4 Menghubungkan Printer Struk Bluetooth Thermal
1. Nyalakan printer thermal Bluetooth Anda dan pastikan Bluetooth di HP Android aktif.
2. Lakukan *pairing* awal melalui menu **Pengaturan Bluetooth Android** (PIN standar printer thermal umumnya `0000` atau `1234`).
3. Buka aplikasi **KasirHPP**, masuk ke tab **Pengaturan** -> **Printer Thermal Bluetooth**.
4. Ketuk **Pindai Perangkat**, pilih nama printer Anda dari daftar, lalu ketuk **Cetak Struk Uji Coba**. Jika struk percobaan keluar dengan rapi, konfigurasi printer telah tersimpan otomatis.

---

## 3. Panduan Langkah demi Langkah Penggunaan Modul Utama

Antarmuka utama **KasirHPP** memiliki **5 Tab Navigasi Bawah** untuk peran Pemilik: **POS**, **Produk & HPP**, **Belanja & Biaya**, **Laporan**, dan **Pengaturan**.

### 3.1 Mengelola Bahan Baku & Kalkulator HPP Riil (`Produk & HPP`)
Agar HPP setiap produk dihitung secara akurat dan otomatis berubah saat harga belanja bahan naik, ikuti urutan berikut:

1. **Daftarkan Master Bahan Baku:**
   - Buka tab **Produk & HPP** -> pilih segmen **Bahan Baku** -> ketuk tombol **+ Tambah Bahan**.
   - Isi **Nama Bahan** (contoh: *Roti Tawar Kupas*), **Satuan Beli** (contoh: *Pack*), **Satuan Pakai Resep** (contoh: *lembar*), dan **Faktor Konversi** (isi `10` jika 1 Pack berisi 10 lembar).
   - Masukkan **Harga Beli Terakhir** (atau biarkan `0` jika akan diisi lewat menu Nota Belanja Bahan) dan **Batas Minimum Stok** untuk pengingat belanja.
2. **Buat Produk Jual & Susun Resep HPP:**
   - Pindah ke segmen **Produk Jual** -> ketuk **+ Tambah Produk**.
   - Isi **Nama Produk** (contoh: *Roti Bakar Cokelat Keju*), **Kategori**, dan **Harga Jual** (contoh: `Rp 15.000`).
   - Pada bagian **Komposisi Resep Bahan Baku**, tambahkan bahan yang dipakai untuk membuat **1 porsi/pcs** produk tersebut (misalnya: `2 lembar` Roti Tawar, `15 gram` Mentega, `25 gram` Selai Cokelat, `20 gram` Keju Parut, dan `1 pcs` Dus Kemasan).
   - Pada kolom **Biaya Pembuatan per 1 Pcs**, masukkan estimasi biaya langsung per unit di luar bahan baku (misalnya `Rp 1.000` untuk alokasi gas pemanggang dan tenaga pembuatan per porsi).
   - Sistem akan langsung menampilkan rincian:
     - **Total HPP Bahan Baku**
     - **Biaya Pembuatan per Pcs**
     - **HPP Riil Total per Pcs**
     - **Laba Kotor & Persentase Margin (%)** beserta label status (`PROFIT` atau `LOW MARGIN` jika margin di bawah batas aman `20%`).

### 3.2 Mencatat Nota Belanja Bahan (`Belanja & Biaya` -> `Belanja Bahan`)
Setiap kali Anda membeli bahan baku dari pasar atau supplier:
1. Buka tab **Belanja & Biaya** -> pastikan segmen **Belanja Bahan** aktif -> ketuk **+ Catat Nota Belanja**.
2. Isi **Nama Supplier**, **Tanggal Belanja**, dan pilih **Sumber Pembayaran** (**Kas Tunai** dari laci kasir atau **Rekening Bank / QRIS**).
3. Ketuk **+ Tambah Item Bahan**, pilih bahan baku yang dibeli, masukkan **Jumlah Beli** sesuai satuan beli (misalnya `5 Pack`), dan masukkan **Total Harga Baris** sesuai nota.
4. Ketuk **Simpan Nota Belanja**. Secara otomatis sistem akan:
   - Menambah stok bahan baku dalam satuan dasar (`5 Pack x 10 = 50 lembar`).
   - Menghitung ulang harga modal rata-rata tertimbang (*Weighted-Average Cost*).
   - Memperbarui **HPP Riil** pada seluruh produk yang menggunakan bahan tersebut.
   - Mencatat jurnal pengeluaran kas/bank dan penambahan nilai persediaan bahan baku ke dalam **Neraca** dan **Arus Kas**.

### 3.3 Mencatat Biaya Operasional & Overhead Harian (`Belanja & Biaya` -> `Biaya Operasional`)
Pengeluaran rutin di luar resep produk (seperti gas LPG, token listrik, es batu, sewa tempat, atau upah harian) dicatat di modul ini:
1. Buka tab **Belanja & Biaya** -> pindah ke segmen **Biaya Operasional**.
2. Anda dapat mengetuk **Template Cepat** di bagian atas (contoh: *Isi Ulang Gas LPG 3kg* atau *Es Batu Kristal Harian*) untuk pengisian 1 ketukan, atau ketuk **+ Catat Biaya Baru**.
3. Pilih **Kategori Akun Biaya** (Gas & Bahan Bakar, Listrik & Air, Sewa Tempat, Gaji & Upah, Kemasan Non-Resep, Promosi, atau Lain-Lain), masukkan **Nominal Rupiah**, dan pilih **Sumber Pembayaran** (**Kas Tunai** atau **Bank/QRIS**).
4. Ketuk **Simpan Biaya**. Nominal pengeluaran langsung mengurangi **Laba Bersih** di laporan Laba Rugi dan saldo kas pada **Arus Kas**.

### 3.4 Melakukan Transaksi Kasir & Cetak Struk (`POS`)
1. Buka tab **POS** di pojok kiri bawah.
2. Ketuk kartu produk untuk menambahkannya ke keranjang (atau gunakan kolom pencarian dan tab kategori di bagian atas).
3. Ketuk bilah keranjang di bagian bawah layar untuk meninjau pesanan, mengubah jumlah item (`+` / `-`), atau menambahkan **Diskon Transaksi** jika ada.
4. Ketuk tombol **Bayar**, lalu pilih metode pembayaran:
   - **Tunai (`CASH`):** Gunakan tombol pecahan cepat (`Uang Pas`, `Rp 10.000`, `Rp 20.000`, `Rp 50.000`, `Rp 100.000`) atau ketik nominal uang diterima pada keypad layar. Kembalian dihitung otomatis.
   - **QRIS / Transfer Bank:** Saldo otomatis masuk ke akun **Rekening Bank & QRIS**.
5. Pastikan sakelar **Cetak Struk Otomatis** aktif (jika terhubung ke printer thermal), lalu ketuk **Konfirmasi Pembayaran**.
6. Transaksi tersimpan permanen, stok bahan baku terpotong sesuai resep, HPP penjualan tercatat, dan struk tercetak. Jika printer sedang mati atau kehabisan kertas, transaksi tetap aman tersimpan dan Anda dapat mengetuk **Cetak Ulang** atau **Bagikan Struk Digital (PDF/Gambar)** via WhatsApp.

### 3.5 Membaca Laporan Keuangan Usaha (`Laporan`)
Buka tab **Laporan** untuk memantau kesehatan finansial usaha berdasarkan rentang tanggal (*Hari Ini*, *Minggu Ini*, *Bulan Ini*, atau *Tanggal Kustom*):

1. **Laporan Laba Rugi (*Profit & Loss*):**
   - Menampilkan **Penjualan Kotor**, **Diskon**, **Pendapatan Bersih**, dikurangi total **Harga Pokok Penjualan (HPP Terjual)** untuk menghasilkan **Laba Kotor**.
   - Dikurangi rincian **Biaya Operasional Harian** untuk menampilkan **Laba Bersih Usaha** beserta persentase margin bersih.
2. **Laporan Arus Kas (*Cash Flow*):**
   - Melacak pergerakan uang tunai dan rekening bank secara nyata, mencakup **Saldo Kas Awal**, **Arus Kas Masuk** (penjualan tunai/QRIS dan tambahan modal), **Arus Kas Keluar** (belanja bahan baku, biaya operasional, dan penarikan pemilik/*prive*), hingga **Saldo Kas Akhir**.
3. **Laporan Neraca (*Balance Sheet*):**
   - Menampilkan posisi kekayaan usaha pada tanggal tertentu yang terbagi menjadi **Aset** (Kas Tunai + Saldo Bank/QRIS + Nilai Persediaan Bahan Baku yang masih tersisa di gudang/dapur) di satu sisi, serta **Modal & Ekuitas** (Modal Awal + Laba Ditahan + Laba Periode Berjalan) di sisi lainnya dengan status keseimbangan terverifikasi (`BALANCED`).
4. **Export Laporan:** Ketuk ikon **Export** di pojok kanan atas layar laporan untuk mengunduh atau membagikan laporan dalam format **PDF** siap cetak maupun **CSV** (Excel).

### 3.6 Aktivasi Paket Pro & Manajemen Akun Kasir (`Pengaturan`)
Jika usaha Anda mulai mempekerjakan staf kasir dan membutuhkan pembatasan hak akses:
1. Buka tab **Pengaturan** -> pilih menu **Lisensi & Upgrade Pro**.
2. Tempelkan (*paste*) kode lisensi resmi Anda (format `KHPP-PRO-...`) ke kolom aktivasi, lalu ketuk **Aktifkan Lisensi Pro**. Verifikasi tanda tangan digital **Ed25519** berjalan seketika secara offline dan tersimpan aman di **Android Keystore**.
3. Setelah status berubah menjadi **PRO**, buka menu **Kelola Pengguna & Staf Kasir** -> ketuk **+ Tambah Staf Kasir**.
4. Masukkan **Nama Kasir** dan **6 digit PIN Login** khusus staf tersebut.
5. Saat staf kasir masuk menggunakan PIN-nya, aplikasi hanya menampilkan tab **POS** dan **Shift & Printer**—seluruh data HPP produk, harga modal bahan baku, biaya operasional, laporan Neraca/Laba Rugi, serta menu Backup Database terkunci sepenuhnya.

---

## 4. Manajemen Keamanan, Hak Akses & Backup / Migrasi Database

### 4.1 Panduan Export Cadangan Database (`.khpp.bak`)
Lakukan pencadangan rutin (disarankan setiap akhir hari setelah tutup toko) agar data usaha selalu aman meskipun HP hilang, rusak, atau diganti baru:
1. Masuk ke tab **Pengaturan** -> pilih **Backup & Restore Database**.
2. Ketuk tombol **Export Database Sekarang**.
3. Pilih mode pengamanan berkas cadangan:
   - **Mode Standar Portabel (Rekomendasi):** Mengenkripsi database dengan kunci pemulihan standar aplikasi sehingga Anda dapat memulihkannya di HP baru dengan 1 ketukan tanpa risiko lupa kata sandi.
   - **Mode Proteksi Kata Sandi Kustom:** Mengenkripsi arsip dengan kata sandi tambahan buatan Anda sendiri (pastikan kata sandi dicatat karena tidak dapat direset apabila lupa).
4. Simpan berkas berakhiran **`.khpp.bak`** ke folder penyimpanan HP, kartu SD, Google Drive pribadi, atau kirim ke fitur *Pesan Tersimpan (Saved Messages)* di WhatsApp/Telegram Anda.

### 4.2 Panduan Pindah HP / Restore Database 100% Utuh
1. Instal aplikasi **KasirHPP** di HP Android yang baru.
2. Pada layar **Setup Awal** (atau melalui menu **Pengaturan** -> **Backup & Restore Database** -> **Import / Restore Database**), ketuk **Pilih File Backup (`.khpp.bak`)**.
3. Pilih berkas `.khpp.bak` Anda dari penyimpanan HP.
4. Sistem secara otomatis memverifikasi keaslian enkripsi **AES-256-GCM** dan integritas **SHA-256**, lalu memulihkan seluruh profil toko, PIN akun, daftar bahan baku, resep HPP, riwayat penjualan, nota belanja, biaya operasional, dan buku besar akuntansi.
5. Aplikasi langsung siap digunakan tanpa perlu mengatur ulang data dari awal. *(Catatan: Jika Anda menggunakan Paket Pro, masukkan kembali kode lisensi `KHPP-PRO-...` Anda pada menu Aktivasi Pro di HP baru).*

---

## 5. Tabel Pemecahan Masalah (*Troubleshooting*)

| Gejala / Kendala | Penyebab Umum | Langkah Penyelesaian |
| :--- | :--- | :--- |
| **Printer Bluetooth tidak ditemukan saat dipindai** | Bluetooth HP belum aktif, printer belum di-*pairing* di sistem Android, atau izin perangkat sekitar ditolak. | Aktifkan Bluetooth HP, lakukan *pairing* printer terlebih dahulu melalui menu **Pengaturan Bluetooth Android**, lalu berikan izin **Perangkat Terdekat** (*Nearby Devices*) saat diminta oleh aplikasi KasirHPP. |
| **Transaksi kasir berhasil, tetapi struk tidak keluar dari printer** | Baterai printer lemah, kertas thermal terpasang terbalik, atau koneksi Bluetooth terputus sementara. | Transaksi Anda sudah aman tersimpan di database. Periksa daya & arah kertas printer (sisi mengilap menghadap ke luar), lalu ketuk tombol **Cetak Ulang** pada riwayat transaksi terakhir atau gunakan **Bagikan Struk Digital**. |
| **Nilai HPP produk terlihat `Rp 0` atau terlalu rendah** | Bahan baku di dalam resep belum memiliki riwayat harga beli pada menu **Belanja Bahan** atau satuan konversi belum sesuai. | Buka menu **Belanja & Biaya** -> **Belanja Bahan** dan catat minimal satu nota pembelian untuk bahan baku terkait, atau periksa kembali angka **Faktor Konversi** pada master bahan baku. |
| **Muncul peringatan `LOW MARGIN` pada kartu produk** | Harga beli bahan baku pada nota belanja terbaru mengalami kenaikan sehingga margin laba turun di bawah batas `20%`. | Ketuk kartu produk tersebut untuk melihat rincian bahan baku mana yang harganya naik, lalu sesuaikan harga jual menu atau evaluasi takaran resep. |
| **Gagal melakukan Import / Restore berkas `.khpp.bak`** | Berkas terpotong saat diunduh/dikirim, ekstensi file diubah manual, atau kata sandi backup kustom salah. | Pastikan ukuran file `.khpp.bak` utuh dan tidak rusak saat pengiriman (hindari kompresi gambar; kirim sebagai **Dokumen** jika lewat WhatsApp). Jika memakai kata sandi kustom, periksa kembali huruf besar/kecil kata sandi. |
| **Layar kunci PIN terkunci selama 30 detik** | Terjadi 5 kali kesalahan memasukkan PIN login secara berturut-turut. | Tunggu hingga hitungan mundur 30 detik selesai, pastikan akun pengguna yang dipilih (*Pemilik* atau *Kasir*) sudah benar, lalu masukkan kembali 6 digit PIN yang sesuai. |
