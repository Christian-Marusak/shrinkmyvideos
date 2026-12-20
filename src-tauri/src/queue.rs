//! Job queue: runs N ffmpeg processes at once, reads their progress and calls verification and swap when they finish.

use crate::encoder::{build_args, EncoderSetup};
use crate::finalize::{discard_partial, finalize, Outcome, Plan};
use crate::probe::{probe, VideoInfo};
use crate::sys;
use crate::tools::Tools;
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct JobSpec {
    pub path: PathBuf,
    pub delete_original: bool,
    /// duration from the analysis (used to compute overall progress)
    pub duration: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct QueueConfig {
    pub parallel: usize,
    pub quality: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunningProgress {
    pub id: usize,
    pub pct: u32,
    pub speed: f64,
    /// seconds remaining, -1 = still being calculated
    pub eta_sec: i64,
    /// encoding has ended, the file is being finalized and verified
    pub saving: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    pub total: usize,
    pub ok: usize,
    pub not_smaller: usize,
    pub errors: usize,
    pub skipped: usize,
    pub cancelled: usize,
    /// total sizes of the successfully re-encoded originals and of the new videos
    pub in_bytes: u64,
    pub out_bytes: u64,
    /// space actually freed (only where the original was deleted)
    pub freed_bytes: u64,
    pub elapsed_sec: f64,
    pub stopped: bool,
    pub disk_lost: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    JobStarted {
        id: usize,
        path: String,
    },
    Progress {
        overall_pct: f64,
        eta_sec: i64,
        elapsed_sec: f64,
        finished: usize,
        total: usize,
        running: Vec<RunningProgress>,
    },
    JobFinished {
        id: usize,
        path: String,
        output: String,
        /// ok | not_smaller | error | skipped | cancelled
        status: String,
        /// reason code for an error or a skip
        code: String,
        detail: String,
        in_bytes: u64,
        out_bytes: u64,
        deleted: bool,
    },
    Finished {
        summary: Summary,
    },
}

#[derive(Default)]
struct Live {
    out_sec: f64,
    speed: f64,
    ended: bool,
}

struct Running {
    id: usize,
    plan: Plan,
    info: VideoInfo,
    child: Child,
    live: Arc<Mutex<Live>>,
    stderr: Arc<Mutex<Vec<String>>>,
    readers: Vec<JoinHandle<()>>,
}

impl Running {
    fn join_readers(&mut self) {
        for handle in self.readers.drain(..) {
            let _ = handle.join();
        }
    }

    fn stderr_tail(&self) -> String {
        let lines = self.stderr.lock().unwrap();
        let from = lines.len().saturating_sub(2);
        lines[from..].join(" ")
    }
}

/// Parses one line of `-progress pipe:1` output.
fn parse_progress_line(line: &str, live: &mut Live) {
    let Some((key, value)) = line.trim().split_once('=') else { return };
    match key {
        "out_time_us" => {
            if let Ok(us) = value.trim().parse::<f64>() {
                live.out_sec = (us / 1e6).max(0.0);
            }
        }
        "speed" => {
            if let Ok(x) = value.trim().trim_end_matches('x').parse::<f64>() {
                live.speed = x;
            }
        }
        "progress" => {
            if value.trim() == "end" {
                live.ended = true;
            }
        }
        _ => {}
    }
}

enum Prepared {
    Started(Box<Running>),
    Skipped { code: &'static str, detail: String, in_bytes: u64, error: bool },
}

fn prepare(tools: &Tools, setup: &EncoderSetup, cfg: &QueueConfig, id: usize, job: &JobSpec) -> Prepared {
    let skip = |code, in_bytes| Prepared::Skipped { code, detail: String::new(), in_bytes, error: false };
    let Ok(meta) = std::fs::metadata(&job.path) else { return skip("missing", 0) };
    let in_bytes = meta.len();
    // fresh probe right before encoding – the file may have changed since it was listed
    let Some(info) = probe(tools, &job.path) else {
        return Prepared::Skipped { code: "unreadable", detail: String::new(), in_bytes, error: true };
    };
    if info.already_small() {
        return skip("already_hevc", in_bytes);
    }
    let plan = Plan::new(&job.path, job.delete_original);
    if plan.target_taken() {
        return Prepared::Skipped {
            code: "target_exists",
            detail: plan.final_path.to_string_lossy().to_string(),
            in_bytes,
            error: false,
        };
    }
    discard_partial(&plan);

    let mut cmd = sys::command(&tools.ffmpeg);
    cmd.args(build_args(setup, cfg.quality, &plan.src, &info, &plan.tmp))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            return Prepared::Skipped { code: "ffmpeg_failed", detail: e.to_string(), in_bytes, error: true };
        }
    };
    sys::adopt(&child);

    let live = Arc::new(Mutex::new(Live::default()));
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let live = Arc::clone(&live);
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                parse_progress_line(&line, &mut live.lock().unwrap());
            }
        }));
    }
    if let Some(err) = child.stderr.take() {
        let stderr = Arc::clone(&stderr);
        readers.push(std::thread::spawn(move || {
            let mut reader = BufReader::new(err);
            let mut buf = Vec::new();
            // error messages are not necessarily valid UTF-8
            while reader.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                let line = String::from_utf8_lossy(&buf).trim().to_string();
                buf.clear();
                if !line.is_empty() {
                    let mut lines = stderr.lock().unwrap();
                    lines.push(line);
                    if lines.len() > 20 {
                        lines.remove(0);
                    }
                }
            }
        }));
    }
    Prepared::Started(Box::new(Running { id, plan, info, child, live, stderr, readers }))
}

impl Drop for Running {
    fn drop(&mut self) {
        // by now the process has ended and was waited for
        sys::release(&self.child);
    }
}

struct State<'a> {
    emit: &'a dyn Fn(Event),
    summary: Summary,
    /// total duration of the finished videos (for overall progress)
    done_sec: f64,
    finished: usize,
}

impl State<'_> {
    #[allow(clippy::too_many_arguments)]
    fn finish(&mut self, id: usize, job: &JobSpec, output: String, status: &str, code: &str, detail: String,
              in_bytes: u64, out_bytes: u64, deleted: bool) {
        match status {
            "ok" => {
                self.summary.ok += 1;
                self.summary.in_bytes += in_bytes;
                self.summary.out_bytes += out_bytes;
                if deleted {
                    self.summary.freed_bytes += in_bytes.saturating_sub(out_bytes);
                }
            }
            "not_smaller" => self.summary.not_smaller += 1,
            "error" => self.summary.errors += 1,
            "skipped" => self.summary.skipped += 1,
            _ => self.summary.cancelled += 1,
        }
        self.finished += 1;
        self.done_sec += job.duration;
        (self.emit)(Event::JobFinished {
            id,
            path: job.path.to_string_lossy().to_string(),
            output,
            status: status.to_string(),
            code: code.to_string(),
            detail,
            in_bytes,
            out_bytes,
            deleted,
        });
    }
}

/// Processes the whole list. Blocks until everything finishes or `stop` is set.
/// Keeps the computer from sleeping while it runs.
pub fn run(
    tools: &Tools,
    setup: &EncoderSetup,
    cfg: &QueueConfig,
    jobs: &[JobSpec],
    stop: &AtomicBool,
    emit: &dyn Fn(Event),
) -> Summary {
    let _awake = sys::KeepAwake::new();
    let started = Instant::now();
    let total = jobs.len();
    let total_sec: f64 = jobs.iter().map(|j| j.duration.max(0.0)).sum();
    let parallel = cfg.parallel.max(1);
    let mut state = State { emit, summary: Summary { total, ..Summary::default() }, done_sec: 0.0, finished: 0 };
    let mut running: Vec<Box<Running>> = Vec::new();
    let mut next = 0usize;
    let mut disk_lost = false;
    let mut last_progress = Instant::now() - Duration::from_secs(1);

    loop {
        if stop.load(Ordering::Relaxed) || disk_lost {
            // stop the running ffmpeg processes and clean up unfinished files; the originals stay
            for mut r in running.drain(..) {
                let _ = r.child.kill();
                let _ = r.child.wait();
                r.join_readers();
                discard_partial(&r.plan);
                let job = &jobs[r.id];
                state.finish(r.id, job, String::new(), "cancelled", "", String::new(), 0, 0, false);
            }
            while next < total {
                state.finish(next, &jobs[next], String::new(), "cancelled", "", String::new(), 0, 0, false);
                next += 1;
            }
            break;
        }

        while running.len() < parallel && next < total {
            let id = next;
            next += 1;
            match prepare(tools, setup, cfg, id, &jobs[id]) {
                Prepared::Started(r) => {
                    emit(Event::JobStarted { id, path: jobs[id].path.to_string_lossy().to_string() });
                    running.push(r);
                }
                Prepared::Skipped { code, detail, in_bytes, error } => {
                    let status = if error { "error" } else { "skipped" };
                    state.finish(id, &jobs[id], String::new(), status, code, detail, in_bytes, 0, false);
                }
            }
        }

        let mut i = 0;
        while i < running.len() {
            let exited = match running[i].child.try_wait() {
                Ok(Some(status)) => Some(status.success()),
                Ok(None) => None,
                Err(_) => Some(false),
            };
            let Some(ffmpeg_ok) = exited else {
                i += 1;
                continue;
            };
            let mut r = running.swap_remove(i);
            r.join_readers();
            let job = &jobs[r.id];
            match finalize(tools, &r.plan, &r.info, ffmpeg_ok, &r.stderr_tail(), None) {
                Outcome::Ok { in_bytes, out_bytes, deleted } => {
                    let output = r.plan.final_path.to_string_lossy().to_string();
                    state.finish(r.id, job, output, "ok", "", String::new(), in_bytes, out_bytes, deleted);
                }
                Outcome::NotSmaller { in_bytes, out_bytes } => {
                    state.finish(r.id, job, String::new(), "not_smaller", "", String::new(), in_bytes, out_bytes, false);
                }
                Outcome::Error { code, detail } => {
                    // the folder is gone = disk disconnected: stop everything and do not continue
                    if !r.plan.src.parent().map(|p| p.exists()).unwrap_or(true) {
                        disk_lost = true;
                    }
                    state.finish(r.id, job, String::new(), "error", code, detail, 0, 0, false);
                }
            }
        }

        if running.is_empty() && next >= total {
            break;
        }

        if last_progress.elapsed() >= Duration::from_millis(500) {
            last_progress = Instant::now();
            let mut run_sec = 0.0;
            let mut bars = Vec::new();
            for r in &running {
                let live = r.live.lock().unwrap();
                let dur = r.info.duration;
                let out = if dur > 0.0 { live.out_sec.min(dur) } else { live.out_sec };
                run_sec += out;
                let pct = if dur > 0.0 { ((100.0 * out / dur).floor() as u32).min(99) } else { 0 };
                let eta = if live.speed > 0.0 && dur > 0.0 { ((dur - out) / live.speed) as i64 } else { -1 };
                bars.push(RunningProgress { id: r.id, pct, speed: live.speed, eta_sec: eta, saving: live.ended || pct >= 99 });
            }
            let processed = state.done_sec + run_sec;
            let elapsed = started.elapsed().as_secs_f64();
            let overall = if total_sec > 0.0 { (100.0 * processed / total_sec).min(100.0) } else { 0.0 };
            let eta = if processed > 30.0 && elapsed > 20.0 {
                ((total_sec - processed).max(0.0) / (processed / elapsed)) as i64
            } else {
                -1
            };
            emit(Event::Progress { overall_pct: overall, eta_sec: eta, elapsed_sec: elapsed, finished: state.finished, total, running: bars });
        }
        std::thread::sleep(Duration::from_millis(150));
    }

    let mut summary = state.summary;
    summary.elapsed_sec = started.elapsed().as_secs_f64();
    summary.disk_lost = disk_lost;
    summary.stopped = stop.load(Ordering::Relaxed) && summary.cancelled > 0;
    emit(Event::Finished { summary: summary.clone() });
    summary
}

/// Asks a running queue to stop and waits until it has ended its ffmpeg processes and deleted the
/// unfinished files. `busy` is the flag the caller holds while `run` is working.
/// Returns `false` if the queue was still busy after `timeout`.
pub fn stop_and_wait(stop: &AtomicBool, busy: &AtomicBool, timeout: Duration) -> bool {
    if !busy.load(Ordering::SeqCst) {
        return true;
    }
    stop.store(true, Ordering::SeqCst);
    let deadline = Instant::now() + timeout;
    while busy.load(Ordering::SeqCst) {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_and_wait_returns_at_once_when_idle() {
        let (stop, busy) = (AtomicBool::new(false), AtomicBool::new(false));
        assert!(stop_and_wait(&stop, &busy, Duration::from_secs(5)));
        assert!(!stop.load(Ordering::SeqCst), "an idle queue is not asked to stop");
        busy.store(true, Ordering::SeqCst);
        assert!(!stop_and_wait(&stop, &busy, Duration::from_millis(50)));
        assert!(stop.load(Ordering::SeqCst));
    }

    #[test]
    fn progress_lines() {
        let mut live = Live::default();
        for line in ["frame=120", "out_time_us=N/A", "out_time_us=4500000", "speed=3.25x", "speed=N/A", "progress=continue"] {
            parse_progress_line(line, &mut live);
        }
        assert!((live.out_sec - 4.5).abs() < 1e-9);
        assert!((live.speed - 3.25).abs() < 1e-9);
        assert!(!live.ended);
        parse_progress_line("progress=end", &mut live);
        assert!(live.ended);
    }
}
