//! A form that can only be saved when it has a name.

const LANGUAGES: [&str; 2] = ["English", "Indonesia"];

#[derive(Default)]
struct Settings {
    name: String,
    language: usize,
    sound: bool,
}

fn main() -> peechy::Result {
    let mut s = Settings::default();
    let mut status = "";
    peechy::run("Settings", move |ui| {
        ui.heading("General");
        ui.text_field("Device name", &mut s.name);
        ui.dropdown_row("Language", &mut s.language, &LANGUAGES);
        ui.note("When a file arrives").switch("Sound", &mut s.sound);
        ui.row(|ui| {
            if ui.enabled(!s.name.is_empty(), |ui| ui.primary("Save")) {
                status = "Saved.";
            }
            if ui.button("Reset") {
                s = Settings::default();
            }
        });
        ui.status(status);
    })
}
