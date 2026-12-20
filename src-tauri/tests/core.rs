//! Core tests on videos generated with ffmpeg.
//! The most important rule: no test may end with the original being lost.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;
use shrinkmyvideos_lib::analyze::analyze;
use shrinkmyvideos_lib::cache::Cache;
use shrinkmyvideos_lib::encoder::{build_args, detect, detect_all, EncoderSetup};
use shrinkmyvideos_lib::finalize::{finalize, CrashPoint, Outcome, Plan};
use shrinkmyvideos_lib::probe::{probe, VideoInfo};
use shrinkmyvideos_lib::queue::{self, Event, JobSpec, QueueConfig, Summary};
use shrinkmyvideos_lib::recovery::{recover, RecoveryKind};
use shrinkmyvideos_lib::scanner::{self, ScanResult};
use shrinkmyvideos_lib::sys;
use shrinkmyvideos_lib::tools::Tools;

// ---------------------------------------------------------------- helpers

fn tools() -> &'static Tools {
    static TOOLS: OnceLock<Tools> = OnceLock::new();
    TOOLS.get_or_init(|| Tools::locate().expect("ffmpeg and ffprobe must be available"))
}

fn setup() -> EncoderSetup {
    static SETUP: OnceLock<EncoderSetup> = OnceLock::new();
    *SETUP.get_or_init(|| detect(tools()))
}

/// A graphics card allows only a limited number of concurrent encodes – tests encode one at a time.
fn encoder_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn ffmpeg(args: &[&str], out: &Path) {
    let status = Command::new(&tools().ffmpeg)
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .arg(out)
        .stdin(Stdio::null())
        .status()
        .expect("ffmpeg did not start");
    assert!(status.success(), "generating the test video failed: {}", out.display());
}

/// A noisy picture: it is large in high-quality H.264, so HEVC is reliably smaller.
fn picture(size: &str, secs: u32) -> String {
    format!("testsrc2=s={size}:r=30:d={secs},noise=alls=12:allf=t")
}

fn tone(secs: u32) -> String {
    format!("sine=frequency=440:sample_rate=48000:duration={secs}")
}

fn gen_h264(out: &Path, secs: u32) {
    ffmpeg(
        &["-f", "lavfi", "-i", &picture("1280x720", secs), "-f", "lavfi", "-i", &tone(secs),
          "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"],
        out,
    );
}

fn info_of(path: &Path) -> VideoInfo {
    probe(tools(), path).unwrap_or_else(|| panic!("ffprobe could not read {}", path.display()))
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

fn scan_dir(dir: &Path) -> ScanResult {
    scanner::scan(&[dir.to_path_buf()], &no_cancel(), &|_| {})
}

fn job(path: &Path, delete_original: bool) -> JobSpec {
    JobSpec { path: path.to_path_buf(), delete_original, duration: info_of(path).duration }
}

fn run_jobs(jobs: &[JobSpec]) -> (Summary, Vec<Event>) {
    let _guard = encoder_lock();
    let events = Mutex::new(Vec::new());
    let summary = queue::run(tools(), &setup(), &QueueConfig { parallel: 2, quality: 23 }, jobs, &no_cancel(), &|e| {
        events.lock().unwrap().push(e)
    });
    (summary, events.into_inner().unwrap())
}

/// (status, code) of the job at the given index
fn result_of(events: &[Event], job_id: usize) -> (String, String) {
    events
        .iter()
        .find_map(|e| match e {
            Event::JobFinished { id, status, code, .. } if *id == job_id => Some((status.clone(), code.clone())),
            _ => None,
        })
        .expect("the job has no result")
}

fn names(dir: &Path) -> Vec<String> {
    let mut list: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    list.sort();
    list
}

fn assert_no_leftovers(dir: &Path) {
    for name in names(dir) {
        assert!(!name.contains(".hevcpart") && !name.contains(".hevcorig"), "a temporary file was left behind: {name}");
    }
}

fn old_date(days_ago: u64) -> SystemTime {
    // whole seconds, so the comparison does not depend on file system precision
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - days_ago * 86_400)
}

// ---------------------------------------------------------------- scanner and analysis

#[test]
fn scanner_skips_system_and_cache_folders() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let keep = ["Dovolenka/P1000123.MOV", "Dovolenka/klip č1 (2).mp4", "kamera/00012.MTS", "stare.AVI"];
    let skip = [
        "$RECYCLE.BIN/zmazane.mp4",
        "System Volume Information/x.mp4",
        ".Trashes/501/y.mov",
        ".Spotlight-V100/z.mp4",
        ".fseventsd/q.mp4",
        "Projekt/Adobe Premiere Pro Video Previews/Seq.PRV/Rendered - 1f.mpeg",
        "Projekt/Adobe Premiere Pro Auto-Save/a.mp4",
        "Projekt/Media Cache Files/b.mp4",
        "Projekt/Media Cache/c.mp4",
        "Projekt/Peak Files/d.mp4",
        "Dovolenka/._P1000123.MOV",
        "Dovolenka/Rendered - 77.mpeg",
        "Dovolenka/poznamky.txt",
    ];
    for rel in keep.iter().chain(skip.iter()) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"x").unwrap();
    }
    let found = scan_dir(root);
    let mut got: Vec<String> = found
        .videos
        .iter()
        .map(|v| v.path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
        .collect();
    got.sort();
    let mut want: Vec<String> = keep.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn analysis_marks_what_not_to_offer_and_uses_cache() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    gen_h264(&dir.join("bezne.mp4"), 2);
    gen_h264(&dir.join("s kopiou.mp4"), 2);
    fs::write(dir.join("s kopiou_HEVC.mp4"), b"x").unwrap();
    fs::write(dir.join("pokazene.mp4"), b"toto nie je video").unwrap();
    ffmpeg(&["-f", "lavfi", "-i", &picture("640x360", 2), "-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error"],
           &dir.join("uz hevc.mp4"));
    ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=4", "-c:v", "libx264", "-b:v", "300k", "-pix_fmt", "yuv420p"],
           &dir.join("z internetu.mp4"));
    ffmpeg(&["-f", "lavfi", "-i", &picture("640x360", 1), "-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"],
           &dir.join("strih.mov"));

    let cache = Cache::in_memory().unwrap();
    let roots = [dir.to_path_buf()];
    let found = scan_dir(dir);
    let (items, stats) = analyze(tools(), Some(&cache), &roots, &found, &no_cancel(), &|_, _| {});
    // the "_HEVC" file is itself in the list as unreadable (a test stand-in), hence 7 items
    assert_eq!(items.len(), 7);
    assert_eq!(stats.from_cache, 0);
    let by_name = |name: &str| items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("missing {name}"));

    let normal = by_name("bezne.mp4");
    assert!(normal.offer && normal.checked && normal.note.is_none());
    assert_eq!(normal.codec, "h264");
    assert!(normal.est_size < normal.size);

    let copy = by_name("s kopiou.mp4");
    assert!(
        copy.offer && !copy.checked && copy.note.as_deref() == Some("has_hevc_copy"),
        "a video with an _HEVC copy is offered but not checked"
    );

    let broken = by_name("pokazene.mp4");
    assert!(!broken.offer && broken.note.as_deref() == Some("unreadable"));

    let hevc = by_name("uz hevc.mp4");
    assert!(!hevc.offer && hevc.note.as_deref() == Some("already_hevc"));

    let web = by_name("z internetu.mp4");
    assert!(web.offer && !web.checked, "a low-bitrate video is offered but not checked");
    assert_eq!(web.note.as_deref(), Some("low_bitrate"));

    let prores = by_name("strih.mov");
    assert!(prores.offer && prores.ten_bit);
    assert_eq!(prores.warning.as_deref(), Some("prores"));

    // second run: everything readable comes from the cache
    let (again, stats) = analyze(tools(), Some(&cache), &roots, &found, &no_cancel(), &|_, _| {});
    assert_eq!(again.len(), 7);
    assert_eq!(stats.from_cache, 5);
    assert_eq!(stats.probed, 2, "unreadable files are not cached");
}

// ---------------------------------------------------------------- encoding and swap

#[test]
fn keep_copy_creates_hevc_file_next_to_original() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("P1000123.mp4");
    gen_h264(&src, 3);
    let before = fs::read(&src).unwrap();

    let (summary, events) = run_jobs(&[job(&src, false)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!((summary.ok, summary.errors), (1, 0));
    assert_eq!(summary.freed_bytes, 0, "the original stayed, no space was freed");

    assert_eq!(fs::read(&src).unwrap(), before, "the original must not change");
    let copy = tmp.path().join("P1000123_HEVC.mp4");
    let new = info_of(&copy);
    assert_eq!(new.codec, "hevc");
    assert_eq!(new.pix_fmt, "yuv420p");
    assert_eq!(new.audio_codec, "aac");
    assert!(fs::metadata(&copy).unwrap().len() < (before.len() as f64 * 0.9) as u64);
    assert_no_leftovers(tmp.path());
}

#[test]
fn delete_original_keeps_name_dates_and_uncompressed_audio() {
    let tmp = TempDir::new().unwrap();
    // diacritics, spaces, parentheses, uppercase extension; MOV with uncompressed audio as from a GH5
    let src = tmp.path().join("Počiatok klip č1 (2).MOV");
    ffmpeg(
        &["-f", "lavfi", "-i", &picture("1280x720", 3), "-f", "lavfi", "-i", &tone(3),
          "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16be", "-shortest"],
        &src,
    );
    let created = old_date(400);
    let modified = old_date(300);
    sys::set_times(&src, Some(created), Some(modified)).unwrap();
    let in_bytes = fs::metadata(&src).unwrap().len();
    let duration = info_of(&src).duration;

    let (summary, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!(summary.ok, 1);

    assert_eq!(names(tmp.path()), vec!["Počiatok klip č1 (2).MOV".to_string()], "only one file, with the original name, should remain");
    let new = info_of(&src);
    assert_eq!(new.codec, "hevc");
    assert_eq!(new.audio_codec, "pcm_s16be", "audio in MOV is copied unchanged");
    assert!((new.duration - duration).abs() <= 1.5);
    let meta = fs::metadata(&src).unwrap();
    assert!(meta.len() < (in_bytes as f64 * 0.9) as u64);
    assert_eq!(meta.modified().unwrap(), modified, "modification date");
    #[cfg(windows)]
    assert_eq!(meta.created().unwrap(), created, "creation date");
    assert_eq!(summary.freed_bytes, in_bytes - meta.len());
}

#[test]
fn ten_bit_sources_stay_ten_bit() {
    let tmp = TempDir::new().unwrap();
    let h264 = tmp.path().join("vlog 10bit.mp4");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1280x720", 2), "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p10le"], &h264);
    let prores = tmp.path().join("prores 422.mov");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1280x720", 2), "-f", "lavfi", "-i", &tone(2),
             "-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le", "-c:a", "pcm_s24le", "-shortest"], &prores);
    assert!(info_of(&h264).ten_bit() && info_of(&prores).ten_bit());

    let (summary, events) = run_jobs(&[job(&h264, true), job(&prores, true)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!(result_of(&events, 1).0, "ok");
    assert_eq!(summary.ok, 2);
    for path in [&h264, &prores] {
        let new = info_of(path);
        assert_eq!(new.codec, "hevc");
        assert_eq!(new.pix_fmt, "yuv420p10le", "{}", path.display());
    }
    assert_eq!(info_of(&prores).audio_codec, "pcm_s24le");
    assert_no_leftovers(tmp.path());
}

#[test]
fn other_containers_go_to_mp4() {
    let tmp = TempDir::new().unwrap();
    let mts = tmp.path().join("00012.MTS");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1280x720", 3), "-f", "lavfi", "-i", &tone(3),
             "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", "-c:a", "ac3", "-shortest", "-f", "mpegts"], &mts);
    let avi = tmp.path().join("stare.avi");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1280x720", 3), "-f", "lavfi", "-i", &tone(3),
             "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le", "-shortest"], &avi);

    let (summary, events) = run_jobs(&[job(&mts, true), job(&avi, true)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!(result_of(&events, 1).0, "ok");
    assert_eq!(summary.ok, 2);
    assert_eq!(names(tmp.path()), vec!["00012.mp4".to_string(), "stare.mp4".to_string()]);
    assert_eq!(info_of(&tmp.path().join("00012.mp4")).audio_codec, "ac3", "AC3 is copied");
    assert_eq!(info_of(&tmp.path().join("stare.mp4")).audio_codec, "aac", "uncompressed audio becomes AAC in MP4");
}

#[test]
fn already_hevc_is_skipped() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("hotove.mp4");
    ffmpeg(&["-f", "lavfi", "-i", &picture("640x360", 2), "-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error"], &src);
    let before = fs::read(&src).unwrap();
    let (summary, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0), ("skipped".to_string(), "already_hevc".to_string()));
    assert_eq!(summary.skipped, 1);
    assert_eq!(fs::read(&src).unwrap(), before);
    assert_no_leftovers(tmp.path());
}

#[test]
fn existing_target_is_never_overwritten() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("klip.mp4");
    gen_h264(&src, 2);
    let taken = tmp.path().join("klip_HEVC.mp4");
    fs::write(&taken, b"cudzie data").unwrap();
    // keeping the original: the new video gets the next free name, the existing copy stays as it was
    let (_, events) = run_jobs(&[job(&src, false)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!(fs::read(&taken).unwrap(), b"cudzie data");
    let second = tmp.path().join("klip_HEVC_2.mp4");
    assert_eq!(probe(tools(), &second).unwrap().codec, "hevc");
    assert!(src.exists(), "the original must stay");
    // and once more: `_HEVC_3`, nothing overwritten
    let second_bytes = fs::read(&second).unwrap();
    let (_, events) = run_jobs(&[job(&src, false)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert!(tmp.path().join("klip_HEVC_3.mp4").exists());
    assert_eq!(fs::read(&second).unwrap(), second_bytes);
    assert_no_leftovers(tmp.path());
}

#[test]
fn replacing_never_overwrites_a_different_existing_file() {
    let tmp = TempDir::new().unwrap();
    // `klip.avi` would be replaced by `klip.mp4`, but that name belongs to another file
    let src = tmp.path().join("klip.avi");
    gen_h264(&src, 2);
    let taken = tmp.path().join("klip.mp4");
    fs::write(&taken, b"cudzie data").unwrap();
    let before = fs::read(&src).unwrap();
    let (_, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0), ("skipped".to_string(), "target_exists".to_string()));
    assert_eq!(fs::read(&taken).unwrap(), b"cudzie data");
    assert_eq!(fs::read(&src).unwrap(), before);
}

#[test]
fn video_with_a_copy_can_still_replace_its_original() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("klip.mp4");
    gen_h264(&src, 2);
    let copy = tmp.path().join("klip_HEVC.mp4");
    fs::write(&copy, b"cudzie data").unwrap();
    let (_, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0).0, "ok");
    assert_eq!(probe(tools(), &src).unwrap().codec, "hevc", "the original name now holds the new video");
    assert_eq!(fs::read(&copy).unwrap(), b"cudzie data", "the existing copy is not touched");
    assert_no_leftovers(tmp.path());
}

#[test]
fn video_that_would_not_shrink_keeps_original() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("z internetu.mp4");
    // an already heavily compressed video – re-encoding would not make it smaller
    ffmpeg(&["-f", "lavfi", "-i", &picture("1280x720", 4), "-c:v", "libx264", "-preset", "veryslow", "-b:v", "150k", "-pix_fmt", "yuv420p"], &src);
    let before = fs::read(&src).unwrap();
    let (summary, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0).0, "not_smaller");
    assert_eq!((summary.ok, summary.not_smaller), (0, 1));
    assert_eq!(fs::read(&src).unwrap(), before, "the original must stay untouched");
    assert_eq!(names(tmp.path()), vec!["z internetu.mp4".to_string()]);
}

#[test]
fn corrupted_source_fails_and_original_stays() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("poskodene.mp4");
    gen_h264(&src, 4);
    // overwrite the middle of the file (picture data); the header at the end stays readable
    let mut bytes = fs::read(&src).unwrap();
    let (from, to) = (bytes.len() * 3 / 10, bytes.len() * 6 / 10);
    for (i, b) in bytes[from..to].iter_mut().enumerate() {
        *b = (i * 31 % 251) as u8;
    }
    fs::write(&src, &bytes).unwrap();
    assert!(probe(tools(), &src).is_some(), "ffprobe can still read the file");

    let (summary, events) = run_jobs(&[job(&src, true)]);
    assert_eq!(result_of(&events, 0), ("error".to_string(), "ffmpeg_failed".to_string()));
    assert_eq!(summary.errors, 1);
    assert_eq!(fs::read(&src).unwrap(), bytes, "the original must stay untouched");
    assert_eq!(names(tmp.path()), vec!["poskodene.mp4".to_string()]);
}

#[test]
fn unreadable_file_is_reported_and_untouched() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("nevideo.mp4");
    fs::write(&src, b"toto nie je video").unwrap();
    let jobs = [JobSpec { path: src.clone(), delete_original: true, duration: 0.0 }];
    let (_, events) = run_jobs(&jobs);
    assert_eq!(result_of(&events, 0), ("error".to_string(), "unreadable".to_string()));
    assert_eq!(fs::read(&src).unwrap(), b"toto nie je video");
}

#[test]
fn long_paths_and_mac_style_names_work() {
    let tmp = TempDir::new().unwrap();
    // a path longer than 260 characters
    let mut dir = tmp.path().to_path_buf();
    for i in 0..10 {
        dir = dir.join(format!("priecinok s dlhym nazvom {i:02} xxxxxxxx"));
    }
    fs::create_dir_all(&dir).unwrap();
    let long = dir.join("video v hlbokom priecinku.mp4");
    assert!(long.to_string_lossy().len() > 300);
    gen_h264(&tmp.path().join("zdroj.mp4"), 2);
    fs::copy(tmp.path().join("zdroj.mp4"), &long).unwrap();
    // a name from a Mac: diacritics decomposed into a letter and a separate combining mark (NFD)
    let nfd = tmp.path().join("Poc\u{030C}iatok c\u{030C}1.mp4");
    fs::rename(tmp.path().join("zdroj.mp4"), &nfd).unwrap();

    let found = scan_dir(tmp.path());
    assert_eq!(found.videos.len(), 2);
    let (summary, events) = run_jobs(&[job(&long, true), job(&nfd, true)]);
    assert_eq!(result_of(&events, 0).0, "ok", "long path");
    assert_eq!(result_of(&events, 1).0, "ok", "name from a Mac");
    assert_eq!(summary.ok, 2);
    assert_eq!(info_of(&long).codec, "hevc");
    assert_eq!(info_of(&nfd).codec, "hevc");
    assert_no_leftovers(&dir);
    assert_no_leftovers(tmp.path());
}

// ---------------------------------------------------------------- interruption and recovery

#[test]
fn stopping_mid_encode_leaves_original_and_no_partial_file() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("dlhe.mp4");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1920x1080", 40), "-c:v", "libx264", "-preset", "ultrafast", "-crf", "20", "-pix_fmt", "yuv420p"], &src);
    let waiting = tmp.path().join("caka.mp4");
    gen_h264(&waiting, 2);
    let len = fs::metadata(&src).unwrap().len();
    let modified = fs::metadata(&src).unwrap().modified().unwrap();
    let jobs = [job(&src, true), job(&waiting, true)];

    let _guard = encoder_lock();
    let stop = AtomicBool::new(false);
    let events = Mutex::new(Vec::new());
    let part = tmp.path().join("dlhe.hevcpart.mp4");
    let saw_partial = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // wait until ffmpeg is really writing, then stop
            for _ in 0..600 {
                if fs::metadata(&part).map(|m| m.len() > 0).unwrap_or(false) {
                    saw_partial.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            stop.store(true, Ordering::SeqCst);
        });
        queue::run(tools(), &setup(), &QueueConfig { parallel: 1, quality: 23 }, &jobs, &stop, &|e| {
            events.lock().unwrap().push(e)
        });
    });
    let events = events.into_inner().unwrap();
    assert!(saw_partial.load(Ordering::SeqCst), "encoding should have had time to start");
    assert_eq!(result_of(&events, 0).0, "cancelled");
    assert_eq!(result_of(&events, 1).0, "cancelled", "the waiting video is never started");
    let meta = fs::metadata(&src).unwrap();
    assert_eq!((meta.len(), meta.modified().unwrap()), (len, modified), "the original must stay untouched");
    assert_eq!(info_of(&src).codec, "h264");
    assert_no_leftovers(tmp.path());
}

/// Closing the application while encoding: the queue is asked to stop and has cleaned up
/// by the time `stop_and_wait` returns.
#[test]
fn quitting_mid_encode_waits_for_the_partial_file_to_be_deleted() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("dlhé video.mp4");
    ffmpeg(&["-f", "lavfi", "-i", &picture("1920x1080", 40), "-c:v", "libx264", "-preset", "ultrafast", "-crf", "20", "-pix_fmt", "yuv420p"], &src);
    let len = fs::metadata(&src).unwrap().len();
    let jobs = [job(&src, true)];

    let _guard = encoder_lock();
    let stop = AtomicBool::new(false);
    let busy = AtomicBool::new(true);
    let part = tmp.path().join("dlhé video.hevcpart.mp4");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            queue::run(tools(), &setup(), &QueueConfig { parallel: 1, quality: 23 }, &jobs, &stop, &|_| {});
            busy.store(false, Ordering::SeqCst);
        });
        let mut saw_partial = false;
        for _ in 0..600 {
            if fs::metadata(&part).map(|m| m.len() > 0).unwrap_or(false) {
                saw_partial = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(saw_partial, "encoding should have had time to start");
        assert!(queue::stop_and_wait(&stop, &busy, Duration::from_secs(10)), "the queue must stop in time");
        // checked right here, before the queue thread is joined: this is the moment the application exits
        assert_no_leftovers(tmp.path());
    });
    assert_eq!(fs::metadata(&src).unwrap().len(), len, "the original must stay untouched");
    assert_eq!(info_of(&src).codec, "h264");
}

/// Encodes `src` into the temporary file the same way the job queue does, but without the swap.
fn encode_to_partial(plan: &Plan) -> VideoInfo {
    let _guard = encoder_lock();
    let info = info_of(&plan.src);
    let status = Command::new(&tools().ffmpeg)
        .args(build_args(&setup(), 23, &plan.src, &info, &plan.tmp))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    info
}

#[test]
fn crash_after_original_was_set_aside_is_recovered() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("P1000500.MOV");
    gen_h264(&src, 3);
    let before = fs::read(&src).unwrap();
    let plan = Plan::new(&src, true);
    let info = encode_to_partial(&plan);

    // "crash" between setting the original aside and moving the new video
    let outcome = finalize(tools(), &plan, &info, true, "", Some(CrashPoint::AfterBackupRename));
    assert!(matches!(outcome, Outcome::Error { code: "simulated_crash", .. }));
    assert_eq!(names(tmp.path()), vec!["P1000500.hevcorig.MOV".to_string(), "P1000500.hevcpart.MOV".to_string()]);

    // next launch: the original is restored, the unfinished file is deleted
    let actions = recover(&scan_dir(tmp.path()));
    let kinds: Vec<RecoveryKind> = actions.iter().map(|a| a.kind).collect();
    assert!(kinds.contains(&RecoveryKind::RestoredOriginal) && kinds.contains(&RecoveryKind::DeletedPartial));
    assert_eq!(names(tmp.path()), vec!["P1000500.MOV".to_string()]);
    assert_eq!(fs::read(&src).unwrap(), before, "the restored original is unchanged");
}

#[test]
fn crash_before_original_was_deleted_deletes_nothing() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("P1000501.MOV");
    gen_h264(&src, 3);
    let before = fs::read(&src).unwrap();
    let plan = Plan::new(&src, true);
    let info = encode_to_partial(&plan);

    // "crash" after moving the new video, before deleting the set-aside original
    let outcome = finalize(tools(), &plan, &info, true, "", Some(CrashPoint::AfterMove));
    assert!(matches!(outcome, Outcome::Error { code: "simulated_crash", .. }));
    let both = vec!["P1000501.MOV".to_string(), "P1000501.hevcorig.MOV".to_string()];
    assert_eq!(names(tmp.path()), both);

    // next launch: both files exist -> only a notice, nothing is deleted
    let actions = recover(&scan_dir(tmp.path()));
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].kind, RecoveryKind::LeftoverOriginal);
    assert_eq!(names(tmp.path()), both);
    assert_eq!(fs::read(tmp.path().join("P1000501.hevcorig.MOV")).unwrap(), before, "the set-aside original is unchanged");
    assert_eq!(info_of(&src).codec, "hevc");
    // the set-aside original is not offered as a video to re-encode
    assert_eq!(scan_dir(tmp.path()).videos.len(), 1);
}

#[test]
fn recovery_removes_partials_and_restores_orphaned_originals() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("a.hevcpart.mp4"), b"nedokoncene").unwrap();
    fs::write(dir.join("b.hevcorig.MTS"), b"original b").unwrap();
    fs::write(dir.join("c.hevcorig.mov"), b"original c").unwrap();
    fs::write(dir.join("c.mov"), b"nove c").unwrap();
    fs::write(dir.join("d.mp4"), b"nedotknute").unwrap();

    let actions = recover(&scan_dir(dir));
    assert_eq!(actions.len(), 3);
    assert_eq!(names(dir), vec!["b.MTS", "c.hevcorig.mov", "c.mov", "d.mp4"]);
    assert_eq!(fs::read(dir.join("b.MTS")).unwrap(), b"original b");
    assert_eq!(fs::read(dir.join("c.hevcorig.mov")).unwrap(), b"original c");
    assert_eq!(fs::read(dir.join("c.mov")).unwrap(), b"nove c");
}

#[test]
fn failed_check_never_touches_original() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("klip.mp4");
    gen_h264(&src, 3);
    let before = fs::read(&src).unwrap();
    let plan = Plan::new(&src, true);
    let mut info = info_of(&src);

    // the new video is shorter than it should be (duration is off by more than 1.5 s)
    encode_to_partial(&plan);
    info.duration += 10.0;
    let outcome = finalize(tools(), &plan, &info, true, "", None);
    assert!(matches!(outcome, Outcome::Error { code: "verify_failed", .. }));
    assert_eq!(names(tmp.path()), vec!["klip.mp4".to_string()]);

    // ffmpeg exited with an error even though the file was created
    encode_to_partial(&plan);
    let info = info_of(&src);
    let outcome = finalize(tools(), &plan, &info, false, "read error", None);
    assert_eq!(outcome, Outcome::Error { code: "ffmpeg_failed", detail: "read error".to_string() });
    assert_eq!(names(tmp.path()), vec!["klip.mp4".to_string()]);

    // the new video is not HEVC
    fs::copy(&src, &plan.tmp).unwrap();
    let outcome = finalize(tools(), &plan, &info, true, "", None);
    assert!(matches!(outcome, Outcome::Error { code: "verify_failed", .. }));
    assert_eq!(names(tmp.path()), vec!["klip.mp4".to_string()]);
    assert_eq!(fs::read(&src).unwrap(), before, "the original must stay untouched");
}

#[allow(dead_code)]
fn unused(_: PathBuf) {}

/// Every offered encoder really encodes a frame; the list is never empty, has no duplicates
/// and starts with the default encoder.
#[test]
fn offered_encoders_work_and_default_is_first() {
    let all = detect_all(tools());
    assert!(!all.is_empty(), "at least one encoder must be offered");
    assert_eq!(all[0], setup().kind, "the recommended encoder must come first");
    for (i, kind) in all.iter().enumerate() {
        assert!(!all[..i].contains(kind), "an encoder must not be offered twice");
    }
    // each offered encoder must produce a valid HEVC file
    let dir = tempfile::tempdir().unwrap();
    for kind in &all {
        let out = dir.path().join(format!("{}.mp4", kind.ffmpeg_name()));
        let status = sys::command(&tools().ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=1"])
            .args(["-c:v", kind.ffmpeg_name(), "-pix_fmt", "yuv420p", "-y"])
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success(), "{} was offered but failed to encode", kind.ffmpeg_name());
        assert_eq!(probe(tools(), &out).unwrap().codec, "hevc");
    }
}
