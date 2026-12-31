//! Small apps, with only what every user of the library has.

use peechy::test::{Key, Mods, Test};
use peechy::{Item, Task, Theme, Ui, Window, Words};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Default)]
struct Hello {
    name: String,
    greeting: String,
}

fn hello(s: &mut Hello, ui: &mut Ui) {
    ui.title("Hello");
    ui.text_field("Your name", &mut s.name);
    if ui.primary("Greet") {
        s.greeting = format!("Hello, {}!", s.name);
    }
    ui.status(&s.greeting);
}

#[test]
fn a_simple_screen_has_a_whole_window() {
    let mut t = Test::new(Hello::default(), hello);
    t.click("Your name");
    t.write("Ana");
    t.key(Key::Tab, Mods::NONE);
    t.key(Key::Enter, Mods::NONE);
    assert!(t.has("Hello, Ana!") && t.value("Your name") == "Ana");
    // Away from the edges, and below the title bar.
    let r = t.place("Hello");
    assert!(r.x >= 20.0 && r.y >= 50.0, "{r:?}");
    for name in ["Minimize", "Maximize", "Close"] {
        assert!(t.has(name));
    }
    // It scrolls when the window is low. Clicking still finds the button.
    t.resize(320.0, 120.0, 1.0);
    t.state.greeting.clear();
    t.click("Greet");
    assert_eq!(t.state.greeting, "Hello, Ana!");
    t.click("Close");
    assert!(t.closed());
}

#[test]
fn the_words_can_be_in_another_language() {
    let mut words = Words::default();
    words.close = "Tutup".into();
    let window = Window::new("Halo").words(words).theme(Theme::pixel());
    let mut t = Test::window(window, 1.0, Hello::default(), hello);
    assert!(t.has("Tutup") && !t.has("Close") && t.has("Minimize"));
    t.click("Tutup");
    assert!(t.closed());
}

#[test]
fn a_question_has_two_answers_and_escape_is_no() {
    fn screen(s: &mut (bool, Vec<bool>), ui: &mut Ui) {
        s.0 |= ui.button("Delete");
        if s.0
            && let Some(yes) = ui.ask("Delete it?", "It cannot come back.", "Yes", "No")
        {
            s.0 = false;
            s.1.push(yes);
        }
        // Also when it is not the last call.
        ui.text("Below");
    }
    let mut t = Test::new((false, vec![]), screen);
    for answer in ["Yes", "No", ""] {
        t.click("Delete");
        assert_eq!(t.value("Delete it?"), "It cannot come back.");
        assert_eq!(t.focus(), "Yes");
        match answer {
            "" => t.key(Key::Escape, Mods::NONE),
            name => t.click(name),
        }
        assert!(!t.has("Delete it?") && t.focus() == "Delete");
    }
    assert_eq!(t.state.1, [true, false, false]);
}

#[test]
fn an_app_can_copy_and_paste() {
    fn screen(s: &mut String, ui: &mut Ui) {
        ui.row(|ui| {
            if ui.button("Copy") {
                ui.copy("from the app");
            }
            if ui.button("Paste") {
                *s = ui.paste();
            }
        });
        ui.text(s);
        // In a menu too.
        ui.context_menu(|ui| {
            if ui.button("Copy this") {
                ui.copy(s);
            }
        });
    }
    let mut t = Test::new(String::new(), screen);
    t.click("Copy");
    assert_eq!(t.clipboard(), "from the app");
    t.set_clipboard("from outside");
    t.click("Paste");
    assert_eq!(t.state, "from outside");
    t.set_clipboard("");
}

struct Work {
    job: Option<Task<usize>>,
    result: Option<usize>,
    go: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
}

fn work(s: &mut Work, ui: &mut Ui) {
    if ui.primary("Start") {
        let (go, ended) = (s.go.clone(), s.ended.clone());
        s.job = Some(ui.task(move |t| {
            t.set_progress(0.5);
            while !go.load(Ordering::Relaxed) && !t.stopped() {
                std::thread::sleep(Duration::from_millis(1));
            }
            ended.store(true, Ordering::Relaxed);
            7
        }));
    }
    if let Some(job) = &mut s.job {
        ui.progress("Work", job.progress());
        if let Some(n) = job.result() {
            s.result = Some(n);
            s.job = None;
        }
    }
}

#[test]
fn a_task_tells_how_far_it_is_and_gives_a_result() {
    let new = || Work { job: None, result: None, go: Arc::default(), ended: Arc::default() };
    let mut t = Test::new(new(), work);
    t.click("Start");
    t.wait_for(|s| s.job.as_ref().is_some_and(|j| j.progress() == 0.5));
    t.draw();
    assert_eq!((t.value("Work").as_str(), t.next_draw()), ("50%", None));
    t.state.go.store(true, Ordering::Relaxed);
    t.wait_for(|s| s.result.is_some());
    assert_eq!(t.state.result, Some(7));
    assert!(!t.has("Work"));

    // Dropping it stops the work.
    let mut t = Test::new(new(), work);
    t.click("Start");
    t.state.job = None;
    let ended = t.state.ended.clone();
    t.wait_for(|_| ended.load(Ordering::Relaxed));
    assert_eq!(t.state.result, None);
}

#[test]
#[should_panic(expected = "the work broke")]
fn a_task_that_panics_is_not_silent() {
    let mut t = Test::new(None, |job: &mut Option<Task<()>>, ui| {
        let job = job.get_or_insert_with(|| ui.task(|_| panic!("the work broke")));
        job.result();
    });
    t.wait_for(|_| false);
}

#[test]
fn a_note_can_be_removed_while_it_is_shown() {
    // The last one is chosen and goes, so its number is out of the list.
    fn screen(s: &mut (Vec<String>, Option<usize>), ui: &mut Ui) {
        ui.side(240.0, |ui| ui.list("Notes", s.0.len(), &mut s.1, |i| Item::new(&s.0[i])));
        let Some(i) = s.1 else { return ui.text("Choose a note.") };
        ui.title(&s.0[i]);
        if ui.danger("Delete") {
            s.0.remove(i);
            s.1 = None;
        }
    }
    let mut t = Test::new((vec!["A".into(), "B".into()], None), screen);
    assert!(t.has("Choose a note."));
    t.click("B");
    t.click("Delete");
    assert!(t.has("Choose a note.") && !t.has("B") && t.has("A"));
}

#[test]
#[should_panic(expected = "no widget \"Gret\", only")]
fn a_wrong_name_says_what_there_is() {
    Test::new(Hello::default(), hello).click("Gret");
}

#[test]
fn a_dialog_can_come_before_a_side() {
    fn screen(s: &mut bool, ui: &mut Ui) {
        *s |= ui.button("Above");
        if *s && ui.ask("Sure?", "Really?", "Yes", "No").is_some() {
            *s = false;
        }
        ui.side(200.0, |ui| ui.button("Left"));
        ui.button("Right");
    }
    let mut t = Test::new(false, screen);
    let places = ["Above", "Left", "Right"].map(|n| t.place(n));
    for answer in ["Yes", "No"] {
        t.click("Above");
        t.click(answer);
        assert!(!t.state);
        assert_eq!(["Above", "Left", "Right"].map(|n| t.place(n)), places);
    }
}

#[test]
fn a_dialog_can_be_the_first_call() {
    fn screen(s: &mut (bool, usize), ui: &mut Ui) {
        if s.0 && ui.ask("Sure?", "Really?", "Yes", "No").is_some() {
            s.0 = false;
        }
        ui.title_tabs(&["One", "Two"], &mut s.1);
        ui.side(200.0, |ui| ui.button("Left"));
        ui.button("Right");
    }
    let mut t = Test::new((false, 0), screen);
    let places = [t.place("Left"), t.place("Right")];
    t.state.0 = true;
    t.draw();
    assert_eq!(t.focus(), "Yes");
    t.click("No");
    assert_eq!([t.place("Left"), t.place("Right")], places);
    // Nothing moves behind the dialog either.
    let before = t.pixels().2[(300 * 760 + 100) * 4..][..3].to_vec();
    t.state.0 = true;
    t.draw();
    assert!(t.has("Really?") && t.pixels().2[(300 * 760 + 100) * 4..][..3] != before);
    t.key(Key::Enter, Mods::NONE);
    t.click("Two");
    assert_eq!((t.state, t.focus().as_str()), ((false, 1), "Test"));
}
