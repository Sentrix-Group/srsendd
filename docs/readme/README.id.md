<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-dark.svg">
    <img src="https://raw.githubusercontent.com/Sentrix-Group/srsendd/main/assets/readme/banner-light.svg" alt="srsendd: parcels fly from a laptop straight to a phone" width="880">
  </picture>
</p>

[English](https://github.com/Sentrix-Group/srsendd#readme) · [简体中文](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.zh-CN.md) · [日本語](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.ja.md) · [Español](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.es.md) · [Português](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.pt-BR.md) · [Bahasa Indonesia](https://github.com/Sentrix-Group/srsendd/blob/main/docs/readme/README.id.md)

# srsendd

Kirim file langsung ke perangkat lain. Tanpa cloud, tanpa akun, terenkripsi dari ujung ke ujung.

*Ini versi singkat dalam bahasa Indonesia. Keterangan lengkap ada di [README bahasa Inggris](https://github.com/Sentrix-Group/srsendd#readme). Kalau ada yang salah, [beri tahu kami](https://github.com/Sentrix-Group/srsendd/issues).*

Cukup dua perangkat dan satu link atau kode QR. File berpindah langsung dari satu perangkat ke yang lain. Kalau tidak bisa langsung, data lewat relay dalam keadaan terenkripsi, dan relay tidak bisa membacanya. Dengan aplikasi atau program terminal, di Wi-Fi yang sama file tetap terkirim tanpa internet.

## Pakai di browser

Untuk mengirim, buka https://srsendd.com/app/. Untuk menerima, buka link dari pengirim. Tidak perlu memasang apa pun.

## Pasang

**Android:** unduh file `.apk` dari [halaman rilis](https://github.com/Sentrix-Group/srsendd/releases/latest), lalu buka. Izinkan pemasangan dari browser saat Android bertanya.

**Linux dan macOS**:

```sh
curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.ps1 | iex
```

**Dengan Rust:** cara ini tidak memperbarui dirinya sendiri, jalankan lagi untuk versi yang lebih baru.

```sh
cargo install srsendd --locked
```

Perintah resmi hanya yang ada di sini dan di srsendd.com. Jangan jalankan perintah dari komentar, chat, atau email.

## Cara pakai

```sh
srsendd send photos/   # menampilkan tiket, lalu menunggu
srsendd recv <ticket>   # menampilkan isinya dulu, lalu menerima
```

Kalau transfer terputus, jalankan lagi perintah `recv` yang sama di sisi penerima, atau buka lagi link yang sama di aplikasi. Transfer lanjut dari tempat berhenti.

## Yang perlu Anda tahu

- Saat pertama dijalankan, Windows bertanya soal akses jaringan. Izinkan untuk jaringan pribadi, misalnya Wi-Fi rumah.
- Di browser, data selalu lewat relay, jadi lebih lambat daripada aplikasi dan terminal. Jangan tutup atau muat ulang halaman selama transfer.
- Aplikasi dan situs tersedia dalam bahasa Indonesia dan Inggris.
- Belum ada aplikasi iPhone dan aplikasi desktop dengan jendela.

Lisensi: MIT atau Apache-2.0, pilih salah satu.
