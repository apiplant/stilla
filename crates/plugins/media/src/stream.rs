//! Playback beyond direct play (doc 06 "Streaming"): HLS made on demand,
//! one segment at a time, so seeking never waits for a whole transcode; and
//! images from inside media files (embedded covers, video frames).
//!
//! Everything made here is a cache under `<data_dir>/cache/media/`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use tokio::sync::{Mutex, Semaphore};

use crate::probe::Probe;

/// Seconds per HLS segment.
pub const SEGMENT: f64 = 6.0;
/// Longest a stream-copied segment may be (several keyframes together).
pub const MAX_SEG: f64 = 20.0;
/// Room for cached segments on disk; pruning removes the oldest beyond it.
const SEGMENT_BUDGET: u64 = 4 << 30;
/// Codecs a browser decodes without help, so their packets can be copied
/// instead of re-encoded.
const COPY_VIDEO: [&str; 1] = ["h264"];
const COPY_AUDIO: [&str; 2] = ["aac", "mp3"];

/// ffmpeg runs at a time (segments and images together).
static FFMPEG: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(3));

/// Probes by cache key, so the playlist request of every seek does not
/// re-run ffprobe. Small: one entry per file served.
static PROBES: LazyLock<Mutex<HashMap<String, Probe>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Whether h264_nvenc opens at all, checked once with a tiny encode.
static NVENC: tokio::sync::OnceCell<bool> = tokio::sync::OnceCell::const_new();

/// Keyframe scans already running, so a file is scanned at most once.
static SCANNING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Who is already making a segment: further requests for the same one wait
/// on the same lock instead of encoding it twice.
static INFLIGHT: LazyLock<Mutex<HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// One prune at a time, and not more often than this.
static PRUNE: LazyLock<Mutex<Option<std::time::Instant>>> = LazyLock::new(|| Mutex::new(None));

async fn nvenc_ok() -> bool {
    *NVENC
        .get_or_init(|| async {
            let mut cmd = tokio::process::Command::new("ffmpeg");
            cmd.args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=rate=8:size=256x256:duration=0.5",
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-f",
                "null",
                "-",
            ]);
            // The null muxer writes nothing, so this is a status check, not
            // a run(): segments must produce bytes but this must not.
            let ok = cmd
                .kill_on_drop(true)
                .status()
                .await
                .map(|s| s.success())
                .unwrap_or(false);
            tracing::info!(
                "segment encoder: {}",
                ok.then_some("h264_nvenc").unwrap_or("libx264")
            );
            ok
        })
        .await
}

/// The probe of a file, cached by [`key`]; ffprobe only on a miss.
pub async fn probe_of(host: &Path) -> Option<Probe> {
    let k = key(host);
    if let Some(p) = PROBES.lock().await.get(&k) {
        return Some(p.clone());
    }
    let h = host.to_owned();
    let p = tokio::task::spawn_blocking(move || crate::probe::ffprobe(&h))
        .await
        .ok()
        .flatten()?;
    PROBES.lock().await.entry(k).or_insert_with(|| p.clone());
    Some(p)
}

/// Kick the packet scan for a file's keyframe times off in the background
/// (once per process): the next session that opens the file can cut copied
/// segments instead of transcoding them.
pub fn scan_keyframes(data_dir: &Path, host: &Path) {
    let dir = cache_dir(data_dir).join("hls").join(key(host));
    let file = dir.join("kfs.json");
    if file.exists() {
        return;
    }
    let host = host.to_owned();
    let _ = data_dir;
    tokio::spawn(async move {
        let watch = dir.join("kfs.json").display().to_string();
        if !SCANNING.lock().await.insert(watch.clone()) {
            return; // a scan for this file is already going
        }
        let h = host.clone();
        let kfs = tokio::task::spawn_blocking(move || {
            std::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_packets",
                    "-show_entries",
                    "packet=pts_time,flags",
                    "-of",
                    "csv=p=0",
                ])
                .arg(&h)
                .output()
                .ok()
                .map(|out| {
                    String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .filter_map(|l| {
                            let mut f = l.split(',');
                            let ts = f.next()?.parse::<f64>().ok()?;
                            let flags = f.next().unwrap_or("");
                            flags.contains('K').then_some(ts)
                        })
                        .collect::<Vec<f64>>()
                })
        })
        .await
        .ok()
        .flatten();
        SCANNING.lock().await.remove(&watch);
        let Some(kfs) = kfs else {
            return;
        };
        if kfs.len() < 2 {
            return; // too few keyframes to cut on: let it transcode
        }
        let json = match serde_json::to_vec(&kfs) {
            Ok(j) => j,
            Err(_) => return,
        };
        if tokio::fs::create_dir_all(&dir).await.is_ok() {
            let tmp = dir.join(format!("kfs.json.{}.tmp", std::process::id()));
            if tokio::fs::write(&tmp, &json).await.is_ok() {
                let _ = tokio::fs::rename(&tmp, &dir.join("kfs.json")).await;
            }
        }
    });
}

/// The keyframe times so far: the cache, or nothing yet.
async fn cached_keyframes(dir: &Path) -> Option<Vec<f64>> {
    let b = tokio::fs::read(dir.join("kfs.json")).await.ok()?;
    serde_json::from_slice(&b).ok()
}

/// Keyframe-aligned cut points (start, end) for stream-copying a file: each
/// segment begins on a keyframe the decoder can start at, and runs the
/// shortest number of keyframes that reaches [`SEGMENT`]. `None` when the
/// file's keyframes are too sparse to cut without long segments.
fn copy_plan(kfs: &[f64], duration: f64) -> Option<Vec<(f64, f64)>> {
    let mut bounds = kfs.to_vec();
    bounds.retain(|t| *t >= 0.0 && *t <= duration);
    if bounds.first().is_none_or(|t| *t > 0.01) {
        bounds.insert(0, 0.0); // the head only decodes from here
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < bounds.len() - 1 {
        let start = bounds[i];
        let mut j = i + 1;
        while j < bounds.len() - 1 && bounds[j] - start < SEGMENT {
            j += 1;
        }
        let end = bounds[j];
        if end - start > MAX_SEG {
            return None; // a keyframe gap too big to sit through on seek
        }
        out.push((start, end));
        i = j;
    }
    // A tail below one segment is still a segment (the file's last frames).
    let end = bounds[bounds.len() - 1].max(duration);
    if end > out.last()?.1 + 0.001 {
        out.push((out.last()?.1, end));
    }
    (!out.is_empty()).then_some(out)
}

/// Prune cached segments to [`SEGMENT_BUDGET`], keeping the newest. Runs
/// rarely: at most every ten minutes, and only after fresh encodes.
fn prune(data_dir: PathBuf) {
    tokio::spawn(async move {
        let mut last = PRUNE.lock().await;
        if let Some(at) = *last {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return;
            }
        }
        *last = Some(std::time::Instant::now());
        drop(last);
        let now = std::time::SystemTime::now();
        let mut files = Vec::new();
        let mut total = 0u64;
        let root = cache_dir(&data_dir).join("hls");
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|e| e == "ts") {
                    if let Ok(m) = e.metadata() {
                        total += m.len();
                        let age = m
                            .modified()
                            .ok()
                            .map(|t| t.duration_since(now).unwrap_or_default());
                        if !matches!(age, Some(d) if d.as_secs() < 600) {
                            files.push((m.modified().ok(), p, m.len()));
                        }
                    }
                }
            }
        }
        if total <= SEGMENT_BUDGET {
            return;
        }
        files.sort_by_key(|(t, _, _)| *t);
        let mut over = total - SEGMENT_BUDGET;
        let mut removed = HashSet::new();
        for (_, p, len) in files {
            if over == 0 {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                removed.insert(p.parent().map(|d| d.to_path_buf()));
                over = over.saturating_sub(len);
            }
        }
        if !removed.is_empty() {
            tracing::info!(freed = removed.len(), "pruned hls segment cache");
        }
    });
}

pub fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("media")
}

/// A cache key for a file as it is now (path, size, mtime).
pub fn key(host: &Path) -> String {
    let meta = std::fs::metadata(host).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    crate::scan::id(&format!("{}|{size}|{mtime}", host.display()))
}

/// The media playlist for a file of `duration` seconds; segment URLs are
/// made by `url(n)`. `plan` gives keyframe-aligned cut points (start, end)
/// for stream-copied segments; without it the file is cut on a fixed grid.
pub fn playlist(
    duration: f64,
    plan: Option<&[(f64, f64)]>,
    url: impl Fn(usize) -> String,
) -> String {
    let n = plan
        .map(|p| p.len())
        .unwrap_or_else(|| (duration / SEGMENT).ceil().max(1.0) as usize);
    let target = plan
        .map(|p| {
            p.iter()
                .map(|(s, e)| (e - s).ceil() as u32)
                .max()
                .unwrap_or(1)
        })
        .unwrap_or(SEGMENT.ceil() as u32)
        + 1;
    let mut out = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
    );
    for i in 0..n {
        let len = plan
            .map(|p| p[i].1 - p[i].0)
            .unwrap_or((duration - i as f64 * SEGMENT).min(SEGMENT));
        out.push_str(&format!("#EXTINF:{len:.3},\n{}\n", url(i)));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out
}

async fn run(mut cmd: tokio::process::Command) -> std::io::Result<Vec<u8>> {
    let _slot = FFMPEG.acquire().await.map_err(std::io::Error::other)?;
    let out = cmd.kill_on_drop(true).output().await?;
    if !out.status.success() || out.stdout.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
        return Err(std::io::Error::other(format!("ffmpeg failed: {tail}")));
    }
    Ok(out.stdout)
}

/// Segment `n` of a file as MPEG-TS (H.264 + AAC, or AAC alone), cached.
/// When the file's codecs are already browser-safe its packets are copied,
/// cut on keyframes; everything else is transcoded, NVENC when the machine
/// has a GPU, libx264 otherwise. A fresh segment primes the next one.
pub async fn segment(
    data_dir: &Path,
    host: &Path,
    n: usize,
    audio_only: bool,
    audio_stream: usize,
) -> std::io::Result<Vec<u8>> {
    segment_inner(data_dir, host, n, audio_only, audio_stream, true).await
}

async fn segment_inner(
    data_dir: &Path,
    host: &Path,
    n: usize,
    audio_only: bool,
    audio_stream: usize,
    prime: bool,
) -> std::io::Result<Vec<u8>> {
    let (bytes, more) = segment_cached(data_dir, host, n, audio_only, audio_stream).await?;
    if prime && more {
        let data_dir = data_dir.to_owned();
        let host = host.to_owned();
        tokio::spawn(async move {
            let _ = segment_cached(&data_dir, &host, n + 1, audio_only, audio_stream).await;
        });
    }
    Ok(bytes)
}

async fn segment_cached(
    data_dir: &Path,
    host: &Path,
    n: usize,
    audio_only: bool,
    audio_stream: usize,
) -> std::io::Result<(Vec<u8>, bool)> {
    let probe = probe_of(host).await;
    let ac = probe.as_ref().and_then(|p| p.acodec.as_deref());
    let width = probe.as_ref().and_then(|p| p.width).unwrap_or(0);
    let plan = if audio_only {
        None
    } else {
        plan_of(data_dir, host, std::time::Duration::from_millis(300)).await
    };
    let mode = if audio_only {
        "aud"
    } else if plan.is_some() {
        "copy"
    } else {
        // Regenerate segments made with the old NV12 conversion.
        "enc-v2"
    };
    let dir = cache_dir(data_dir)
        .join("hls")
        .join(key(host))
        .join(format!("a{audio_stream}"))
        .join(mode);
    let file = dir.join(format!("{n}.ts"));
    // Others asking for the same segment wait here instead of encoding it
    // again (the player and the priming task race each other).
    let making = {
        let mut m = INFLIGHT.lock().await;
        m.entry(file.display().to_string())
            .or_insert_with(|| std::sync::Arc::new(Mutex::new(())))
            .clone()
    };
    {
        let guard = making.lock().await;
        if let Ok(b) = tokio::fs::read(&file).await {
            return Ok((b, false));
        }
        let bytes = match &plan {
            // Copy: the file can play as it is, so just cut it on keyframes.
            // A cut that fails anyway (misreported codec, odd file) encodes
            // the same span, so the playlist still tells the truth.
            Some(p) => {
                let span = p.get(n).copied().ok_or_else(|| {
                    std::io::Error::other(format!("segment {n} is beyond the playlist"))
                })?;
                match copy_segment(host, span, audio_stream, false).await {
                    Some(b) => b,
                    None => {
                        video_segment(host, span.0, span.1 - span.0, audio_stream, width).await?
                    }
                }
            }
            None => {
                let start = n as f64 * SEGMENT;
                if audio_only {
                    audio_segment(host, start, SEGMENT, audio_stream, ac).await?
                } else {
                    video_segment(host, start, SEGMENT, audio_stream, width).await?
                }
            }
        };
        tokio::fs::create_dir_all(&dir).await?;
        let tmp = dir.join(format!("{n}.ts.tmp"));
        tokio::fs::write(&tmp, &bytes).await?;
        tokio::fs::rename(&tmp, &file).await?;
        drop(guard);
        {
            let mut m = INFLIGHT.lock().await;
            if std::sync::Arc::strong_count(&making) == 1 {
                m.remove(&file.display().to_string());
            }
        }
        prune(data_dir.to_owned());
        let more = match &plan {
            Some(p) => n + 1 < p.len(),
            None => probe
                .as_ref()
                .and_then(|p| p.duration)
                .is_some_and(|d| (n + 1) as f64 * SEGMENT < d),
        };
        Ok((bytes, more))
    }
}

/// Whether the file's packets can play as they are, so segments can be cut
/// instead of re-encoded: browser-safe codecs and a keyframe index that
/// makes the cuts accurate. The index is scanned in the background on
/// demand, so the first playlist request only waits `wait` for it.
pub async fn plan_of(
    data_dir: &Path,
    host: &Path,
    wait: std::time::Duration,
) -> Option<Vec<(f64, f64)>> {
    let p = probe_of(host).await?;
    let safe = COPY_VIDEO.contains(&p.vcodec.as_deref().unwrap_or(""))
        && COPY_AUDIO.contains(&p.acodec.as_deref().unwrap_or(""));
    if !safe {
        return None;
    }
    let dir = cache_dir(data_dir).join("hls").join(key(host));
    if cached_keyframes(&dir).await.is_none() {
        // Nothing yet: start the scan and give it a moment. Whoever plays
        // meanwhile gets transcoded segments (a consistent playlist of its
        // own); the next session gets the cheap copy path.
        scan_keyframes(data_dir, host);
        let until = std::time::Instant::now() + wait;
        while std::time::Instant::now() < until {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            if let Some(kfs) = cached_keyframes(&dir).await {
                return copy_plan(&kfs, p.duration?);
            }
        }
        return None;
    }
    let kfs = cached_keyframes(&dir).await.unwrap_or_default();
    copy_plan(&kfs, p.duration?)
}

/// OK when the packets came out; a failed cut tells the caller to encode.
async fn copy_segment(
    host: &Path,
    span: (f64, f64),
    audio_stream: usize,
    audio_only: bool,
) -> Option<Vec<u8>> {
    let (start, dur) = (span.0, span.1 - span.0);
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}")]);
    cmd.arg("-i").arg(host);
    cmd.args([
        "-t",
        &format!("{dur:.3}"),
        "-c",
        "copy",
        "-avoid_negative_ts",
        "disabled",
        "-output_ts_offset",
        &format!("{start:.3}"),
        "-muxdelay",
        "0",
        "-f",
        "mpegts",
        "pipe:1",
    ]);
    if audio_only {
        cmd.args(["-vn", "-map", &format!("0:a:{audio_stream}")]);
        // AAC copies; anything else is told to the caller to encode.
        // (Only reached through [`audio_segment`].)
    } else {
        cmd.args([
            "-map",
            "0:v:0",
            "-map",
            &format!("0:a:{audio_stream}?"),
            "-sn",
        ]);
    }
    run(cmd).await.ok()
}

/// The audio alone: copied straight through when it is AAC (music almost
/// never reaches HLS, but other audio streams may); re-encoded otherwise.
async fn audio_segment(
    host: &Path,
    start: f64,
    dur: f64,
    audio_stream: usize,
    acodec: Option<&str>,
) -> std::io::Result<Vec<u8>> {
    if acodec == Some("aac") {
        if let Some(b) = copy_segment(host, (start, start + dur), audio_stream, true).await {
            return Ok(b);
        }
    }
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}")]);
    cmd.arg("-i").arg(host);
    cmd.args([
        "-t",
        &format!("{dur:.3}"),
        "-vn",
        "-map",
        &format!("0:a:{audio_stream}"),
        "-c:a",
        "aac",
        "-ac",
        "2",
        "-b:a",
        "160k",
        "-output_ts_offset",
        &format!("{start:.3}"),
        "-muxdelay",
        "0",
        "-f",
        "mpegts",
        "pipe:1",
    ]);
    run(cmd).await
}

/// The video (plus audio): hardware-encoded when possible, software
/// otherwise, either falling back to plain libx264 on trouble.
async fn video_segment(
    host: &Path,
    start: f64,
    dur: f64,
    audio_stream: usize,
    width: u32,
) -> std::io::Result<Vec<u8>> {
    let scale_filter = if width > 1920 || width == 0 {
        // width unknown: keep the generic scaler as a safe default.
        Some("scale='min(1920,iw)':-2")
    } else {
        None // already within 1920 wide: just make the pixel format safe
    };
    let build = |hwaccel: bool, nvenc: bool| {
        let mut cmd = tokio::process::Command::new("ffmpeg");
        cmd.arg("-nostdin").arg("-v").arg("error");
        if hwaccel {
            cmd.args(["-hwaccel", "cuda"]);
        }
        cmd.args(["-ss", &format!("{start:.3}")]);
        cmd.arg("-i").arg(host);
        cmd.args([
            "-t",
            &format!("{dur:.3}"),
            "-map",
            "0:v:0",
            "-map",
            &format!("0:a:{audio_stream}?"),
            "-sn",
        ]);
        if nvenc {
            cmd.args([
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                "23",
            ]);
        } else {
            cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"]);
        }
        if let Some(sf) = scale_filter {
            cmd.args(["-vf", sf]);
        }
        // Converting CUDA-decoded 10-bit frames directly to NV12 can corrupt
        // the right edge. Planar 8-bit output works with both H.264 encoders.
        cmd.args(["-pix_fmt", "yuv420p"]);
        cmd.args([
            "-force_key_frames",
            "expr:gte(t,0)",
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-b:a",
            "160k",
            "-output_ts_offset",
            &format!("{start:.3}"),
            "-muxdelay",
            "0",
            "-f",
            "mpegts",
            "pipe:1",
        ]);
        cmd
    };
    let nv = nvenc_ok().await;
    match run(build(nv, nv)).await {
        Ok(b) => Ok(b),
        Err(e) if nv => run(build(false, false)).await.map_err(|_| e),
        Err(e) => Err(e),
    }
}

/// A JPEG from inside a media file: its embedded cover, or a frame from
/// about a tenth of the way in. Cached; `None` when there is none.
pub async fn image(
    data_dir: &Path,
    host: &Path,
    frame: bool,
    duration: Option<f64>,
    full: bool,
) -> Option<Vec<u8>> {
    let dir = cache_dir(data_dir).join("art");
    let file = dir.join(format!(
        "{}-{}{}.jpg",
        key(host),
        if frame { "f" } else { "c" },
        if full { "-full" } else { "" }
    ));
    if let Ok(b) = tokio::fs::read(&file).await {
        return Some(b);
    }
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin"]);
    if frame {
        let at = duration.map(|d| (d / 10.0).min(120.0)).unwrap_or(1.0);
        cmd.args(["-ss", &format!("{at:.2}")]);
    }
    cmd.arg("-i").arg(host);
    if frame {
        cmd.args(["-frames:v", "1", "-vf", "scale=640:-2"]);
    } else {
        // HEIF from phones is a grid of tiles: let ffmpeg pick the composed
        // picture rather than the first tile.
        let heif = host
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| crate::photos::HEIF.contains(&e.to_ascii_lowercase().as_str()));
        if !heif {
            cmd.args(["-map", "0:v:0"]);
        }
        cmd.args([
            "-an",
            "-frames:v",
            "1",
            "-vf",
            if full {
                "scale='min(2560,iw)':-2"
            } else {
                "scale='min(800,iw)':-2"
            },
        ]);
    }
    cmd.args(["-f", "mjpeg", "pipe:1"]);
    let bytes = run(cmd).await.ok()?;
    let _ = tokio::fs::create_dir_all(&dir).await;
    let _ = tokio::fs::write(&file, &bytes).await;
    Some(bytes)
}

/// A camera RAW's own preview (`photos::raw_preview`), cached; scaled
/// down for tiles unless `full`.
pub fn raw_preview(data_dir: &Path, host: &Path, full: bool) -> Option<Vec<u8>> {
    let dir = cache_dir(data_dir).join("art");
    let file = dir.join(format!(
        "{}-r{}.jpg",
        key(host),
        if full { "-full" } else { "" }
    ));
    if let Ok(b) = std::fs::read(&file) {
        return Some(b);
    }
    let jpeg = crate::photos::raw_preview(host)?;
    let out = if full {
        jpeg
    } else {
        // Through ffmpeg, to a tile's size.
        let mut child = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "mjpeg",
                "-i",
                "pipe:0",
                "-frames:v",
                "1",
                "-vf",
                "scale='min(800,iw)':-2",
                "-f",
                "mjpeg",
                "pipe:1",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let writer = std::thread::spawn(move || {
            use std::io::Write;
            let _ = stdin.write_all(&jpeg);
        });
        let output = child.wait_with_output().ok()?;
        let _ = writer.join();
        if !output.status.success() || output.stdout.is_empty() {
            return None;
        }
        output.stdout
    };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&file, &out);
    Some(out)
}

/// Subtitles as WebVTT (from `.srt`, `.ass` …), for `<track>`.
pub async fn vtt(host: &Path) -> Option<Vec<u8>> {
    if host
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vtt"))
    {
        return tokio::fs::read(host)
            .await
            .ok()
            .map(|b| crate::tracks::to_utf8(&b));
    }
    if host
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("srt"))
    {
        // Read here, not by ffmpeg: many SRTs are not UTF-8.
        let b = tokio::fs::read(host).await.ok()?;
        return Some(
            crate::tracks::srt_to_vtt(&String::from_utf8_lossy(&crate::tracks::to_utf8(&b)))
                .into_bytes(),
        );
    }
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-i"])
        .arg(host)
        .args(["-f", "webvtt", "pipe:1"]);
    run(cmd).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlists_cover_the_whole_file() {
        let p = playlist(13.5, None, |i| format!("seg{i}"));
        assert!(p.contains(
            "#EXTINF:6.000,\nseg0\n#EXTINF:6.000,\nseg1\n#EXTINF:1.500,\nseg2\n#EXT-X-ENDLIST"
        ));
    }

    #[test]
    fn playlists_follow_the_copy_plan() {
        let plan = vec![(0.0, 10.4), (10.4, 20.8), (20.8, 24.0)];
        let p = playlist(24.0, Some(&plan), |i| format!("seg{i}"));
        assert!(p.contains("#EXT-X-TARGETDURATION:12"));
        assert!(p.contains("#EXTINF:10.400,\nseg0\n#EXTINF:10.400,\nseg1\n#EXTINF:3.200,\nseg2"));
    }

    #[test]
    fn copy_segments_start_on_keyframes() {
        // Keyframes every ~10.4s: plan segments group the least number of
        // keyframes that reaches a segment, all starting on one; the file's
        // remainder past the last keyframe is a short tail.
        let kfs: Vec<f64> = (0..12).map(|i| i as f64 * 10.4166).collect();
        let plan = copy_plan(&kfs, 120.0).unwrap();
        assert_eq!(plan[0].0, 0.0);
        let (tail, body) = plan.split_last().unwrap();
        assert!(
            body.iter()
                .all(|(s, e)| e - s + 0.01 >= SEGMENT && e - s <= MAX_SEG + 0.01)
        );
        assert!(tail.1 >= 120.0 - 0.01);
        // Dense keyframes: cuts land on the same six-second grid.
        let kfs: Vec<f64> = (0..40).map(|i| i as f64 * 3.0).collect();
        let plan = copy_plan(&kfs, 117.0).unwrap();
        assert_eq!(plan[0], (0.0, 6.0));
        assert_eq!(plan[1], (6.0, 12.0));
        // Keyframes too far apart: copy refused, the encoder handles it.
        assert!(copy_plan(&[0.0, 60.0], 120.0).is_none());
    }
}
