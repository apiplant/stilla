use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, mpsc};

use eframe::egui::{self, Color32, Painter, Rect, TextureHandle, pos2, vec2};
use tokio::{runtime::Runtime, sync::Semaphore};

use crate::server::{Crop, Server};

#[derive(Clone, Hash, PartialEq, Eq)]
struct Key {
    src: String,
    size: u32,
    backdrop: bool,
}

enum Texture {
    Loading,
    Unavailable,
    Ready(TextureHandle),
}

pub struct Artwork {
    pending: Arc<Semaphore>,
    arrivals: mpsc::Receiver<(Key, Option<egui::ColorImage>)>,
    sender: mpsc::Sender<(Key, Option<egui::ColorImage>)>,
    textures: HashMap<Key, (u64, Texture)>,
    frame: u64,
}

impl Default for Artwork {
    fn default() -> Self {
        let (sender, arrivals) = mpsc::channel();
        Self {
            pending: Arc::new(Semaphore::new(6)),
            arrivals,
            sender,
            textures: HashMap::new(),
            frame: 0,
        }
    }
}

impl Artwork {
    pub fn update(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        for (key, image) in self.arrivals.try_iter() {
            if let Some((_, texture)) = self.textures.get_mut(&key) {
                *texture = image
                    .map(|image| {
                        Texture::Ready(ctx.load_texture(
                            &key.src,
                            image,
                            egui::TextureOptions::LINEAR,
                        ))
                    })
                    .unwrap_or(Texture::Unavailable);
            }
        }
        if self.textures.len() > 96 {
            let mut ages: Vec<_> = self.textures.values().map(|(frame, _)| *frame).collect();
            let cutoff = ages.len() - 80;
            ages.select_nth_unstable(cutoff);
            let oldest = ages[ages.len() - 80];
            self.textures.retain(|_, (frame, texture)| {
                *frame >= oldest || matches!(texture, Texture::Loading)
            });
        }
    }

    pub fn get(
        &mut self,
        ctx: &egui::Context,
        runtime: &Runtime,
        server: &Server,
        src: &str,
        size: u32,
        backdrop: bool,
    ) -> Option<&TextureHandle> {
        let key = Key {
            src: src.to_owned(),
            size,
            backdrop,
        };
        if !self.textures.contains_key(&key) {
            let permit = self.pending.clone().try_acquire_owned().ok()?;
            self.textures
                .insert(key.clone(), (self.frame, Texture::Loading));
            let (key, ctx, server, sender) = (
                key.clone(),
                ctx.clone(),
                server.clone(),
                self.sender.clone(),
            );
            runtime.spawn(async move {
                let image = match server.artwork(&key.src, key.size).await {
                    Ok(bytes) => {
                        let (size, backdrop) = (key.size, key.backdrop);
                        tokio::task::spawn_blocking(move || decode(&bytes, size, backdrop))
                            .await
                            .ok()
                            .flatten()
                    }
                    Err(_) => None,
                };
                let _ = sender.send((key, image));
                drop(permit);
                ctx.request_repaint();
            });
        }
        let (last_used, texture) = self.textures.get_mut(&key)?;
        *last_used = self.frame;
        match texture {
            Texture::Ready(texture) => Some(texture),
            _ => None,
        }
    }
}

pub fn decode_edit(bytes: &[u8]) -> Option<egui::ColorImage> {
    decode_limited(bytes, 1200, false, 128)
}

fn decode(bytes: &[u8], size: u32, backdrop: bool) -> Option<egui::ColorImage> {
    decode_limited(bytes, size, backdrop, 48)
}

fn decode_limited(
    bytes: &[u8],
    size: u32,
    backdrop: bool,
    megabytes: u64,
) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(megabytes * 1024 * 1024);
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let image = if image.width() > size || image.height() > size {
        image.thumbnail(size, size)
    } else {
        image
    };
    let image = if backdrop { image.blur(2.0) } else { image }.into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        &image,
    ))
}

pub fn paint(
    painter: &Painter,
    texture: &TextureHandle,
    mut rect: Rect,
    radius: f32,
    cover: bool,
    crop: Option<Crop>,
    tint: Color32,
) {
    let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if let Some(crop) = crop.filter(|c| {
        c.w > 0.0
            && c.h > 0.0
            && c.x >= 0.0
            && c.y >= 0.0
            && c.x + c.w <= 1.001
            && c.y + c.h <= 1.001
    }) {
        uv = Rect::from_min_size(pos2(crop.x, crop.y), vec2(crop.w, crop.h));
    }
    let image_ratio = texture.aspect_ratio() * uv.aspect_ratio();
    let ratio = rect.aspect_ratio();
    let radius = if cover || (ratio - image_ratio).abs() < 0.005 {
        radius
    } else {
        0.0
    };
    if cover {
        let scale = if image_ratio > ratio {
            vec2(ratio / image_ratio, 1.0)
        } else {
            vec2(1.0, image_ratio / ratio)
        };
        uv = Rect::from_center_size(uv.center(), uv.size() * scale);
    } else {
        let size = if image_ratio > ratio {
            vec2(rect.width(), rect.width() / image_ratio)
        } else {
            vec2(rect.height() * image_ratio, rect.height())
        };
        rect = Rect::from_center_size(rect.center(), size);
    }
    painter.add(egui::epaint::RectShape::filled(rect, radius, tint).with_texture(texture.id(), uv));
}

pub fn backdrop(painter: &Painter, texture: &TextureHandle, rect: Rect, opacity: f32) {
    let (ratio, source) = (rect.aspect_ratio(), texture.aspect_ratio());
    let span = if source > ratio {
        vec2(ratio / source, 1.0)
    } else {
        vec2(1.0, source / ratio)
    };
    let uv = Rect::from_min_size(pos2((1.0 - span.x) / 2.0, (1.0 - span.y) * 0.20), span);
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for y in [0.0, 0.30, 0.95] {
        let opacity = if y > 0.30 { 0.0 } else { opacity };
        for x in [0.0, 1.0] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: rect.lerp_inside(vec2(x, y)),
                uv: uv.lerp_inside(vec2(x, y)),
                color: Color32::from_white_alpha((opacity * 255.0) as u8),
            });
        }
    }
    mesh.indices.extend([0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4]);
    painter.add(mesh);
}
