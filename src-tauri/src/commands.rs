//! Príkazy pre okno. Rozhranie samo nerobí žiadne súborové operácie – všetko ide cez jadro.

use crate::analyze::{analyze, AnalyzeStats, VideoItem};
use crate::cache::{log_to_csv, Cache, LogRow};
use crate::encoder::{default_parallel, detect, EncoderSetup, DEFAULT_QUALITY};
use crate::queue::{self, Event, JobSpec, QueueConfig};
use crate::recovery::{recover, RecoveryAction, RecoveryKind};
use crate::scanner;
use crate::sys;
use crate::tools::Tools;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Inner {
    tools: Mutex<Option<Tools>>,
    setup: Mutex<Option<EncoderSetup>>,
    cache: Mutex<Option<Arc<Cache>>>,
    scan_cancel: AtomicBool,
    scanning: AtomicBool,
    stop: AtomicBool,
    encoding: AtomicBool,
    run_id: Mutex<String>,
}

#[derive(Default, Clone)]
pub struct AppState(Arc<Inner>);

#[derive(Serialize)]
pub struct InitInfo {
    /// hevc_nvenc | hevc_amf | hevc_qsv | libx265
    encoder: EncoderSetup,
    parallel: usize,
    quality: u32,
}

#[derive(Clone, Serialize)]
struct ScanProgress {
    /// search | analyze
    phase: &'static str,
    done: usize,
    total: usize,
}

#[derive(Serialize)]
pub struct ScanReport {
    items: Vec<VideoItem>,
    recovery: Vec<RecoveryAction>,
    stats: AnalyzeStats,
    cancelled: bool,
}

#[derive(Deserialize)]
pub struct JobReq {
    path: String,
    delete_original: bool,
    duration: f64,
    size: u64,
}

#[derive(Serialize)]
pub struct CmdError {
    code: String,
    detail: String,
}

fn err(code: &str, detail: impl Into<String>) -> CmdError {
    CmdError { code: code.to_string(), detail: detail.into() }
}

fn parallel_for(setup: &EncoderSetup) -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    default_parallel(setup.kind, cores)
}

/// Nájde ffmpeg, vyberie enkóder a otvorí pamäť analýzy.
#[tauri::command]
pub async fn init(app: AppHandle, state: State<'_, AppState>) -> Result<InitInfo, CmdError> {
    let st = state.inner().clone();
    let data_dir = app.path().app_local_data_dir().map_err(|e| err("data_dir", e.to_string()))?;
    tauri::async_runtime::spawn_blocking(move || {
        let tools = Tools::locate().map_err(|code| err(&code, ""))?;
        let setup = detect(&tools);
        let cache = Cache::open(&data_dir.join("zmensovac.sqlite")).ok().map(Arc::new);
        *st.0.tools.lock().unwrap() = Some(tools);
        *st.0.setup.lock().unwrap() = Some(setup);
        *st.0.cache.lock().unwrap() = cache;
        Ok(InitInfo { encoder: setup, parallel: parallel_for(&setup), quality: DEFAULT_QUALITY })
    })
    .await
    .map_err(|e| err("internal", e.to_string()))?
}

/// Prehľadá priečinky, uprace zvyšky po prerušenom behu a analyzuje videá.
#[tauri::command]
pub async fn scan(app: AppHandle, state: State<'_, AppState>, roots: Vec<String>) -> Result<ScanReport, CmdError> {
    let st = state.inner().clone();
    // počas kódovania sa nesmie upratovať – zmazali by sa rozpracované súbory
    if st.0.encoding.load(Ordering::SeqCst) {
        return Err(err("busy", ""));
    }
    if st.0.scanning.swap(true, Ordering::SeqCst) {
        return Err(err("busy", ""));
    }
    st.0.scan_cancel.store(false, Ordering::SeqCst);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let tools = st.0.tools.lock().unwrap().clone().ok_or_else(|| err("ffmpeg_missing", ""))?;
        let cache = st.0.cache.lock().unwrap().clone();
        let roots: Vec<PathBuf> = roots.iter().map(PathBuf::from).collect();
        for root in &roots {
            if !root.exists() {
                return Err(err("folder_missing", root.to_string_lossy()));
            }
        }
        let cancel = &st.0.scan_cancel;
        let on_found = |n: usize| {
            let _ = app.emit("scan-progress", ScanProgress { phase: "search", done: n, total: 0 });
        };
        let mut found = scanner::scan(&roots, cancel, &on_found);
        let recovery = if cancel.load(Ordering::Relaxed) { Vec::new() } else { recover(&found) };
        if recovery.iter().any(|a| a.kind == RecoveryKind::RestoredOriginal) {
            found = scanner::scan(&roots, cancel, &on_found);
        }
        let on_analyzed = |done: usize, total: usize| {
            if done % 5 == 0 || done == total {
                let _ = app.emit("scan-progress", ScanProgress { phase: "analyze", done, total });
            }
        };
        let (items, stats) = analyze(&tools, cache.as_deref(), &roots, &found, cancel, &on_analyzed);
        Ok(ScanReport { items, recovery, stats, cancelled: cancel.load(Ordering::Relaxed) })
    })
    .await;
    state.0.scanning.store(false, Ordering::SeqCst);
    result.map_err(|e| err("internal", e.to_string()))?
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    state.0.scan_cancel.store(true, Ordering::SeqCst);
}

/// Pre dočasné súbory treba na každom disku aspoň veľkosť najväčšieho videa × počet súbežných.
fn check_free_space(jobs: &[JobReq], parallel: usize) -> Result<(), CmdError> {
    let mut largest: HashMap<PathBuf, (u64, PathBuf)> = HashMap::new();
    for job in jobs {
        let path = Path::new(&job.path);
        let Some(dir) = path.parent() else { continue };
        let volume = path.ancestors().last().unwrap_or(dir).to_path_buf();
        let entry = largest.entry(volume).or_insert((0, dir.to_path_buf()));
        if job.size > entry.0 {
            *entry = (job.size, dir.to_path_buf());
        }
    }
    for (volume, (size, dir)) in largest {
        let count = jobs.len().min(parallel).max(1) as u64;
        let need = size.saturating_mul(count);
        if let Some(free) = sys::free_bytes(&dir) {
            if free < need {
                return Err(err("no_space", format!("{}|{}|{}", volume.to_string_lossy(), need, free)));
            }
        }
    }
    Ok(())
}

/// Spustí kódovanie vybraných videí. Priebeh chodí ako udalosti `queue-event`.
#[tauri::command]
pub fn start(app: AppHandle, state: State<'_, AppState>, jobs: Vec<JobReq>) -> Result<(), CmdError> {
    let st = state.inner().clone();
    if jobs.is_empty() {
        return Err(err("nothing_selected", ""));
    }
    if st.0.scanning.load(Ordering::SeqCst) {
        return Err(err("busy", ""));
    }
    let tools = st.0.tools.lock().unwrap().clone().ok_or_else(|| err("ffmpeg_missing", ""))?;
    let setup = (*st.0.setup.lock().unwrap()).ok_or_else(|| err("ffmpeg_missing", ""))?;
    let cfg = QueueConfig { parallel: parallel_for(&setup), quality: DEFAULT_QUALITY };
    check_free_space(&jobs, cfg.parallel)?;
    if st.0.encoding.swap(true, Ordering::SeqCst) {
        return Err(err("busy", ""));
    }
    st.0.stop.store(false, Ordering::SeqCst);
    let run_id = format!(
        "{}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
    );
    *st.0.run_id.lock().unwrap() = run_id.clone();
    let cache = st.0.cache.lock().unwrap().clone();
    let specs: Vec<JobSpec> = jobs
        .iter()
        .map(|j| JobSpec { path: PathBuf::from(&j.path), delete_original: j.delete_original, duration: j.duration })
        .collect();

    std::thread::spawn(move || {
        let emit = |event: Event| {
            if let (Some(cache), Event::JobFinished { path, output, status, code, detail, in_bytes, out_bytes, deleted, .. }) =
                (&cache, &event)
            {
                let note = if detail.is_empty() { code.clone() } else { format!("{code}: {detail}") };
                cache.log(&run_id, &LogRow {
                    status: status.clone(),
                    source: path.clone(),
                    output: output.clone(),
                    in_bytes: *in_bytes,
                    out_bytes: *out_bytes,
                    deleted: *deleted,
                    note,
                });
            }
            let _ = app.emit("queue-event", &event);
        };
        // príznak "kóduje sa" sa musí zrušiť skôr, než okno dostane udalosť o konci
        let finished = Mutex::new(None);
        queue::run(&tools, &setup, &cfg, &specs, &st.0.stop, &|event| match event {
            Event::Finished { .. } => *finished.lock().unwrap() = Some(event),
            other => emit(other),
        });
        st.0.encoding.store(false, Ordering::SeqCst);
        if let Some(event) = finished.into_inner().unwrap() {
            emit(event);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn stop(state: State<'_, AppState>) {
    state.0.stop.store(true, Ordering::SeqCst);
}

/// Uloží záznam posledného behu ako CSV. Vracia počet riadkov.
#[tauri::command]
pub fn export_log(state: State<'_, AppState>, path: String, header: String) -> Result<usize, CmdError> {
    let cache = state.0.cache.lock().unwrap().clone().ok_or_else(|| err("no_log", ""))?;
    let run_id = state.0.run_id.lock().unwrap().clone();
    let rows = cache.log_rows(&run_id);
    std::fs::write(&path, log_to_csv(&rows, &header)).map_err(|e| err("write_failed", e.to_string()))?;
    Ok(rows.len())
}
