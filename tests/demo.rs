//! The demo screen, without a window.

#[path = "../examples/demo/screen.rs"]
mod screen;

use peechy::Theme;
use peechy::test::{Key, Mods, Test};
use screen::App;
use std::time::Duration;

fn demo(h: f32, scale: f32) -> Test<App> {
    let window = screen::window(Theme::pixel()).size(760.0, h);
    Test::window(window, scale, App::new(), |app, ui| app.screen(ui))
}

#[test]
fn a_thread_sends_and_wakes_the_window() {
    let mut t = demo(560.0, 1.0);
    t.state.trip = Duration::from_millis(400);
    assert!(!t.enabled("Batalkan"));
    t.click("Kirim file");
    assert!(t.enabled("Batalkan"));
    t.wait_for(|a| a.sent > 0.2);
    // The window itself has no clock running.
    assert_eq!(t.next_draw(), None);
    t.wait_for(|a| a.sending.is_none());
    assert_eq!(t.value("Kemajuan kiriman"), "100%");
    assert!(t.has("Terkirim ke Xiaomi 14T Pro."));
    // Another text, and still the same button with the focus.
    assert_eq!(t.focus(), "Kirim lagi");

    t.state.trip = Duration::from_secs(60);
    t.click("Kirim lagi");
    t.click("Batalkan");
    assert_eq!(t.value("Kemajuan kiriman"), "0%");
    assert!(t.has("Dibatalkan.") && !t.enabled("Batalkan"));
}

#[test]
fn closing_asks_only_while_sending() {
    let mut t = demo(560.0, 1.0);
    t.state.trip = Duration::from_secs(60);
    t.click("Kirim file");
    t.close();
    assert!(!t.closed() && t.state.leaving);
    // Enter stays, because the main button has the focus.
    assert_eq!(t.focus(), "Lanjutkan");
    t.key(Key::Enter, Mods::NONE);
    assert!(!t.closed() && !t.state.leaving && t.state.sending.is_some());
    // The question goes away when the transfer is ready.
    t.click("Tutup jendela");
    assert!(t.has("Keluar dari srsendd?"));
    t.state.sending = None;
    t.draw();
    assert!(!t.has("Keluar dari srsendd?"));

    t.click("Kirim lagi");
    t.click("Tutup jendela");
    t.click("Keluar");
    assert!(t.closed());

    let mut t = demo(560.0, 1.0);
    t.close();
    assert!(t.closed());
}

#[test]
fn dropped_files_show_their_names() {
    let mut t = demo(1200.0, 1.0);
    t.hold_files(true);
    t.drop_file("/tmp/liburan.zip");
    t.drop_file("/tmp/日本.txt");
    let names: Vec<_> = t.state.files.iter().rev().take(2).map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["日本.txt", "liburan.zip"]);
}

#[test]
fn the_other_pages_work() {
    let mut t = demo(900.0, 1.0);
    t.click("Kirim");
    assert!(t.is_on("Kirim"));
    t.click("Kosongkan");
    assert_eq!(t.state.message, "");
    assert!(!t.enabled("Kosongkan"));
    // The second file to the top with the menu.
    t.right_click("ocean-2.mp4");
    assert!(!t.enabled("Buka"));
    t.click("Taruh paling atas");
    assert_eq!((t.state.files[0].0.as_str(), t.state.files[1].0.as_str()), ("ocean-2.mp4", "ocean-1.mp4"));
    assert!(t.is_on("ocean-2.mp4") && t.has("Pratinjau ocean-2.mp4"));
    t.right_click("ocean-1.mp4");
    t.click("Hapus dari daftar");
    assert!(!t.has("ocean-1.mp4") && t.state.chosen.is_none());
    t.click("Riwayat");
    assert!(t.has("Layar ini belum ada di contoh."));
    // Never a real link.
    assert!(!screen::CODE.contains("://") && !screen::CODE.contains("srsendd"));
}

#[test]
fn the_code_has_sharp_squares_and_starts_where_the_text_does() {
    let cells = qrcode::QrCode::new(screen::CODE).unwrap();
    let side = cells.width();
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
        let mut t = demo(560.0, scale);
        t.click("Terima");
        t.move_to(-1.0, -1.0);
        let r = t.place("Kode QR contoh");
        let (w, _, data) = t.pixels();
        let pixel = |x: usize, y: usize| data[(y * w as usize + x) * 4];
        let (x0, y0) = ((r.x * scale).round() as usize, (r.y * scale).round() as usize);
        let one = (248.0 * scale) as usize / (side + 8);
        let all = one * (side + 8);
        assert!(all as f32 <= r.h * scale && pixel(x0 - 1, y0) < 50 && pixel(x0 + all, y0) < 50);
        assert!(pixel(x0, y0 - 1) < 50 && pixel(x0, y0 + all) < 50);
        for (x, y) in (0..all * all).map(|i| (i % all, i / all)) {
            let (cx, cy) = ((x / one).wrapping_sub(4), (y / one).wrapping_sub(4));
            let dark = cx < side && cy < side && cells[(cx, cy)] == qrcode::Color::Dark;
            assert_eq!(pixel(x0 + x, y0 + y), if dark { 0 } else { 255 }, "{x} {y} at {scale}");
        }
    }
}
