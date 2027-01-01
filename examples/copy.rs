//! Slow work in its own thread, with progress and a stop button.

use peechy::Task;

fn main() -> peechy::Result {
    let mut job: Option<Task<usize>> = None;
    let mut status = String::from("Ready.");
    peechy::run("Copy", move |ui| {
        if let Some(task) = &mut job {
            ui.progress("Copying", task.progress());
            if let Some(n) = task.result() {
                status = format!("Copied {n} files.");
                job = None;
            } else if ui.button("Stop") {
                status = "Stopped.".into();
                job = None;
            }
        } else if ui.primary("Start") {
            status.clear();
            job = Some(ui.task(|t| {
                for i in 0..100 {
                    if t.stopped() {
                        return i;
                    }
                    copy_file(i);
                    t.set_progress((i + 1) as f32 / 100.0);
                }
                100
            }));
        }
        ui.status(&status);
    })
}

/// Only waits. A real program copies a file here.
fn copy_file(_: usize) {
    std::thread::sleep(std::time::Duration::from_millis(50));
}
