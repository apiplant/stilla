use std::collections::BTreeMap;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Button, Color32, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Stroke, TextEdit, Ui, pos2, vec2,
};
use tokio::runtime::Runtime;

use crate::artwork::{self, Artwork};
use crate::catalog::{self, Catalog, Layout as Grid, Mode, Section, Sort, Zoom};
use crate::design::{self, Palette, action, icon, icon_button, label, text, white};
use crate::server::{CollectionResponse, Item, Progress, Server};

#[derive(Default)]
pub enum View {
    #[default]
    Browse,
    Item(usize),
    Collection(Box<CollectionResponse>),
}

pub enum Action {
    Mode(Mode),
    Search,
    BrowseGalleries,
    Settings,
    Downloads,
    Rescan,
    Fullscreen,
    Open(usize),
    Play(Vec<Item>, usize, bool),
    Collection(String),
    ExpandPhotos(String),
    Back,
    Watched(usize),
    Download(usize),
    Edit(usize),
    Trash(usize),
    AddTo(usize),
    FixMatch(usize),
    PhotoQuery,
    Refresh,
}

pub struct Browser<'a> {
    pub catalog: &'a Catalog,
    pub server: &'a Server,
    pub runtime: &'a Runtime,
    pub images: &'a mut Artwork,
    pub palette: Palette,
    pub view: &'a View,
    pub mode: Mode,
    pub sections: &'a [Section],
    pub zoom: &'a mut Zoom,
    pub query: &'a mut String,
    pub sort: &'a mut Sort,
    pub search_focus: &'a mut bool,
    pub backdrop: &'a mut Option<String>,
    pub photo_group: Option<&'a str>,
    pub scroll_id: u64,
    pub playing_music: bool,
    pub activity: &'a str,
    pub error: Option<&'a str>,
}

impl Browser<'_> {
    pub fn show(mut self, ui: &mut Ui) -> Option<Action> {
        let area = ui.max_rect();
        self.palette.background(ui.painter(), area);
        let detail = match self.view {
            View::Item(index) => Some(&self.catalog.library.items[*index]),
            _ => None,
        };
        let compact = area.width() <= 800.0;
        let phone = area.width() <= 600.0;
        let background = detail
            .and_then(|it| it.backdrop.as_deref().or(it.poster.as_deref()))
            .or(self.backdrop.as_deref());
        if let Some(background) = background
            && let Some(image) =
                self.images
                    .get(ui.ctx(), self.runtime, self.server, background, 640, true)
        {
            artwork::backdrop(
                ui.painter(),
                image,
                area,
                if detail.is_some() { 0.28 } else { 0.22 },
            );
        }
        let mut result = self.header(ui, compact, phone);
        if result.is_none() && matches!(self.view, View::Browse) {
            result = self.categories(ui, compact, phone);
        }
        let margin = if phone {
            14
        } else if compact {
            16
        } else {
            40
        };
        if !self.activity.is_empty() || self.error.is_some() {
            Frame::new()
                .inner_margin(Margin::symmetric(margin, 4))
                .show(ui, |ui| {
                    if let Some(error) = self.error {
                        label(ui, error, 15.0, Color32::from_rgb(255, 138, 128));
                    } else {
                        label(ui, self.activity, 15.0, self.palette.muted);
                    }
                });
        }
        let body = Frame::new()
            .inner_margin(Margin::symmetric(margin, 6))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let height = ui.available_height()
                    - if self.playing_music {
                        if phone { 128.0 } else { 80.0 }
                    } else {
                        0.0
                    };
                ScrollArea::vertical()
                    .max_height(height.max(80.0))
                    .auto_shrink([false, false])
                    .id_salt(self.scroll_id)
                    .show(ui, |ui| {
                        let result = match self.view {
                            View::Browse => self.browse(ui, phone),
                            View::Item(index) => self.detail(ui, *index),
                            View::Collection(collection) => self.collection(ui, collection),
                        };
                        ui.add_space(140.0);
                        result
                    })
                    .inner
            })
            .inner;
        result.or(body)
    }

    fn header(&mut self, ui: &mut Ui, compact: bool, phone: bool) -> Option<Action> {
        let mut result = None;
        let lib = &self.catalog.library;
        let (item_kind, brand_icon, count_name) = catalog::kind(&lib.kind);
        let count = lib
            .items
            .iter()
            .filter(|item| item.kind == item_kind)
            .count();
        let margin = if phone {
            12
        } else if compact {
            16
        } else {
            40
        };
        let header = Frame::new()
            .inner_margin(Margin {
                left: margin,
                right: margin,
                top: if compact { 8 } else { 18 },
                bottom: 6,
            })
            .show(ui, |ui| {
                let width = ui.available_width();
                let action_count = if matches!(lib.kind.as_str(), "photos" | "ebooks") {
                    4
                } else {
                    5
                };
                let available = if compact {
                    width
                } else {
                    width - 76.0 * action_count as f32 - 130.0
                };
                ui.allocate_ui_with_layout(
                    vec2(width, if compact { 46.0 } else { 67.0 }),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = if phone { 4.0 } else { 18.0 };
                        if (!matches!(self.view, View::Browse) || self.photo_group.is_some())
                            && icon_button(ui, "back", "Back", self.palette, false).clicked()
                        {
                            result = Some(Action::Back);
                        }
                        let title = &lib.title;
                        let status = format!("{count} {count_name}");
                        let status_width = if phone {
                            0.0
                        } else {
                            status.len() as f32 * 7.5 + 12.0
                        };
                        let title_font = design::font(if phone { 21.0 } else { 30.0 }, "light");
                        let title_layout = ui.painter().layout_no_wrap(
                            title.clone(),
                            title_font.clone(),
                            self.palette.fg,
                        );
                        let remainder = (available
                            - 82.0
                            - 62.0 * usize::from(!matches!(self.view, View::Browse)) as f32)
                            .max(98.0);
                        let show_status = !phone && remainder > 200.0;
                        let status_width = if show_status { status_width } else { 0.0 };
                        let brand_width =
                            (title_layout.rect.width() + 54.0 + status_width).min(remainder);
                        let brand = design::button(ui, vec2(brand_width, 46.0), title);
                        let p = ui.painter();
                        if brand.hovered() || brand.has_focus() {
                            p.rect_filled(brand.rect, 10.0, white(15));
                        }
                        let left = brand.rect.left();
                        let y = brand.rect.center().y;
                        icon(
                            p,
                            pos2(left + 22.0, y),
                            brand_icon,
                            if phone { 24.0 } else { 32.0 },
                            self.palette.accent,
                        );
                        let limit = brand_width - 54.0 - status_width;
                        truncate(
                            p,
                            pos2(left + 50.0, y),
                            title,
                            title_font,
                            limit,
                            self.palette.fg,
                        );
                        if show_status {
                            text(
                                p,
                                pos2(brand.rect.right() - status_width + 6.0, y + 4.0),
                                Align2::LEFT_CENTER,
                                &status,
                                15.0,
                                self.palette.muted,
                            );
                        }
                        if brand.clicked() {
                            result = Some(Action::Mode(Mode::Home));
                        }
                        if icon_button(
                            ui,
                            "galleries",
                            "Browse media galleries",
                            self.palette,
                            true,
                        )
                        .clicked()
                        {
                            result = Some(Action::BrowseGalleries);
                        }
                        if !compact {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let clock = chrono::Local::now().format("%H:%M").to_string();
                                ui.ctx().request_repaint_after(Duration::from_secs(15));
                                ui.label(
                                    RichText::new(clock)
                                        .font(design::font(46.0, "thin"))
                                        .color(self.palette.fg),
                                );
                                ui.add_space(8.0);
                                ui.allocate_ui_with_layout(
                                    vec2(76.0 * action_count as f32 - 6.0, 58.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        if let Some(action) = self.actions(ui) {
                                            result = Some(action);
                                        }
                                    },
                                );
                            });
                        } else if phone {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let inner = egui::Popup::menu(&icon_button(
                                    ui,
                                    "more",
                                    "More library actions",
                                    self.palette,
                                    false,
                                ))
                                .show(|ui| self.mobile_actions(ui));
                                if let Some(action) = inner.and_then(|r| r.inner) {
                                    result = Some(action);
                                }
                            });
                        }
                    },
                );
                if compact && !phone {
                    ui.add_space(6.0);
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(action) = self.actions(ui) {
                                result = Some(action);
                            }
                        });
                    });
                }
            });
        let line = header.response.rect.bottom();
        ui.painter()
            .hline(ui.max_rect().x_range(), line, Stroke::new(1.0, white(14)));
        result
    }

    fn actions(&self, ui: &mut Ui) -> Option<Action> {
        ui.spacing_mut().item_spacing.x = 6.0;
        [
            ("search", "Search", Action::Search),
            ("download", "Get more", Action::Downloads),
            ("sources", "Settings", Action::Settings),
            ("rescan", "Rescan", Action::Rescan),
            ("tvmode", "TV", Action::Fullscreen),
        ]
        .into_iter()
        .filter(|(icon, _, _)| {
            *icon != "download"
                || !matches!(self.catalog.library.kind.as_str(), "photos" | "ebooks")
        })
        .filter_map(|(name, title, command)| {
            action(ui, name, title, self.palette)
                .on_hover_text(title)
                .clicked()
                .then_some(command)
        })
        .last()
    }

    fn mobile_actions(&self, ui: &mut Ui) -> Option<Action> {
        let mut selected = None;
        for (symbol, title, action) in [
            ("search", "Search", Action::Search),
            ("download", "Get more", Action::Downloads),
            ("sources", "Settings", Action::Settings),
            ("rescan", "Rescan", Action::Rescan),
            ("tvmode", "TV", Action::Fullscreen),
        ] {
            if symbol == "download"
                && matches!(self.catalog.library.kind.as_str(), "photos" | "ebooks")
            {
                continue;
            }
            let button = design::button(ui, vec2(215.0, 44.0), title);
            if button.hovered() || button.has_focus() {
                ui.painter().rect_filled(button.rect, 8.0, white(25));
            }
            icon(
                ui.painter(),
                button.rect.left_center() + vec2(23.0, 0.0),
                symbol,
                21.0,
                self.palette.fg,
            );
            text(
                ui.painter(),
                button.rect.left_center() + vec2(44.0, 0.0),
                Align2::LEFT_CENTER,
                title,
                14.0,
                self.palette.fg,
            );
            if button.clicked() {
                ui.close();
                selected = Some(action);
            }
        }
        selected
    }

    fn categories(&self, ui: &mut Ui, compact: bool, phone: bool) -> Option<Action> {
        let mut result = None;
        let nodes = catalog::nodes(&self.catalog.library.kind);
        Frame::new()
            .inner_margin(Margin {
                left: if compact { 16 } else { 40 },
                right: 0,
                top: if compact { 10 } else { 12 },
                bottom: 4,
            })
            .show(ui, |ui| {
                if phone {
                    let current = nodes
                        .iter()
                        .find(|(mode, _, _)| *mode == self.mode)
                        .map_or("Browse library", |entry| entry.2);
                    egui::ComboBox::from_id_salt("gallery-category")
                        .width(ui.available_width())
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for &(mode, _, name) in nodes {
                                if ui.selectable_label(mode == self.mode, name).clicked() {
                                    result = Some(Action::Mode(mode));
                                }
                            }
                        });
                } else {
                    ScrollArea::horizontal()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 14.0;
                                for &(mode, icon, name) in nodes {
                                    if design::node(
                                        ui,
                                        icon,
                                        name,
                                        self.palette,
                                        self.mode == mode,
                                        compact,
                                    )
                                    .clicked()
                                    {
                                        result = Some(Action::Mode(mode));
                                    }
                                }
                            });
                        });
                }
            });
        result
    }

    fn browse(&mut self, ui: &mut Ui, phone: bool) -> Option<Action> {
        let mut result = None;
        if self.catalog.library.kind == "photos" {
            match self.mode {
                Mode::Albums if self.photo_group.is_none() => {
                    if let Some(action) = self.photo_groups(ui, phone, false) {
                        result = Some(action);
                    }
                }
                Mode::People if self.photo_group.is_none() => {
                    return self.photo_groups(ui, phone, true);
                }
                _ => result = self.photo_toolbar(ui),
            }
        }
        let photo_queue = || {
            self.sections
                .iter()
                .filter(|s| s.kind == Grid::Photos)
                .flat_map(|s| {
                    s.indices
                        .iter()
                        .map(|&i| self.catalog.library.items[i].clone())
                })
                .collect::<Vec<_>>()
        };
        for section in self.sections {
            if section.filter {
                ui.add_space(18.0);
                if self.wall_head(ui, &section.title) {
                    result = Some(Action::Refresh);
                }
            } else {
                ui.add_space(18.0);
                let size = if section.kind == Grid::Photos {
                    15.0
                } else {
                    22.0
                };
                ui.label(
                    RichText::new(&section.title)
                        .font(design::font(
                            size,
                            if section.kind == Grid::Photos {
                                "strong"
                            } else {
                                "light"
                            },
                        ))
                        .color(self.palette.fg),
                );
            }
            ui.add_space(if section.kind == Grid::Photos {
                8.0
            } else {
                14.0
            });
            let width = ui.available_width();
            let height = self.zoom.height();
            if section.indices.is_empty() {
                label(
                    ui,
                    if self.query.is_empty() {
                        "Nothing here yet."
                    } else {
                        "No matching titles."
                    },
                    15.0,
                    self.palette.muted,
                );
            }
            if section.kind == Grid::Photos {
                let items = &self.catalog.library.items;
                let mut row = Vec::new();
                let mut used = 0.0;
                for &i in &section.indices {
                    let aspect = items[i]
                        .photo
                        .as_ref()
                        .and_then(|p| {
                            let ratio = p.width?.max(1) as f32 / p.height?.max(1) as f32;
                            Some(
                                if p.orientation.is_some_and(|orientation| orientation >= 5) {
                                    ratio.recip()
                                } else {
                                    ratio
                                },
                            )
                        })
                        .unwrap_or(1.0);
                    let tile_width =
                        (aspect * height).clamp(height * 0.45, width.max(height * 0.45));
                    if used + tile_width > width && !row.is_empty() {
                        if let Some(i) = self.photo_row(ui, &row, height) {
                            let queue = photo_queue();
                            let start = queue
                                .iter()
                                .position(|it| it.id == items[i].id)
                                .unwrap_or_default();
                            result = Some(Action::Play(queue, start, false));
                        }
                        row.clear();
                        used = 0.0;
                        ui.add_space(4.0);
                    }
                    used += tile_width + 4.0;
                    row.push((i, tile_width));
                }
                if let Some(i) = self.photo_row(ui, &row, height) {
                    let queue = photo_queue();
                    let start = queue
                        .iter()
                        .position(|it| it.id == items[i].id)
                        .unwrap_or_default();
                    result = Some(Action::Play(queue, start, false));
                }
                ui.add_space(6.0);
                continue;
            }
            let inset = if section.filter || section.immediate {
                0.0
            } else {
                4.0
            };
            ui.add_space(if inset > 0.0 { 8.0 } else { 1.0 });
            let (columns, width, height) = dimensions(width - inset * 2.0, section.kind, phone);
            let len = if section.single_row {
                columns.min(section.indices.len())
            } else {
                section.indices.len()
            };
            let indices = &section.indices[..len];
            if let Some(index) = self.grid(ui, section, indices, columns, width, height, inset) {
                result = if section.kind == Grid::Collection {
                    Some(Action::Collection(
                        self.catalog.collections[index].id.clone(),
                    ))
                } else if section.immediate {
                    let queue = section
                        .indices
                        .iter()
                        .map(|&index| self.catalog.library.items[index].clone())
                        .collect();
                    Some(Action::Play(
                        queue,
                        section
                            .indices
                            .iter()
                            .position(|&i| i == index)
                            .unwrap_or(0),
                        false,
                    ))
                } else {
                    Some(Action::Open(index))
                };
            }
            ui.add_space(if inset > 0.0 { 24.0 } else { 12.0 });
        }
        if self.sections.is_empty()
            && !(self.catalog.library.kind == "photos" && self.mode == Mode::Albums)
        {
            ui.add_space(72.0);
            ui.vertical_centered(|ui| {
                label(
                    ui,
                    match self.mode {
                        Mode::NextUp => "Start a show and the next episode waits here.",
                        Mode::Favourites => "Star a photo to see it here.",
                        Mode::Lists => "No collections here yet.",
                        _ if self.catalog.library.kind == "ebooks"
                            && self.catalog.library.items.is_empty() =>
                        {
                            "No eBooks yet. Add books such as PDF, EPUB or MOBI files, then Rescan."
                        }
                        _ if self.catalog.library.items.is_empty() => {
                            "Nothing playable here yet. Add files to this folder, then Rescan."
                        }
                        _ => "Nothing here yet.",
                    },
                    16.0,
                    self.palette.muted,
                )
            });
        }
        result
    }

    fn wall_head(&mut self, ui: &mut Ui, title: &str) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            label(ui, title, 22.0, self.palette.fg);
            if ui.available_width() > 330.0 {
                ui.add_space(ui.available_width() - 310.0);
            }
            let search = ui.add(
                TextEdit::singleline(self.query)
                    .hint_text("Filter titles…")
                    .desired_width(165.0)
                    .margin(Margin::symmetric(12, 8)),
            );
            if *self.search_focus {
                search.request_focus();
                *self.search_focus = false;
            }
            changed = search.changed();
            egui::ComboBox::from_id_salt("sort-titles")
                .width(110.0)
                .selected_text(self.sort.name())
                .show_ui(ui, |ui| {
                    for value in [Sort::Title, Sort::Year, Sort::Added] {
                        changed |= ui
                            .selectable_value(self.sort, value, value.name())
                            .changed();
                    }
                });
        });
        changed
    }

    fn photo_toolbar(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut result = None;
        let queue = || {
            self.sections
                .iter()
                .filter(|s| s.kind == Grid::Photos)
                .flat_map(|s| {
                    s.indices
                        .iter()
                        .map(|&i| self.catalog.library.items[i].clone())
                })
                .collect::<Vec<_>>()
        };
        let count: usize = self
            .sections
            .iter()
            .filter(|s| s.kind == Grid::Photos)
            .map(|s| s.indices.len())
            .sum();
        ui.horizontal_wrapped(|ui| {
            label(
                ui,
                &catalog::plural_count(count, "item"),
                14.0,
                self.palette.muted,
            );
            if ui.available_width() > 550.0 {
                ui.add_space(ui.available_width() - 515.0);
            }
            if count > 1 && pill(ui, "Slideshow", Some("slideshow"), self.palette, false).clicked()
            {
                let photos: Vec<_> = queue()
                    .into_iter()
                    .filter(|item| item.kind == "photo")
                    .collect();
                if !photos.is_empty() {
                    result = Some(Action::Play(photos, 0, true));
                }
            }
            let search = ui.add(
                TextEdit::singleline(self.query)
                    .hint_text("Search photos")
                    .desired_width(126.0)
                    .margin(Margin::symmetric(9, 6)),
            );
            if *self.search_focus {
                search.request_focus();
                *self.search_focus = false;
            }
            if search.changed() {
                result = Some(Action::PhotoQuery);
            }
            for (zoom, title) in [
                (Zoom::Day, "Days"),
                (Zoom::Month, "Months"),
                (Zoom::Year, "Years"),
            ] {
                if ui.selectable_value(self.zoom, zoom, title).changed() {
                    result = Some(Action::Refresh);
                }
            }
        });
        result
    }

    fn photo_groups(&mut self, ui: &mut Ui, phone: bool, people: bool) -> Option<Action> {
        let mut result = None;
        let items = &self.catalog.library.items;
        let mut groups = BTreeMap::new();
        if people {
            for person in &self.catalog.people {
                let name = person.name.as_deref().unwrap_or("Unnamed person");
                let poster = person
                    .photos
                    .iter()
                    .find_map(|id| self.catalog.item(id))
                    .and_then(|it| it.poster.as_deref());
                groups.insert(
                    (name.to_owned(), person.id.as_str()),
                    (poster, person.photos.len()),
                );
            }
        } else {
            let folders = &self.catalog.library.folder_albums;
            for item in items
                .iter()
                .filter(|it| it.kind == "photo" || it.kind == "video")
            {
                if let Some(parent) = &item.parent {
                    let folder = folders.get(parent);
                    let title = folder
                        .map_or_else(|| parent.rsplit('/').next().unwrap_or(parent), |f| &f.title);
                    let group = groups
                        .entry((title.to_owned(), parent.as_str()))
                        .or_insert((
                            folder
                                .and_then(|f| f.poster.as_deref())
                                .or(item.poster.as_deref()),
                            0,
                        ));
                    group.1 += 1;
                }
            }
        }
        ui.add_space(18.0);
        label(
            ui,
            if people { "People" } else { "Folders" },
            22.0,
            self.palette.fg,
        );
        ui.add_space(14.0);
        if groups.is_empty() {
            label(
                ui,
                if people {
                    "No people found yet."
                } else {
                    "Folders inside this one show here, each as an album."
                },
                15.0,
                self.palette.muted,
            );
        }
        let (columns, width, height) = dimensions(ui.available_width(), Grid::Collection, phone);
        let groups: Vec<_> = groups.into_iter().collect();
        for row in groups.chunks(columns) {
            let start = ui.cursor().min;
            for (column, ((title, key), (poster, count))) in row.iter().enumerate() {
                let rect = Rect::from_min_size(
                    start + vec2(column as f32 * (width + 20.0), 0.0),
                    vec2(width, height),
                );
                if rect.expand(50.0).intersects(ui.clip_rect()) {
                    let subtitle = catalog::plural_count(*count, "item");
                    if self.tile(ui, rect, title, &subtitle, *poster, None, None, None, None) {
                        result = Some(Action::ExpandPhotos((*key).into()));
                    }
                }
            }
            ui.add_space(height + 73.0);
        }
        result
    }

    fn photo_row(&mut self, ui: &mut Ui, row: &[(usize, f32)], height: f32) -> Option<usize> {
        if row.is_empty() {
            return None;
        }
        let (_, space) = ui.allocate_space(vec2(ui.available_width(), height));
        if !ui.is_rect_visible(space) {
            return None;
        }
        let mut result = None;
        let mut x = space.left();
        for &(i, width) in row {
            let item = &self.catalog.library.items[i];
            let rect = Rect::from_min_size(pos2(x, space.top()), vec2(width, height));
            x += width + 4.0;
            let r = ui.interact(
                rect,
                ui.scope_id().with(("photo", i, space.top().to_bits())),
                egui::Sense::click(),
            );
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.title));
            self.art(
                ui,
                rect,
                item.poster.as_deref(),
                &item.title,
                3.0,
                self.catalog.crops.items.get(&item.id).copied(),
                false,
            );
            if r.hovered() || r.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(2.0, self.palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if item.kind == "video" {
                let duration = design::time(item.duration.unwrap_or_default());
                text(
                    ui.painter(),
                    rect.right_bottom() - vec2(8.0, 6.0),
                    Align2::RIGHT_BOTTOM,
                    &duration,
                    12.0,
                    Color32::WHITE,
                );
            }
            if self.catalog.favourites.contains(&item.id) {
                icon(
                    ui.painter(),
                    rect.right_top() + vec2(-14.0, 14.0),
                    "star",
                    16.0,
                    self.palette.accent,
                );
            }
            if r.clicked() {
                result = Some(i);
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn grid(
        &mut self,
        ui: &mut Ui,
        section: &Section,
        indices: &[usize],
        columns: usize,
        width: f32,
        height: f32,
        inset: f32,
    ) -> Option<usize> {
        let mut result = None;
        let row_height = height + 76.0;
        let count = indices.len().div_ceil(columns);
        let (_, region) = ui.allocate_space(vec2(
            ui.available_width(),
            (row_height * count as f32 - 26.0).max(0.0),
        ));
        let visible = ui.clip_rect();
        let first = ((visible.top() - region.top() - 10.0) / row_height)
            .floor()
            .max(0.0) as usize;
        let end =
            (((visible.bottom() - region.top() + 10.0) / row_height).ceil() as usize).min(count);
        for row in first..end {
            for (column, &index) in indices[row * columns..((row + 1) * columns).min(indices.len())]
                .iter()
                .enumerate()
            {
                let min = region.left_top()
                    + vec2(
                        inset + column as f32 * (width + 20.0),
                        row as f32 * row_height,
                    );
                let rect = Rect::from_min_size(min, vec2(width, height));
                let clicked = ui
                    .push_id((section.title.as_str(), index), |ui| {
                        if section.kind == Grid::Collection {
                            let c = &self.catalog.collections[index];
                            let sub = catalog::plural_count(c.count, "item");
                            self.tile(
                                ui,
                                rect,
                                &c.name,
                                &sub,
                                c.covers.first().map(String::as_str),
                                None,
                                None,
                                None,
                                None,
                            )
                        } else {
                            let item = &self.catalog.library.items[index];
                            self.tile(
                                ui,
                                rect,
                                &item.title,
                                &self.catalog.subtitle(item),
                                item.poster.as_deref(),
                                item.backdrop.as_deref(),
                                self.catalog.crops.items.get(&item.id).copied(),
                                self.catalog
                                    .progress
                                    .get(&item.id)
                                    .map(|p| (p, item.duration)),
                                (section.immediate && item.kind == "video")
                                    .then_some(item.duration)
                                    .flatten(),
                            )
                        }
                    })
                    .inner;
                if clicked {
                    result = Some(index);
                }
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        title: &str,
        subtitle: &str,
        art: Option<&str>,
        bg: Option<&str>,
        crop: Option<crate::server::Crop>,
        progress: Option<(&Progress, Option<f64>)>,
        duration: Option<f64>,
    ) -> bool {
        let hit = rect.with_max_y(rect.bottom() + 47.0);
        let response = ui.interact(
            hit,
            ui.scope_id()
                .with(("tile", title, rect.left().to_bits(), rect.top().to_bits())),
            egui::Sense::click(),
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
        let active = response.hovered() || response.has_focus();
        if active
            && let Some(src) = bg.or(art)
            && self.backdrop.as_deref() != Some(src)
        {
            *self.backdrop = Some(src.into());
            ui.ctx().request_repaint();
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let rect = if active {
            Rect::from_center_size(rect.center(), rect.size() * 1.046)
        } else {
            rect
        };
        ui.painter().add(
            egui::epaint::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(61),
            }
            .as_shape(rect, 8),
        );
        let watched = progress.is_some_and(|(p, _)| p.watched);
        self.art(ui, rect, art, title, 8.0, crop, watched);
        let p = ui.painter();
        if active {
            p.rect_stroke(
                rect,
                8.0,
                Stroke::new(4.0, self.palette.accent),
                egui::StrokeKind::Outside,
            );
        }
        if watched {
            let center = rect.right_top() + vec2(-20.0, 20.0);
            p.circle_filled(center, 12.0, self.palette.accent);
            icon(p, center, "check", 15.0, Color32::from_rgb(26, 20, 8));
        } else if let Some((progress, length)) = progress
            && progress.position > 0.0
            && let Some(length) = length.or(progress.duration).filter(|d| *d > 0.0)
        {
            let bar = Rect::from_min_size(
                rect.left_bottom() + vec2(8.0, -12.0),
                vec2(rect.width() - 16.0, 4.0),
            );
            p.rect_filled(bar, 2.0, white(64));
            p.rect_filled(
                bar.with_max_x(
                    bar.min.x + bar.width() * (progress.position / length).clamp(0.0, 1.0) as f32,
                ),
                2.0,
                self.palette.accent,
            );
        }
        if let Some(seconds) = duration {
            let label = design::time(seconds);
            let r = Rect::from_min_size(rect.right_bottom() - vec2(57.0, 29.0), vec2(49.0, 21.0));
            p.rect_filled(r, 4.0, Color32::from_black_alpha(182));
            text(
                p,
                r.center(),
                Align2::CENTER_CENTER,
                &label,
                12.0,
                self.palette.fg,
            );
        }
        truncate(
            p,
            pos2(hit.left(), hit.bottom() - 26.0),
            title,
            design::font(15.0, "strong"),
            hit.width(),
            self.palette.fg,
        );
        truncate(
            p,
            pos2(hit.left(), hit.bottom() - 7.0),
            subtitle,
            FontId::proportional(13.0),
            hit.width(),
            self.palette.muted,
        );
        response.on_hover_text(title).clicked()
    }

    #[allow(clippy::too_many_arguments)]
    fn art(
        &mut self,
        ui: &Ui,
        rect: Rect,
        src: Option<&str>,
        title: &str,
        radius: f32,
        crop: Option<crate::server::Crop>,
        watched: bool,
    ) {
        let p = ui.painter();
        p.rect_filled(rect, radius, self.palette.card);
        if let Some(src) = src
            && let Some(texture) = self.images.get(
                ui.ctx(),
                self.runtime,
                self.server,
                src,
                if rect.width() > 450.0 { 600 } else { 360 },
                false,
            )
        {
            artwork::paint(
                p,
                texture,
                rect,
                radius,
                self.catalog.crop,
                crop,
                white(if watched { 140 } else { 255 }),
            );
        } else if src.is_none() {
            let hue = title
                .encode_utf16()
                .fold(7_u32, |h, c| (h * 31 + u32::from(c)) % 360) as f32
                / 360.0;
            let first = hsl(hue, 0.45, 0.32);
            let second = hsl((hue + 40.0 / 360.0) % 1.0, 0.50, 0.16);
            design::rounded_gradient(p, rect, radius, first, second);
            let text = p.layout(
                title.to_owned(),
                design::font(16.0, "strong"),
                self.palette.fg,
                (rect.width() - 24.0).max(40.0),
            );
            p.with_clip_rect(rect)
                .galley(rect.center() - text.size() / 2.0, text, self.palette.fg);
        }
        if self.catalog.library.kind == "ebooks" {
            let spine = Rect::from_min_max(
                rect.left_top(),
                pos2(
                    rect.left() + (rect.width() * 0.085).min(12.0),
                    rect.bottom(),
                ),
            );
            p.rect_filled(spine, radius, Color32::from_black_alpha(72));
            p.line_segment(
                [
                    pos2(spine.right() + 1.0, rect.top() + 8.0),
                    pos2(spine.right() + 1.0, rect.bottom() - 8.0),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(46)),
            );
            p.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, Color32::from_white_alpha(27)),
                egui::StrokeKind::Inside,
            );
        }
    }

    fn detail(&mut self, ui: &mut Ui, index: usize) -> Option<Action> {
        let item = &self.catalog.library.items[index];
        let width = ui.available_width();
        let poster_width = if width < 550.0 {
            (width * 0.27).clamp(92.0, 132.0)
        } else if item.kind == "album" {
            300.0
        } else {
            240.0
        };
        let height = if matches!(item.kind.as_str(), "album" | "artist") {
            poster_width
        } else {
            poster_width * 1.5
        };
        let mut result = None;
        ui.add_space(30.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = if width < 550.0 { 14.0 } else { 34.0 };
            let (_, rect) = ui.allocate_space(vec2(poster_width, height));
            ui.painter().add(
                egui::epaint::Shadow {
                    offset: [0, 16],
                    blur: 40,
                    spread: 0,
                    color: Color32::from_black_alpha(153),
                }
                .as_shape(rect, 12),
            );
            self.art(
                ui,
                rect,
                item.poster.as_deref(),
                &item.title,
                12.0,
                self.catalog.crops.items.get(&item.id).copied(),
                false,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(
                    RichText::new(&item.title)
                        .font(design::font(
                            if width < 550.0 { 26.0 } else { 36.0 },
                            "bold",
                        ))
                        .color(self.palette.fg),
                );
                let mut details = Vec::new();
                let game = item.kind == "game";
                let ebook = item.kind == "ebook";
                if game || ebook {
                    let format = self.catalog.subtitle(item);
                    if !format.is_empty() {
                        details.push(format);
                    }
                }
                if ebook {
                    if let Some(author) = &item.artist {
                        details.push(author.clone());
                    }
                }
                if let Some(year) = item.year {
                    details.push(year.to_string());
                }
                if let Some(date) = &item.date {
                    details.push(date.clone());
                }
                if let Some(duration) = item.duration {
                    let minutes = (duration / 60.0).round() as u64;
                    details.push(if minutes == 0 {
                        format!("{:.0} s", duration)
                    } else if minutes < 60 {
                        format!("{minutes} min")
                    } else {
                        format!("{} h {} min", minutes / 60, minutes % 60)
                    });
                }
                details.extend(item.genres.iter().cloned());
                if !details.is_empty() {
                    label(ui, &details.join(" · "), 15.0, self.palette.muted);
                }
                if let Some(tech) = &item.tech {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut labels = Vec::new();
                        if let Some(height) = tech.height {
                            labels.push(match height {
                                2000.. => "4K".into(),
                                1000.. => "1080p".into(),
                                700.. => "720p".into(),
                                _ => format!("{height}p"),
                            });
                        }
                        if tech.hdr {
                            labels.push("HDR".into());
                        }
                        if let Some(codec) = &tech.vcodec {
                            labels.push(codec.to_uppercase());
                        }
                        if let Some(codec) = &tech.acodec {
                            let channels = match tech.channels {
                                None => "".into(),
                                Some(1) => " mono".into(),
                                Some(2) => " 2.0".into(),
                                Some(6) => " 5.1".into(),
                                Some(8) => " 7.1".into(),
                                Some(n) => format!(" {n}"),
                            };
                            labels.push(codec.to_uppercase() + &channels);
                        }
                        for badge in labels {
                            Frame::new()
                                .inner_margin(Margin::symmetric(7, 1))
                                .corner_radius(4)
                                .stroke(Stroke::new(1.0, Color32::from_rgb(58, 59, 66)))
                                .show(ui, |ui| {
                                    design::label(ui, &badge, 12.0, self.palette.muted);
                                });
                        }
                    });
                }
                if item.file.is_some() {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                        if game {
                            if pill(ui, "Play", Some("play"), self.palette, true).clicked() {
                                result = Some(Action::Play(vec![item.clone()], 0, true));
                            }
                        } else if ebook {
                            let progress = self.catalog.progress.get(&item.id);
                            let resume = progress.filter(|p| p.position > 0.0);
                            if pill(
                                ui,
                                if resume.is_some() {
                                    "Continue reading"
                                } else {
                                    "Read"
                                },
                                Some("book"),
                                self.palette,
                                true,
                            )
                            .clicked()
                            {
                                result = Some(Action::Play(vec![item.clone()], 0, false));
                            }
                            if resume.is_some()
                                && pill(ui, "From the start", None, self.palette, false).clicked()
                            {
                                result = Some(Action::Play(vec![item.clone()], 0, true));
                            }
                        } else {
                            let progress = self.catalog.progress.get(&item.id);
                            let resume = progress.filter(|p| !p.watched && p.position > 0.0);
                            let play = if let Some(resume) = resume {
                                format!("Resume from {}", design::time(resume.position))
                            } else {
                                "Play".into()
                            };
                            if pill(ui, &play, Some("play"), self.palette, true).clicked() {
                                result = Some(Action::Play(vec![item.clone()], 0, false));
                            }
                            if resume.is_some()
                                && pill(ui, "From the start", None, self.palette, false).clicked()
                            {
                                result = Some(Action::Play(vec![item.clone()], 0, true));
                            }
                            let watched = progress.is_some_and(|p| p.watched);
                            if pill(
                                ui,
                                if watched { "Watched" } else { "Mark watched" },
                                watched.then_some("check"),
                                self.palette,
                                false,
                            )
                            .clicked()
                            {
                                result = Some(Action::Watched(index));
                            }
                        }
                        if pill(ui, "Download", Some("download"), self.palette, false).clicked() {
                            result = Some(Action::Download(index));
                        }
                        if pill(ui, "Edit metadata", Some("edit"), self.palette, false).clicked() {
                            result = Some(Action::Edit(index));
                        }
                        let mut danger = self.palette;
                        danger.accent = Color32::from_rgb(176, 50, 45);
                        if pill(ui, "Delete", Some("trash"), danger, true).clicked() {
                            result = Some(Action::Trash(index));
                        }
                        if matches!(
                            item.kind.as_str(),
                            "game" | "movie" | "video" | "episode" | "track"
                        ) {
                            let title = if game || item.kind == "movie" {
                                "Add to collection"
                            } else {
                                "Add to playlist"
                            };
                            if pill(ui, title, Some("addto"), self.palette, false).clicked() {
                                result = Some(Action::AddTo(index));
                            }
                        }
                    });
                    ui.add_space(8.0);
                }
                if item.file.is_none() && matches!(item.kind.as_str(), "show" | "album") {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if pill(ui, "Edit metadata", Some("edit"), self.palette, false).clicked() {
                            result = Some(Action::Edit(index));
                        }
                        if item.kind == "show"
                            && pill(ui, "Add to collection", Some("addto"), self.palette, false)
                                .clicked()
                        {
                            result = Some(Action::AddTo(index));
                        }
                    });
                }
                if let Some(overview) = &item.overview {
                    label(ui, overview, 15.0, self.palette.fg);
                }
                if let Some(file) = &item.file {
                    label(ui, file, 12.0, self.palette.muted);
                }
                if !item.people.is_empty() {
                    label(ui, &item.people.join(" · "), 14.0, self.palette.muted);
                }
                if matches!(item.kind.as_str(), "movie" | "show" | "album") {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 13.0;
                        if let Some((provider, _)) = item
                            .matched
                            .as_deref()
                            .and_then(|value| value.split_once(':'))
                        {
                            label(
                                ui,
                                &format!("Information from {provider}"),
                                13.0,
                                self.palette.muted,
                            );
                        }
                        if ui
                            .link(RichText::new("Fix match").color(self.palette.accent))
                            .clicked()
                        {
                            result = Some(Action::FixMatch(index));
                        }
                    });
                }
            });
        });
        let children = if item.kind == "show" {
            self.catalog.episodes(item)
        } else {
            self.catalog.ordered_children(item)
        };
        if children.is_empty() {
            return result;
        }
        ui.add_space(22.0);
        let mut season = None;
        for (position, &child) in children.iter().enumerate() {
            let item = &self.catalog.library.items[child];
            if item.kind == "episode" && season != item.disc {
                season = item.disc;
                if let Some(season) = season {
                    ui.add_space(12.0);
                    label(ui, &format!("Season {season}"), 20.0, self.palette.fg);
                    ui.add_space(8.0);
                }
            }
            if list_row(
                ui,
                &item.title,
                &self.catalog.subtitle(item),
                false,
                self.palette,
            )
            .clicked()
            {
                if item.file.is_some() {
                    let queue = children
                        .iter()
                        .map(|&i| self.catalog.library.items[i].clone())
                        .collect();
                    result = Some(Action::Play(queue, position, false));
                } else {
                    result = Some(Action::Open(child));
                }
            }
            ui.add_space(6.0);
        }
        result
    }

    fn collection(&mut self, ui: &mut Ui, collection: &CollectionResponse) -> Option<Action> {
        ui.add_space(24.0);
        label(ui, &collection.collection.name, 36.0, self.palette.fg);
        if let Some(overview) = &collection.collection.overview {
            label(ui, overview, 15.0, self.palette.muted);
        }
        ui.add_space(16.0);
        let mut result = None;
        for (index, item) in collection.items.iter().enumerate() {
            if list_row(
                ui,
                &item.title,
                item.library.as_deref().unwrap_or_default(),
                false,
                self.palette,
            )
            .clicked()
            {
                result = if item.kind == "game" {
                    Some(Action::Play(vec![item.clone()], 0, true))
                } else if item.file.is_some() {
                    Some(Action::Play(collection.items.clone(), index, false))
                } else {
                    self.catalog.item_index(&item.id).map(Action::Open)
                };
            }
            ui.add_space(6.0);
        }
        result
    }
}

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let channel = |offset: f32| {
        let k = (offset + h * 12.0_f32) % 12.0_f32;
        let a = s * l.min(1.0 - l);
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(channel(0.0), channel(8.0), channel(4.0))
}

fn dimensions(available: f32, grid: Grid, phone: bool) -> (usize, f32, f32) {
    let wide = matches!(grid, Grid::Wide | Grid::Collection);
    let minimum = match (wide, phone) {
        (true, false) => 320.0,
        (true, true) => 155.0,
        (false, true) => 110.0,
        _ => 190.0,
    };
    let columns = (((available + 20.0) / (minimum + 20.0)).floor() as usize).max(1);
    let width = (available - (columns - 1) as f32 * 20.0) / columns as f32;
    let ratio = if wide {
        9.0 / 16.0
    } else if grid == Grid::Square {
        1.0
    } else {
        1.5
    };
    (columns, width, width * ratio)
}

fn truncate(
    p: &egui::Painter,
    anchor: egui::Pos2,
    title: &str,
    font: FontId,
    width: f32,
    color: Color32,
) {
    if width <= 0.0 {
        return;
    }
    let mut text = egui::text::LayoutJob::simple(title.to_owned(), font, color, width);
    text.wrap.max_rows = 1;
    text.wrap.break_anywhere = true;
    let galley = p.layout_job(text);
    p.galley(
        pos2(anchor.x, anchor.y - galley.size().y / 2.0),
        galley,
        color,
    );
}

pub fn pill(
    ui: &mut Ui,
    title: &str,
    symbol: Option<&str>,
    palette: Palette,
    primary: bool,
) -> egui::Response {
    let button = Button::new(
        RichText::new(title)
            .color(if primary { Color32::WHITE } else { palette.fg })
            .size(15.0),
    )
    .fill(if primary { palette.accent } else { white(25) })
    .corner_radius(8)
    .min_size(vec2(74.0, 36.0));
    if let Some(symbol) = symbol {
        let size = ui
            .painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(15.0), palette.fg)
            .size();
        let response = design::button(ui, vec2(size.x + 57.0, 36.0), title);
        let fill = if response.hovered() || response.has_focus() {
            if primary {
                design::mix(palette.accent, Color32::WHITE, 0.18)
            } else {
                white(41)
            }
        } else if primary {
            palette.accent
        } else {
            white(25)
        };
        ui.painter().rect_filled(response.rect, 8.0, fill);
        let color = if primary { Color32::WHITE } else { palette.fg };
        icon(
            ui.painter(),
            response.rect.left_center() + vec2(24.0, 0.0),
            symbol,
            18.0,
            color,
        );
        text(
            ui.painter(),
            response.rect.left_center() + vec2(39.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            15.0,
            color,
        );
        response
    } else {
        ui.add(button)
    }
}

pub fn list_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    palette: Palette,
) -> egui::Response {
    let response = design::button(ui, vec2(ui.available_width(), 53.0), title);
    if response.hovered() || response.has_focus() || selected {
        ui.painter().rect_filled(response.rect, 8.0, white(25));
    }
    let left = response.rect.left() + 12.0;
    truncate(
        ui.painter(),
        pos2(left, response.rect.top() + 16.0),
        title,
        design::font(15.0, "strong"),
        response.rect.width() - 24.0,
        palette.fg,
    );
    truncate(
        ui.painter(),
        pos2(left, response.rect.top() + 36.0),
        subtitle,
        FontId::proportional(13.0),
        response.rect.width() - 24.0,
        palette.muted,
    );
    response
}
