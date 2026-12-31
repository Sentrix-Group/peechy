# peechy

Simple native Rust UI for desktop apps. No web view.

Say "pea-chee". [Bahasa Indonesia](README.id.md)

![The demo in the pixel theme](docs/demo.png)

It is an early version. It is not on crates.io yet, and the API still changes.

- Draws its own widgets on the CPU, so it needs no GPU.
- Buttons, switches, lists, menus, dialogs, text fields, pictures, a progress bar
  and its own title bar.
- Works with the keyboard and gives screen readers a description of the window.
- Colours, sizes and fonts are in a theme. [The same demo in another theme](docs/plain.png).
- Screens can be tested without opening a window.

winit opens the window, parley shapes the text and accesskit talks to screen
readers.

## Try it

```
cargo run --release --example hello
cargo run --release --example demo
cargo run --release --example demo -- --plain
```

The demo looks like the settings of srsendd. It sends nothing.

## Example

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

The window gets its title bar, padding and scrolling by itself. There are more in
[examples](examples): settings, a list with notes, and copying in the background.

Your app keeps its own state. peechy only remembers the focus, the scroll
position and the text cursor.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.

The font, JetBrains Mono, is under the
[SIL Open Font License 1.1](assets/fonts/OFL.txt).
