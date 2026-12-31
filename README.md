# peechy

A small desktop UI library in pure Rust. Say "pea-chee".

This is an early sample to try out the idea. It is not finished, not published,
and everything in it can still change.

It draws on the CPU, without a web view and without a GPU. The parts it does not
make itself are the window (winit), the shaping of text (parley) and the link to
screen readers (accesskit).

## Try it

```
cargo run --release --example demo
cargo run --release --example demo -- --plain
cargo run --release --example demo -- --pictures some-folder
```

The first opens a pretended settings screen. Nothing is sent, and all names in
it are made up. The second shows the same screen in another theme. The third
draws the screen to PNG files without a window.

## How an app looks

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

The app owns its state. The library calls one function of the app for every
event and for every picture, and that function names its widgets from top to
bottom. The library only remembers the focus, the pointer, how far things are
scrolled, and the cursor in a text field.

All colours, sizes and fonts are in `Theme`.

## Tests

```
cargo test
```

`Headless` runs a screen without a window. The tests use it to send clicks and
keys, and to read what a screen reader would get.

## Fonts

The pixel theme uses JetBrains Mono, under the SIL Open Font License 1.1. The
text of that license is in [assets/fonts/OFL.txt](assets/fonts/OFL.txt).

## License

Not chosen yet.
