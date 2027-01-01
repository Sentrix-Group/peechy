//! Every widget in a small app: the journal of an orchard. All of it is made up.

use peechy::{Icon, Image, Item, Task, Theme, Ui, Window};
use std::time::Duration;

fn main() -> peechy::Result {
    let mut app = Orchard::new();
    // `gallery dark messages` opens it dark, with that page.
    let look = std::env::args().nth(1).unwrap_or_default();
    app.look = LOOKS.iter().position(|l| l.eq_ignore_ascii_case(&look)).unwrap_or(0);
    if let Some(page) = std::env::args().nth(2) {
        app.page = PAGES.iter().position(|p| p.0.eq_ignore_ascii_case(&page));
    }
    let mut window = Window::new("Orchard").size(920.0, 640.0);
    if let Some(icon) = sign() {
        window = window.icon(icon);
    }
    window.run(move |ui| app.screen(ui))
}

const PAGES: [(&str, Icon); 8] = [
    ("Today", Icon::CALENDAR),
    ("Baskets", Icon::FOLDER),
    ("Delivery", Icon::SEND),
    ("Journal", Icon::EDIT),
    ("Messages", Icon::USER),
    ("Settings", Icon::SETTINGS),
    ("Buttons", Icon::STAR),
    ("Fields", Icon::CHECK),
];
const LOOKS: [&str; 4] = ["System", "Light", "Dark", "Pixel"];
const UNITS: [&str; 2] = ["Kilograms", "Pounds"];
const BOXES: [&str; 3] = ["Wooden boxes", "Cardboard", "Their own crates"];
const MARKETS: [&str; 14] = [
    "Abbey Square",
    "Bridge Street",
    "Castle Hill",
    "Corn Exchange",
    "Fountain Yard",
    "Harbour Hall",
    "Long Meadow",
    "Market Cross",
    "Mill Lane",
    "New Town",
    "Old Station",
    "Saint Anne",
    "South Gate",
    "Water Lane",
];

/// Who, and what they wrote.
type Letter = (&'static str, &'static str);

const LETTERS: [Letter; 3] = [
    (
        "Nadia, Harbour Hall",
        "Good morning! \u{1f351}\u{1f44d}\u{1f3fd} All twelve baskets were gone by ten. \
         The way to our new stand is on https://example.com/harbour-hall, \
         and for a call there is mailto:nadia@example.com.",
    ),
    ("Karim", "سلام، الخوخ لذيذ جدا \u{1f60b} شكرا لكم!"),
    ("Yael and Hanako", "שלום, נבוא ביום שישי עם 6 ארגזים. 桃の箱を六つお願いします。\u{2764}\u{fe0f}"),
];

/// Messages from the markets.
struct Post {
    folder: usize,
    letters: Vec<Letter>,
    removed: Option<Letter>,
    bell: u32,
    more: bool,
    night: bool,
    fetching: Option<Task<()>>,
}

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
    search: String,
    by_weight: bool,
    order: Order,
    post: Post,
}

/// A delivery to a market.
struct Order {
    market: usize,
    boxes: usize,
    count: u32,
    price: f64,
    password: String,
    cover: bool,
    call: bool,
    asking: bool,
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
            search: String::new(),
            by_weight: false,
            post: Post {
                folder: 0,
                letters: LETTERS.to_vec(),
                removed: None,
                bell: 70,
                more: false,
                night: true,
                fetching: None,
            },
            order: Order {
                market: 5,
                boxes: 0,
                count: 12,
                price: 3.4,
                password: "six ladders".into(),
                cover: true,
                call: false,
                asking: false,
            },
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
            if ui.list("Pages", PAGES.len(), &mut self.page, |i| Item::new(PAGES[i].0).icon(PAGES[i].1)) {
                self.status.clear();
            }
            ui.dropdown_row("Look", &mut self.look, &LOOKS);
        });
        match self.page {
            Some(1) => self.baskets(ui),
            Some(2) => self.delivery(ui),
            Some(3) => self.journal(ui),
            Some(4) => self.messages(ui),
            Some(5) => self.settings(ui),
            Some(6) => self.buttons(ui),
            Some(7) => self.fields(ui),
            _ => self.today(ui),
        }
    }

    fn today(&mut self, ui: &mut Ui) {
        ui.title("Today");
        ui.text("Dry until the evening. The Red Haven rows are ripe, and Suncrest can wait two more days.");
        ui.progress("Picked today", self.picked);
        ui.row(|ui| {
            if ui.icon(Icon::PLUS).primary("Add a basket") {
                self.picked = (self.picked + 0.08).min(1.0);
                self.status = "One more basket in the shed.".into();
            }
            if ui.icon(Icon::UNDO).button("Start again") {
                self.picked = 0.0;
                self.status = "A new day.".into();
            }
            ui.status(&self.status);
        });

        ui.heading("Last baskets");
        ui.height(36.0 * 4.0).list("Last baskets", self.baskets.len(), &mut self.chosen, |i| {
            let b = &self.baskets[i];
            Item::new(&b.name).detail(weight(b.weight, self.units)).image(&self.photos[b.photo])
        });
    }

    fn baskets(&mut self, ui: &mut Ui) {
        ui.title("Baskets");
        ui.row(|ui| {
            ui.shortcut("Ctrl+F").search("Search baskets", &mut self.search);
            if ui.icon_only(Icon::PLUS).shortcut("Ctrl+N").button("New basket") {
                self.baskets.push(Basket { name: "Without a name".into(), weight: 10.0, photo: 1 });
            }
            ui.icon_only(Icon::MORE).menu_button("More", |ui| {
                if ui.icon(Icon::COPY).shortcut("Ctrl+Shift+C").button("Copy all names") {
                    let names: Vec<_> = self.baskets.iter().map(|b| b.name.as_str()).collect();
                    ui.copy(&names.join("\n"));
                }
                ui.checkbox("Heavy ones first", &mut self.by_weight);
                ui.separator();
                ui.menu_button("Weight in", |ui| {
                    for (i, unit) in UNITS.iter().enumerate() {
                        if ui.checkbox(unit, &mut (self.units == i)) {
                            self.units = i;
                        }
                    }
                });
                ui.enabled(false, |ui| ui.icon(Icon::UPLOAD).button("Send to the shed"));
            });
        });
        let word = self.search.to_lowercase();
        let fits = |i: &usize| self.baskets[*i].name.to_lowercase().contains(&word);
        let mut found: Vec<usize> = (0..self.baskets.len()).filter(fits).collect();
        if self.by_weight {
            found.sort_by(|a, b| self.baskets[*b].weight.total_cmp(&self.baskets[*a].weight));
        }
        let mut row = found.iter().position(|i| Some(*i) == self.chosen);
        ui.list("Baskets", found.len(), &mut row, |i| {
            let b = &self.baskets[found[i]];
            Item::new(&b.name).detail(weight(b.weight, self.units)).image(&self.photos[b.photo])
        });
        self.chosen = row.map(|i| found[i]);
        let some = self.chosen.is_some();
        ui.context_menu(|ui| {
            if ui.enabled(some, |ui| ui.icon(Icon::EDIT).shortcut("F2").button("Rename")) {
                self.renaming = self.chosen.map(|i| self.baskets[i].name.clone());
            }
            if ui.icon(Icon::COPY).shortcut("Ctrl+C").button("Copy the name")
                && let Some(i) = self.chosen
            {
                ui.copy(&self.baskets[i].name);
            }
            ui.enabled(false, |ui| ui.button("Move to the shed"));
            ui.separator();
            self.removing |= ui.enabled(some, |ui| ui.icon(Icon::TRASH).shortcut("Delete").button("Remove"));
        });
        ui.row(|ui| {
            if ui.enabled(some, |ui| ui.button("Rename")) {
                self.renaming = self.chosen.map(|i| self.baskets[i].name.clone());
            }
            self.removing |= ui.enabled(some, |ui| ui.icon(Icon::TRASH).danger("Remove"));
        });

        let Some(i) = self.chosen else { return };
        if self.removing
            && let Some(yes) = ui.ask_danger(
                "Remove this basket?",
                "It also leaves the total of today.",
                "Remove",
                "Keep it",
            )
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

    fn delivery(&mut self, ui: &mut Ui) {
        let o = &mut self.order;
        ui.title("Delivery");
        ui.text(
            "The van leaves at six in the morning. What is ordered before nine in the evening comes along.",
        );
        ui.columns(2, |ui| {
            ui.dropdown("Market", &mut o.market, &MARKETS);
            ui.password("Password of the market", &mut o.password);
            ui.number("Number of baskets", &mut o.count, 1..=40);
            ui.step(0.05).number("Price for a kilogram", &mut o.price, 0.5..=9.0);
        });
        ui.columns(2, |ui| {
            ui.radio("Packed in", &mut o.boxes, &BOXES);
            ui.scope("extra", |ui| {
                ui.note("When it rains or gets hot").checkbox("Cover the fruit", &mut o.cover);
                ui.checkbox("Call before arrival", &mut o.call);
            });
        });
        ui.row(|ui| {
            if ui.icon(Icon::SEND).shortcut("Ctrl+Enter").primary("Order the van") {
                self.status = format!("{} baskets go to {}.", o.count, MARKETS[o.market]);
            }
            ui.menu_button("Other days", |ui| {
                for day in ["Tomorrow", "Every Friday"] {
                    if ui.icon(Icon::CALENDAR).button(day) {
                        self.status = format!("{day}, at six.");
                    }
                }
                ui.separator();
                o.asking |= ui.icon(Icon::TRASH).button("Cancel all deliveries");
            });
        });
        if o.asking
            && let Some(yes) = ui.ask_danger(
                "Cancel all deliveries?",
                "The markets get a message.",
                "Cancel them",
                "Go back",
            )
        {
            o.asking = false;
            self.status = if yes { "All are cancelled." } else { "" }.into();
        }
        ui.status(&self.status);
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

    fn messages(&mut self, ui: &mut Ui) {
        let p = &mut self.post;
        ui.title("Messages");
        ui.tabs("Messages", &mut p.folder, &["New", "From the markets", "Kept"]);
        if p.folder > 0 || p.letters.is_empty() {
            ui.text("Nothing here.");
        } else {
            let address = ui.selectable(|ui| {
                let mut pressed = None;
                for (who, words) in &p.letters {
                    ui.heading(who);
                    pressed = ui.text_with_links(words).or(pressed);
                }
                pressed
            });
            if let Some(address) = address {
                // An app opens it here, for example with the crate `open`.
                ui.toast(&format!("This would open {address}"));
            }
        }
        ui.row(|ui| {
            if ui.enabled(!p.letters.is_empty(), |ui| ui.icon(Icon::TRASH).button("Remove the last")) {
                p.removed = p.letters.pop();
                ui.toast_with("The message is removed.", "Undo");
            }
            if let Some(task) = &mut p.fetching {
                ui.spinner("Looking for new ones");
                if task.result().is_some() {
                    p.fetching = None;
                    ui.toast("No new messages.");
                }
            } else if ui.icon(Icon::REFRESH).button("Look for new ones") {
                p.fetching = Some(ui.task(|_| std::thread::sleep(Duration::from_secs(3))));
            }
        });
        if ui.toast_pressed("Undo") {
            p.letters.extend(p.removed.take());
        }
        ui.slider("How loud the bell is", &mut p.bell, 0..=100);
        ui.fold("More about the bell", &mut p.more, |ui| {
            ui.note("From nine in the evening until six").switch("Quiet at night", &mut p.night);
        });
        ui.link("How markets can write to you", "https://example.com/help");
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.title("Settings");
        ui.heading("Warnings");
        ui.note("The evening before a cold night").switch("Frost", &mut self.frost);
        ui.note("When more than 10 mm is on its way").switch("Heavy rain", &mut self.rain);
        // Without a warning there is nothing to hear.
        ui.enabled(self.frost || self.rain, |ui| ui.switch("Play a sound", &mut self.sound));

        ui.heading("Orchard");
        ui.dropdown_row("Weight", &mut self.units, &UNITS);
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
                    ui.row(|ui| {
                        ui.icon(Icon::DOWNLOAD).primary("Fetch");
                        ui.icon(Icon::CALENDAR).button("Plan");
                        ui.menu_button("Sort", |ui| _ = ui.button("By name"));
                        ui.icon_only(Icon::EDIT).button("Edit");
                        ui.icon_only(Icon::STAR).button("Keep");
                        ui.icon_only(Icon::TRASH).danger("Remove");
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

    fn fields(&mut self, ui: &mut Ui) {
        let o = &mut self.order;
        ui.title("Fields");
        ui.text("Ready at the left, and not now at the right.");
        ui.columns(2, |ui| {
            for on in [true, false] {
                ui.scope(on, |ui| {
                    ui.enabled(on, |ui| {
                        ui.search("Search the shed", &mut self.search);
                        ui.dropdown("Market", &mut o.market, &MARKETS);
                        ui.number("Number of baskets", &mut o.count, 1..=40);
                        ui.password("Password", &mut o.password);
                        ui.radio("Packed in", &mut o.boxes, &BOXES);
                        ui.checkbox("Cover the fruit", &mut o.cover);
                        ui.checkbox("Call before arrival", &mut o.call);
                        ui.icon(Icon::BELL).switch("Sound", &mut self.sound);
                        ui.icon(Icon::FOLDER).dropdown_row("Weight", &mut self.units, &UNITS);
                    });
                });
            }
        });
    }
}

fn weight(kg: f32, units: usize) -> String {
    if units == 0 { format!("{kg:.1} kg") } else { format!("{:.1} lb", kg * 2.2046) }
}

/// The icon: a peach with a leaf.
fn sign() -> Option<Image> {
    let n = 128u32;
    // How far a place is inside of a round shape.
    let round = |x: f32, y: f32, r: f32| ((r - x.hypot(y)) + 0.5).clamp(0.0, 1.0);
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for i in 0..n * n {
        let (x, y) = ((i % n) as f32 - 63.5, (i / n) as f32 - 63.5);
        let (fx, fy) = (x, y - 9.0);
        let fruit = round(fx, fy, 50.0);
        // Where two circles meet.
        let leaf = round(x - 32.0, y + 24.0, 34.0).min(round(x - 4.0, y + 62.0, 34.0));
        let fold = (1.0 - (fx - 8.0 + fy * fy * 0.006).abs() / 3.5).clamp(0.0, 0.5);
        let red = ((fx + fy * 0.5) / 80.0 + 0.45).clamp(0.0, 1.0);
        let skin =
            [255.0 - 45.0 * red, 176.0 - 112.0 * red, 120.0 - 26.0 * red].map(|c| c * (1.0 - 0.4 * fold));
        let color = [0, 1, 2].map(|c| skin[c] + ([86.0, 158.0, 92.0][c] - skin[c]) * leaf);
        data.extend(color.map(|c| c as u8));
        data.push((fruit.max(leaf) * 255.0) as u8);
    }
    Image::from_rgba(n, n, &data)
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
