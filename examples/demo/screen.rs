//! The screen of the demo. All names, files and speeds are made up, and
//! nothing is sent.

use peechy::{Align, Image, Item, MenuItem, Painter, Rect, Style, Theme, TitleBar, Ui, Waker};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const GOLD: u32 = 0xd4b483;

/// What the code on "Terima" says. Never a link that works.
pub const CODE: &str = "Ini hanya contoh dari peechy, bukan link.";

/// A pretended transfer in its own thread. It only counts.
pub struct Sending {
    /// From 0 to 1000.
    sent: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

impl Sending {
    fn start(trip: Duration, window: Waker) -> Self {
        let new = Self::halfway(0);
        let (sent, stop) = (new.sent.clone(), new.stop.clone());
        std::thread::spawn(move || {
            let start = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let part = (start.elapsed().as_secs_f32() / trip.as_secs_f32()).min(1.0);
                sent.store((part * 1000.0) as u32, Ordering::Relaxed);
                window.wake();
                if part >= 1.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        new
    }

    /// Without a thread, for pictures that are always the same.
    pub fn halfway(sent: u32) -> Self {
        Self { sent: Arc::new(sent.into()), stop: Arc::default() }
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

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
    pub sending: Option<Sending>,
    pub sent: f32,
    /// The question before the window closes.
    pub leaving: bool,
    pub status: &'static str,
    pub message: String,
    photos: Vec<Image>,
    code: Vec<bool>,
    logo: Image,
    parcel: Image,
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
            logo: Image::from_png(include_bytes!("logo.png")).expect("logo.png"),
            parcel: Image::from_png(include_bytes!("parcel.png")).expect("parcel.png"),
        }
    }

    pub fn screen(&mut self, ui: &mut Ui) {
        let bar = TitleBar {
            icon: &self.logo,
            name: "srsendd",
            menu: &["Kirim", "Terima", "Riwayat", "Pengaturan"],
            buttons: ["Kecilkan ke taskbar", "Besarkan", "Kembalikan ukuran", "Tutup jendela"],
        };
        ui.title_bar(&bar, &mut self.menu);
        // On every screen, or a transfer would never end on another one.
        if let Some(s) = &self.sending {
            let sent = s.sent.load(Ordering::Relaxed);
            self.sent = sent as f32 / 1000.0;
            if sent >= 1000 {
                self.sending = None;
                self.status = "Terkirim ke Xiaomi 14T Pro.";
            }
        }
        for path in ui.dropped_files() {
            let name = path.file_name().unwrap_or(path.as_os_str());
            self.files.push((name.to_string_lossy().into_owned(), "baru".into()));
        }

        match self.menu {
            0 => ui.scroll("Kirim", |ui| self.send(ui)),
            1 => ui.scroll("Terima", |ui| self.receive(ui)),
            3 => ui.scroll("Pengaturan", |ui| self.settings(ui)),
            _ => ui.scroll("Contoh", |ui| ui.text("Layar ini belum ada di contoh.")),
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
        let text = "Transfer masih berjalan dan akan berhenti.";
        let mut stay = false;
        let escape = ui.dialog("Keluar dari srsendd?", text, |ui| {
            ui.row_of(2, |ui| {
                if ui.danger("Keluar") {
                    ui.close();
                }
                stay = ui.primary("Lanjutkan");
            });
        });
        self.leaving = !(stay || escape);
    }

    fn send(&mut self, ui: &mut Ui) {
        ui.text_area("Teks", &mut self.message, "Tulis atau tempel teks di sini", 120.0);
        ui.space(12.0);
        if ui.enabled(!self.message.is_empty(), |ui| ui.button("Kosongkan")) {
            self.message.clear();
        }
        ui.tooltip("Menghapus semua teks di atas. File di bawah tetap ada.");
        ui.space(18.0);

        ui.heading("File yang akan dikirim");
        ui.space(4.0);
        // By its name, so that a file keeps its photo.
        let photo = |name: &str| self.photos.get(name.bytes().map(usize::from).sum::<usize>() % 4);
        let items: Vec<Item> =
            self.files.iter().map(|(text, detail)| Item { text, detail, image: photo(text) }).collect();
        ui.list("File yang akan dikirim", 184.0, &items, &mut self.chosen);
        let line = |text, enabled| MenuItem { text, enabled };
        let menu = [
            line("Buka", false),
            line("Taruh paling atas", self.chosen.is_some_and(|i| i > 0)),
            line("Hapus dari daftar", self.chosen.is_some()),
        ];
        match (ui.context_menu(&menu), self.chosen) {
            (Some(1), Some(i)) => {
                self.files[..=i].rotate_right(1);
                self.chosen = Some(0);
            }
            (Some(2), Some(i)) => {
                self.files.remove(i);
                self.chosen = None;
            }
            _ => {}
        }
        if let Some((image, file)) =
            self.chosen.and_then(|i| self.files.get(i)).and_then(|f| Some((photo(&f.0)?, f)))
        {
            ui.space(18.0);
            ui.image(image, &format!("Pratinjau {}", file.0), 200.0);
        }
    }

    fn receive(&mut self, ui: &mut Ui) {
        ui.heading("Siap menerima");
        ui.text(&format!("Terlihat sebagai {}. Jendela ini boleh ditutup.", self.name));
        ui.space(18.0);
        ui.code(&self.code, "Kode QR contoh", 248.0);
        ui.space(18.0);
        ui.text("Kode ini hanya contoh, tidak membuka apa pun.");
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Umum");
        if ui.choice("Bahasa", if self.english { "English" } else { "Indonesia" }) {
            self.english = !self.english;
        }
        ui.switch("Notifikasi", "", &mut self.notify);
        // Without notifications there is no sound to choose.
        ui.enabled(self.notify, |ui| ui.switch("Suara", "", &mut self.sound));
        ui.space(18.0);

        ui.heading("File");
        if ui.choice("Lokasi file", "Downloads\\srsendd") {
            self.status = "Memilih folder belum ada di contoh.";
        }
        ui.switch("Simpan riwayat", "", &mut self.history);
        ui.space(18.0);

        ui.heading("Laptop");
        ui.space(4.0);
        ui.text_field("Nama perangkat", &mut self.name, "Nama laptop ini");
        ui.space(18.0);

        ui.heading("File yang akan dikirim");
        ui.space(4.0);
        let items: Vec<Item> =
            self.files.iter().map(|(text, detail)| Item { text, detail, ..Default::default() }).collect();
        ui.list("File yang akan dikirim", 184.0, &items, &mut self.chosen);
        self.transfer(ui);
    }

    fn transfer(&mut self, ui: &mut Ui) {
        let (sent, parcel, now) = (self.sent, &self.parcel, ui.time());
        let t = ui.theme().clone();
        ui.canvas(56.0, |p, r| track(p, r, &t, parcel, sent, now));
        ui.progress_with("Kemajuan kiriman", sent, 48.0, |p, r| barcode(p, r, t.empty, sent));
        ui.space(18.0);
        ui.row(|ui| {
            let again = self.sending.is_none() && self.sent > 0.0;
            let send = ui.key("kirim").primary(if again { "Kirim lagi" } else { "Kirim file" });
            if send && self.sending.is_none() {
                self.sending = Some(Sending::start(self.trip, ui.waker()));
                self.sent = 0.0;
                self.status = "Mengirim ke Xiaomi 14T Pro.";
            }
            if ui.enabled(self.sending.is_some(), |ui| ui.button("Batalkan")) {
                self.sending = None;
                self.sent = 0.0;
                self.status = "Dibatalkan.";
            }
        });
        ui.space(16.0);
        ui.text(self.status);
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
fn barcode(p: &mut Painter, r: Rect, empty: u32, sent: f32) {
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
    p.fill(r, 0x17140f);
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
