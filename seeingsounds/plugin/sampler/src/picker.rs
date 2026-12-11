//! The system's file window, opened only after the plug-in's frame is drawn.
//!
//! Why: the window library (baseview) draws each frame while holding the
//! plug-in window's state borrowed. A file window opened inside that frame
//! blocks it, and when the file window takes focus, macOS tells the plug-in
//! window it lost focus (on Windows, the frame timer fires instead). Baseview
//! then borrows the same state again, panics inside a system callback that
//! can't unwind, and the whole host quits (Sampler 0.3.0 in FL Studio on Mac).
//!
//! So a click only asks for a file window. The window opens after the frame
//! has returned (macOS: on the main thread, from its run loop; Windows: on its
//! own thread), and the next frame picks up the files chosen.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What a file window is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Samples,
    Pack,
    Art,
}

/// One file window to show: what for, and the folder to start in.
#[derive(Clone, PartialEq, Debug)]
pub struct Request {
    pub what: Pick,
    pub dir: Option<PathBuf>,
}

/// Work to run later, outside the frame.
pub type Job = Box<dyn FnOnce() + Send + 'static>;

/// How file windows are opened: `defer` schedules a job to run after the
/// current frame (false if it can't), `dialog` shows the window and waits
/// for the answer (empty when cancelled).
#[derive(Clone, Copy)]
pub struct Backend {
    pub defer: fn(Job) -> bool,
    pub dialog: fn(&Request) -> Vec<PathBuf>,
}

/// What became of a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asked {
    /// The window opens once this frame is done.
    Opening,
    /// One is open already; nothing new was asked.
    AlreadyOpen,
    /// This system has no file window here (Linux): type a path instead.
    NoDialog,
    /// The window couldn't be scheduled.
    Failed,
}

/// An answer from a file window: the files, or why there are none.
pub type Answer = (Pick, Result<Vec<PathBuf>, String>);

#[derive(Default)]
struct Slot {
    open: bool,
    done: Option<Answer>,
}

pub struct Picker {
    backend: Option<Backend>,
    slot: Arc<Mutex<Slot>>,
}

impl Default for Picker {
    /// The system's file window on macOS and Windows; none elsewhere.
    fn default() -> Self {
        Self::new(system())
    }
}

impl Picker {
    pub fn new(backend: Option<Backend>) -> Self {
        Self { backend, slot: Arc::new(Mutex::new(Slot::default())) }
    }

    /// Asks for a file window. Never opens it here: call this from a frame.
    pub fn request(&self, req: Request) -> Asked {
        let Some(backend) = self.backend else { return Asked::NoDialog };
        {
            let mut slot = lock(&self.slot);
            if slot.open {
                return Asked::AlreadyOpen;
            }
            slot.open = true;
        }
        let slot = self.slot.clone();
        let dialog = backend.dialog;
        let job: Job = Box::new(move || {
            // On macOS this runs inside a C callback from the run loop, where
            // a panic would take the host down too, so keep it in here.
            let got = catch_unwind(AssertUnwindSafe(|| dialog(&req))).map_err(|_| "The file window couldn't open.".to_string());
            let mut slot = lock(&slot);
            slot.open = false;
            slot.done = Some((req.what, got));
        });
        if (backend.defer)(job) {
            Asked::Opening
        } else {
            lock(&self.slot).open = false;
            Asked::Failed
        }
    }

    /// Whether a file window is open (or about to be).
    pub fn is_open(&self) -> bool {
        lock(&self.slot).open
    }

    /// The answer from the last file window, once it has closed.
    pub fn take(&self) -> Option<Answer> {
        lock(&self.slot).done.take()
    }
}

fn lock(slot: &Mutex<Slot>) -> std::sync::MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(target_os = "macos")]
fn system() -> Option<Backend> {
    // The main queue runs when the host's run loop is next idle: after this
    // frame, with nothing of baseview's borrowed. AppKit windows have to be
    // opened on the main thread, so this is also where rfd needs to be.
    Some(Backend {
        defer: |job| {
            dispatch2::DispatchQueue::main().exec_async(job);
            true
        },
        dialog: system_dialog,
    })
}

#[cfg(target_os = "windows")]
fn system() -> Option<Backend> {
    // The Windows file window can run on any thread with its own message
    // loop (rfd's own async dialogs do this), so the host's thread and the
    // plug-in's frame timer never run inside it.
    Some(Backend {
        defer: |job| std::thread::Builder::new().name("Seeing Sounds file window".into()).spawn(job).is_ok(),
        dialog: system_dialog,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn system() -> Option<Backend> {
    None
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn system_dialog(req: &Request) -> Vec<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if let Some(d) = &req.dir {
        dlg = dlg.set_directory(d);
    }
    match req.what {
        Pick::Samples => dlg.set_title("Load samples").add_filter("WAV audio", &["wav", "wave"]).pick_files().unwrap_or_default(),
        Pick::Pack => dlg.set_title("Open a Seeing Sounds pack").add_filter("Seeing Sounds pack", &["zip"]).pick_file().into_iter().collect(),
        Pick::Art => dlg.set_title("Background art").add_filter("PNG image", &["png"]).pick_file().into_iter().collect(),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// Jobs waiting for the "run loop".
        pub static QUEUE: RefCell<Vec<Job>> = RefCell::new(vec![]);
        /// Stands in for baseview's window state, borrowed for each frame.
        pub static WINDOW: RefCell<()> = const { RefCell::new(()) };
        /// File windows shown, and how many found the window state borrowed
        /// (what crashed FL: baseview borrowing it again on the focus change).
        pub static SHOWN: Cell<usize> = const { Cell::new(0) };
        pub static IN_FRAME: Cell<usize> = const { Cell::new(0) };
        pub static ANSWER: RefCell<Vec<PathBuf>> = RefCell::new(vec![]);
    }

    /// A file window that checks what the real one would trip over.
    pub fn fake_dialog(_: &Request) -> Vec<PathBuf> {
        SHOWN.with(|n| n.set(n.get() + 1));
        if WINDOW.with(|w| w.try_borrow_mut().is_err()) {
            IN_FRAME.with(|n| n.set(n.get() + 1));
        }
        ANSWER.with(|a| a.borrow().clone())
    }

    pub const LATER: Backend = Backend {
        defer: |job| {
            QUEUE.with(|q| q.borrow_mut().push(job));
            true
        },
        dialog: fake_dialog,
    };

    /// Runs what was deferred, the way the host's run loop does: no frame open.
    pub fn run_loop() {
        let jobs: Vec<Job> = QUEUE.with(|q| q.borrow_mut().drain(..).collect());
        for job in jobs {
            job();
        }
    }

    /// Calls `f` the way baseview calls the editor: window state borrowed.
    pub fn in_frame<R>(f: impl FnOnce() -> R) -> R {
        WINDOW.with(|w| {
            let _held = w.borrow_mut();
            f()
        })
    }

    pub fn reset(answer: Vec<PathBuf>) {
        QUEUE.with(|q| q.borrow_mut().clear());
        SHOWN.with(|n| n.set(0));
        IN_FRAME.with(|n| n.set(0));
        ANSWER.with(|a| *a.borrow_mut() = answer);
    }

    fn shown() -> (usize, usize) {
        (SHOWN.with(Cell::get), IN_FRAME.with(Cell::get))
    }

    #[test]
    fn opens_only_after_the_frame() {
        reset(vec![PathBuf::from("/x/kick.wav")]);
        let p = Picker::new(Some(LATER));
        let req = Request { what: Pick::Samples, dir: None };
        assert_eq!(in_frame(|| p.request(req.clone())), Asked::Opening);
        assert_eq!(shown(), (0, 0), "nothing may open inside the frame");
        assert!(p.is_open());
        assert_eq!(in_frame(|| p.request(req)), Asked::AlreadyOpen, "a second click waits");
        assert!(p.take().is_none());
        run_loop();
        assert_eq!(shown(), (1, 0), "one window, opened with the frame's borrow released");
        assert!(!p.is_open());
        assert_eq!(p.take(), Some((Pick::Samples, Ok(vec![PathBuf::from("/x/kick.wav")]))));
        assert!(p.take().is_none());
    }

    /// The same check catches 0.3.0's behaviour: a window opened inline.
    #[test]
    fn check_catches_a_window_opened_inside_the_frame() {
        reset(vec![]);
        let inline = Backend {
            defer: |job| {
                job();
                true
            },
            dialog: fake_dialog,
        };
        let p = Picker::new(Some(inline));
        in_frame(|| p.request(Request { what: Pick::Pack, dir: None }));
        assert_eq!(shown(), (1, 1));
    }

    #[test]
    fn a_failing_window_reports_and_frees_the_button() {
        reset(vec![]);
        let broken = Backend { defer: LATER.defer, dialog: |_| panic!("no window") };
        let p = Picker::new(Some(broken));
        in_frame(|| p.request(Request { what: Pick::Art, dir: None }));
        run_loop();
        assert!(!p.is_open());
        assert!(matches!(p.take(), Some((Pick::Art, Err(_)))));
        let refused = Backend { defer: |_| false, dialog: fake_dialog };
        let p = Picker::new(Some(refused));
        assert_eq!(p.request(Request { what: Pick::Art, dir: None }), Asked::Failed);
        assert!(!p.is_open());
    }

    #[test]
    fn no_system_window_means_typing() {
        assert_eq!(Picker::new(None).request(Request { what: Pick::Samples, dir: None }), Asked::NoDialog);
    }
}
