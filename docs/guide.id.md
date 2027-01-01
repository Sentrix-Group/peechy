# Panduan

Dari jendela kosong sampai aplikasi kecil yang menyimpan datanya. [English](guide.md)

Semua kode di sini ikut dikompilasi saat tes, kecuali bagian
[urusan sistem](#urusan-sistem). Bagian itu butuh crate lain, dan di situ
ditulis apa saja yang sudah dicoba.

## Jendela pertama

peechy belum ada di crates.io, jadi ambil dari git:

```sh
cargo new notes
cd notes
cargo add peechy --git https://github.com/Sentrix-Group/peechy
```

Butuh Rust 1.96 atau yang lebih baru. Ganti seluruh isi `src/main.rs` dengan ini:

```rust,no_run
fn main() -> peechy::Result {
    peechy::run("Halo", |ui| {
        ui.title("Halo");
        ui.text("Ini sebuah jendela.");
    })
}
```

Jalankan dengan `cargo run`. Build pertama makan waktu beberapa menit, berikutnya
hanya hitungan detik. Semua contoh di sini program utuh, jadi bisa langsung
ditaruh di `src/main.rs` seperti yang ini.

Build untuk coba-coba menggambar dengan lambat. Kalau terasa mengganggu, tambahkan ini
ke `Cargo.toml`. Build pertamanya jadi kira-kira dua kali lebih lama:

```toml
[profile.dev]
opt-level = 1
```

Yang paling cepat `cargo run --release`, dan itu yang dibagikan ke orang lain.

Fungsimu dipanggil setiap kali jendela digambar dan setiap ada kejadian, misalnya
klik. Setiap kali dipanggil, semua komponen disebut lagi dari atas ke bawah. Jadi
isinya harus cepat selesai. Saat tidak terjadi apa-apa, fungsi ini tidak dipanggil
dan aplikasinya tidak memakai CPU.

## Data aplikasi

Datanya dipegang aplikasimu. Komponen menerimanya lewat `&mut`, lalu mengubahnya:

```rust,no_run
fn main() -> peechy::Result {
    let (mut name, mut loud, mut copies) = (String::new(), true, 1);
    peechy::run("Pengaturan", move |ui| {
        ui.text_field("Nama", &mut name);
        ui.switch("Suara", &mut loud);
        ui.number("Salinan", &mut copies, 1..=99);
        if ui.primary("Simpan") {
            println!("{name} {loud} {copies}");
        }
    })
}
```

Komponen juga langsung memberi tahu apa yang terjadi. `ui.primary("Simpan")` bernilai
true hanya pada panggilan saat tombolnya ditekan, dan `ui.switch(..)` saat nilainya baru
berubah.

Sisanya gampang ditebak dengan tiga aturan:

- Nama dulu, baru nilainya.
- Tambahan ditaruh di depan: `ui.hint("Boleh kosong").text_field("Kota", &mut kota)`.
- Yang menempel pada suatu komponen ditulis sesudahnya: `ui.tooltip("Bisa juga dengan Ctrl dan klik")`.

## Mengatur letak

Komponen tersusun ke bawah. Kalau tidak muat, halamannya bisa digulir dengan sendirinya.

```rust,no_run
fn main() -> peechy::Result {
    let (mut first, mut last, mut page) = (String::new(), String::new(), Some(0));
    let (mut part, mut more, mut port) = (0, false, 8080u16);
    peechy::run("Tempat", move |ui| {
        // Daftar di kiri, sisanya di sebelahnya.
        ui.side(180.0, |ui| {
            ui.list("Halaman", 2, &mut page, |i| peechy::Item::new(["Orang", "Server"][i]));
        });
        // Berjajar, masing-masing selebar isinya.
        ui.row(|ui| {
            ui.primary("Simpan");
            ui.button("Batal");
        });
        // Dua kolom yang sama lebar.
        ui.columns(2, |ui| {
            ui.text_field("Nama depan", &mut first);
            ui.text_field("Nama belakang", &mut last);
        });
        ui.tabs("Server", &mut part, &["Umum", "Log"]);
        ui.fold("Pengaturan lain", &mut more, |ui| {
            ui.number("Port", &mut port, 1024..=65535);
        });
    })
}
```

Komponen dikenali dari namanya. Kalau komponen yang sama muncul berulang, beri tiap
kelompok kunci yang tidak berubah, misalnya nomornya di database:

```rust,no_run
fn main() -> peechy::Result {
    let mut people = vec![(1, String::from("Ana")), (2, String::from("Budi"))];
    peechy::run("Orang", move |ui| {
        for (id, name) in &mut people {
            ui.scope(*id, |ui| _ = ui.text_field("Nama", name));
        }
    })
}
```

## Pertanyaan dan pesan singkat

Dialog terbuka selama kamu memanggilnya. Jadi cukup simpan `bool` atau `Option` di
datamu untuk menandai apakah dialognya sedang terbuka:

```rust,no_run
fn main() -> peechy::Result {
    let (mut names, mut asking) = (vec!["Ana", "Budi"], false);
    peechy::run("Nama", move |ui| {
        asking |= ui.danger("Hapus semua");
        if asking && let Some(yes) = ui.ask_danger("Hapus semua nama?", "Tidak bisa dikembalikan.", "Hapus", "Jangan") {
            asking = false;
            if yes {
                names.clear();
                ui.toast("Semua nama dihapus.");
            }
        }
    })
}
```

Sering kali tombol urungkan lebih enak daripada pertanyaan. Panggil toast sekali saja,
tepat saat kejadiannya:

```rust,no_run
fn main() -> peechy::Result {
    let (mut names, mut old) = (vec!["Ana", "Budi"], None);
    peechy::run("Nama", move |ui| {
        if ui.button("Hapus yang terakhir") {
            old = names.pop();
            ui.toast_with("Dihapus.", "Urungkan");
        }
        if ui.toast_pressed("Urungkan") {
            names.extend(old.take());
        }
    })
}
```

## Pekerjaan yang lama

Jangan menunggu di dalam layar, nanti jendelanya macet. Serahkan pekerjaannya ke task:

```rust,no_run
use peechy::Task;

fn main() -> peechy::Result {
    let mut counting: Option<Task<u64>> = None;
    let mut answer = String::new();
    peechy::run("Hitung", move |ui| {
        if let Some(task) = &mut counting {
            ui.progress("Menghitung", task.progress());
            if let Some(sum) = task.result() {
                counting = None;
                answer = format!("Jumlahnya {sum}.");
            }
        } else if ui.button("Hitung") {
            counting = Some(ui.task(|t| {
                let mut sum = 0;
                for i in 0..1000u64 {
                    if t.stopped() {
                        break;
                    }
                    sum += i;
                    t.set_progress(i as f32 / 1000.0);
                }
                sum
            }));
        }
        ui.status(&answer);
    })
}
```

Kalau lamanya tidak bisa diperkirakan, pakai `ui.spinner("Menghitung")`. Thread buatan
sendiri bisa minta layar digambar ulang lewat `ui.waker()`.

## Teks dari orang lain

Dengan `ui.selectable`, teks bisa dipilih dan disalin, juga lewat klik kanan.
`ui.text_with_links` mencari alamat di dalam teks:

```rust,no_run
fn open(address: &str) {
    println!("{address}");
}

fn main() -> peechy::Result {
    let message = "Petanya di https://example.com/map.";
    peechy::run("Pesan", move |ui| {
        let address = ui.selectable(|ui| {
            ui.heading("Ana");
            ui.text_with_links(message)
        });
        if let Some(address) = address {
            open(&address);
        }
    })
}
```

peechy tidak membuka apa pun sendiri. Yang diberikan hanya alamat yang diawali
`https://`, `http://`, atau `mailto:`, karena teksnya bisa datang dari orang tak dikenal.
Untuk membukanya di browser ada crate [open](https://docs.rs/open).

Teks yang sangat panjang makan waktu sekali, saat pertama ditampilkan: sekitar setengah
detik untuk satu megabyte. Kalau teks sepanjang itu bisa masuk, tampilkan sebagian saja.

Teks yang ditempel juga dibatasi. Kolom satu baris menerima 4096 karakter dan area teks
sejuta, sisanya dibuang. Batasnya bisa diganti dengan `ui.max_length(50).text_field(..)`.
Mengetik di area teks tetap cepat walaupun isinya panjang.

## Aplikasi kecil yang utuh

Daftar belanja. Isi daftar dan letak jendelanya disimpan di dua berkas. Saat ditutup
tidak ada pertanyaan, karena semuanya sudah tersimpan. Keduanya ada di folder baru
bernama `belanja`, di tempat aplikasinya dijalankan.

```rust,no_run
use peechy::{Icon, Item, Ui, Window};
use std::{fs, path::PathBuf};

struct App {
    folder: PathBuf,
    lines: Vec<String>,
    chosen: Option<usize>,
    new: String,
    removed: Option<(usize, String)>,
}

impl App {
    fn save(&self, ui: &mut Ui) {
        if let Err(e) = fs::write(self.folder.join("daftar.txt"), self.lines.join("\n")) {
            ui.toast(&format!("Gagal disimpan: {e}"));
        }
    }

    fn screen(&mut self, ui: &mut Ui) {
        ui.title("Belanja");
        ui.row(|ui| {
            ui.hint("Enam telur").text_field("Baru", &mut self.new);
            let ready = !self.new.trim().is_empty();
            if ui.enabled(ready, |ui| ui.icon(Icon::PLUS).shortcut("Enter").primary("Tambah")) {
                self.lines.push(self.new.trim().to_owned());
                self.new.clear();
                self.save(ui);
            }
        });
        ui.list("Belanja", self.lines.len(), &mut self.chosen, |i| Item::new(&self.lines[i]));
        let some = self.chosen.filter(|i| *i < self.lines.len());
        let remove = ui.enabled(some.is_some(), |ui| {
            ui.icon(Icon::TRASH).shortcut("Delete").button("Hapus")
        });
        if remove && let Some(i) = some {
            self.removed = Some((i, self.lines.remove(i)));
            self.chosen = None;
            ui.toast_with("Dihapus.", "Urungkan");
            self.save(ui);
        }
        if ui.toast_pressed("Urungkan") && let Some((i, line)) = self.removed.take() {
            self.lines.insert(i.min(self.lines.len()), line);
            self.save(ui);
        }
        if ui.closing() {
            _ = fs::write(self.folder.join("jendela.txt"), ui.place().to_string());
        }
    }
}

fn main() -> peechy::Result {
    // Crate `directories` tahu folder yang lebih tepat di tiap sistem.
    let folder = PathBuf::from("belanja");
    _ = fs::create_dir_all(&folder);
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
    let lines = read("daftar.txt").lines().map(str::to_owned).collect();
    let place = read("jendela.txt").parse().ok();
    let mut app = App { folder, lines, chosen: None, new: String::new(), removed: None };
    Window::new("Belanja").size(480.0, 560.0).place(place).run(move |ui| app.screen(ui))
}
```

## Tes

Tes memakai layar seperti orang memakainya, tanpa membuka jendela. Taruh ini di berkas
baru `tests/names.rs`, lalu jalankan dengan `cargo test`:

```rust,test_harness
use peechy::test::{Key, Mods, Test};

#[test]
fn a_name_is_added() {
    let mut t = Test::new(vec![], |names: &mut Vec<String>, ui| {
        if ui.shortcut("Ctrl+N").button("Tambah") {
            names.push("Ana".into());
        }
        ui.text(&format!("{} nama", names.len()));
    });
    t.click("Tambah");
    t.key(Key::Char('n'), Mods::CTRL);
    assert_eq!(t.state.len(), 2);
    assert!(t.has("2 nama"));
}
```

Untuk mengetes layar aplikasimu sendiri, tulis layarnya sebagai fungsi yang menerima data
dan `ui`, seperti `App::screen` di atas, lalu taruh tesnya di berkas yang sama.

## Urusan sistem

Bagian ini dikerjakan crate lain. Kodenya sudah dikompilasi untuk Linux dan Windows
dengan versi yang disebut. Belum ada yang dijalankan di desktop sungguhan untuk
panduan ini, dan di Mac belum dicoba sama sekali.

### Memilih berkas

[rfd](https://docs.rs/rfd) 0.18 membuka dialog bawaan sistem. Jalankan di task supaya
jendelanya tidak macet. Di Linux dibutuhkan desktop portal atau program Zenity.

```sh
cargo add rfd
```

```rust,ignore
use peechy::Task;
use std::path::PathBuf;

fn main() -> peechy::Result {
    let mut asking: Option<Task<Option<PathBuf>>> = None;
    let mut file = None;
    peechy::run("Berkas", move |ui| {
        if ui.enabled(asking.is_none(), |ui| ui.button("Buka...")) {
            let dialog = rfd::FileDialog::new().set_parent(&ui.window_handle());
            asking = Some(ui.task(move |_| dialog.pick_file()));
        }
        if let Some(answer) = asking.as_mut().and_then(|t| t.result()) {
            asking = None;
            // None kalau tidak ada yang dipilih.
            file = answer.or(file.take());
        }
        ui.text(&file.as_ref().map_or("Belum ada berkas".into(), |f| f.display().to_string()));
    })
}
```

### Notifikasi

[notify-rust](https://docs.rs/notify-rust) 4.19. Di Windows, notifikasinya muncul atas
nama PowerShell sampai aplikasimu didaftarkan oleh installer dan `app_id`-nya kamu isi.

```sh
cargo add notify-rust
```

```rust,ignore
fn main() -> peechy::Result {
    peechy::run("Kabar", |ui| {
        if ui.button("Kabari aku") {
            // Bisa menunggu sistem, jadi jangan di dalam layar.
            std::thread::spawn(|| {
                _ = notify_rust::Notification::new().summary("Selesai").body("Penyalinan selesai.").show();
            });
        }
    })
}
```

### Ikon tray

[tray-icon](https://docs.rs/tray-icon) 0.29. Di Linux crate ini memakai GTK 3, kecuali
kamu memilih fitur `ksni` seperti di bawah. GNOME baru menampilkan ikon tray kalau
dipasangi ekstensi.

```sh
cargo add tray-icon --no-default-features --features ksni
```

Di contoh ini tombol tutup hanya menyembunyikan jendela, dan tray memunculkannya lagi.
Itu hanya dilakukan kalau ikonnya ada. Kalau tidak, aplikasinya tidak bisa dibuka lagi.
Menyembunyikan dan memunculkan jendela sudah dicoba di Linux dengan X11. Di Wayland
jendela tidak bisa disembunyikan, jadi hanya diperkecil, dan aplikasi tidak bisa
memunculkannya lagi sendiri.

```rust,ignore
use std::sync::{Arc, mpsc};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder};

fn main() -> peechy::Result {
    let (send, clicks) = mpsc::channel();
    let (mut started, mut tray) = (false, None);
    peechy::run("Tray", move |ui| {
        if !started {
            started = true;
            let (send, waker) = (send.clone(), ui.waker());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                _ = send.send(e.id.0);
                waker.wake();
            })));
            let menu = Menu::new();
            _ = menu.append(&MenuItem::with_id("show", "Tampilkan", true, None));
            _ = menu.append(&MenuItem::with_id("quit", "Keluar", true, None));
            // 16 kali 16 piksel dengan satu warna.
            let icon = Icon::from_rgba([210, 63, 99, 255].repeat(256), 16, 16).ok();
            let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Tray");
            tray = icon.and_then(|i| builder.with_icon(i).build().ok());
        }
        while let Ok(id) = clicks.try_recv() {
            match id.as_str() {
                "show" => ui.show(),
                _ => ui.close(),
            }
        }
        if ui.closing() && tray.is_some() {
            ui.keep_open();
            ui.hide();
        }
        ui.text("Tutup jendela ini, lalu lihat ikon di baris tugas.");
    })
}
```

### Installer

Belum ada yang dicoba dengan peechy.

- [cargo-packager](https://docs.rs/cargo-packager) membuat `.exe` dan `.msi` untuk Windows,
  `.app` dan `.dmg` untuk Mac, serta `.deb`, AppImage, dan paket Pacman untuk Linux.
- [cargo-deb](https://docs.rs/cargo-deb) hanya membuat `.deb`.
- Di Windows, tambahkan `#![windows_subsystem = "windows"]` di baris paling atas `main.rs`.
  Kalau tidak, jendela konsol ikut terbuka.
- Windows dan macOS memberi peringatan untuk aplikasi tanpa tanda tangan. Sertifikatnya
  berbayar, dan tidak ada crate yang bisa menggantikannya.
