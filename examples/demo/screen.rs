//! The screen of the demo. All names, files and speeds are made up, and
//! nothing is sent.

use peechy::{Align, Color, Image, Item, Painter, Rect, Style, Task, Theme, Ui, Window, Words};
use std::time::{Duration, Instant};

const GOLD: Color = Color::hex(0xd4b483);

/// What the code on "Terima" says. Never a link that works.
pub const CODE: &str = "Ini hanya contoh dari peechy, bukan link.";

/// Everything the app knows. The library keeps none of this.
pub struct App {
    pub menu: usize,
    pub english: bool,
    pub notify: bool,
    pub sound: bool,
    pub history: bool,
    pub name: String,
    pub files: Vec<(String, String)>,
    pub chosen: Option<usize>,
    /// How long the pretended transfer takes.
    pub trip: Duration,
    pub sending: Option<Task<()>>,
    pub sent: f32,
    /// The question before the window closes.
    pub leaving: bool,
    pub status: &'static str,
    pub message: String,
    photos: Vec<Image>,
    code: Vec<bool>,
    parcel: Image,
}

pub fn window(theme: Theme) -> Window {
    let mut words = Words::default();
    words.minimize = "Kecilkan ke taskbar".into();
    words.maximize = "Besarkan".into();
    words.restore = "Kembalikan ukuran".into();
    words.close = "Tutup jendela".into();
    let logo = Image::from_png(include_bytes!("logo.png")).expect("logo.png");
    Window::new("srsendd").min_size(480.0, 320.0).theme(theme).icon(logo).words(words)
}

impl App {
    pub fn new() -> Self {
        let file = |name: &str, size: &str| (name.to_owned(), size.to_owned());
        Self {
            menu: 3,
            english: false,
            notify: true,
            sound: true,
            history: true,
            name: "LAPTOP-KERJA".into(),
            files: vec![
                file("ocean-1.mp4", "642,6 MB"),
                file("ocean-2.mp4", "304,7 MB"),
                file("ocean-3.mp4", "26,0 MB"),
                file("ocean-4.mp4", "21,1 MB"),
                file("catatan rapat.pdf", "1,2 MB"),
                file("foto keluarga.jpg", "4,8 MB"),
                file("daftar belanja.txt", "2 KB"),
            ],
            chosen: None,
            trip: Duration::from_secs(8),
            sending: None,
            sent: 0.0,
            leaving: false,
            status: "Belum ada yang dikirim.",
            message: "Alamat kantornya di Jalan Melati 12.\nMasuk dari pintu samping.".into(),
            photos: (0..4).filter_map(photo).collect(),
            code: qrcode::QrCode::new(CODE)
                .map(|c| c.into_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect())
                .unwrap_or_default(),
            parcel: Image::from_png(include_bytes!("parcel.png")).expect("parcel.png"),
        }
    }

    pub fn screen(&mut self, ui: &mut Ui) {
        ui.title_tabs(&["Kirim", "Terima", "Riwayat", "Pengaturan"], &mut self.menu);
        // On every page, or a transfer would never end on another one.
        if let Some(task) = &mut self.sending {
            self.sent = task.progress();
            if task.result().is_some() {
                self.sending = None;
                self.status = "Terkirim ke Xiaomi 14T Pro.";
            }
        }
        for path in ui.dropped_files() {
            let name = path.file_name().unwrap_or(path.as_os_str());
            self.files.push((name.to_string_lossy().into_owned(), "baru".into()));
        }

        match self.menu {
            0 => self.send(ui),
            1 => self.receive(ui),
            3 => self.settings(ui),
            _ => ui.text("Layar ini belum ada di contoh."),
        }
        if ui.files_over() {
            drop_here(ui);
        }
        if ui.closing() && self.sending.is_some() {
            ui.keep_open();
            self.leaving = true;
        }
        // No need to ask any more when the transfer is ready.
        self.leaving &= self.sending.is_some();
        if self.leaving {
            self.ask_to_leave(ui);
        }
    }

    fn ask_to_leave(&mut self, ui: &mut Ui) {
        let mut stay = false;
        let escape = ui.dialog("Keluar dari srsendd?", |ui| {
            ui.text("Transfer masih berjalan dan akan berhenti.");
            ui.space(24.0);
            ui.columns(2, |ui| {
                if ui.danger("Keluar") {
                    ui.close();
                }
                stay = ui.primary("Lanjutkan");
            });
        });
        self.leaving = !(stay || escape);
    }

    fn send(&mut self, ui: &mut Ui) {
        ui.hint("Tulis atau tempel teks di sini").text_area("Teks", &mut self.message);
        if ui.enabled(!self.message.is_empty(), |ui| ui.button("Kosongkan")) {
            self.message.clear();
        }
        ui.tooltip("Menghapus semua teks di atas. File di bawah tetap ada.");

        ui.heading("File yang akan dikirim");
        // By its name, so that a file keeps its photo.
        let photo = |name: &str| &self.photos[name.bytes().map(usize::from).sum::<usize>() % 4];
        ui.height(184.0).list("File yang akan dikirim", self.files.len(), &mut self.chosen, |i| {
            let (name, size) = &self.files[i];
            Item::new(name).detail(size).image(photo(name))
        });
        ui.context_menu(|ui| {
            ui.enabled(false, |ui| ui.button("Buka"));
            if ui.enabled(self.chosen.is_some_and(|i| i > 0), |ui| ui.button("Taruh paling atas"))
                && let Some(i) = self.chosen
            {
                self.files[..=i].rotate_right(1);
                self.chosen = Some(0);
            }
            if ui.enabled(self.chosen.is_some(), |ui| ui.button("Hapus dari daftar"))
                && let Some(i) = self.chosen.take()
            {
                self.files.remove(i);
            }
        });
        if let Some((name, _)) = self.chosen.and_then(|i| self.files.get(i)) {
            ui.space(18.0);
            ui.height(200.0).image(&format!("Pratinjau {name}"), photo(name));
        }
    }

    fn receive(&mut self, ui: &mut Ui) {
        ui.heading("Siap menerima");
        ui.text(&format!("Terlihat sebagai {}. Jendela ini boleh ditutup.", self.name));
        ui.canvas("Kode QR contoh", 248.0, |p, r| code(p, r, &self.code));
        ui.text("Kode ini hanya contoh, tidak membuka apa pun.");
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Umum");
        if ui.open_row("Bahasa", if self.english { "English" } else { "Indonesia" }) {
            self.english = !self.english;
        }
        ui.switch("Notifikasi", &mut self.notify);
        // Without notifications there is no sound to choose.
        ui.enabled(self.notify, |ui| ui.switch("Suara", &mut self.sound));

        ui.heading("File");
        if ui.open_row("Lokasi file", "Downloads\\srsendd") {
            self.status = "Memilih folder belum ada di contoh.";
        }
        ui.switch("Simpan riwayat", &mut self.history);

        ui.heading("Laptop");
        ui.hint("Nama laptop ini").text_field("Nama perangkat", &mut self.name);

        ui.heading("File yang akan dikirim");
        ui.height(184.0).list("File yang akan dikirim", self.files.len(), &mut self.chosen, |i| {
            Item::new(&self.files[i].0).detail(&self.files[i].1)
        });
        self.transfer(ui);
    }

    fn transfer(&mut self, ui: &mut Ui) {
        let (sent, parcel, now) = (self.sent, &self.parcel, ui.time());
        let t = ui.theme().clone();
        ui.space(0.0);
        ui.progress_with("Kemajuan kiriman", sent, 104.0, |p, r| {
            track(p, Rect { h: 56.0, ..r }, &t, parcel, sent, now);
            barcode(p, Rect::new(r.x, r.y + 56.0, r.w, 48.0), t.empty, sent);
        });
        ui.space(18.0);
        ui.row(|ui| {
            let again = self.sending.is_none() && self.sent > 0.0;
            let send = ui.key("kirim").primary(if again { "Kirim lagi" } else { "Kirim file" });
            if send && self.sending.is_none() {
                self.send_in(ui, self.trip);
            }
            if ui.enabled(self.sending.is_some(), |ui| ui.button("Batalkan")) {
                self.sending = None;
                self.sent = 0.0;
                self.status = "Dibatalkan.";
            }
        });
        ui.status(self.status);
    }

    /// A pretended transfer in its own thread. It only counts.
    fn send_in(&mut self, ui: &Ui, trip: Duration) {
        self.sent = 0.0;
        self.status = "Mengirim ke Xiaomi 14T Pro.";
        self.sending = Some(ui.task(move |t| {
            let start = Instant::now();
            while !t.stopped() && start.elapsed() < trip {
                t.set_progress(start.elapsed().as_secs_f32() / trip.as_secs_f32());
                std::thread::sleep(Duration::from_millis(33));
            }
            t.set_progress(1.0);
        }));
    }
}

/// A QR code: the rows of a square one after another, true for dark. Black on
/// white with a border of four squares in every theme, and every square is the
/// same number of whole pixels, or a camera may not read it.
fn code(p: &mut Painter, r: Rect, cells: &[bool]) {
    let side = cells.len().isqrt();
    let s = p.scale();
    let one = (r.h * s / (side + 8) as f32).floor().max(1.0) / s;
    let (x, y) = ((r.x * s).round() / s, (r.y * s).round() / s);
    let all = one * (side + 8) as f32;
    p.fill(Rect::new(x, y, all, all), Color::hex(0xffffff));
    for i in (0..cells.len()).filter(|i| cells[*i]) {
        let (column, row) = ((i % side + 4) as f32, (i / side + 4) as f32);
        p.fill(Rect::new(x + column * one, y + row * one, one, one), Color::hex(0x000000));
    }
}

/// A made-up photo: a sun above the sea, a little different for every `n`.
fn photo(n: u32) -> Option<Image> {
    let (w, h) = (640u32, 400u32);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 - 140.0 - 110.0 * n as f32, y as f32 - 130.0);
            let deep = y as f32 / h as f32;
            let wave = ((x as f32 / 23.0 + n as f32).sin() * 6.0 + y as f32 / 9.0).sin();
            let c = match () {
                () if y > 230 => [20.0 + 20.0 * wave, 90.0 + 25.0 * wave, 150.0 - 60.0 * deep],
                () if dx.hypot(dy) < 60.0 => [255.0, 225.0, 150.0],
                () => [120.0 + 160.0 * deep, 110.0 + 90.0 * deep, 190.0 - 30.0 * n as f32],
            };
            data.extend(c.map(|v| v as u8));
            data.push(255);
        }
    }
    Image::from_rgba(w, h, &data)
}

/// The parcel on its way, with the part behind it in gold.
fn track(p: &mut Painter, r: Rect, t: &Theme, parcel: &Image, sent: f32, now: Duration) {
    let percent = format!("{}%", (sent * 100.0) as u32);
    let style = Style::new(14.0, t.text).weight(800.0).align(Align::Right);
    p.text(&percent, Rect::new(r.right() - 44.0, r.y + 24.0, 44.0, 16.0), style);
    let r = Rect { w: r.w - 60.0, ..r };
    let mut x = 0.0;
    while x + 4.0 <= r.w {
        let color = if x < r.w * sent { GOLD } else { t.empty };
        p.fill(Rect::new(r.x + x, r.y + 32.0, 4.0, 4.0), color);
        x += 12.0;
    }
    let moving = sent > 0.0 && sent < 1.0;
    let hop = if moving && now.as_millis() / 400 % 2 == 1 { 3.0 } else { 0.0 };
    let place = Rect::new(r.x + (r.w - 34.0) * sent, r.y + 14.0 - hop, 34.0, 24.0);
    p.fill(Rect::new(place.x - 3.0, r.y + 30.0, 40.0, 8.0), t.back);
    p.image(parcel, place);
}

/// Only a picture, there is no data in it. The gold part has been sent.
fn barcode(p: &mut Painter, r: Rect, empty: Color, sent: f32) {
    let one = r.w / 300.0;
    let (mut x, mut n) = (0u32, 11u32);
    while x < 298 {
        n = (n * 1103 + 12345) % 65536;
        let w = [2, 2, 4, 2, 6][n as usize % 5].min(300 - x);
        let bar = Rect::new(r.x + x as f32 * one, r.y, w as f32 * one, r.h);
        p.fill(bar, empty);
        let gold = (r.x + r.w * sent - bar.x).clamp(0.0, bar.w);
        p.fill(Rect { w: gold, ..bar }, GOLD);
        x += w + [2, 2, 4][(n >> 4) as usize % 3];
    }
}

fn drop_here(ui: &mut Ui) {
    let top = ui.theme().title_height;
    let w = ui.window();
    let r = Rect::new(0.0, top, w.w, w.h - top);
    let p = ui.painter();
    p.fill(r, Color::hex(0x17140f));
    let mut at = 0.0;
    while at < r.w.max(r.h) {
        for side in [
            Rect::new(at, r.y, 9.0, 3.0),
            Rect::new(at, r.bottom() - 3.0, 9.0, 3.0),
            Rect::new(0.0, r.y + at, 3.0, 9.0),
            Rect::new(r.w - 3.0, r.y + at, 3.0, 9.0),
        ] {
            p.fill(side, GOLD);
        }
        at += 15.0;
    }
    p.text("Lepaskan file di sini", r, Style::new(24.0, GOLD).weight(800.0).align(Align::Center));
}
