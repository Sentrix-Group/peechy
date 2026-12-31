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
cargo run --release --example demo
cargo run --release --example demo -- --plain
```

The demo looks like the settings of srsendd. It sends nothing.

## Example

```rust
let mut sound = true;
let window = peechy::Window::new("Example", 760.0, 560.0);
peechy::run(window, peechy::Theme::pixel(), move |ui| {
    ui.heading("Settings");
    ui.switch("Sound", "", &mut sound);
    if ui.primary("Close") {
        ui.close();
    }
})
```

Your app keeps its own state. peechy only remembers the focus, the scroll
position and the text cursor.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.

The font, JetBrains Mono, is under the
[SIL Open Font License 1.1](assets/fonts/OFL.txt).
