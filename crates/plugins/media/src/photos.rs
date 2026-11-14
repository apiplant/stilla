//! Photos (doc 19, the fifth kind): what a picture says about itself
//! (EXIF: when, where, with what), and previews of files browsers cannot
//! show (HEIC through ffmpeg, camera RAW through the JPEG every RAW carries).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Picture files a Photos directory shows. The browser shows the first
/// group itself; HEIC/AVIF go through ffmpeg; RAW through its preview.
pub const WEB: &[&str] = &["jpg", "jpeg", "png", "webp", "gif"];
pub const HEIF: &[&str] = &["heic", "heif", "avif"];
pub const RAW: &[&str] = &[
    "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw",
];

pub fn is_photo(ext: &str) -> bool {
    WEB.contains(&ext) || HEIF.contains(&ext) || RAW.contains(&ext)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Photo {
    /// Manual descriptive overrides for the gallery's image-tagging tools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// When it was taken, local time as the camera wrote it
    /// (`YYYY-MM-DDTHH:MM:SS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken: Option<String>,
    /// Latitude, longitude.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gps: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    /// `1/250 s`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    /// `f/1.8`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aperture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iso: Option<u32>,
    /// `26 mm`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal: Option<String>,
    /// EXIF orientation (1–8), when not 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<u16>,
    /// "Adobe Lightroom 12.3" — whatever wrote the file last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
    /// Photographer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    /// `"Aperture-priority AE"` etc. from the exposure-program tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// `"Center-weighted average"` etc.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metering: Option<String>,
    /// `"Auto"` or `"Manual"` set on the camera.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub white_balance: Option<String>,
    /// Human reading of the flash tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<String>,
}

/// EXIF flash bits, as short words.
fn flash_of(v: u32) -> Option<String> {
    let fired = v & 1 == 1;
    let back = match (v >> 3) & 0b11 {
        0b10 => Some(", return detected"),
        0b11 => Some(", return not detected"),
        _ => None,
    };
    if v & (1 << 5) != 0 {
        Some("No flash function".into())
    } else if fired {
        let mode = match (v >> 3) & 0b11 {
            0b01 => Some(", compulsory"),
            0b11 => Some(", auto"),
            _ => None,
        };
        let eye = if v & (1 << 6) != 0 { ", red-eye" } else { "" };
        Some(format!(
            "Fired{eye}{}{}",
            mode.unwrap_or(""),
            back.unwrap_or("")
        ))
    } else if (v >> 3) & 0b11 == 0b10 {
        Some("Did not fire, compulsory".into())
    } else {
        None
    }
}

/// EXIF of a picture (JPEG, TIFF and TIFF-based RAW, HEIF, PNG, WebP).
pub fn read(path: &Path) -> Option<Photo> {
    use exif::{In, Tag, Value};
    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let ex = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = |t: Tag| ex.get_field(t, In::PRIMARY);
    let text = |t: Tag| {
        field(t).map(|f| {
            f.display_value()
                .to_string()
                .trim_matches('"')
                .trim()
                .to_string()
        })
    };
    let uint = |t: Tag| field(t).and_then(|f| f.value.get_uint(0));
    let rational = |t: Tag| match field(t).map(|f| &f.value) {
        Some(Value::Rational(v)) if !v.is_empty() && v[0].denom != 0 => Some(v[0].to_f64()),
        _ => None,
    };
    let taken = text(Tag::DateTimeOriginal)
        .or_else(|| text(Tag::DateTimeDigitized))
        .or_else(|| text(Tag::DateTime))
        .and_then(|d| iso(&d));
    let gps = {
        let deg = |t: Tag| match field(t).map(|f| &f.value) {
            Some(Value::Rational(v)) if v.len() >= 3 && v.iter().all(|r| r.denom != 0) => {
                Some(v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0)
            }
            _ => None,
        };
        match (deg(Tag::GPSLatitude), deg(Tag::GPSLongitude)) {
            (Some(lat), Some(lon))
                if lat.abs() <= 90.0 && lon.abs() <= 180.0 && (lat, lon) != (0.0, 0.0) =>
            {
                let s = text(Tag::GPSLatitudeRef).is_some_and(|r| r.starts_with('S'));
                let w = text(Tag::GPSLongitudeRef).is_some_and(|r| r.starts_with('W'));
                Some([if s { -lat } else { lat }, if w { -lon } else { lon }])
            }
            _ => None,
        }
    };
    let make = text(Tag::Make).unwrap_or_default();
    let model = text(Tag::Model).unwrap_or_default();
    // "Apple iPhone 15" from "Apple" + "iPhone 15", but "Canon EOS R5" from
    // "Canon" + "Canon EOS R5".
    let camera = match (make.is_empty(), model.is_empty()) {
        (_, true) if !make.is_empty() => Some(make.clone()),
        (true, false) => Some(model.clone()),
        (false, false) if model.to_lowercase().starts_with(&make.to_lowercase()) => {
            Some(model.clone())
        }
        (false, false) => Some(format!("{make} {model}")),
        _ => None,
    };
    let exposure = rational(Tag::ExposureTime).map(|t| {
        if t >= 1.0 {
            format!("{} s", trim(t))
        } else {
            format!("1/{} s", (1.0 / t).round())
        }
    });
    Some(Photo {
        description: None,
        tags: None,
        taken,
        gps,
        width: uint(Tag::PixelXDimension).or_else(|| uint(Tag::ImageWidth)),
        height: uint(Tag::PixelYDimension).or_else(|| uint(Tag::ImageLength)),
        camera,
        lens: text(Tag::LensModel).filter(|l| !l.is_empty()),
        exposure,
        aperture: rational(Tag::FNumber).map(|f| format!("f/{}", trim(f))),
        iso: uint(Tag::PhotographicSensitivity),
        focal: rational(Tag::FocalLength).map(|f| format!("{} mm", trim(f))),
        orientation: uint(Tag::Orientation)
            .map(|o| o as u16)
            .filter(|&o| o != 1 && o <= 8),
        software: text(Tag::Software).filter(|s| !s.is_empty()),
        artist: text(Tag::Artist).filter(|s| !s.is_empty()),
        copyright: text(Tag::Copyright)
            .filter(|s| !s.is_empty() && s.trim() != "©" && s.trim() != "\u{a9}"),
        program: uint(Tag::ExposureProgram).and_then(|p| {
            Some(
                match p {
                    1 => "Manual",
                    2 => "Program AE",
                    3 => "Aperture-priority AE",
                    4 => "Shutter-priority AE",
                    5 => "Creative (deep depth)",
                    6 => "Action (fast shutter)",
                    7 => "Portrait",
                    8 => "Landscape",
                    _ => return None,
                }
                .to_string(),
            )
        }),
        metering: uint(Tag::MeteringMode).and_then(|m| {
            Some(
                match m {
                    1 => "Mean",
                    2 => "Center-weighted average",
                    3 => "Spot",
                    4 => "Multi-spot",
                    5 => "Pattern",
                    6 => "Partial",
                    _ => return None,
                }
                .to_string(),
            )
        }),
        white_balance: uint(Tag::WhiteBalance).and_then(|w| {
            Some(
                match w {
                    0 => "Auto",
                    1 => "Manual",
                    _ => return None,
                }
                .to_string(),
            )
        }),
        flash: uint(Tag::Flash).and_then(flash_of),
    })
}

fn trim(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// `2024:07:14 18:03:22` → `2024-07-14T18:03:22`.
pub fn iso(exif: &str) -> Option<String> {
    let b = exif.as_bytes();
    if b.len() < 19 || !b[..4].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let s: String = exif.chars().take(19).collect();
    let (date, time) = s.split_at(10);
    let date = date.replace(':', "-");
    if date.starts_with("0000") {
        return None;
    }
    Some(format!("{date}T{}", time.trim_start()))
}

/// The biggest JPEG inside a camera RAW: every RAW format carries a
/// full-size or near-full-size preview, which is what we show.
pub fn raw_preview(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == 0xFF
            && bytes[i + 1] == 0xD8
            && bytes[i + 2] == 0xFF
            && let Some(end) = jpeg_end(&bytes, i)
        {
            if best.is_none_or(|(s, e)| end - i > e - s) {
                best = Some((i, end));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    let (s, e) = best?;
    // Thumbnails are not worth it.
    (e - s > 16 * 1024).then(|| bytes[s..e].to_vec())
}

/// Where the JPEG starting at `start` ends, walking its segments (so an
/// embedded thumbnail's end marker does not cut it short).
fn jpeg_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 2;
    loop {
        if i + 2 > b.len() || b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        if marker == 0xD9 {
            return Some(i + 2);
        }
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        if i + 4 > b.len() {
            return None;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        i += 2 + len;
        if marker == 0xDA {
            // Entropy-coded data until a marker that is not a stuffed byte
            // or a restart.
            while i + 1 < b.len() {
                if b[i] == 0xFF && b[i + 1] != 0 && !(0xD0..=0xD7).contains(&b[i + 1]) {
                    break;
                }
                i += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_dates() {
        assert_eq!(
            iso("2024:07:14 18:03:22").as_deref(),
            Some("2024-07-14T18:03:22")
        );
        assert_eq!(iso("0000:00:00 00:00:00"), None);
        assert_eq!(iso("garbage"), None);
    }

    #[test]
    fn the_biggest_jpeg_inside() {
        // A fake RAW: a header, a small JPEG, then a big one.
        let jpeg = |n: usize| {
            let mut j = vec![
                0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xDA, 0x00, 0x02,
            ];
            j.extend(std::iter::repeat_n(0x11u8, n));
            j.extend([0xFF, 0xD9]);
            j
        };
        let mut raw = b"II*\0junk".to_vec();
        raw.extend(jpeg(2_000));
        raw.extend(b"more");
        raw.extend(jpeg(40_000));
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.nef");
        std::fs::write(&p, &raw).unwrap();
        let got = raw_preview(&p).unwrap();
        assert_eq!(got.len(), jpeg(40_000).len());
        assert_eq!(&got[..2], &[0xFF, 0xD8]);
    }
}
