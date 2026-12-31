# Dusk Courier

**Dusk Courier** adalah game desktop native 2D side-scrolling endless runner yang dibangun dengan **Rust** dan **macroquad**. Bawa lentera seorang kurir melintasi padang senja yang berganti perlahan dari sore, senja, malam, hingga fajar — semuanya digambar secara prosedural tanpa satu pun aset gambar, audio, atau font eksternal saat runtime.

Game berjalan sebagai aplikasi desktop penuh (Windows `.exe`, binary Linux, paket `.rpm`, dan bundle Flatpak), bukan game web/WASM. Target performanya 60 FPS pada kelas Intel Core i5 Gen 8 dengan grafis terintegrasi Intel UHD 620.

---

## Fitur

- **Dunia prosedural penuh**: gunung, lapisan pinus, kabut, awan, bintang, lentera, batu tajam, dan tekstur tanah dihasilkan dari kode.
- **Siklus langit dinamis**: gradasi langit sore → senja → malam → fajar yang berjalan terus-menerus, lengkap dengan matahari/bulan, bintang, dan lapisan parallax yang bergerak.
- **Atmosfer hidup**: 4–5 lapis parallax gunung dan pinus dengan haze, kunang-kunang yang terbawa angin, partikel debu, dan dedaunan.
- **Kurir bergaya siluet**: syal berkibar disimulasikan dengan fisika Verlet, jejak bayangan saat dash, tas kurir, dan animasi lari yang responsif.
- **Gameplay lari tanpa henti**:
  - Lompat, lompat ganda, dan *variable jump height* (tahan tombol lompat untuk melompat lebih tinggi).
  - Dash singkat yang kebal sesaat dan mampu menghancurkan batu tajam.
  - Kumpulkan lentera untuk skor, kombo, dan momentum.
  - **Arus Senja**: saat momentum penuh, kecepatan naik dan jangkauan tarikan lentera membesar.
  - Hindari jurang dan batu tajam; tabrakan dengan tebing atau jatuh ke jurang mengakhiri perjalanan.
- **Umpan balik rasa**: getaran kamera halus saat dash, mendarat, memecahkan batu, dan kombo; *hitstop* singkat saat kombo kelipatan lima; burst partikel dan teks skor mengambang.
- **Menu utama hidup**: dunia senja tetap beranimasi di belakang menu.
- **Rekor lokal dan pengaturan**: skor tertinggi dan opsi getaran layar tersimpan otomatis.
- **Pembaruan otomatis dari GitHub Releases**:
  - Pemeriksaan versi berjalan di thread latar sehingga permainan tidak pernah membeku.
  - Pop-up pembaruan menampilkan versi baru, ringkasan changelog, dan tombol **Update Sekarang** / **Nanti**.
  - Pada instalasi portable (`.exe` Windows / binary Linux), pembaruan diunduh dengan progress bar lalu menggantikan binary dan memulai ulang aplikasi.
  - Pada instalasi yang dikelola sistem (Flatpak, `/usr/bin` dari RPM) atau folder read-only, aplikasi otomatis membuka halaman rilis di browser sebagai fallback.
- **Antarmuka Bahasa Indonesia** dengan tipografi vektor prosedural untuk judul, HUD, dan tombol.

---

## Instalasi

Semua artefak rilis tersedia di halaman [GitHub Releases](https://github.com/tamaaa25/dusk-courier/releases/latest):

| Platform | Berkas | Keterangan |
|---|---|---|
| Windows | `dusk-courier-windows-x86_64.exe` | Portable, cukup dijalankan langsung |
| Linux | `dusk-courier-linux-x86_64` / `.tar.gz` | Binary portable (dipakai juga oleh auto-update) |
| Linux | `dusk-courier-<versi>-1.x86_64.rpm` | Paket RPM untuk Fedora/RHEL/openSUSE |
| Linux | `dusk-courier-<versi>-x86_64.flatpak` | Bundle Flatpak |
| Semua | `SHA256SUMS.txt` | Checksum SHA-256 artefak rilis |

### Windows (`.exe`)

1. Unduh `dusk-courier-windows-x86_64.exe` dari halaman rilis.
2. Letakkan di folder yang dapat ditulis (misalnya `Downloads` atau folder aplikasi pribadi) lalu jalankan.
3. Auto-update bekerja selama `.exe` tidak berada di folder yang dilindungi seperti `C:\Program Files`. Jika berada di folder read-only, Dusk Courier akan membuka halaman rilis di browser.

### Linux — binary portable

```bash
# Opsi 1: langsung dari binary mentah
chmod +x dusk-courier-linux-x86_64
./dusk-courier-linux-x86_64

# Opsi 2: dari arsip tar.gz
tar -xzf dusk-courier-linux-x86_64.tar.gz
chmod +x dusk-courier-linux-x86_64
./dusk-courier-linux-x86_64
```

Letakkan binary di folder milik pengguna (misalnya `~/.local/bin`) agar fitur pembaruan mandiri dapat mengganti berkasnya.

### Linux — paket RPM

```bash
sudo dnf install ./dusk-courier-<versi>-1.x86_64.rpm
# atau
sudo rpm -i dusk-courier-<versi>-1.x86_64.rpm

dusk-courier
```

Paket memasang binary di `/usr/bin/dusk-courier`, entri aplikasi desktop, ikon, dan metadata AppStream. Karena lokasinya dikelola sistem, pembaruan mandiri tidak menimpa `/usr/bin`; aplikasi akan menawarkan membuka halaman rilis di browser.

### Linux — Flatpak

```bash
flatpak install --user ./dusk-courier-<versi>-x86_64.flatpak
flatpak run io.github.tamaaa25.DuskCourier
```

Bundle dibuat untuk runtime `org.freedesktop.Platform//24.08`. Jika runtime belum terpasang, Flatpak akan mengambilnya dari repositori Flathub yang tercantum di bundle. Di dalam sandbox Flatpak, pembaruan mandiri juga otomatis beralih ke halaman rilis di browser.

---

## Kontrol

| Aksi | Input |
|---|---|
| Mulai bermain / memilih menu | `Enter`, `Spasi`, atau klik kiri |
| Navigasi menu | `↑`/`↓` atau `W`/`S` |
| Lompat | `Spasi`, klik kiri, atau `↑` |
| Lompat lebih tinggi | Tahan tombol lompat |
| Lompat ganda | Tekan lompat sekali lagi saat di udara |
| Dash (kebal sesaat, menghancurkan batu tajam) | `Shift` (kiri/kanan) atau `→` |
| Jeda / lanjutkan | `Esc` atau `P` |
| Mulai ulang saat jeda atau game over | `R` |
| Mulai ulang instan saat game over | `R` atau `Spasi` |
| Buka/tutup panel pembaruan | Klik tombol, `Enter` untuk aksi utama, `Esc` untuk menutup |

Tombol **KONTROL** di menu utama juga memuat panduan lengkap dan sakelar **Getaran layar** (`AKTIF` / `NONAKTIF`).

### Cara bermain singkat

- Setiap lentera menambah poin dan kombo. Kombo yang terus berlanjut menaikkan pengali skor hingga **x5**.
- Kombo direset jika tidak ada lentera yang diambil selama 4 detik.
- Mengisi penuh bar **Arus Senja** mengaktifkan surge: kecepatan lari naik dan radius tarikan lentera membesar. Surge tetap aktif sampai momentum turun melewati ambang bawah.
- Menghancurkan batu dengan dash memberi bonus poin.
- Satu tabrakan dengan batu tajam, tebing, atau jurang mengakhiri perjalanan. Skor tertinggi disimpan secara lokal.

---

## Lokasi Data Tersimpan

- **Linux**: `$XDG_DATA_HOME/dusk-courier/save.txt`, atau `~/.local/share/dusk-courier/save.txt` jika `XDG_DATA_HOME` tidak diatur.
- **Windows**: `%APPDATA%\DuskCourier\save.txt`.
- **macOS** (jika dibangun dari source): `~/Library/Application Support/DuskCourier/save.txt`.
- Override untuk pengujian/portabel: atur variabel lingkungan `DUSK_COURIER_DATA_DIR` ke folder tujuan.

Berkas `save.txt` menyimpan `high_score` dan preferensi `shake`.

---

## Pembaruan Otomatis

- Saat mulai, Dusk Courier memeriksa `https://api.github.com/repos/tamaaa25/dusk-courier/releases/latest` di thread terpisah tanpa memblokir permainan.
- Tombol **CEK UPDATE** di menu utama dapat dipakai kapan saja untuk memeriksa ulang atau membuka kembali pop-up jika versi baru sudah diketahui.
- Jika versi rilis lebih baru daripada versi aplikasi (`v<versi>` pada `Cargo.toml`), muncul pop-up berisi nomor versi, ringkasan changelog, serta tombol **UPDATE SEKARANG** dan **NANTI**.
- **Update Sekarang** mengunduh aset yang sesuai platform (`dusk-courier-windows-x86_64.exe` atau `dusk-courier-linux-x86_64`), menampilkan progress bar dan persentase, memvalidasi ukuran serta header binary, lalu mengganti binary dan memulai ulang aplikasi.
- Jika aset tidak tersedia untuk platform tersebut, atau binary berada di lokasi yang dikelola sistem/read-only (Flatpak, `/usr/bin` hasil RPM, `/app`, `/nix/store`, `Program Files`, sandbox), aplikasi membuka `https://github.com/tamaaa25/dusk-courier/releases/latest` di browser dan menampilkan tombol **BUKA HALAMAN RILIS**.
- Untuk menguji fallback browser secara paksa, atur `DUSK_COURIER_FORCE_BROWSER_UPDATE=1`.

---

## Build dari Source

### Prasyarat

- Rust **1.85+** dengan Cargo (edition 2021).
- **Linux** (Ubuntu/Debian):
  ```bash
  sudo apt-get update
  sudo apt-get install -y libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev pkg-config
  ```
  Penyetelan serupa berlaku untuk distro lain (misalnya `libX11-devel libXi-devel mesa-libGL-devel alsa-lib-devel pkgconf-pkg-config` di Fedora).
- **Windows**: Microsoft C++ Build Tools (target `x86_64-pc-windows-msvc`) dan Rust toolchain stable.
- **Flatpak** (opsional, untuk membuat bundle): `flatpak`, `flatpak-builder`, runtime `org.freedesktop.Sdk//24.08`, dan ekstensi `org.freedesktop.Sdk.Extension.rust-stable//24.08`.

### Langkah build

```bash
git clone https://github.com/tamaaa25/dusk-courier.git
cd dusk-courier

# Jalankan pengujian unit
cargo test

# Build release
cargo build --release

# Jalankan
./target/release/dusk-courier          # Linux
# .\target\release\dusk-courier.exe    # Windows
```

Untuk build Windows MSVC dari mana saja:

```bash
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

### Membuat paket secara lokal

**RPM** (metadata paket ada di `[package.metadata.generate-rpm]` pada `Cargo.toml`):

```bash
cargo install cargo-generate-rpm --locked
cargo build --release --locked
cargo generate-rpm
ls target/generate-rpm/
```

**Flatpak** (build offline memakai crate yang di-vendor):

```bash
cargo vendor --locked vendor > .cargo/config.toml

flatpak-builder --user --install-deps-from=flathub --force-clean \
  --repo=repo build-dir packaging/flatpak/io.github.tamaaa25.DuskCourier.yml

flatpak build-bundle repo dusk-courier-0.1.0-x86_64.flatpak \
  io.github.tamaaa25.DuskCourier \
  --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo
```

Manifest Flatpak berada di `packaging/flatpak/io.github.tamaaa25.DuskCourier.yml` beserta berkas `.desktop`, ikon `.svg`, dan `.metainfo.xml`.

### Rilis otomatis (GitHub Actions)

Workflow `.github/workflows/release.yml` berjalan pada **setiap `git push`** (semua branch dan tag) serta dapat dipicu manual lewat `workflow_dispatch`:

1. Membangun binary Linux portable beserta `.tar.gz`.
2. Membuat paket `.rpm` dengan `cargo-generate-rpm`.
3. Mem-vendor crate lalu membangun bundle Flatpak dengan `flatpak-builder`.
4. Membangun `.exe` Windows MSVC.
5. Membuat `SHA256SUMS.txt` dan menerbitkan semua artefak ke GitHub Release.

Aturan tag rilis:

- **Push branch biasa** (misalnya `main`): rilis dibuat otomatis dengan tag `v<versi>-build.<nomor-run>`, mis. `v0.1.0-build.12`, dan ditandai **pre-release**, sehingga setiap push selalu menghasilkan rilis baru yang bisa diunduh tanpa menggeser rilis stabil terbaru.
- **Push tag resmi** `vX.Y.Z`: tag harus sama dengan versi di `Cargo.toml`; rilis diterbitkan sebagai rilis stabil terbaru yang dipakai auto-update.

Naikkan versi di `Cargo.toml` sebelum push bila perubahan ingin ditawarkan sebagai pembaruan otomatis:

```bash
# contoh: ubah version = "0.1.0" menjadi "0.2.0" di Cargo.toml
git commit -am "Rilis v0.2.0"
git push origin main
git tag v0.2.0
git push origin v0.2.0
```

---

## Struktur Proyek

```text
.
├── Cargo.toml                  # Dependensi, profil rilis, metadata paket RPM
├── Cargo.lock
├── src
│   ├── main.rs                 # Konfigurasi jendela & entry point macroquad
│   ├── game.rs                 # State machine, input, simulasi run, HUD & semua layar
│   ├── player.rs               # Fisika kurir, lompat/dash, syal Verlet
│   ├── terrain.rs              # Generator terrain, jurang, batu tajam, lentera
│   ├── renderer.rs             # Langit dinamis, parallax, dunia, font vektor & UI
│   ├── particles.rs            # Kunang-kunang, debu, percikan, cincin, teks skor
│   └── updater.rs              # Pemeriksa GitHub Releases & pemasang pembaruan
├── packaging/flatpak
│   ├── io.github.tamaaa25.DuskCourier.yml
│   ├── io.github.tamaaa25.DuskCourier.desktop
│   ├── io.github.tamaaa25.DuskCourier.svg
│   └── io.github.tamaaa25.DuskCourier.metainfo.xml
├── .github/workflows/release.yml
└── LICENSE
```

---

## Lisensi

Dirilis di bawah [MIT License](LICENSE) © 2026 tamaaa25.
