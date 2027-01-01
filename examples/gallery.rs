//! Every widget in a small app: the journal of an orchard. All of it is made up.

use peechy::{Image, Item, Task, Theme, Ui, Window};
use std::time::Duration;

fn main() -> peechy::Result {
    let mut app = Orchard::new();
    Window::new("Orchard").size(920.0, 640.0).run(move |ui| app.screen(ui))
}

const PAGES: [&str; 5] = ["Today", "Baskets", "Journal", "Settings", "Buttons"];
const LOOKS: [&str; 4] = ["System", "Light", "Dark", "Pixel"];
const UNITS: [&str; 2] = ["Kilograms", "Pounds"];

struct Basket {
    name: String,
    weight: f32,
    photo: usize,
}

struct Orchard {
    page: Option<usize>,
    look: usize,
    picked: f32,
    baskets: Vec<Basket>,
    chosen: Option<usize>,
    removing: bool,
    renaming: Option<String>,
    journal: String,
    name: String,
    email: String,
    units: usize,
    frost: bool,
    rain: bool,
    sound: bool,
    backup: Option<Task<()>>,
    status: String,
    photos: Vec<Image>,
}

impl Orchard {
    fn new() -> Self {
        let basket =
            |(i, (name, weight)): (usize, (&str, f32))| Basket { name: name.into(), weight, photo: i % 4 };
        let baskets = [
            ("Red Haven, row 4", 12.4),
            ("Red Haven, row 5", 11.8),
            ("Suncrest, by the wall", 9.6),
            ("White Lady, row 1", 14.2),
            ("Suncrest, row 7", 10.1),
            ("Elberta, old trees", 8.3),
            ("Red Haven, row 6", 12.9),
            ("White Lady, row 2", 13.5),
        ];
        Self {
            page: Some(0),
            look: 0,
            picked: 0.68,
            baskets: baskets.into_iter().enumerate().map(basket).collect(),
            chosen: Some(1),
            removing: false,
            renaming: None,
            journal: "Picked the lower rows before noon. The fruit by the wall is a week ahead, \
                      it gets the sun twice.\n\nThe ladder needs a new step."
                .into(),
            name: "Hill Orchard".into(),
            email: String::new(),
            units: 0,
            frost: true,
            rain: false,
            sound: true,
            backup: None,
            status: String::new(),
            photos: (0..4).filter_map(peach).collect(),
        }
    }

    fn screen(&mut self, ui: &mut Ui) {
        ui.set_theme(match self.look {
            1 => Some(Theme::light()),
            2 => Some(Theme::dark()),
            3 => Some(Theme::pixel()),
            _ => None,
        });
        ui.side(210.0, |ui| {
            if ui.list("Pages", PAGES.len(), &mut self.page, |i| Item::new(PAGES[i])) {
                self.status.clear();
            }
            if ui.open_row("Look", LOOKS[self.look]) {
                self.look = (self.look + 1) % LOOKS.len();
            }
        });
        match self.page {
            Some(1) => self.baskets(ui),
            Some(2) => self.journal(ui),
            Some(3) => self.settings(ui),
            Some(4) => self.buttons(ui),
            _ => self.today(ui),
        }
    }

    fn today(&mut self, ui: &mut Ui) {
        ui.title("Today");
        ui.text("Dry until the evening. The Red Haven rows are ripe, and Suncrest can wait two more days.");
        ui.progress("Picked today", self.picked);
        ui.row(|ui| {
            if ui.primary("Add a basket") {
                self.picked = (self.picked + 0.08).min(1.0);
                self.status = "One more basket in the shed.".into();
            }
            if ui.button("Start again") {
                self.picked = 0.0;
                self.status = "A new day.".into();
            }
        });
        ui.status(&self.status);

        ui.heading("Last baskets");
        ui.height(36.0 * 4.0).list("Last baskets", self.baskets.len(), &mut self.chosen, |i| {
            let b = &self.baskets[i];
            Item::new(&b.name).detail(weight(b.weight, self.units)).image(&self.photos[b.photo])
        });
    }

    fn baskets(&mut self, ui: &mut Ui) {
        ui.title("Baskets");
        ui.list("Baskets", self.baskets.len(), &mut self.chosen, |i| {
            let b = &self.baskets[i];
            Item::new(&b.name).detail(weight(b.weight, self.units)).image(&self.photos[b.photo])
        });
        let some = self.chosen.is_some();
        ui.context_menu(|ui| {
            if ui.enabled(some, |ui| ui.button("Rename")) {
                self.renaming = self.chosen.map(|i| self.baskets[i].name.clone());
            }
            if ui.button("Copy the name")
                && let Some(i) = self.chosen
            {
                ui.copy(&self.baskets[i].name);
            }
            ui.enabled(false, |ui| ui.button("Move to the shed"));
            self.removing |= ui.enabled(some, |ui| ui.button("Remove"));
        });
        ui.row(|ui| {
            if ui.enabled(some, |ui| ui.button("Rename")) {
                self.renaming = self.chosen.map(|i| self.baskets[i].name.clone());
            }
            self.removing |= ui.enabled(some, |ui| ui.danger("Remove"));
        });

        let Some(i) = self.chosen else { return };
        if self.removing
            && let Some(yes) =
                ui.ask("Remove this basket?", "It also leaves the total of today.", "Remove", "Keep it")
        {
            self.removing = false;
            if yes {
                self.baskets.remove(i);
                self.chosen = None;
            }
        }
        if let Some(name) = &mut self.renaming {
            let mut done = false;
            let mut save = false;
            let escape = ui.dialog("Rename the basket", |ui| {
                ui.text_field("Name", name);
                ui.space(20.0);
                ui.columns(2, |ui| {
                    done = ui.button("Cancel");
                    save = ui.enabled(!name.is_empty(), |ui| ui.primary("Save"));
                });
            });
            if save {
                self.baskets[i].name.clone_from(name);
            }
            if done || save || escape {
                self.renaming = None;
            }
        }
    }

    fn journal(&mut self, ui: &mut Ui) {
        ui.title("Journal");
        ui.height(170.0).text_area("Notes of today", &mut self.journal);
        ui.row(|ui| {
            if ui.primary("Save") {
                self.status = "Saved.".into();
            }
            if ui.enabled(!self.journal.is_empty(), |ui| ui.button("Clear")) {
                self.journal.clear();
            }
            ui.tooltip("Removes the notes of today. Older days stay.");
        });
        ui.heading("Picture of the day");
        ui.height(180.0).image("Peaches on a table", &self.photos[0]);
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.title("Settings");
        ui.heading("Warnings");
        ui.note("The evening before a cold night").switch("Frost", &mut self.frost);
        ui.note("When more than 10 mm is on its way").switch("Heavy rain", &mut self.rain);
        // Without a warning there is nothing to hear.
        ui.enabled(self.frost || self.rain, |ui| ui.switch("Play a sound", &mut self.sound));

        ui.heading("Orchard");
        if ui.open_row("Weight", UNITS[self.units]) {
            self.units = (self.units + 1) % UNITS.len();
        }
        if ui.open_row("Saved in", "Documents/Orchard") {
            self.status = "Choosing a folder is not in this example.".into();
        }

        ui.columns(2, |ui| {
            ui.text_field("Name", &mut self.name);
            ui.hint("name@example.com").text_field("Email for reports", &mut self.email);
        });

        ui.heading("Backup");
        if let Some(task) = &mut self.backup {
            ui.progress("Copying the journal", task.progress());
            if task.result().is_some() {
                self.backup = None;
                self.status = "The copy is ready.".into();
            } else if ui.button("Stop") {
                self.backup = None;
                self.status = "Stopped.".into();
            }
        } else if ui.button("Make a copy") {
            self.backup = Some(ui.task(|t| {
                for i in 1..=100 {
                    if t.stopped() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(30));
                    t.set_progress(i as f32 / 100.0);
                }
            }));
        }
        ui.status(&self.status);
    }

    fn buttons(&mut self, ui: &mut Ui) {
        ui.title("Buttons");
        ui.text("What can be used, and the same when it cannot.");
        for (name, on) in [("Ready", true), ("Not now", false)] {
            ui.heading(name);
            ui.enabled(on, |ui| {
                ui.scope(name, |ui| {
                    ui.row(|ui| {
                        ui.primary("Pick");
                        ui.button("Weigh");
                        ui.danger("Throw away");
                    });
                    ui.switch("Gate open", &mut self.frost);
                    ui.open_row("Shed", "North");
                    ui.columns(2, |ui| {
                        ui.text_field("Label", &mut self.name);
                        ui.hint("Optional").text_field("Remark", &mut self.email);
                    });
                });
            });
        }
    }
}

fn weight(kg: f32, units: usize) -> String {
    if units == 0 { format!("{kg:.1} kg") } else { format!("{:.1} lb", kg * 2.2046) }
}

/// A made-up photo: peaches on a table, a little different for every `n`.
fn peach(n: u32) -> Option<Image> {
    let (w, h) = (640u32, 400u32);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let fruit = [
        [(250.0, 235.0, 105.0), (420.0, 255.0, 88.0), (0.0, 0.0, 0.0)],
        [(320.0, 225.0, 125.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)],
        [(210.0, 250.0, 85.0), (335.0, 215.0, 100.0), (450.0, 260.0, 80.0)],
        [(300.0, 245.0, 110.0), (445.0, 270.0, 72.0), (0.0, 0.0, 0.0)],
    ][n as usize % 4];
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (x, y) = (x as f32, y as f32);
            let wall = mix([236.0, 226.0, 218.0], [214.0, 200.0, 192.0], y / 290.0);
            let mut c = if y < 290.0 {
                wall
            } else {
                mix([178.0, 140.0, 116.0], [150.0, 112.0, 92.0], (y - 290.0) / 110.0)
            };
            for (fx, fy, r) in fruit.into_iter().filter(|f| f.2 > 0.0) {
                // Its shadow on the table, and then the fruit.
                let s = ((x - fx - 14.0) / (r * 1.15)).hypot((y - fy - r * 0.9) / (r * 0.22));
                c = mix(c, [92.0, 62.0, 54.0], (1.0 - s).clamp(0.0, 0.6));
                let (dx, dy) = ((x - fx) / r, (y - fy) / (r * 0.94));
                let d = dx.hypot(dy);
                let light = (1.0 - (dx + 0.35).hypot(dy + 0.45) * 0.62).clamp(0.0, 1.0);
                let red = (dx * 0.9 + dy * 0.35 + 0.45 + (dx * 7.0 + dy * 3.0).sin() * 0.05).clamp(0.0, 1.0);
                let skin = mix(
                    mix([255.0, 196.0, 128.0], [214.0, 66.0, 84.0], red),
                    [255.0, 236.0, 214.0],
                    light * 0.35,
                );
                let skin = mix(skin, [120.0, 34.0, 50.0], ((d - 0.55) * 0.9).clamp(0.0, 0.5));
                let line = (dx - 0.18 + dy * dy * 0.22).abs();
                let skin = mix(skin, [150.0, 40.0, 54.0], (0.28 - line * 7.0).clamp(0.0, 0.28));
                c = mix(c, skin, (1.0 - d) * r + 0.5);
            }
            data.extend(c.map(|v| v as u8));
            data.push(255);
        }
    }
    Image::from_rgba(w, h, &data)
}
