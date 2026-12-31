//! A list at the left and the chosen note beside it.

use peechy::Item;

fn main() -> peechy::Result {
    let mut notes = load();
    let mut chosen = None;
    peechy::run("Notes", move |ui| {
        ui.side(240.0, |ui| {
            ui.list("Notes", notes.len(), &mut chosen, |i| Item::new(&notes[i].0));
        });
        let Some(i) = chosen else {
            return ui.text("Choose a note.");
        };
        ui.title(&notes[i].0);
        ui.text(&notes[i].1);
        if ui.danger("Delete") {
            notes.remove(i);
            chosen = None;
        }
    })
}

fn load() -> Vec<(String, String)> {
    let note = |i| (format!("Note {i}"), format!("This is the text of note {i}."));
    (1..=50).map(note).collect()
}
