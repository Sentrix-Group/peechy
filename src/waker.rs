use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Asks for a new picture from any thread. Get one with [`Ui::waker`].
///
/// The app keeps what the thread does behind a channel or a lock, changes that
/// first, and then calls [`Waker::wake`]. Clones belong to the same window.
///
/// [`Ui::waker`]: crate::Ui::waker
#[derive(Clone)]
pub struct Waker(Arc<Inner>);

struct Inner {
    /// Asked for, and not drawn yet.
    waiting: AtomicBool,
    send: Mutex<Box<dyn Fn() + Send>>,
}

impl Waker {
    pub(crate) fn new(send: impl Fn() + Send + 'static) -> Self {
        Self(Arc::new(Inner { waiting: AtomicBool::new(false), send: Mutex::new(Box::new(send)) }))
    }

    /// Never waits for the window. Many calls before the next picture count
    /// as one, and after the window closed nothing happens.
    pub fn wake(&self) {
        if !self.0.waiting.swap(true, Ordering::AcqRel)
            && let Ok(send) = self.0.send.lock()
        {
            send();
        }
    }

    /// Called just before a picture, so that later changes ask again.
    pub(crate) fn done(&self) {
        self.0.waiting.store(false, Ordering::Release);
    }
}
