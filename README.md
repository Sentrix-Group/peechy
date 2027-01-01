# peechy

Simple native Rust UI for desktop apps. No web view.

Say "pea-chee". [Bahasa Indonesia](README.id.md)

![The gallery in light](docs/light.png)

It is an early version. It is not on crates.io yet, and the API still changes.

- Draws its own widgets on the CPU, so it needs no GPU.
- Buttons, switches, checkboxes, sliders, dropdowns, lists, tabs, menus, dialogs, short
  messages, fields for text, numbers and passwords, pictures, a progress bar and its
  own title bar.
- Text that can be selected, links, and emoji in colour.
- 43 icons, and your own from an SVG path. Keyboard shortcuts that are shown as each
  system writes them.
- Works with the keyboard and gives screen readers a description of the window.
- Light or [dark](docs/dark.png) as the system has it, with one [accent colour](docs/accents.png)
  you can change. There is also a [pixel theme](docs/demo.png).
- Screens can be tested without opening a window.

winit opens the window, parley shapes the text and accesskit talks to screen
readers.

## Try it

```sh
cargo run --release --example hello
cargo run --release --example gallery
cargo run --release --example demo
cargo run --release --example demo -- --plain
```

The gallery has every widget. The demo looks like the settings of srsendd, in the
pixel theme or with `--plain` in the normal look. It sends nothing.

## Example

```rust,no_run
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
The [guide](docs/guide.md) goes step by step to a small real app.

Your app keeps its own state. peechy only remembers the focus, the scroll
position and the text cursor.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.

The font, JetBrains Mono, is under the
[SIL Open Font License 1.1](assets/fonts/OFL.txt). The icons come from
[Lucide](https://lucide.dev), under the [ISC and MIT licenses](assets/icons/LICENSE).
