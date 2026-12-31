use crate::{Ui, Waker};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Work in its own thread, started with [`Ui::task`]. Keep it as long as you
/// want the work: when it is dropped, the work is told to stop.
pub struct Task<T> {
    state: Arc<State>,
    result: Arc<Mutex<Option<std::thread::Result<T>>>>,
}

/// What the work of a [`Task`] gets, to tell how far it is.
pub struct Worker(Arc<State>);

struct State {
    /// The bits of an `f32`.
    progress: AtomicU32,
    stop: AtomicBool,
    window: Waker,
}

impl Worker {
    /// How far the work is, from 0 to 1. The window is drawn again for it.
    pub fn set_progress(&self, part: f32) {
        self.0.progress.store(part.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.0.window.wake();
    }

    /// The task was dropped. Nobody waits for the result any more, so return
    /// soon.
    pub fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::Relaxed)
    }
}

impl<T> Task<T> {
    /// What the work said last, from 0 to 1.
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.state.progress.load(Ordering::Relaxed))
    }

    /// What the work returned, once, when it is ready. Panics when the work
    /// panicked.
    pub fn result(&mut self) -> Option<T> {
        let result = self.result.lock().ok()?.take()?;
        // The screen may have drawn the bar already, and drops it now.
        self.state.window.wake();
        Some(result.unwrap_or_else(|panic| resume_unwind(panic)))
    }
}

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
    }
}

impl Ui {
    /// Runs `work` in its own thread, so the window stays quick. Keep the
    /// task in your state and ask it for its progress and result.
    ///
    /// ```no_run
    /// let mut job: Option<peechy::Task<u64>> = None;
    /// peechy::run("Sum", move |ui| {
    ///     if ui.primary("Start") {
    ///         job = Some(ui.task(|_| (1..1_000_000_000).sum()));
    ///     }
    ///     if let Some(sum) = job.as_mut().and_then(|j| j.result()) {
    ///         println!("{sum}");
    ///     }
    /// })
    /// .unwrap();
    /// ```
    pub fn task<T: Send + 'static>(&self, work: impl FnOnce(&Worker) -> T + Send + 'static) -> Task<T> {
        let state = Arc::new(State { progress: 0.into(), stop: false.into(), window: self.waker() });
        let task = Task { state: state.clone(), result: Arc::default() };
        let place = task.result.clone();
        std::thread::spawn(move || {
            let worker = Worker(state);
            let result = catch_unwind(AssertUnwindSafe(|| work(&worker)));
            if let Ok(mut place) = place.lock() {
                *place = Some(result);
            }
            worker.0.window.wake();
        });
        task
    }
}
