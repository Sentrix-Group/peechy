//! A text field, a button and an answer.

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
