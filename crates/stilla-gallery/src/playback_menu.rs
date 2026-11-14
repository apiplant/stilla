use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Margin, Order, Rect, RichText, Stroke, Ui, pos2, vec2,
};

use crate::design::{self, Palette, icon, text, white};
use crate::playback_ui::{PlayerAction, control};
use crate::player::{Player, Track};
use crate::server::SubtitleSearch;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Subtitles,
    Audio,
    Speed,
    Find,
}

#[derive(Default)]
pub struct Menus {
    pub open: Option<Menu>,
    find: Find,
    last_size: Option<egui::Vec2>,
}

#[derive(Default)]
struct Find {
    title: String,
    languages: String,
    search: Option<SubtitleSearch>,
    busy: bool,
    saving: Option<String>,
    error: Option<String>,
}

const SPEEDS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
const MENU_TEXT: Color32 = Color32::from_gray(238);
const DETAIL: Color32 = Color32::from_gray(153);

impl Menus {
    pub fn toggle(&mut self, menu: Menu) {
        self.open = (self.open != Some(menu)).then_some(menu);
    }

    pub fn show(
        &mut self,
        ui: &Ui,
        window: Rect,
        player: &Player,
        title: &str,
        previous: Option<Menu>,
        palette: Palette,
    ) -> Option<PlayerAction> {
        let menu = self.open?;
        let width = match menu {
            Menu::Speed => 180.0_f32,
            Menu::Find => 520.0,
            _ => 340.0,
        }
        .min(window.width() - 32.0);
        let max_height = (window.height() - 140.0).max(106.0);
        let panel = egui::Area::new(ui.scope_id().with(("playback-menu", menu as u8)))
            .default_size(vec2(width, max_height))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, [-16.0, -84.0])
            .movable(false)
            .show(ui.ctx(), |ui| {
                ui.set_max_height(max_height);
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(22, 22, 26, 245))
                    .corner_radius(12)
                    .inner_margin(8)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                        color: Color32::from_black_alpha(128),
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        ui.set_width(width - 16.0);
                        egui::ScrollArea::vertical()
                            .id_salt(menu as u8)
                            .max_height(max_height - 16.0)
                            .show(ui, |ui| self.content(ui, menu, player, title, palette))
                            .inner
                    })
                    .inner
            });
        let size = panel.response.rect.size();
        if self.last_size.replace(size) != Some(size) {
            ui.ctx().request_repaint();
        }
        if previous == self.open
            && ui.input(|input| {
                input.pointer.any_click()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !panel.response.rect.contains(pos))
            })
        {
            self.open = None;
        }
        panel.inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        menu: Menu,
        player: &Player,
        title: &str,
        palette: Palette,
    ) -> Option<PlayerAction> {
        if menu == Menu::Find {
            return self.find.ui(ui, &mut self.open, palette);
        }
        heading(
            ui,
            match menu {
                Menu::Subtitles => "Subtitles",
                Menu::Audio => "Audio",
                Menu::Speed => "Speed",
                Menu::Find => unreachable!(),
            },
        );
        match menu {
            Menu::Speed => {
                for &speed in SPEEDS {
                    let title = if speed == 1.0 {
                        "Normal".into()
                    } else {
                        format!("{speed}×")
                    };
                    let selected = player.speed == speed;
                    if choice(ui, &title, "", selected, palette) {
                        player.command(&["set", "speed", &speed.to_string()]);
                        self.open = None;
                    }
                }
            }
            Menu::Audio => {
                for track in player.tracks.iter().filter(|track| track.kind == "audio") {
                    let language = language_name(&track.language);
                    let title = if track.title.is_empty() {
                        language
                    } else {
                        &track.title
                    };
                    let channels = match track.channels {
                        0 => String::new(),
                        1 => "Mono".into(),
                        2 => "Stereo".into(),
                        6 => "5.1".into(),
                        8 => "7.1".into(),
                        n => format!("{n} ch"),
                    };
                    let codec = track.codec.to_uppercase();
                    let detail = [
                        if track.title.is_empty() { "" } else { language },
                        &codec,
                        &channels,
                        if track.default { "default" } else { "" },
                    ]
                    .into_iter()
                    .filter(|label| !label.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    if choice(
                        ui,
                        title,
                        &detail,
                        player.audio_id == Some(track.id),
                        palette,
                    ) {
                        player.command(&["set", "aid", &track.id.to_string()]);
                        self.open = None;
                    }
                }
            }
            Menu::Subtitles => {
                if choice(ui, "Off", "", player.subtitle_id.is_none(), palette) {
                    player.command(&["set", "sid", "no"]);
                    self.open = None;
                }
                for external in [true, false] {
                    for track in player
                        .tracks
                        .iter()
                        .filter(|track| track.kind == "sub" && track.external.is_some() == external)
                    {
                        let (title, detail) = subtitle_label(track);
                        if choice(
                            ui,
                            &title,
                            &detail,
                            player.subtitle_id == Some(track.id),
                            palette,
                        ) {
                            player.command(&["set", "sid", &track.id.to_string()]);
                            self.open = None;
                        }
                    }
                }
                if menu_item(
                    ui,
                    "Download subtitles…",
                    "",
                    Some("download"),
                    palette.accent,
                ) {
                    self.open = Some(Menu::Find);
                    self.find = Find {
                        title: title.to_owned(),
                        languages: "en".into(),
                        busy: true,
                        ..Find::default()
                    };
                    return Some(self.find.action());
                }
                ui.add_space(6.0);
                let (_, line) = ui.allocate_space(vec2(ui.available_width(), 1.0));
                ui.painter().hline(
                    line.shrink2(vec2(4.0, 0.0)).x_range(),
                    line.center().y,
                    Stroke::new(1.0, white(25)),
                );
                ui.add_space(6.0);
                let delay = player.subtitle_delay;
                let size = player.subtitle_size;
                let label = if delay > 0.0 {
                    format!("+{delay:.1} s")
                } else {
                    format!("{delay:.1} s")
                };
                adjust(ui, "Delay", &label, "Earlier (z)", "Later (x)", |delta| {
                    player.command(&["add", "sub-delay", if delta < 0.0 { "-0.1" } else { "0.1" }]);
                });
                adjust(
                    ui,
                    "Size",
                    &format!("{:.0}%", size * 100.0),
                    "Smaller",
                    "Larger",
                    |delta| {
                        player.command(&[
                            "set",
                            "sub-scale",
                            &format!("{:.1}", (size + delta).clamp(0.6, 2.2)),
                        ]);
                    },
                );
            }
            Menu::Find => unreachable!(),
        }
        None
    }

    pub fn finish_search(&mut self, result: Result<SubtitleSearch, String>) {
        self.find.busy = false;
        match result {
            Ok(results) => self.find.search = Some(results),
            Err(error) => self.find.error = Some(error),
        }
    }

    pub fn finish_download(&mut self, result: Result<reqwest::Url, String>, player: &Player) {
        self.find.saving = None;
        match result {
            Ok(url) => {
                player.command(&["sub-add", url.as_str(), "select"]);
                if self.open == Some(Menu::Find) {
                    self.open = None;
                }
            }
            Err(error) => self.find.error = Some(error),
        }
    }
}

impl Find {
    fn action(&self) -> PlayerAction {
        PlayerAction::SearchSubtitles {
            title: self.title.clone(),
            languages: self
                .languages
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|lang| !lang.is_empty())
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    fn ui(
        &mut self,
        ui: &mut Ui,
        open: &mut Option<Menu>,
        palette: Palette,
    ) -> Option<PlayerAction> {
        ui.horizontal(|ui| {
            heading(ui, "Download subtitles");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (_, rect) = ui.allocate_space(vec2(32.0, 32.0));
                if control(ui, rect, "close", "Close", MENU_TEXT) {
                    *open = None;
                }
            });
        });
        let mut submit = false;
        Frame::new()
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let title = ui.add(
                        egui::TextEdit::singleline(&mut self.title)
                            .hint_text("Title")
                            .desired_width((ui.available_width() - 180.0).max(75.0))
                            .margin(Margin::symmetric(9, 6)),
                    );
                    let langs = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.languages)
                                .hint_text("Languages")
                                .desired_width(72.0)
                                .margin(Margin::symmetric(9, 6)),
                        )
                        .on_hover_text("Languages, most wanted first (en, it, fr…)");
                    submit = ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(if self.busy { "Searching…" } else { "Search" })
                                .fill(white(20))
                                .corner_radius(8)
                                .min_size(vec2(65.0, 31.0)),
                        )
                        .clicked()
                        || (title.lost_focus() || langs.lost_focus())
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
            });
        if submit && !self.busy && self.saving.is_none() {
            self.busy = true;
            self.error = None;
            return Some(self.action());
        }
        if let Some(error) = &self.error {
            design::label(ui, error, 13.0, Color32::from_rgb(255, 123, 114));
        }
        let results = self.search.as_ref()?;
        for error in &results.errors {
            design::label(
                ui,
                &format!("{} · {}", error.provider, error.error),
                13.0,
                Color32::from_rgb(255, 123, 114),
            );
        }
        if results.candidates.is_empty() && !self.busy {
            design::label(ui, "No subtitles found.", 13.0, DETAIL);
        }
        for candidate in &results.candidates {
            let mut detail = vec![candidate.provider.clone()];
            if candidate.hash_match {
                detail.push("made for this file".into());
            }
            if candidate.hearing_impaired {
                detail.push("hearing impaired".into());
            }
            if let Some(count) = candidate.downloads.filter(|count| *count > 0) {
                detail.push(format!("{count} downloads"));
            }
            let key = format!("{}:{}", candidate.provider, candidate.id);
            if self.saving.as_ref() == Some(&key) {
                detail.push("saving…".into());
            }
            let name = format!(
                "{}  {}",
                candidate.language.to_uppercase(),
                if candidate.name.is_empty() {
                    "(no name)"
                } else {
                    &candidate.name
                }
            );
            let clicked = ui
                .add_enabled_ui(!self.busy && self.saving.is_none(), |ui| {
                    menu_item(ui, &name, &detail.join(" · "), None, MENU_TEXT)
                })
                .inner;
            if clicked {
                self.error = None;
                self.saving = Some(key);
                return Some(PlayerAction::DownloadSubtitle(candidate.clone()));
            }
        }
        if !results.unconfigured.is_empty() {
            let names = results
                .unconfigured
                .iter()
                .map(|provider| provider.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            design::label(
                ui,
                &format!("Needs an API key in Sources to search {names}."),
                13.0,
                palette.muted,
            );
        }
        None
    }
}

fn heading(ui: &mut Ui, title: &str) {
    Frame::new()
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 6,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.label(
                RichText::new(title.to_uppercase())
                    .font(design::font(13.0, "strong"))
                    .color(Color32::from_gray(170)),
            );
        });
}

fn choice(ui: &mut Ui, title: &str, detail: &str, selected: bool, palette: Palette) -> bool {
    menu_item(
        ui,
        title,
        detail,
        selected.then_some("check"),
        if selected { palette.accent } else { MENU_TEXT },
    )
}

fn menu_item(ui: &mut Ui, title: &str, detail: &str, symbol: Option<&str>, color: Color32) -> bool {
    let width = ui.available_width();
    let p = ui.painter();
    let title_galley = p.layout(
        title.to_owned(),
        FontId::proportional(14.0),
        color,
        (width - 44.0).max(40.0),
    );
    let detail_galley = (!detail.is_empty()).then(|| {
        p.layout(
            detail.to_owned(),
            FontId::proportional(12.0),
            DETAIL,
            (width - 44.0).max(40.0),
        )
    });
    let height = 16.0
        + title_galley.size().y
        + detail_galley
            .as_ref()
            .map_or(0.0, |detail| detail.size().y + 3.0);
    let response = design::button(ui, vec2(width, height.max(36.0)), title);
    let p = ui.painter();
    if response.hovered() || response.has_focus() {
        p.rect_filled(response.rect, 8.0, white(26));
    }
    if let Some(symbol) = symbol {
        icon(p, response.rect.min + vec2(18.0, 17.0), symbol, 16.0, color);
    }
    let at = response.rect.min + vec2(34.0, 8.0);
    let y = title_galley.size().y;
    p.galley(at, title_galley, color);
    if let Some(detail) = detail_galley {
        p.galley(at + vec2(0.0, y + 3.0), detail, DETAIL);
    }
    response.clicked()
}

fn adjust(ui: &mut Ui, title: &str, value: &str, minus: &str, plus: &str, change: impl Fn(f64)) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 36.0));
    text(
        ui.painter(),
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        14.0,
        MENU_TEXT,
    );
    let right = rect.right_center() - vec2(26.0, 0.0);
    let plus_rect = Rect::from_center_size(right, vec2(32.0, 32.0));
    let minus_rect = plus_rect.translate(vec2(-96.0, 0.0));
    text(
        ui.painter(),
        pos2(right.x - 48.0, right.y),
        Align2::CENTER_CENTER,
        value,
        13.0,
        MENU_TEXT,
    );
    if control(ui, minus_rect, "minus", minus, MENU_TEXT) {
        change(-0.1);
    }
    if control(ui, plus_rect, "plus", plus, MENU_TEXT) {
        change(0.1);
    }
}

fn subtitle_label(track: &Track) -> (String, String) {
    if let Some(external) = &track.external {
        let path = reqwest::Url::parse(external).ok().and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "path")
                .map(|(_, value)| value.into_owned())
        });
        let basename = path
            .as_deref()
            .unwrap_or(external)
            .rsplit('/')
            .next()
            .unwrap_or(external);
        let suffix = basename
            .rsplit('.')
            .nth(1)
            .filter(|suffix| matches!(suffix.len(), 2 | 3))
            .unwrap_or("");
        let language = if track.language.is_empty() {
            language_name(suffix)
        } else {
            language_name(&track.language)
        };
        (language.into(), basename.into())
    } else {
        let mut name = if track.title.is_empty() {
            language_name(&track.language).into()
        } else {
            track.title.clone()
        };
        if track.forced {
            name.push_str(" · forced");
        }
        (name, format!("in the file · {}", track.codec))
    }
}

fn language_name(code: &str) -> &str {
    match code.split(['-', '_']).next().unwrap_or("") {
        "en" | "eng" => "English",
        "el" | "gre" | "ell" => "Greek",
        "es" | "spa" => "Spanish",
        "fr" | "fre" | "fra" => "French",
        "de" | "ger" | "deu" => "German",
        "it" | "ita" => "Italian",
        "ja" | "jpn" => "Japanese",
        "zh" | "chi" | "zho" => "Chinese",
        "pt" | "por" => "Portuguese",
        "ru" | "rus" => "Russian",
        "ar" | "ara" => "Arabic",
        "ko" | "kor" => "Korean",
        "hi" | "hin" => "Hindi",
        "tr" | "tur" => "Turkish",
        "nl" | "dut" | "nld" => "Dutch",
        "pl" | "pol" => "Polish",
        "uk" | "ukr" => "Ukrainian",
        "sv" | "swe" => "Swedish",
        "" | "und" => "Unknown",
        _ => code,
    }
}
