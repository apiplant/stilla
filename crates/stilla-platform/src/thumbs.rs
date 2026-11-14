//! Thumbnails (doc 06): made on first request and cached under
//! `<data_dir>/cache/thumbs/`, keyed by the file's etag, so an edit gets a
//! new one and an old one is simply never asked for again (the cache is
//! rebuildable; `stilla` may clear it at any time).
//!
//! Images with the `image` crate; video with `ffmpeg` and PDF with
//! `pdftoppm` when installed (feature-detected per request: missing tools
//! mean no thumbnail, not an error).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use stilla_core::{FileKind, FileMeta, Result};
use tokio::process::Command;
use tokio::sync::Semaphore;

use crate::Workspace;

/// Sizes served; a request is rounded up to one of them.
pub const SIZES: [u32; 3] = [128, 256, 512];
/// Images larger than this are not decoded for a thumbnail.
const MAX_IMAGE_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Clone)]
pub struct Thumbs {
    dir: PathBuf,
    busy: Arc<Semaphore>,
}

/// A cached thumbnail and its type.
pub struct Thumb {
    pub path: PathBuf,
    pub mime: &'static str,
}

pub fn snap(size: u32) -> u32 {
    SIZES
        .into_iter()
        .find(|s| *s >= size)
        .unwrap_or(SIZES[SIZES.len() - 1])
}

/// Whether a thumbnail can be made for this type at all.
pub fn supported(mime: &str) -> bool {
    (mime.starts_with("image/") && mime != "image/svg+xml")
        || mime.starts_with("video/")
        || mime == "application/pdf"
}

fn err(e: impl std::fmt::Display) -> stilla_core::Error {
    stilla_core::Error::Io(std::io::Error::other(format!("thumbnail: {e}")))
}

impl Thumbs {
    pub fn new(data_dir: &Path) -> Thumbs {
        Thumbs {
            dir: data_dir.join("cache").join("thumbs"),
            busy: Arc::new(Semaphore::new(4)),
        }
    }

    /// The thumbnail of `meta` at `size`, making it if needed. `None` when
    /// this type has none (or the tool that makes it is missing).
    pub async fn get(&self, ws: &Workspace, meta: &FileMeta, size: u32) -> Result<Option<Thumb>> {
        if meta.kind != FileKind::File || !supported(&meta.mime) {
            return Ok(None);
        }
        let size = snap(size);
        let key =
            blake3::hash(format!("{}\0{}\0{}\0{size}", ws.org, meta.path, meta.etag).as_bytes())
                .to_hex()
                .to_string();
        let (mime, ext) =
            if meta.mime == "image/png" || meta.mime == "image/gif" || meta.mime == "image/webp" {
                ("image/png", "png")
            } else {
                ("image/jpeg", "jpg")
            };
        let out = self.dir.join(&key[..2]).join(format!("{key}.{ext}"));
        if tokio::fs::try_exists(&out).await.unwrap_or(false) {
            return Ok(Some(Thumb { path: out, mime }));
        }
        let _permit = self.busy.acquire().await.map_err(err)?;
        // Made by another request while this one waited.
        if tokio::fs::try_exists(&out).await.unwrap_or(false) {
            return Ok(Some(Thumb { path: out, mime }));
        }
        tokio::fs::create_dir_all(out.parent().expect("thumb has a parent")).await?;
        let tmp = out.with_extension(format!("{ext}.tmp{}", std::process::id()));
        let host = ws.fs.host_path(&meta.path).await?;
        let made = if meta.mime.starts_with("image/") {
            if meta.size > MAX_IMAGE_BYTES {
                return Ok(None);
            }
            let (host, tmp2) = (host.clone(), tmp.clone());
            tokio::task::spawn_blocking(move || image_thumb(&host, &tmp2, size, ext))
                .await
                .map_err(err)?
        } else if meta.mime.starts_with("video/") {
            video_thumb(&host, &tmp, size).await
        } else {
            pdf_thumb(&host, &tmp, size).await
        };
        match made {
            Ok(true) => {
                tokio::fs::rename(&tmp, &out).await?;
                Ok(Some(Thumb { path: out, mime }))
            }
            Ok(false) => Ok(None),
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp).await;
                tracing::debug!(path = %meta.path, error = %e, "no thumbnail");
                Ok(None)
            }
        }
    }
}

fn image_thumb(host: &Path, out: &Path, size: u32, ext: &str) -> Result<bool> {
    let img = image::ImageReader::open(host)
        .map_err(err)?
        .with_guessed_format()
        .map_err(err)?
        .decode()
        .map_err(err)?;
    let thumb = img.thumbnail(size, size);
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    if ext == "png" {
        thumb
            .write_to(&mut file, image::ImageFormat::Png)
            .map_err(err)?;
    } else {
        image::DynamicImage::ImageRgb8(thumb.to_rgb8())
            .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut file, 82,
            ))
            .map_err(err)?;
    }
    Ok(true)
}

/// A frame a few seconds in (or the first, for a short clip).
async fn video_thumb(host: &Path, out: &Path, size: u32) -> Result<bool> {
    for at in ["3", "0"] {
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-ss", at, "-i"])
            .arg(host)
            .args(["-frames:v", "1", "-vf"])
            .arg(format!("scale='min({size},iw)':-2"))
            .args(["-f", "image2", "-c:v", "mjpeg"])
            .arg(out)
            .kill_on_drop(true)
            .status()
            .await;
        match status {
            Ok(s)
                if s.success()
                    && tokio::fs::metadata(out)
                        .await
                        .map(|m| m.len() > 0)
                        .unwrap_or(false) =>
            {
                return Ok(true);
            }
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

/// The first page.
async fn pdf_thumb(host: &Path, out: &Path, size: u32) -> Result<bool> {
    // pdftoppm appends `.jpg` to the prefix it is given.
    let prefix = PathBuf::from(format!("{}-page", out.display()));
    let status = Command::new("pdftoppm")
        .args(["-jpeg", "-singlefile", "-f", "1", "-l", "1", "-scale-to"])
        .arg(size.to_string())
        .arg(host)
        .arg(&prefix)
        .kill_on_drop(true)
        .status()
        .await;
    match status {
        Ok(s) if s.success() => {
            tokio::fs::rename(format!("{}.jpg", prefix.display()), out).await?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
