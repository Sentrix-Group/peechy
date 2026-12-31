# peechy

UI native Rust yang sederhana untuk aplikasi desktop. Tanpa web view.

Dibaca "pi-ci". [English](README.md)

![Contoh dengan tema piksel](docs/demo.png)

Ini versi awal. Belum ada di crates.io, dan API-nya masih berubah.

- Tombol dan lainnya digambar sendiri dengan CPU, jadi tidak butuh GPU.
- Ada tombol, sakelar, daftar, menu, dialog, kolom teks, gambar, bilah progres,
  dan baris judul sendiri.
- Bisa dipakai dengan keyboard, dan isi jendelanya bisa dibaca pembaca layar.
- Warna, ukuran, dan huruf diatur lewat tema. [Contoh yang sama dengan tema lain](docs/plain.png).
- Tampilan bisa dites tanpa membuka jendela.

Jendelanya dibuka oleh winit, hurufnya disusun parley, dan pembaca layar
dihubungkan lewat accesskit.

## Coba

```
cargo run --release --example hello
cargo run --release --example demo
cargo run --release --example demo -- --plain
```

Contohnya meniru halaman pengaturan srsendd. Tidak ada yang benar-benar dikirim.

## Contoh kode

```rust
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

Data aplikasi tetap dipegang aplikasi. peechy hanya mengingat fokus, posisi
gulir, dan kursor teks.

## Lisensi

[MIT](LICENSE-MIT) atau [Apache 2.0](LICENSE-APACHE), bebas pilih.

Huruf JetBrains Mono memakai
[SIL Open Font License 1.1](assets/fonts/OFL.txt).
