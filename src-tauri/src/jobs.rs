use crate::messages::{Code, Failure};
use crate::{device::Mode, fail, Result, Shared};
use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};

type Task = dyn Fn(&Work) -> Result<()> + Send + Sync;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JobLabel {
    #[cfg(test)]
    Simulator,
    LibraryDeletion,
    Upload { folder: String },
    Manga { title: String },
    SaveSettings,
    RestoreSettings,
    UploadPatches,
    UploadFonts,
    RestartKindle,
    RestartReader,
    RestoreZip,
    Backup,
    ExportNotes,
    InstallStore,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Progress {
    File { name: String },
    BackingUp { name: String },
    Deleting { name: String },
    Transferring { name: String, done: u64, total: u64 },
    OptimizingPage { page: usize, total: usize },
    CopyingManga { title: String },
    WaitingForReader,
    Validating { path: String },
    Restoring { path: String },
    Reading { name: String },
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    id: String,
    label: JobLabel,
    detail: Option<Progress>,
    error: Option<Failure>,
    done: u64,
    total: u64,
    state: Status,
}

pub struct Work {
    data: Mutex<Snapshot>,
    cancelled: AtomicBool,
}

impl Work {
    #[cfg(test)]
    pub fn test_work() -> Self {
        Self {
            data: Mutex::new(Snapshot {
                id: "test".into(),
                label: JobLabel::Simulator,
                detail: None,
                error: None,
                done: 0,
                total: 0,
                state: Status::Running,
            }),
            cancelled: AtomicBool::new(false),
        }
    }

    pub fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err(fail(Code::JobCancelled))
        } else {
            Ok(())
        }
    }

    pub fn update(&self, detail: Progress, done: u64, total: u64) -> Result<()> {
        self.check()?;
        let mut data = self.data.lock().unwrap();
        data.detail = Some(detail);
        data.done = done;
        data.total = total;
        Ok(())
    }
}

struct Job {
    mode: Mode,
    work: Arc<Work>,
    task: Arc<Task>,
}

pub struct Queue {
    jobs: Mutex<Vec<Job>>,
    available: Condvar,
    running: Mutex<usize>,
    maximum: usize,
}

impl Queue {
    pub fn new() -> Arc<Self> {
        let maximum = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
        Arc::new(Self {
            jobs: Mutex::new(Vec::new()),
            available: Condvar::new(),
            running: Mutex::new(0),
            maximum,
        })
    }

    pub fn start(
        self: &Arc<Self>,
        mode: Mode,
        label: JobLabel,
        task: impl Fn(&Work) -> Result<()> + Send + Sync + 'static,
    ) -> Result<String> {
        self.enqueue(mode, label, Arc::new(task))
    }

    fn enqueue(self: &Arc<Self>, mode: Mode, label: JobLabel, task: Arc<Task>) -> Result<String> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let work = Arc::new(Work {
            data: Mutex::new(Snapshot {
                id: id.clone(),
                label,
                detail: None,
                error: None,
                done: 0,
                total: 0,
                state: Status::Queued,
            }),
            cancelled: AtomicBool::new(false),
        });
        let mut jobs = self.jobs.lock().unwrap();
        if jobs.len() >= 40 {
            if let Some(index) = jobs.iter().position(|j| {
                !matches!(
                    j.work.data.lock().unwrap().state,
                    Status::Running | Status::Queued
                )
            }) {
                jobs.remove(index);
            } else {
                return Err(fail(Code::JobQueueFull));
            }
        }
        jobs.push(Job {
            mode,
            work: work.clone(),
            task: task.clone(),
        });
        drop(jobs);
        let queue = Arc::clone(self);
        std::thread::spawn(move || {
            let mut active = queue.running.lock().unwrap();
            while *active >= queue.maximum && work.check().is_ok() {
                active = queue.available.wait(active).unwrap();
            }
            if work.check().is_err() {
                let mut data = work.data.lock().unwrap();
                data.state = Status::Cancelled;
                return;
            }
            *active += 1;
            drop(active);
            work.data.lock().unwrap().state = Status::Running;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&work)))
                .unwrap_or_else(|_| Err(fail(Code::JobInterrupted)));
            {
                let mut data = work.data.lock().unwrap();
                match result {
                    Ok(()) => {
                        data.state = Status::Done;
                        data.done = data.total;
                        data.detail = None;
                    }
                    Err(error) => {
                        data.state = if work.cancelled.load(Ordering::Relaxed) {
                            Status::Cancelled
                        } else {
                            Status::Failed
                        };
                        data.detail = None;
                        data.error = Some(Failure::from_error(error));
                    }
                }
            }
            *queue.running.lock().unwrap() -= 1;
            queue.available.notify_all();
        });
        Ok(id)
    }
}

#[tauri::command]
pub fn list_jobs(app: Shared<'_>, mode: Mode) -> Vec<Snapshot> {
    app.jobs
        .jobs
        .lock()
        .unwrap()
        .iter()
        .rev()
        .filter(|j| j.mode == mode)
        .map(|job| job.work.data.lock().unwrap().clone())
        .collect()
}

#[tauri::command]
pub fn cancel_job(app: Shared<'_>, id: String) {
    let active = app.jobs.running.lock().unwrap();
    if let Some(job) = app
        .jobs
        .jobs
        .lock()
        .unwrap()
        .iter()
        .find(|job| job.work.data.lock().unwrap().id == id)
    {
        job.work.cancelled.store(true, Ordering::Relaxed);
    }
    drop(active);
    app.jobs.available.notify_all();
}

#[tauri::command]
pub fn retry_job(app: Shared<'_>, id: String) -> std::result::Result<String, Failure> {
    let (mode, label, task) = {
        let jobs = app.jobs.jobs.lock().unwrap();
        let job = jobs
            .iter()
            .find(|job| job.work.data.lock().unwrap().id == id)
            .ok_or_else(|| Code::JobMissing.message())?;
        let data = job.work.data.lock().unwrap();
        if !matches!(data.state, Status::Failed | Status::Cancelled) {
            return Err(Code::JobNotRetryable.message());
        }
        (job.mode, data.label.clone(), job.task.clone())
    };
    app.jobs
        .enqueue(mode, label, task)
        .map_err(Failure::from_error)
}
