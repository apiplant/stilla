use anyhow::Result;
use eframe::egui::{self, Color32, ColorImage, Key, TextureHandle, Ui, vec2};
use tokio::{runtime::Runtime, task::JoinHandle};

use crate::design::{self, Palette};
use crate::server::{Book, Item, Server};

const DEFAULT_FONT: u8 = 13;

enum Loaded {
    Info(Book),
    Pages(Vec<ColorImage>),
}

#[derive(Clone, Copy, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Preferences {
    pub two_page: bool,
    pub page_turn: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            two_page: true,
            page_turn: true,
        }
    }
}

pub struct Reader {
    pub server: Server,
    pub library: String,
    pub item: Item,
    book: Book,
    page: u32,
    page_input: u32,
    font: u8,
    zoom: f32,
    scroll: u64,
    textures: Vec<TextureHandle>,
    pending_turn: Option<i8>,
    turn: Option<(i8, std::time::Instant)>,
    loading: Option<JoinHandle<Result<Loaded>>>,
    error: Option<String>,
    last: Option<(u32, u32)>,
    initial: (f64, f64),
}

impl Reader {
    pub async fn open(
        server: Server,
        library: String,
        item: Item,
        position: f64,
        duration: f64,
        preferences: Preferences,
    ) -> Result<Self> {
        let path = item
            .file
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("The eBook has no file."))?;
        let book = server.ebook(path, DEFAULT_FONT).await?;
        anyhow::ensure!(book.pages > 0, "The book has no pages.");
        let page = resume(position, duration, book.pages, preferences.two_page);
        Ok(Self {
            server,
            library,
            item,
            book,
            page,
            page_input: page,
            font: DEFAULT_FONT,
            zoom: 1.0,
            scroll: 0,
            textures: Vec::new(),
            pending_turn: None,
            turn: None,
            loading: None,
            error: None,
            last: None,
            initial: (position, duration),
        })
    }

    fn poll(&mut self, runtime: &Runtime, ctx: &egui::Context, preferences: Preferences) {
        if !self.loading.as_ref().is_some_and(|task| task.is_finished()) {
            return;
        }
        let Some(task) = self.loading.take() else {
            return;
        };
        match runtime.block_on(task) {
            Ok(Ok(Loaded::Info(book))) if book.pages > 0 => {
                let (position, length) = self
                    .last
                    .map(|(position, length)| (f64::from(position), f64::from(length)))
                    .unwrap_or(self.initial);
                self.page = resume(position, length, book.pages, preferences.two_page);
                self.page_input = self.page;
                self.book = book;
                self.load_page(runtime, ctx, self.page, preferences.two_page, false);
            }
            Ok(Ok(Loaded::Pages(images))) => {
                self.textures = images
                    .into_iter()
                    .enumerate()
                    .map(|(index, image)| {
                        ctx.load_texture(
                            format!("ebook page {index}"),
                            image,
                            egui::TextureOptions::LINEAR,
                        )
                    })
                    .collect();
                let position = (self.page - 1, self.book.pages - 1);
                self.last = Some(position);
                self.turn = preferences
                    .page_turn
                    .then(|| self.pending_turn.take())
                    .flatten()
                    .map(|direction| (direction, std::time::Instant::now()));
                if !preferences.page_turn {
                    self.pending_turn = None;
                }
            }
            Ok(Ok(Loaded::Info(_))) => self.error = Some("The book has no pages.".into()),
            Ok(Err(error)) => self.error = Some(error.to_string()),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn load_page(
        &mut self,
        runtime: &Runtime,
        ctx: &egui::Context,
        page: u32,
        two_page: bool,
        animate: bool,
    ) {
        let bounded = page.clamp(1, self.book.pages);
        self.page = if two_page {
            ((bounded - 1) / 2) * 2 + 1
        } else {
            bounded
        };
        self.page_input = self.page;
        self.scroll += 1;
        self.textures.clear();
        self.error = None;
        self.turn = None;
        self.pending_turn = if animate {
            self.last
                .map(|(previous, _)| if self.page > previous + 1 { 1 } else { -1 })
        } else {
            None
        };
        let server = self.server.clone();
        let path = self.item.file.clone().unwrap_or_default();
        let (font, page, total) = (self.font, self.page, self.book.pages);
        let mut pages = vec![page];
        if two_page && page < total {
            pages.push(page + 1);
        }
        let ctx = ctx.clone();
        self.loading = Some(runtime.spawn(async move {
            let result = async {
                let mut rendered = Vec::with_capacity(pages.len());
                for page in pages {
                    let bytes = server.ebook_page(&path, font, page).await?;
                    let image = image::load_from_memory(&bytes)?.into_rgba8();
                    let size = [image.width() as usize, image.height() as usize];
                    rendered.push(ColorImage::from_rgba_unmultiplied(size, image.as_raw()));
                }
                Ok(Loaded::Pages(rendered))
            }
            .await;
            ctx.request_repaint();
            result
        }));
    }

    fn relayout(&mut self, runtime: &Runtime, ctx: &egui::Context, font: u8) {
        self.font = font;
        self.textures.clear();
        self.error = None;
        self.turn = None;
        self.pending_turn = None;
        let server = self.server.clone();
        let path = self.item.file.clone().unwrap_or_default();
        let ctx = ctx.clone();
        self.loading = Some(runtime.spawn(async move {
            let result = server.ebook(&path, font).await.map(Loaded::Info);
            ctx.request_repaint();
            result
        }));
    }

    pub fn progress(&self) -> Option<(f64, f64)> {
        let progress = self
            .last
            .map(|(position, length)| (f64::from(position), f64::from(length)))?;
        (progress != self.initial).then_some(progress)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        runtime: &Runtime,
        palette: Palette,
        preferences: &mut Preferences,
    ) -> bool {
        let ctx = ui.ctx().clone();
        self.poll(runtime, &ctx, *preferences);
        if self.loading.is_none() && self.textures.is_empty() && self.error.is_none() {
            self.load_page(runtime, &ctx, self.page, preferences.two_page, false);
        }
        if self.loading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let ready = self.loading.is_none() && self.error.is_none();
        let move_page =
            |key| ready && !ctx.egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(key));
        let mut target = self.page;
        let mut layout_changed = false;
        if move_page(Key::ArrowLeft) || move_page(Key::PageUp) {
            target = target
                .saturating_sub(if preferences.two_page { 2 } else { 1 })
                .max(1);
        }
        if move_page(Key::ArrowRight) || move_page(Key::PageDown) {
            target = (target + if preferences.two_page { 2 } else { 1 }).min(self.book.pages);
        }
        let mut font = self.font;
        let close = ui.input(|i| i.key_pressed(Key::Escape));
        let mut back = false;
        egui::Frame::new()
            .fill(palette.bg)
            .inner_margin(14)
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(palette.card)
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            back = ui.button("‹").clicked();
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&self.item.title)
                                        .size(18.0)
                                        .strong()
                                        .color(palette.fg),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let label = if preferences.two_page {
                                        "Two pages"
                                    } else {
                                        "One page"
                                    };
                                    if ui
                                        .button(label)
                                        .on_hover_text(
                                            "Switch between a book spread and single page",
                                        )
                                        .clicked()
                                    {
                                        preferences.two_page = !preferences.two_page;
                                        target = if preferences.two_page {
                                            ((target - 1) / 2) * 2 + 1
                                        } else {
                                            target
                                        };
                                        layout_changed = true;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(8.0);
                ui.add_enabled_ui(ready, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(self.page > 1, egui::Button::new("‹"))
                            .on_hover_text("Previous page")
                            .clicked()
                        {
                            target = self
                                .page
                                .saturating_sub(if preferences.two_page { 2 } else { 1 })
                                .max(1);
                        }
                        ui.label("Page");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.page_input)
                                    .range(1..=self.book.pages),
                            )
                            .changed()
                        {
                            target = self.page_input;
                        }
                        let end_page = if preferences.two_page {
                            (self.page + 1).min(self.book.pages)
                        } else {
                            self.page
                        };
                        ui.label(if end_page > self.page {
                            format!("– {end_page} of {}", self.book.pages)
                        } else {
                            format!("of {}", self.book.pages)
                        });
                        if ui
                            .add_enabled(
                                (self.page + if preferences.two_page { 1 } else { 0 })
                                    < self.book.pages,
                                egui::Button::new("›"),
                            )
                            .on_hover_text("Next page")
                            .clicked()
                        {
                            target = (self.page + if preferences.two_page { 2 } else { 1 })
                                .min(self.book.pages);
                        }
                        if !self.book.chapters.is_empty() {
                            egui::ComboBox::from_id_salt("ebook contents")
                                .selected_text("Contents")
                                .width(210.0)
                                .show_ui(ui, |ui| {
                                    for chapter in &self.book.chapters {
                                        let label = format!(
                                            "{}{}",
                                            " ".repeat(chapter.depth),
                                            chapter.title
                                        );
                                        if ui.selectable_label(false, label).clicked() {
                                            target = chapter.page;
                                        }
                                    }
                                });
                        }
                        if self.book.reflowable {
                            let names = [
                                (13, "Standard text"),
                                (17, "Large text"),
                                (21, "Largest text"),
                            ];
                            let label = names
                                .iter()
                                .find(|(size, _)| *size == font)
                                .map_or("Text size", |(_, text)| *text);
                            egui::ComboBox::from_id_salt("ebook text")
                                .selected_text(label)
                                .show_ui(ui, |ui| {
                                    for (size, text) in names {
                                        ui.selectable_value(&mut font, size, text);
                                    }
                                });
                        }
                        if ui.button("−").on_hover_text("Zoom out").clicked() {
                            self.zoom = (self.zoom - 0.25).max(1.0);
                        }
                        if ui
                            .button(if self.zoom == 1.0 {
                                "Fit page".to_owned()
                            } else {
                                format!("{:.0}%", self.zoom * 100.0)
                            })
                            .on_hover_text("Fit page")
                            .clicked()
                        {
                            self.zoom = 1.0;
                        }
                        if ui.button("+").on_hover_text("Zoom in").clicked() {
                            self.zoom = (self.zoom + 0.25).min(3.0);
                        }
                    });
                });
                ui.separator();
                ui.add_space(8.0);
                let stage = ui.available_rect_before_wrap().shrink(2.0);
                ui.painter().rect_filled(
                    stage,
                    14.0,
                    design::mix(palette.bg, Color32::BLACK, 0.26),
                );
                ui.painter().rect_stroke(
                    stage,
                    14.0,
                    egui::Stroke::new(1.0, Color32::from_white_alpha(18)),
                    egui::StrokeKind::Inside,
                );
                if !self.textures.is_empty() {
                    let available = ui.available_size();
                    let gap = if self.textures.len() > 1 { 6.0 } else { 0.0 };
                    let page_width =
                        ((available.x - gap - 12.0) / self.textures.len() as f32).max(1.0);
                    let fit_height = (available.y - 16.0).max(1.0);
                    let sizes: Vec<_> = self
                        .textures
                        .iter()
                        .map(|texture| {
                            let original = texture.size_vec2();
                            let scale = (page_width / original.x)
                                .min(fit_height / original.y)
                                .max(0.01)
                                * self.zoom;
                            original * scale
                        })
                        .collect();
                    let spread_width = sizes.iter().map(|size| size.x).sum::<f32>() + gap;
                    let mut page_rects = Vec::with_capacity(self.textures.len());
                    egui::ScrollArea::both()
                        .id_salt(("ebook page", self.scroll))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(
                                    (available.y
                                        - sizes.iter().map(|size| size.y).fold(0.0, f32::max))
                                    .max(0.0)
                                        / 2.0,
                                );
                                ui.horizontal(|ui| {
                                    ui.add_space((available.x - spread_width).max(0.0) / 2.0);
                                    for (index, texture) in self.textures.iter().enumerate() {
                                        let size = sizes[index];
                                        let response = ui.add(egui::Image::new((
                                            texture.id(),
                                            vec2(size.x, size.y),
                                        )));
                                        page_rects.push(response.rect);
                                        ui.painter().rect_stroke(
                                            response.rect,
                                            2.0,
                                            egui::Stroke::new(1.0, Color32::from_white_alpha(20)),
                                            egui::StrokeKind::Inside,
                                        );
                                        if let Some((direction, started)) = self.turn {
                                            let progress = (started.elapsed().as_secs_f32() / 0.58)
                                                .clamp(0.0, 1.0);
                                            let forward_first_half =
                                                direction > 0 && progress < 0.5;
                                            let backward_first_half =
                                                direction < 0 && progress < 0.5;
                                            let page_index = match (direction > 0, progress < 0.5) {
                                                (true, true) => self.textures.len() - 1,
                                                (true, false) => 0,
                                                (false, true) => 0,
                                                (false, false) => self.textures.len() - 1,
                                            };
                                            let turning_index = if self.textures.len() == 1 {
                                                0
                                            } else {
                                                page_index
                                            };
                                            if index == turning_index && progress < 1.0 {
                                                let fraction = if progress < 0.5 {
                                                    1.0 - progress * 2.0
                                                } else {
                                                    (progress - 0.5) * 2.0
                                                };
                                                let width = response.rect.width() * fraction;
                                                let left_edge =
                                                    if forward_first_half || backward_first_half {
                                                        response.rect.left()
                                                    } else if direction > 0 {
                                                        response.rect.right() - width
                                                    } else {
                                                        response.rect.left()
                                                    };
                                                let sheet = egui::Rect::from_min_size(
                                                    egui::pos2(left_edge, response.rect.top()),
                                                    vec2(width, response.rect.height()),
                                                );
                                                ui.painter().rect_filled(
                                                    sheet,
                                                    0.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        246, 241, 230, 218,
                                                    ),
                                                );
                                                let fold_x = if direction > 0 {
                                                    sheet.right()
                                                } else {
                                                    sheet.left()
                                                };
                                                ui.painter().line_segment(
                                                    [
                                                        egui::pos2(fold_x, sheet.top()),
                                                        egui::pos2(fold_x, sheet.bottom()),
                                                    ],
                                                    egui::Stroke::new(
                                                        2.0,
                                                        Color32::from_black_alpha(
                                                            (fraction * 75.0) as u8,
                                                        ),
                                                    ),
                                                );
                                            }
                                        }
                                        if index + 1 < self.textures.len() {
                                            ui.add_space(gap);
                                        }
                                    }
                                });
                            });
                        });
                    if page_rects.len() == 2 {
                        let spine = egui::Rect::from_min_max(
                            egui::pos2(page_rects[0].right() - 3.0, page_rects[0].top()),
                            egui::pos2(page_rects[1].left() + 3.0, page_rects[1].bottom()),
                        );
                        ui.painter()
                            .rect_filled(spine, 0.0, Color32::from_black_alpha(25));
                    }
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(48.0);
                        if let Some(error) = &self.error {
                            design::label(ui, error, 15.0, palette.fg);
                            if ui.button("Retry").clicked() {
                                self.relayout(runtime, &ctx, self.font);
                            }
                        } else {
                            ui.spinner();
                            design::label(ui, "Loading page…", 15.0, palette.muted);
                        }
                    });
                }
            });
        if close || back {
            true
        } else {
            if self.turn.is_some_and(|(_, started)| {
                started.elapsed() < std::time::Duration::from_millis(600)
            }) {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            } else {
                self.turn = None;
            }
            if font != self.font {
                self.relayout(runtime, &ctx, font);
            } else if layout_changed || target != self.page {
                self.load_page(runtime, &ctx, target, preferences.two_page, !layout_changed);
            }
            false
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(task) = self.loading.take() {
            task.abort();
        }
    }
}

fn resume(position: f64, length: f64, pages: u32, two_page: bool) -> u32 {
    let position = if length > 0.0 {
        position / length * f64::from(pages - 1)
    } else {
        position
    };
    let page = (position.round().clamp(0.0, f64::from(pages - 1)) as u32) + 1;
    if two_page {
        ((page - 1) / 2) * 2 + 1
    } else {
        page
    }
}
