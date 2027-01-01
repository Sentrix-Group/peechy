# peechy

UI native Rust yang sederhana untuk aplikasi desktop. Tanpa web view.

Dibaca "pi-ci". [English](README.md)

![Galeri dengan tampilan terang](docs/light.png)

Ini versi awal. Belum ada di crates.io, dan API-nya masih berubah.

- Tombol dan lainnya digambar sendiri dengan CPU, jadi tidak butuh GPU.
- Ada tombol, sakelar, kotak centang, slider, menu pilihan, daftar, tab, menu, dialog,
  pesan singkat, gambar, bilah progres, baris judul sendiri, serta kolom untuk teks,
  angka, dan kata sandi.
- Teks bisa dipilih dan disalin, ada tautan, dan emoji tampil berwarna.
- Ada 43 ikon, dan bisa pakai ikon sendiri dari path SVG. Pintasan keyboard ditulis
  sesuai kebiasaan tiap sistem.
- Bisa dipakai dengan keyboard, dan isi jendelanya bisa dibaca pembaca layar.
- Terang atau [gelap](docs/dark.png) mengikuti sistem, dengan satu [warna utama](docs/accents.png)
  yang bisa diganti. Ada juga [tema piksel](docs/demo.png).
- Tampilan bisa dites tanpa membuka jendela.

Jendelanya dibuka oleh winit, hurufnya disusun parley, dan pembaca layar
dihubungkan lewat accesskit.

## Coba

```sh
cargo run --release --example hello
cargo run --release --example gallery
cargo run --release --example demo
cargo run --release --example demo -- --plain
```

Galeri berisi semua komponen. Demo meniru halaman pengaturan srsendd, dengan tema
piksel atau tampilan biasa (`--plain`). Tidak ada yang benar-benar dikirim.

## Contoh kode

```rust,no_run
fn main() -> peechy::Result {
    let mut name = String::new();
    let mut greeting = String::new();
    peechy::run("Hello", move |ui| {
        ui.title("Hello");
        ui.text_field("Your name", &mut name);
        if ui.primary("Greet") {
            greeting = format!("Hello, {name}!");
        }
        ui.status(&greeting);
    })
}
```

Baris judul, jarak tepi, dan gulirnya sudah otomatis. Contoh lain ada di folder
[examples](examples): pengaturan, daftar catatan, dan proses di latar belakang.
[Panduan](docs/guide.id.md) menuntun dari jendela pertama sampai aplikasi kecil yang utuh.

Data aplikasi tetap dipegang aplikasi. peechy hanya mengingat fokus, posisi
gulir, dan kursor teks.

## Lisensi

[MIT](LICENSE-MIT) atau [Apache 2.0](LICENSE-APACHE), bebas pilih.

Huruf JetBrains Mono memakai
[SIL Open Font License 1.1](assets/fonts/OFL.txt). Ikonnya dari
[Lucide](https://lucide.dev), dengan [lisensi ISC dan MIT](assets/icons/LICENSE).
