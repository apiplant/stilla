use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use eframe::egui::{
    self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2,
};

use crate::design::{self, Palette};
use crate::gallery_ui::pill;
use crate::server::Crop;

const MAX_BYTES: usize = 20 * 1024 * 1024;
const FULL: Crop = Crop {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
};

pub struct PickedArtwork {
    bytes: Vec<u8>,
    preview: egui::ColorImage,
}

impl PickedArtwork {
    fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.len() <= MAX_BYTES, "Artwork is limited to 20 MB.");
        let preview = crate::artwork::decode_edit(&bytes)
            .context("Choose a supported image up to 8192 pixels wide or tall.")?;
        Ok(Self { bytes, preview })
    }

    pub fn file(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path).context("Could not open the image.")?;
        ensure!(file.metadata()?.is_file(), "Choose an image file.");
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Self::from_bytes(bytes)
    }

    pub fn clipboard() -> Result<Self> {
        let image = arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.get_image())
            .context("Could not read an image from the clipboard.")?;
        ensure!(
            image.width <= 8192 && image.height <= 8192,
            "Clipboard artwork is too large."
        );
        let rgba = image::RgbaImage::from_raw(
            image.width as u32,
            image.height as u32,
            image.bytes.into_owned(),
        )
        .context("The clipboard image could not be read.")?;
        Self::from_rgba(rgba)
    }

    pub fn pasted(image: &egui::ColorImage) -> Result<Self> {
        ensure!(
            image.size.iter().all(|size| *size <= 8192),
            "Clipboard artwork is too large."
        );
        let rgba = image::RgbaImage::from_raw(
            image.size[0] as u32,
            image.size[1] as u32,
            image
                .pixels
                .iter()
                .flat_map(|pixel| pixel.to_srgba_unmultiplied())
                .collect(),
        )
        .context("The clipboard image could not be read.")?;
        Self::from_rgba(rgba)
    }

    fn from_rgba(rgba: image::RgbaImage) -> Result<Self> {
        let preview = image::DynamicImage::ImageRgba8(rgba).thumbnail(1200, 1200);
        let mut bytes = Cursor::new(Vec::new());
        preview.write_to(&mut bytes, image::ImageFormat::Png)?;
        Self::from_bytes(bytes.into_inner())
    }
}

pub enum Pick {
    File(PathBuf),
    Clipboard,
    Dialog,
    Pasted(std::sync::Arc<egui::ColorImage>),
}

pub async fn choose_file() -> Result<Option<PathBuf>> {
    use std::os::unix::ffi::OsStringExt;
    for (command, arguments) in [
        (
            "zenity",
            &[
                "--file-selection",
                "--title=Choose artwork",
                "--file-filter=Images | *.png *.jpg *.jpeg *.webp *.gif *.bmp *.tiff *.tif",
            ][..],
        ),
        (
            "kdialog",
            &[
                "--getopenfilename",
                ".",
                "*.png *.jpg *.jpeg *.webp *.gif *.bmp *.tiff *.tif|Images",
                "--title",
                "Choose artwork",
            ][..],
        ),
    ] {
        match tokio::process::Command::new(command)
            .args(arguments)
            .kill_on_drop(true)
            .output()
            .await
        {
            Ok(result) if result.status.success() => {
                let mut path = result.stdout;
                if path.last() == Some(&b'\n') {
                    path.pop();
                }
                return Ok(
                    (!path.is_empty()).then(|| PathBuf::from(std::ffi::OsString::from_vec(path)))
                );
            }
            Ok(result) if result.status.code() == Some(1) && result.stderr.is_empty() => {
                return Ok(None);
            }
            _ => {}
        }
    }
    bail!(
        "The system file picker is unavailable. Enter an image path or drop a file onto Artwork."
    );
}

#[derive(Default)]
pub struct EditArtwork {
    pub path: Option<String>,
    pub bytes: Option<Vec<u8>>,
    preview: Option<TextureHandle>,
    pub crop: Option<Crop>,
    pub crop_changed: bool,
    selecting: Option<CropSelection>,
}

impl EditArtwork {
    pub fn replace(&mut self, ctx: &egui::Context, artwork: PickedArtwork) {
        self.preview =
            Some(ctx.load_texture("new artwork", artwork.preview, egui::TextureOptions::LINEAR));
        self.bytes = Some(artwork.bytes);
        self.crop = None;
        self.crop_changed = true;
        self.path = None;
    }

    pub fn selecting(&self) -> bool {
        self.selecting.is_some()
    }

    pub fn card(
        &mut self,
        ui: &mut Ui,
        existing: Option<&TextureHandle>,
        palette: Palette,
    ) -> Option<Pick> {
        let texture = self.preview.as_ref().or(existing);
        let mut pick = None;
        let response = egui::Frame::new()
            .fill(palette.card)
            .stroke(Stroke::new(1.0, design::white(29)))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let (_, preview) = ui.allocate_space(vec2(92.0, 106.0));
                    ui.painter().rect_filled(preview, 7, palette.bg);
                    if let Some(texture) = texture {
                        crate::artwork::paint(
                            ui.painter(),
                            texture,
                            preview,
                            7.0,
                            false,
                            self.crop,
                            Color32::WHITE,
                        );
                    } else {
                        design::icon(ui.painter(), preview.center(), "image", 27.0, palette.muted);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        design::label(ui, "Artwork", 17.0, palette.fg);
                        design::label(ui, "Drop or paste an image here.", 14.0, palette.muted);
                        ui.add_space(5.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill(ui, "Choose image", None, palette, false).clicked() {
                                pick = Some(Pick::Dialog);
                            }
                            if pill(ui, "Paste image", None, palette, false).clicked() {
                                pick = Some(Pick::Clipboard);
                            }
                            if texture.is_some()
                                && pill(ui, "Select crop", None, palette, false).clicked()
                            {
                                self.selecting = Some(CropSelection {
                                    crop: valid_crop(self.crop),
                                    drag: None,
                                });
                            }
                            if self.crop.is_some()
                                && pill(ui, "Reset crop", None, palette, false).clicked()
                            {
                                self.crop = None;
                                self.crop_changed = true;
                            }
                        });
                    });
                });
            })
            .response;
        if ui.is_enabled()
            && self.selecting.is_none()
            && let Some(path) = ui.input(|input| {
                let pointer = input.pointer.hover_pos().or(input.pointer.latest_pos());
                if pointer.is_some_and(|p| !response.rect.contains(p)) {
                    return None;
                }
                input
                    .raw
                    .dropped_files
                    .first()
                    .map(|file| file.path().to_owned())
            })
        {
            pick = Some(Pick::File(path));
        }
        if ui.is_enabled()
            && self.selecting.is_none()
            && let Some(image) = ui.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::PasteImage(image) = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            })
        {
            pick = Some(Pick::Pasted(image));
        }
        pick
    }

    pub fn crop_dialog(
        &mut self,
        ui: &Ui,
        existing: Option<&TextureHandle>,
        title: &str,
        palette: Palette,
    ) {
        let (Some(selection), Some(texture)) =
            (&mut self.selecting, self.preview.as_ref().or(existing))
        else {
            return;
        };
        let area = ui.ctx().content_rect();
        let modal = egui::Modal::new(egui::Id::unique("artwork-crop"))
            .frame(
                egui::Frame::new()
                    .fill(palette.card)
                    .corner_radius(14)
                    .inner_margin(18),
            )
            .show(ui.ctx(), |ui| {
                let width = (area.width() - 58.0).clamp(250.0, 720.0);
                ui.set_width(width);
                design::label(ui, "Select artwork area", 21.0, palette.fg);
                design::label(ui, title, 15.0, palette.fg);
                design::label(
                    ui,
                    "Drag across the image, then adjust the corners.",
                    14.0,
                    palette.muted,
                );
                ui.add_space(9.0);
                let bounds = vec2(width, (area.height() - 195.0).clamp(120.0, 580.0));
                let stage = ui.allocate_exact_size(bounds, Sense::hover()).0;
                ui.painter().rect_filled(stage, 8, palette.bg);
                let ratio = texture.aspect_ratio();
                let w = stage.width().min(stage.height() * ratio);
                let image = Rect::from_center_size(stage.center(), vec2(w, w / ratio));
                crate::artwork::paint(
                    ui.painter(),
                    texture,
                    image,
                    0.0,
                    false,
                    None,
                    Color32::WHITE,
                );
                selection.show(ui, image, palette);
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, "Select all", None, palette, false).clicked() {
                        selection.crop = FULL;
                    }
                    if pill(ui, "Cancel", None, palette, false).clicked() {
                        ui.close();
                    }
                    pill(ui, "Use selection", None, palette, true).clicked()
                })
                .inner
            });
        if modal.inner {
            self.crop = Some(selection.crop);
            self.crop_changed = true;
        }
        if modal.inner || modal.should_close() {
            self.selecting = None;
        }
    }
}

fn valid_crop(crop: Option<Crop>) -> Crop {
    crop.filter(|c| {
        c.x >= 0.0
            && c.y >= 0.0
            && c.w >= 0.01
            && c.h >= 0.01
            && c.x + c.w <= 1.0
            && c.y + c.h <= 1.0
    })
    .unwrap_or(FULL)
}

struct CropSelection {
    crop: Crop,
    drag: Option<(Pos2, Crop)>,
}

impl CropSelection {
    fn show(&mut self, ui: &Ui, image: Rect, palette: Palette) {
        let point = |p: Pos2| {
            pos2(
                ((p.x - image.left()) / image.width()).clamp(0.0, 1.0),
                ((p.y - image.top()) / image.height()).clamp(0.0, 1.0),
            )
        };
        let box_at = |c: Crop| {
            let min = image.lerp_inside(vec2(c.x, c.y));
            Rect::from_min_size(min, vec2(c.w * image.width(), c.h * image.height()))
        };
        let selection = box_at(self.crop);
        let response = ui
            .interact(image, ui.scope_id().with("crop-image"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        let primary = egui::PointerButton::Primary;
        if response.drag_started_by(primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let anchor = [
                (selection.left_top(), selection.right_bottom()),
                (selection.right_top(), selection.left_bottom()),
                (selection.left_bottom(), selection.right_top()),
                (selection.right_bottom(), selection.left_top()),
            ]
            .into_iter()
            .min_by(|(a, _), (b, _)| a.distance_sq(origin).total_cmp(&b.distance_sq(origin)))
            .filter(|(corner, _)| corner.distance(origin) <= 13.0)
            .map_or(origin, |(_, opposite)| opposite);
            self.drag = Some((point(anchor), self.crop));
        }
        if let Some((anchor, original)) = self.drag {
            if let Some(pointer) = response.interact_pointer_pos() {
                let end = point(pointer);
                self.crop = Crop {
                    x: anchor.x.min(end.x),
                    y: anchor.y.min(end.y),
                    w: (anchor.x - end.x).abs(),
                    h: (anchor.y - end.y).abs(),
                };
            }
            if !ui.input(|i| i.pointer.button_down(primary)) {
                if self.crop.w < 0.01 || self.crop.h < 0.01 {
                    self.crop = original;
                }
                self.drag = None;
            }
        }
        let selected = box_at(self.crop);
        let painter = ui.painter();
        for shade in [
            image.with_max_y(selected.top()),
            image.with_min_y(selected.bottom()),
            Rect::from_min_max(pos2(image.left(), selected.top()), selected.left_bottom()),
            Rect::from_min_max(selected.right_top(), pos2(image.right(), selected.bottom())),
        ] {
            painter.rect_filled(shade, 0, Color32::from_black_alpha(166));
        }
        painter.rect_stroke(
            selected,
            0,
            Stroke::new(2.0, palette.accent),
            StrokeKind::Inside,
        );
        for corner in [
            selected.left_top(),
            selected.right_top(),
            selected.left_bottom(),
            selected.right_bottom(),
        ] {
            painter.rect_filled(
                Rect::from_center_size(corner, vec2(9.0, 9.0)),
                2,
                palette.accent,
            );
        }
    }
}
