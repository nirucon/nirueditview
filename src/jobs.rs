//! Work off the window's thread: pictures decoded (the one asked for first,
//! then its neighbours, so turning a page is instant), PDF pages drawn,
//! thumbnails made, the words of a PDF read and the wallpaper set.
//! Results come back on a channel, and NIRUKIT's waker wakes the window's
//! event loop.
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// Decode a picture. `preload` jobs give way to everything else.
    Picture {
        path: PathBuf,
        preload: bool,
    },
    /// Draw page `page` (0-based) at `dpi`. `gen` is the document's
    /// generation (bumped when an annotation changes the file).
    Page {
        path: PathBuf,
        page: usize,
        dpi: u32,
        gen: u64,
    },
    /// Read the outline, links and annotations of a PDF.
    Model {
        path: PathBuf,
        gen: u64,
    },
    Thumb {
        path: PathBuf,
    },
    /// Find the lines and boxes of a flat form's page (0-based).
    Detect {
        path: PathBuf,
        page: usize,
        gen: u64,
    },
    /// Read the words of a PDF (to find and copy text).
    Words {
        path: PathBuf,
    },
    /// Set a picture as the desktop wallpaper with NIRUWALLPAPER.
    Wallpaper {
        path: PathBuf,
    },
}

impl Job {
    fn urgent(&self) -> u8 {
        match self {
            Job::Picture { preload: false, .. } | Job::Wallpaper { .. } => 0,
            Job::Page { .. } | Job::Words { .. } => 1,
            Job::Model { .. } | Job::Detect { .. } => 2,
            Job::Thumb { .. } => 2,
            Job::Picture { preload: true, .. } => 3,
        }
    }
}

pub enum Done {
    Picture(PathBuf, Result<crate::picture::Picture, String>),
    Page(PathBuf, usize, u32, u64, Result<crate::pdf::Raster, String>),
    Model(PathBuf, u64, Result<crate::pdfmodel::Model, String>),
    Thumb(PathBuf, Option<image::RgbaImage>),
    Words(PathBuf, Result<crate::pdftext::Words, String>),
    Detect(
        PathBuf,
        usize,
        u64,
        Result<Vec<crate::detect::Target>, String>,
    ),
    Wallpaper(PathBuf, Result<(), String>),
}

/// The NIRUWALLPAPER command (`NIRUEDITVIEW_NIRUWALLPAPER` names another,
/// for tests).
pub fn wallpaper_command() -> PathBuf {
    std::env::var_os("NIRUEDITVIEW_NIRUWALLPAPER")
        .map(PathBuf::from)
        .unwrap_or_else(|| "niruwallpaper".into())
}

/// `niruwallpaper set PATH`: NIRUWALLPAPER hands the picture to niructl,
/// which keeps it in the shared settings and redraws the desktop.
pub fn set_wallpaper(path: &std::path::Path) -> Result<(), String> {
    let out = std::process::Command::new(wallpaper_command())
        .arg("set")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                "niruwallpaper is not installed (it comes with NIRUX)".to_string()
            }
            _ => format!("niruwallpaper: {e}"),
        })?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err
            .lines()
            .last()
            .unwrap_or("niruwallpaper failed")
            .trim_start_matches("niruwallpaper: ")
            .to_string())
    }
}

struct Queue {
    jobs: Vec<Job>,
    busy: Vec<Job>,
}

pub struct Jobs {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    pub rx: Receiver<Done>,
}

impl Jobs {
    pub fn start(threads: usize) -> Self {
        let waker = nirukit::shell::waker();
        let queue = Arc::new((
            Mutex::new(Queue {
                jobs: Vec::new(),
                busy: Vec::new(),
            }),
            Condvar::new(),
        ));
        let (tx, rx): (Sender<Done>, Receiver<Done>) = std::sync::mpsc::channel();
        for i in 0..threads.max(1) {
            let (q, tx) = (queue.clone(), tx.clone());
            let _ = std::thread::Builder::new()
                .name(format!("nirueditview-{i}"))
                .spawn(move || loop {
                    let job = {
                        let (lock, cv) = &*q;
                        let Ok(mut g) = lock.lock() else { return };
                        loop {
                            if !g.jobs.is_empty() {
                                // The most urgent; among equals the newest.
                                let best = (0..g.jobs.len())
                                    .rev()
                                    .min_by_key(|i| g.jobs[*i].urgent())
                                    .unwrap_or(0);
                                let j = g.jobs.remove(best);
                                g.busy.push(j.clone());
                                break j;
                            }
                            g = match cv.wait(g) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                    };
                    let done = match &job {
                        Job::Picture { path, .. } => {
                            Done::Picture(path.clone(), crate::picture::load(path))
                        }
                        Job::Page {
                            path,
                            page,
                            dpi,
                            gen,
                        } => Done::Page(
                            path.clone(),
                            *page,
                            *dpi,
                            *gen,
                            crate::pdf::render(path, page + 1, *dpi),
                        ),
                        Job::Model { path, gen } => Done::Model(
                            path.clone(),
                            *gen,
                            crate::pdf::info(path)
                                .and_then(|i| crate::pdfmodel::read(path, &i.pages)),
                        ),
                        Job::Detect { path, page, gen } => Done::Detect(
                            path.clone(),
                            *page,
                            *gen,
                            crate::detect::page(path, page + 1),
                        ),
                        Job::Thumb { path } => {
                            Done::Thumb(path.clone(), crate::files::thumbnail(path))
                        }
                        Job::Words { path } => {
                            Done::Words(path.clone(), crate::pdftext::read(path))
                        }
                        Job::Wallpaper { path } => {
                            Done::Wallpaper(path.clone(), set_wallpaper(path))
                        }
                    };
                    if let Ok(mut g) = q.0.lock() {
                        if let Some(i) = g.busy.iter().position(|b| *b == job) {
                            g.busy.remove(i);
                        }
                    }
                    if tx.send(done).is_err() {
                        return;
                    }
                    waker.wake();
                });
        }
        Self { queue, rx }
    }

    /// Queue a job unless the same one is queued or running.
    pub fn ask(&self, job: Job) {
        let (lock, cv) = &*self.queue;
        if let Ok(mut g) = lock.lock() {
            if g.jobs.contains(&job) || g.busy.contains(&job) {
                return;
            }
            g.jobs.push(job);
        }
        cv.notify_one();
    }

    /// Forget queued work of one kind (thumbnails of a closed gallery,
    /// preloads of a folder left behind).
    pub fn drop_where(&self, f: impl Fn(&Job) -> bool) {
        if let Ok(mut g) = self.queue.0.lock() {
            g.jobs.retain(|j| !f(j));
        }
    }
}

/// What a background task says: how far it is, or that it is done.
pub enum TaskMsg {
    Progress(usize, usize, String),
    Done(Result<TaskOut, String>),
}

/// The end of a task: what to tell, a file to show, whether the folder
/// changed.
#[derive(Debug, Default)]
pub struct TaskOut {
    pub message: String,
    pub open: Option<PathBuf>,
    pub refresh: bool,
}

/// One longer piece of work (OCR, a batch, a smaller copy, redaction) on a
/// thread of its own, with its progress shown and Esc to stop it where it
/// can stop.
pub struct Task {
    pub label: String,
    pub done: usize,
    pub total: usize,
    pub step: String,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    rx: Receiver<TaskMsg>,
}

/// Tells the window how far a task is.
pub struct Progress {
    tx: Sender<TaskMsg>,
    waker: nirukit::shell::Waker,
}

impl Progress {
    pub fn set(&self, done: usize, total: usize, step: &str) {
        let _ = self
            .tx
            .send(TaskMsg::Progress(done, total, step.to_string()));
        self.waker.wake();
    }
}

impl Task {
    pub fn spawn(
        label: &str,
        f: impl FnOnce(&Progress, &std::sync::atomic::AtomicBool) -> Result<TaskOut, String>
            + Send
            + 'static,
    ) -> Task {
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let c = cancel.clone();
        let waker = nirukit::shell::waker();
        let _ = std::thread::Builder::new()
            .name("nirueditview-task".into())
            .spawn(move || {
                let p = Progress {
                    tx: tx.clone(),
                    waker,
                };
                let r = f(&p, &c);
                let _ = tx.send(TaskMsg::Done(r));
                waker.wake();
            });
        Task {
            label: label.to_string(),
            done: 0,
            total: 0,
            step: String::new(),
            cancel,
            rx,
        }
    }

    /// Take what came; the result when the task is done.
    pub fn poll(&mut self) -> Option<Result<TaskOut, String>> {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                TaskMsg::Progress(d, t, s) => {
                    self.done = d;
                    self.total = t;
                    self.step = s;
                }
                TaskMsg::Done(r) => return Some(r),
            }
        }
        None
    }
}
