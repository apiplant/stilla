use anyhow::{Result, ensure};
use eframe::egui::{self, Align2, Color32, Rect, RichText, ScrollArea, TextEdit, Ui, vec2};
use reqwest::Url;
use serde::Deserialize;

use crate::design::{self, Palette};
use crate::server::{Item, Server, Stream};
use crate::{GalleryApp, Reply, Screen, artwork, panels, primary_button};

const PREVIEW_LIMIT: usize = 8;

#[derive(Clone, Deserialize)]
pub(super) struct Provider {
    pub id: String,
    name: String,
    description: String,
    key_help: String,
    enabled: bool,
    needs_key: bool,
    available: bool,
    categories: Vec<Category>,
}

#[derive(Clone, Deserialize)]
struct Category {
    id: String,
    title: String,
}

#[derive(Deserialize)]
pub(super) struct Page {
    items: Vec<Title>,
    next: Option<String>,
}

#[derive(Deserialize)]
struct Title {
    id: String,
    title: String,
    kind: String,
    summary: String,
    byline: String,
    artwork: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Detail {
    title: Title,
    playback: Option<Playback>,
    seasons: Vec<Season>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct Season {
    number: u32,
    title: String,
    episodes: Vec<Episode>,
}

#[derive(Deserialize)]
struct Episode {
    number: u32,
    title: String,
    playback: Playback,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Playback {
    Direct { url: String },
    Embed { page: String },
    External { page: String },
}

impl Playback {
    fn label(&self) -> &'static str {
        match self {
            Self::Direct { .. } => "Play",
            Self::Embed { .. } | Self::External { .. } => "Open in browser",
        }
    }
}

pub(super) fn public_url(input: &str) -> Result<Url> {
    let url = Url::parse(input)?;
    ensure!(
        url.scheme() == "https"
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "This provider returned an invalid HTTPS link."
    );
    Ok(url)
}

#[derive(Default)]
pub(super) struct Streaming {
    providers: Vec<Provider>,
    providers_loaded: bool,
    provider_list_task: Option<tokio::task::JoinHandle<Result<Vec<Provider>>>>,
    providers_error: Option<String>,
    selected: usize,
    category: Option<String>,
    query: String,
    search: String,
    items: Vec<Title>,
    next: Option<String>,
    detail: Option<Detail>,
    season: usize,
    key: String,
    settings: bool,
}

impl GalleryApp {
    pub(super) fn open_streaming_provider(
        &mut self,
        ctx: &egui::Context,
        preferred: Option<String>,
    ) {
        self.finish_playback();
        self.drawer = None;
        self.screen = Screen::Streaming;
        self.streaming = Streaming::default();
        self.load_streaming_providers(ctx, preferred, true);
    }

    fn streaming_server(&self) -> Option<Server> {
        Some(
            self.server
                .as_ref()?
                .in_workspace(&self.workspace.as_ref()?.id),
        )
    }

    fn load_streaming_providers(
        &mut self,
        ctx: &egui::Context,
        preferred: Option<String>,
        browse: bool,
    ) {
        if let Some(server) = self.streaming_server() {
            self.request(ctx, "Loading streaming providers…", async move {
                Ok(Reply::StreamingProviders(
                    server.streaming_providers().await?,
                    preferred,
                    browse,
                ))
            });
        }
    }

    fn load_streaming_provider_list(&mut self, ctx: &egui::Context) {
        let Some(server) = self.streaming_server() else {
            return;
        };
        let ctx = ctx.clone();
        self.streaming.providers_error = None;
        self.streaming.provider_list_task = Some(self.runtime.spawn(async move {
            let result = server.streaming_providers().await;
            ctx.request_repaint();
            result
        }));
    }

    pub(super) fn select_streaming_providers(
        &mut self,
        ctx: &egui::Context,
        providers: Vec<Provider>,
        preferred: Option<String>,
        browse: bool,
    ) {
        self.streaming = Streaming {
            selected: preferred
                .and_then(|id| providers.iter().position(|p| p.id == id))
                .or_else(|| providers.iter().position(|p| p.available))
                .unwrap_or(0),
            providers_loaded: true,
            provider_list_task: None,
            providers_error: None,
            providers,
            ..Default::default()
        };
        if browse {
            self.browse_streaming(ctx, None);
        }
    }

    pub(super) fn show_streaming_page(&mut self, page: Page, append: bool) {
        if !append {
            self.streaming.items.clear();
        }
        for item in page.items {
            if !self.streaming.items.iter().any(|old| old.id == item.id) {
                self.streaming.items.push(item);
            }
        }
        self.streaming.next = page.next;
    }

    pub(super) fn show_streaming_detail(&mut self, detail: Detail) {
        self.streaming.detail = Some(detail);
        self.streaming.season = 0;
    }

    fn browse_streaming(&mut self, ctx: &egui::Context, cursor: Option<String>) {
        let Some(provider) = self.streaming.providers.get(self.streaming.selected) else {
            return;
        };
        if !provider.available {
            return;
        }
        let Some(server) = self.streaming_server() else {
            return;
        };
        let (id, search, category) = (
            provider.id.clone(),
            self.streaming.search.clone(),
            self.streaming.category.clone(),
        );
        if cursor.is_none() {
            self.streaming.items.clear();
            self.streaming.next = None;
        }
        self.request(ctx, "Loading streaming titles…", async move {
            let page = server
                .browse_streaming(&id, &search, category.as_deref(), cursor.as_deref())
                .await?;
            Ok(Reply::StreamingPage(page, cursor.is_some()))
        });
    }

    fn save_streaming_provider(
        &mut self,
        ctx: &egui::Context,
        id: String,
        key: Option<String>,
        enabled: Option<bool>,
    ) {
        if let Some(server) = self.streaming_server() {
            self.request(ctx, "Saving provider settings…", async move {
                server
                    .save_streaming_provider(&id, key.as_deref(), enabled)
                    .await?;
                Ok(Reply::StreamingProviders(
                    server.streaming_providers().await?,
                    Some(id),
                    true,
                ))
            });
        }
    }

    fn play_streaming(
        &mut self,
        ctx: &egui::Context,
        id: String,
        title: String,
        playback: Playback,
    ) -> Result<()> {
        match playback {
            Playback::Direct { url } => {
                let stream = Stream {
                    url: public_url(&url)?,
                    authorization: String::new(),
                    subtitles: vec![],
                };
                let item = Item {
                    id,
                    title,
                    kind: "video".into(),
                    ..Default::default()
                };
                self.request(ctx, "Opening video…", async move {
                    Ok(Reply::Playing(vec![item], 0, stream, 0.0, false))
                });
            }
            Playback::Embed { page } | Playback::External { page } => {
                ctx.open_url(egui::OpenUrl::new_tab(public_url(&page)?.to_string()));
            }
        }
        Ok(())
    }

    pub(super) fn streaming_entry(&mut self, ui: &mut Ui) -> bool {
        let palette = Palette::theme(self.theme);
        let Some(workspace_name) = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.name.clone())
        else {
            return false;
        };
        if self
            .streaming
            .provider_list_task
            .as_ref()
            .is_some_and(|task| task.is_finished())
            && let Some(task) = self.streaming.provider_list_task.take()
        {
            match self.runtime.block_on(task) {
                Ok(Ok(providers)) => {
                    self.streaming.providers = providers;
                    self.streaming.providers_loaded = true;
                    self.streaming.providers_error = None;
                }
                Ok(Err(error)) => {
                    self.streaming.providers_error = Some(error.to_string());
                }
                Err(error) => {
                    self.streaming.providers_error = Some(error.to_string());
                }
            }
        }
        if !self.streaming.providers_loaded
            && self.streaming.provider_list_task.is_none()
            && self.streaming.providers_error.is_none()
        {
            self.load_streaming_provider_list(ui.ctx());
        }
        if !self.streaming.providers_loaded {
            if let Some(error) = &self.streaming.providers_error {
                design::label(
                    ui,
                    &format!("Streaming sources unavailable: {error}"),
                    12.0,
                    palette.muted,
                );
                if ui.button("Retry streaming sources").clicked() {
                    self.load_streaming_provider_list(ui.ctx());
                }
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading streaming sources…");
                });
            }
            return false;
        }
        if self.streaming.providers.is_empty() {
            design::label(ui, "No streaming sources available.", 12.0, palette.muted);
            return false;
        }
        for provider in self.streaming.providers.clone() {
            let title = format!("Streaming · {}", provider.name);
            if panels::gallery_sidebar_row(
                ui,
                "clips",
                &title,
                &workspace_name,
                false,
                None,
                palette,
            )
            .clicked()
            {
                self.open_streaming_provider(ui.ctx(), Some(provider.id));
                return true;
            }
        }
        false
    }

    pub(super) fn streaming_ui(&mut self, ui: &mut Ui) {
        let palette = Palette::theme(self.theme);
        ui.horizontal(|ui| {
            if ui.button("← Media galleries").clicked() {
                self.streaming = Streaming::default();
                if self.catalog.is_some() {
                    self.screen = Screen::Library;
                } else {
                    self.screen = Screen::Galleries;
                }
                self.error = None;
            }
            design::label(ui, "Streaming", 25.0, palette.fg);
        });
        if !matches!(self.screen, Screen::Streaming) {
            return;
        }
        ui.add_space(10.0);
        let mut choose = self.streaming.selected;
        ui.horizontal_wrapped(|ui| {
            for (index, provider) in self.streaming.providers.iter().enumerate() {
                if ui
                    .selectable_label(index == choose, &provider.name)
                    .clicked()
                {
                    choose = index;
                }
            }
        });
        if choose != self.streaming.selected {
            self.streaming = Streaming {
                providers: std::mem::take(&mut self.streaming.providers),
                selected: choose,
                providers_loaded: true,
                provider_list_task: None,
                providers_error: None,
                ..Default::default()
            };
            self.error = None;
            self.browse_streaming(ui.ctx(), None);
        }
        let Some(provider) = self.streaming.providers.get(choose).cloned() else {
            if self.pending.is_none() && ui.button("Reload providers").clicked() {
                self.load_streaming_providers(ui.ctx(), None, true);
            }
            return;
        };
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&provider.description).color(palette.muted));
            if ui.button("Provider settings").clicked() {
                self.streaming.settings = !self.streaming.settings;
            }
        });
        if self.streaming.settings || !provider.available {
            ui.add_space(8.0);
            if !provider.key_help.is_empty() {
                ui.label(&provider.key_help);
                ui.label(
                    RichText::new("Workspace admins can manage this key.").color(palette.muted),
                );
                ui.horizontal_wrapped(|ui| {
                    let key = ui.add(
                        TextEdit::singleline(&mut self.streaming.key)
                            .password(true)
                            .char_limit(256)
                            .hint_text(if provider.needs_key {
                                "API key"
                            } else {
                                "Replacement API key"
                            }),
                    );
                    let ready = !self.streaming.key.trim().is_empty();
                    let save = ui
                        .add_enabled(ready, egui::Button::new("Save key"))
                        .clicked()
                        || (ready
                            && key.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if save {
                        let key = std::mem::take(&mut self.streaming.key);
                        self.save_streaming_provider(
                            ui.ctx(),
                            provider.id.clone(),
                            Some(key),
                            Some(true),
                        );
                    } else if !provider.needs_key && ui.button("Remove key").clicked() {
                        self.save_streaming_provider(
                            ui.ctx(),
                            provider.id.clone(),
                            Some(String::new()),
                            None,
                        );
                    }
                });
            }
            if !provider.needs_key
                && ui
                    .button(if provider.enabled {
                        "Disable for this workspace"
                    } else {
                        "Enable for this workspace"
                    })
                    .clicked()
            {
                self.save_streaming_provider(
                    ui.ctx(),
                    provider.id.clone(),
                    None,
                    Some(!provider.enabled),
                );
            }
            ui.separator();
        }
        if !provider.available {
            return;
        }
        if self.streaming.detail.is_some() {
            self.streaming_detail_ui(ui, palette);
        } else {
            self.streaming_catalog_ui(ui, &provider, palette);
        }
    }

    fn streaming_catalog_ui(&mut self, ui: &mut Ui, provider: &Provider, palette: Palette) {
        ui.add_space(13.0);
        let mut submit = false;
        ui.horizontal(|ui| {
            let input = ui.add(
                TextEdit::singleline(&mut self.streaming.query)
                    .desired_width(310.0)
                    .char_limit(120)
                    .hint_text(format!("Search {}", provider.name)),
            );
            submit = ui.add(primary_button("Search", 86.0)).clicked()
                || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        });
        if submit {
            self.streaming.search = self.streaming.query.trim().to_owned();
            self.browse_streaming(ui.ctx(), None);
        }
        ui.add_space(8.0);
        let previous = self.streaming.category.clone();
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.streaming.category.is_none(), "All")
                .clicked()
            {
                self.streaming.category = None;
            }
            for category in &provider.categories {
                if ui
                    .selectable_label(
                        self.streaming.category.as_ref() == Some(&category.id),
                        &category.title,
                    )
                    .clicked()
                {
                    self.streaming.category = Some(category.id.clone());
                }
            }
        });
        if self.streaming.category != previous {
            self.browse_streaming(ui.ctx(), None);
        }
        ui.add_space(14.0);
        let Some(server) = self.streaming_server() else {
            return;
        };
        let searching = !self.streaming.search.trim().is_empty();
        let section_title = if searching {
            format!("Results for \u{201c}{}\u{201d}", self.streaming.search)
        } else {
            self.streaming
                .category
                .as_ref()
                .and_then(|category| {
                    provider
                        .categories
                        .iter()
                        .find(|entry| &entry.id == category)
                        .map(|entry| entry.title.clone())
                })
                .unwrap_or_else(|| "Popular titles".into())
        };
        if !searching
            && self.streaming.items.is_empty()
            && self.pending.is_none()
            && self.error.is_none()
        {
            ui.label(RichText::new("No titles found.").color(palette.muted));
        }
        if searching
            && self.streaming.items.is_empty()
            && self.pending.is_none()
            && self.error.is_none()
        {
            ui.label(
                RichText::new(format!(
                    "No matches for \u{201c}{}\u{201d} on {}.",
                    self.streaming.search, provider.name
                ))
                .color(palette.muted),
            );
        }
        ui.add_space(8.0);
        design::label(ui, &section_title, 20.0, palette.fg);
        ui.label(
            RichText::new(if searching {
                format!(
                    "{} title{} loaded{}",
                    self.streaming.items.len(),
                    if self.streaming.items.len() == 1 {
                        ""
                    } else {
                        "s"
                    },
                    if self.streaming.next.is_some() {
                        " · search has more results"
                    } else {
                        ""
                    }
                )
            } else {
                format!("Search to explore the full {} catalog.", provider.name)
            })
            .color(palette.muted),
        );
        ui.add_space(8.0);
        let mut open = None;
        let mut load_more = false;
        ScrollArea::vertical()
            .id_salt("streaming-catalog")
            .show(ui, |ui| {
                let columns = ((ui.available_width() + 12.0) / 190.0).floor().max(1.0) as usize;
                let width = ((ui.available_width() - 12.0 * (columns - 1) as f32) / columns as f32)
                    .min(270.0);
                let visible_count = if searching {
                    self.streaming.items.len()
                } else {
                    self.streaming.items.len().min(PREVIEW_LIMIT)
                };
                for row in self.streaming.items[..visible_count].chunks(columns) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for item in row {
                            let response = ui
                                .push_id(&item.id, |ui| {
                                    design::button(
                                        ui,
                                        vec2(width, width * 9.0 / 16.0 + 52.0),
                                        &item.title,
                                    )
                                })
                                .inner;
                            let rect = response.rect;
                            let art =
                                Rect::from_min_size(rect.min, vec2(width, width * 9.0 / 16.0));
                            ui.painter().rect_filled(rect, 8.0, palette.card);
                            if let Some(texture) = item.artwork.as_deref().and_then(|source| {
                                self.images.get(
                                    ui.ctx(),
                                    &self.runtime,
                                    &server,
                                    source,
                                    320,
                                    false,
                                )
                            }) {
                                artwork::paint(
                                    ui.painter(),
                                    texture,
                                    art,
                                    8.0,
                                    true,
                                    None,
                                    Color32::WHITE,
                                );
                            } else {
                                design::icon(
                                    ui.painter(),
                                    art.center(),
                                    "clips",
                                    28.0,
                                    palette.muted,
                                );
                            }
                            if response.hovered() || response.has_focus() {
                                ui.painter().rect_stroke(
                                    rect,
                                    8.0,
                                    egui::Stroke::new(1.0, palette.accent),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let painter = ui.painter().with_clip_rect(rect.shrink(8.0));
                            painter.text(
                                art.left_bottom() + vec2(10.0, 9.0),
                                Align2::LEFT_TOP,
                                &item.title,
                                design::font(14.0, "strong"),
                                palette.fg,
                            );
                            painter.text(
                                art.left_bottom() + vec2(10.0, 28.0),
                                Align2::LEFT_TOP,
                                if item.kind == "series" {
                                    "Series"
                                } else {
                                    &item.byline
                                },
                                design::font(12.0, "regular"),
                                palette.muted,
                            );
                            if response.clicked() {
                                open = Some(item.id.clone());
                            }
                        }
                    });
                    ui.add_space(9.0);
                }
                if searching && self.streaming.next.is_some() {
                    load_more = ui.button("Load more").clicked();
                }
            });
        if let Some(id) = open {
            let provider = provider.id.clone();
            self.request(ui.ctx(), "Loading title…", async move {
                Ok(Reply::StreamingDetail(
                    server.streaming_detail(&provider, &id).await?,
                ))
            });
        } else if load_more {
            self.browse_streaming(ui.ctx(), self.streaming.next.clone());
        }
    }

    fn streaming_detail_ui(&mut self, ui: &mut Ui, palette: Palette) {
        if ui.button("← Browse titles").clicked() {
            self.streaming.detail = None;
            self.error = None;
            return;
        }
        let Some(detail) = &self.streaming.detail else {
            return;
        };
        let mut play = None;
        ScrollArea::vertical()
            .id_salt("streaming-detail")
            .show(ui, |ui| {
                ui.set_max_width(740.0);
                ui.add_space(12.0);
                design::label(ui, &detail.title.title, 26.0, palette.fg);
                ui.label(RichText::new(&detail.title.byline).color(palette.muted));
                if !detail.title.summary.is_empty() {
                    ui.add_space(8.0);
                    ui.label(&detail.title.summary);
                }
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(playback) = &detail.playback
                        && ui.button(playback.label()).clicked()
                    {
                        play = Some((
                            detail.title.id.clone(),
                            detail.title.title.clone(),
                            playback.clone(),
                        ));
                    }
                    if let Some(url) = detail
                        .source
                        .as_deref()
                        .and_then(|url| public_url(url).ok())
                    {
                        ui.hyperlink_to("About this title ↗", url.as_str());
                    }
                });
                if detail.seasons.is_empty() {
                    return;
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label("Season");
                    let label = |season: &Season| {
                        if season.title.is_empty() {
                            format!("Season {}", season.number)
                        } else {
                            season.title.clone()
                        }
                    };
                    egui::ComboBox::from_id_salt("streaming-season")
                        .selected_text(label(&detail.seasons[self.streaming.season]))
                        .show_ui(ui, |ui| {
                            for (index, season) in detail.seasons.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.streaming.season,
                                    index,
                                    label(season),
                                );
                            }
                        });
                });
                for episode in &detail.seasons[self.streaming.season].episodes {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(format!("{}. {}", episode.number, episode.title));
                        if ui.button(episode.playback.label()).clicked() {
                            let id = format!(
                                "{}:{}:{}",
                                detail.title.id, self.streaming.season, episode.number
                            );
                            play = Some((id, episode.title.clone(), episode.playback.clone()));
                        }
                    });
                }
            });
        if let Some((id, title, playback)) = play
            && let Err(error) = self.play_streaming(ui.ctx(), id, title, playback)
        {
            self.error = Some(error.to_string());
        }
    }
}
