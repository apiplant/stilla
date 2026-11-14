use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Ui, pos2, vec2};

use crate::design::{self, Palette, icon, text, white};
use crate::playback_menu::{Menu, Menus};
use crate::player::Player;
use crate::server::{Item, SubtitleCandidate};

pub enum PlayerAction {
    Close,
    Step(isize),
    Open(usize),
    Favourite,
    Slideshow,
    Download,
    SearchSubtitles { title: String, languages: String },
    DownloadSubtitle(SubtitleCandidate),
}

pub struct Controls {
    activity: Instant,
    pointer: Option<egui::Pos2>,
    queue: bool,
    information: bool,
    pub menus: Menus,
    volume_open: bool,
    subtitle_position: Option<u32>,
    last_subtitle: Option<i64>,
    zoom: f64,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            activity: Instant::now(),
            pointer: None,
            queue: false,
            information: false,
            menus: Menus::default(),
            volume_open: false,
            subtitle_position: None,
            last_subtitle: None,
            zoom: 0.0,
        }
    }
}

impl Controls {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        player: &Player,
        queue: &[Item],
        index: usize,
        slideshow: bool,
        favourite: bool,
        subtitle_title: &str,
        palette: Palette,
    ) -> Option<PlayerAction> {
        let item = &queue[index];
        let photo = item.kind == "photo";
        let clip = item.kind == "video";
        let episode = item.kind == "episode";
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        player.paint(ui.painter(), rect);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let moved = pointer != self.pointer;
        self.pointer = pointer;
        if moved
            || ui.input(|i| {
                i.pointer.any_pressed()
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            })
        {
            self.activity = Instant::now();
        }
        let previous_menu = self.menus.open;
        let key = |key| ui.input(|i| i.key_pressed(key));
        let shortcut = |key| {
            ui.input(|input| {
                input.events.iter().any(|event| matches!(
                event,
                egui::Event::Key { key: pressed, pressed: true, repeat: false, modifiers, .. }
                    if *pressed == key && !modifiers.alt && !modifiers.ctrl && !modifiers.command
            ))
            })
        };
        if key(Key::Escape) {
            if self.menus.open.take().is_none() && !std::mem::take(&mut self.queue) {
                return Some(PlayerAction::Close);
            }
            ui.ctx().request_repaint();
        }
        let editing = self.menus.open == Some(Menu::Find);
        if key(Key::Backspace) && !editing {
            return Some(PlayerAction::Close);
        }
        let volume_focused =
            ui.memory(|memory| memory.has_focus(ui.scope_id().with("volume-slider")));
        if key(Key::F11) || !editing && key(Key::F) && !photo {
            super::toggle_fullscreen(ui.ctx());
        }
        if !editing && !photo {
            if let Some(current) = player.subtitle_id {
                self.last_subtitle = Some(current);
            }
            if key(Key::C) {
                self.queue = false;
                self.menus.toggle(Menu::Subtitles);
            }
            if shortcut(Key::S) {
                if player.subtitle_id.is_some() {
                    player.command(&["set", "sid", "no"]);
                } else {
                    let subtitle = player
                        .tracks
                        .iter()
                        .filter(|track| track.kind == "sub")
                        .max_by_key(|track| {
                            (
                                Some(track.id) == self.last_subtitle,
                                track.default,
                                std::cmp::Reverse(track.id),
                            )
                        });
                    if let Some(track) = subtitle {
                        player.command(&["set", "sid", &track.id.to_string()]);
                    }
                }
            }
            if shortcut(Key::A) {
                let mut audio = player.tracks.iter().filter(|track| track.kind == "audio");
                if let Some(first) = audio.next()
                    && audio.clone().next().is_some()
                {
                    let current = if Some(first.id) == player.audio_id {
                        audio.next()
                    } else {
                        audio
                            .find(|track| Some(track.id) == player.audio_id)
                            .and_then(|_| audio.next())
                    };
                    player.command(&["set", "aid", &current.unwrap_or(first).id.to_string()]);
                }
            }
            if key(Key::Z) {
                player.command(&["add", "sub-delay", "-0.1"]);
            }
            if key(Key::X) {
                player.command(&["add", "sub-delay", "0.1"]);
            }
        }
        if self.menus.open.is_none() && !editing {
            if !photo && shortcut(Key::ArrowUp) {
                let volume = player.volume.clamp(0.0, 100.0);
                player.command(&["set", "volume", &(volume + 5.0).min(100.0).to_string()]);
                player.command(&["set", "mute", "no"]);
            } else if !photo && shortcut(Key::ArrowDown) {
                let volume = player.volume.clamp(0.0, 100.0);
                player.command(&["set", "volume", &(volume - 5.0).max(0.0).to_string()]);
                player.command(&["set", "mute", "no"]);
            }
            if shortcut(Key::ArrowLeft) {
                if photo {
                    return Some(PlayerAction::Step(-1));
                }
                player.command(&["seek", "-10"]);
            } else if shortcut(Key::ArrowRight) {
                if photo {
                    return Some(PlayerAction::Step(1));
                }
                player.command(&["seek", "10"]);
            }
        }
        if self.menus.open.is_none() && !volume_focused {
            if episode && index + 1 < queue.len() && shortcut(Key::N) {
                return Some(PlayerAction::Step(1));
            }
            if key(Key::F) && photo {
                return Some(PlayerAction::Favourite);
            }
            if key(Key::I) && photo {
                self.information = !self.information;
            }
            if key(Key::Space) || key(Key::K) {
                if photo {
                    return Some(PlayerAction::Slideshow);
                }
                player.command(&["cycle", "pause"]);
            }
            if key(Key::J) && !photo {
                player.command(&["seek", "-10"]);
            }
            if key(Key::L) && !photo {
                player.command(&["seek", "10"]);
            }
            if key(Key::M) && !photo {
                player.command(&["cycle", "mute"]);
            }
        }
        if player.loading {
            text(
                ui.painter(),
                rect.center(),
                Align2::CENTER_CENTER,
                "Loading…",
                16.0,
                Color32::WHITE,
            );
        }
        if photo {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if key(Key::Plus) || key(Key::Equals) || scroll > 5.0 {
                self.zoom(player, 0.25);
            }
            if key(Key::Minus) || scroll < -5.0 {
                self.zoom(player, -0.25);
            }
        }
        if !photo {
            let stage = Rect::from_min_max(
                pos2(rect.left(), rect.top() + 70.0),
                pos2(rect.right(), rect.bottom() - 95.0),
            );
            let video = ui.interact(stage, ui.scope_id().with("video-surface"), Sense::click());
            if video.clicked_by(egui::PointerButton::Primary) {
                if self.menus.open.is_none() && !self.queue {
                    player.command(&["cycle", "pause"]);
                } else {
                    self.queue = false;
                }
            }
        }
        let hovered_controls =
            pointer.is_some_and(|p| p.y < rect.top() + 70.0 || p.y > rect.bottom() - 95.0);
        let timeout = Duration::from_secs(3);
        let elapsed = self.activity.elapsed();
        let visible = photo
            || player.paused
            || elapsed < timeout
            || hovered_controls
            || self.queue
            || self.menus.open.is_some()
            || volume_focused;
        if !photo && player.subtitle_id.is_some() {
            let offset = if visible { 70.0 } else { 16.0 };
            let position = (100.0 - offset / rect.height().max(1.0) * 100.0)
                .clamp(70.0, 100.0)
                .round() as u32;
            if self.subtitle_position.replace(position) != Some(position) {
                player.command(&["set", "sub-pos", &position.to_string()]);
            }
        }
        if !visible {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            return None;
        }
        if !photo && !player.paused && elapsed < timeout {
            ui.ctx().request_repaint_after(timeout - elapsed);
        }
        let mut result = None;
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), 85.0));
        let bottom = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - 101.0),
            vec2(rect.width(), 101.0),
        );
        design::gradient(ui.painter(), top, |_, y| {
            Color32::from_black_alpha((179.0 * (1.0 - y)) as u8)
        });
        design::gradient(ui.painter(), bottom, |_, y| {
            Color32::from_black_alpha((204.0 * y) as u8)
        });

        let at = pos2(rect.left() + 18.0, rect.top() + 12.0);
        let back = Rect::from_min_size(at, vec2(40.0, 40.0));
        if control(ui, back, "back", "Back", Color32::WHITE) {
            return Some(PlayerAction::Close);
        }
        let title = Rect::from_min_max(
            back.right_top() + vec2(14.0, 0.0),
            pos2(rect.right() - 64.0, back.bottom()),
        );
        let size = if photo { 20.0 } else { 17.0 };
        let p = ui.painter().with_clip_rect(title);
        text(
            &p,
            title.left_center(),
            Align2::LEFT_CENTER,
            &item.title,
            size,
            Color32::WHITE,
        );
        if control(
            ui,
            Rect::from_min_size(pos2(rect.right() - 58.0, at.y), vec2(40.0, 40.0)),
            "close",
            "Close player",
            Color32::WHITE,
        ) {
            return Some(PlayerAction::Close);
        }

        let mut x = rect.left() + 18.0;
        let y = rect.bottom() - 52.0;
        let button_width = if clip && rect.width() <= 460.0 {
            36.0
        } else {
            40.0
        };
        let button_step = button_width + 2.0;
        let mut btn = |name, description, color| {
            let r = Rect::from_min_size(pos2(x, y), vec2(button_width, 40.0));
            x += button_step;
            control(ui, r, name, description, color)
        };
        if photo {
            if btn("prev", "Previous photo", Color32::WHITE) {
                result = Some(PlayerAction::Step(-1));
            }
            if btn(
                if slideshow { "pause" } else { "play" },
                "Slideshow",
                Color32::WHITE,
            ) {
                result = Some(PlayerAction::Slideshow);
            }
            if btn("next", "Next photo", Color32::WHITE) {
                result = Some(PlayerAction::Step(1));
            }
            if btn("zoomout", "Zoom out", Color32::WHITE) {
                self.zoom(player, -0.25);
            }
            if btn("zoomin", "Zoom in", Color32::WHITE) {
                self.zoom(player, 0.25);
            }
            if btn(
                "star",
                "Favourite",
                if favourite {
                    palette.accent
                } else {
                    Color32::WHITE
                },
            ) {
                result = Some(PlayerAction::Favourite);
            }
            if btn(
                "info",
                "Photo information",
                if self.information {
                    palette.accent
                } else {
                    Color32::WHITE
                },
            ) {
                self.information = !self.information;
            }
            if self.information {
                let panel = Rect::from_min_size(
                    pos2(rect.right() - 284.0, rect.top() + 65.0),
                    vec2(266.0, 128.0),
                );
                ui.painter()
                    .rect_filled(panel, 10.0, Color32::from_black_alpha(200));
                text(
                    ui.painter(),
                    panel.min + vec2(12.0, 12.0),
                    Align2::LEFT_TOP,
                    "Photo information",
                    17.0,
                    Color32::WHITE,
                );
                if let Some(photo) = &item.photo {
                    if let (Some(w), Some(h)) = (photo.width, photo.height) {
                        text(
                            ui.painter(),
                            panel.min + vec2(12.0, 48.0),
                            Align2::LEFT_TOP,
                            &format!("{w} × {h} · {:.1} MP", f64::from(w) * f64::from(h) / 1e6),
                            14.0,
                            white(222),
                        );
                    }
                    if let Some(date) = &photo.taken {
                        text(
                            ui.painter(),
                            panel.min + vec2(12.0, 76.0),
                            Align2::LEFT_TOP,
                            date,
                            14.0,
                            white(222),
                        );
                    }
                }
            }
            text(
                ui.painter(),
                pos2(rect.right() - 28.0, y + 20.0),
                Align2::RIGHT_CENTER,
                &format!("{} / {}", index + 1, queue.len()),
                14.0,
                Color32::WHITE,
            );
            return result;
        }
        let compact = rect.width() <= 640.0;
        let mut button = |name, label, enabled| {
            let area = Rect::from_min_size(pos2(x, y), vec2(button_width, 40.0));
            x += button_step;
            ui.add_enabled_ui(enabled, |ui| {
                let color = if enabled { Color32::WHITE } else { white(95) };
                control(ui, area, name, label, color)
            })
            .inner
        };
        if (queue.len() > 1 || episode)
            && button(
                "prev",
                if episode {
                    "Previous episode"
                } else {
                    "Previous"
                },
                index > 0,
            )
        {
            result = Some(PlayerAction::Step(-1));
        }
        if button(
            if player.paused { "play" } else { "pause" },
            if player.paused {
                "Play (k)"
            } else {
                "Pause (k)"
            },
            true,
        ) {
            player.command(&["cycle", "pause"]);
        }
        if (queue.len() > 1 || episode)
            && button(
                "next",
                if episode { "Next episode" } else { "Next" },
                index + 1 < queue.len(),
            )
        {
            result = Some(PlayerAction::Step(1));
        }
        if !compact && button("back10", "Back 10 seconds (j)", true) {
            player.command(&["seek", "-10"]);
        }
        if !compact && button("fwd10", "Forward 10 seconds (l)", true) {
            player.command(&["seek", "10"]);
        }
        let volume_rect = Rect::from_min_size(pos2(x, y), vec2(button_width, 40.0));
        x += button_step
            + volume(
                ui,
                volume_rect,
                player,
                palette,
                if compact {
                    VolumeMode::Hidden
                } else {
                    VolumeMode::Hover
                },
                &mut self.volume_open,
            );
        let seek = Rect::from_min_size(
            pos2(rect.left() + 18.0, y - 23.0),
            vec2(rect.width() - 36.0, 18.0),
        );
        if let Some(duration) = player.duration.filter(|d| *d > 0.0) {
            let fraction = (player.position / duration).clamp(0.0, 1.0) as f32;
            let response = ui.interact(seek, ui.scope_id().with("seek"), Sense::click_and_drag());
            let p = ui.painter();
            let center = seek.center().y;
            let size = if response.hovered() || response.dragged() {
                3.0
            } else {
                2.0
            };
            let bar = Rect::from_min_max(
                pos2(seek.left(), center - size),
                pos2(seek.right(), center + size),
            );
            let played = bar.left() + bar.width() * fraction;
            p.rect_filled(bar, 3.0, white(56));
            p.rect_filled(bar.with_max_x(played), 3.0, palette.accent);
            if response.hovered() || response.dragged() {
                p.circle_filled(pos2(played, center), 6.5, palette.accent);
            }
            if (response.clicked() || response.dragged())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let position =
                    f64::from(((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0)) * duration;
                player.command(&["seek", &position.to_string(), "absolute+exact"]);
            }
        }
        let mut right = rect.right() - 18.0;
        let right_button = |right: &mut f32| {
            *right -= button_step;
            Rect::from_min_size(pos2(*right, y), vec2(button_width, 40.0))
        };
        let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if control(
            ui,
            right_button(&mut right),
            if fullscreen { "windowed" } else { "fullscreen" },
            "Fullscreen",
            Color32::WHITE,
        ) {
            super::toggle_fullscreen(ui.ctx());
        }
        if control(
            ui,
            right_button(&mut right),
            "queue",
            "Queue",
            if self.queue {
                palette.accent
            } else {
                Color32::WHITE
            },
        ) {
            self.queue = !self.queue;
            self.menus.open = None;
        }
        let speed_rect = right_button(&mut right);
        if control_label(
            ui,
            speed_rect,
            "Speed",
            &format!("{}×", player.speed),
            if player.speed == 1.0 {
                Color32::WHITE
            } else {
                palette.accent
            },
        ) {
            self.queue = false;
            self.menus.toggle(Menu::Speed);
        }
        if player
            .tracks
            .iter()
            .filter(|track| track.kind == "audio")
            .count()
            > 1
            && control(
                ui,
                right_button(&mut right),
                "audio",
                "Audio (a)",
                if self.menus.open == Some(Menu::Audio) {
                    palette.accent
                } else {
                    Color32::WHITE
                },
            )
        {
            self.queue = false;
            self.menus.toggle(Menu::Audio);
        }
        if control(
            ui,
            right_button(&mut right),
            "cc",
            "Subtitles (s to toggle)",
            if player.subtitle_id.is_some() {
                palette.accent
            } else {
                Color32::WHITE
            },
        ) {
            self.queue = false;
            self.menus.toggle(Menu::Subtitles);
        }
        if clip {
            let rect = right_button(&mut right);
            let label = "Loop clip";
            let response = control_response(ui, rect, label, Some(player.looping));
            let color = if player.looping {
                palette.accent
            } else {
                Color32::WHITE
            };
            icon(ui.painter(), rect.center(), "repeat", 22.0, color);
            if response.on_hover_text(label).clicked() {
                player.command(&["cycle-values", "loop-file", "inf", "no"]);
            }
        }
        let timestamp = format!(
            "{} / {}",
            design::time(player.position),
            design::time(player.duration.unwrap_or_default())
        );
        let size = if compact { 12.0 } else { 13.0 };
        let label =
            ui.painter()
                .layout_no_wrap(timestamp, egui::FontId::proportional(size), white(221));
        if x + label.size().x + 8.0 < right {
            ui.painter().galley(
                pos2(
                    x + if compact { 4.0 } else { 10.0 },
                    y + (40.0 - label.size().y) / 2.0,
                ),
                label,
                white(221),
            );
        }
        if let Some(action) =
            self.menus
                .show(ui, rect, player, subtitle_title, previous_menu, palette)
        {
            result = Some(action);
        }
        if self.queue {
            let width = (rect.width() - 28.0).min(420.0);
            let height = (rect.height() * 0.48).min(440.0);
            let panel = Rect::from_min_size(
                pos2(rect.right() - width - 14.0, bottom.top() - height),
                vec2(width, height),
            );
            ui.painter()
                .rect_filled(panel, 14.0, Color32::from_rgb(25, 30, 37));
            ui.painter().rect_stroke(
                panel,
                14.0,
                egui::Stroke::new(1.0, white(33)),
                egui::StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("queue-panel")
                    .max_rect(panel.shrink(12.0)),
            );
            design::label(
                &mut child,
                &format!("Queue · {}", queue.len()),
                16.0,
                Color32::WHITE,
            );
            child.add_space(6.0);
            egui::ScrollArea::vertical().show_rows(&mut child, 53.0, queue.len(), |ui, range| {
                for n in range {
                    let item = &queue[n];
                    let title = format!("{}   {}", n + 1, item.title);
                    if ui
                        .push_id(n, |ui| {
                            super::gallery_ui::list_row(
                                ui,
                                &title,
                                item.artist.as_deref().unwrap_or_default(),
                                n == index,
                                palette,
                            )
                            .clicked()
                        })
                        .inner
                    {
                        result = Some(PlayerAction::Open(n));
                    }
                }
            });
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub fn music(
        &mut self,
        ui: &mut Ui,
        player: &Player,
        queue: &[Item],
        index: usize,
        album: Option<&str>,
        artwork: Option<&egui::TextureHandle>,
        palette: Palette,
    ) -> Option<PlayerAction> {
        let item = &queue[index];
        let window = ui.max_rect();
        let narrow = window.width() < 820.0;
        let height = if narrow { 124.0 } else { 77.0 };
        let bar = window.with_min_y(window.bottom() - height);
        let p = ui.painter().clone();
        p.rect_filled(bar, 0.0, Color32::from_rgb(24, 25, 29));
        p.hline(
            bar.x_range(),
            bar.top(),
            egui::Stroke::new(1.0, Color32::from_rgb(44, 45, 51)),
        );
        let art = Rect::from_min_size(bar.min + vec2(18.0, 10.0), vec2(56.0, 56.0));
        if let Some(texture) = artwork {
            crate::artwork::paint(&p, texture, art, 6.0, true, None, Color32::WHITE);
        } else {
            p.rect_filled(art, 6.0, palette.card);
            icon(&p, art.center(), "note", 26.0, palette.accent);
        }
        let controls_x = if narrow {
            bar.right() - 158.0
        } else {
            bar.left() + (window.width() * 0.25).max(230.0)
        };
        let info = Rect::from_min_max(
            art.right_top() + vec2(14.0, 0.0),
            pos2(controls_x - 12.0, art.bottom()),
        );
        let clipped = p.with_clip_rect(info);
        clipped.text(
            info.min + vec2(0.0, 16.0),
            Align2::LEFT_CENTER,
            &item.title,
            design::font(15.0, "strong"),
            palette.fg,
        );
        let subtitle = [item.artist.as_deref(), album]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" — ");
        text(
            &clipped,
            info.min + vec2(0.0, 38.0),
            Align2::LEFT_CENTER,
            &subtitle,
            13.0,
            palette.muted,
        );

        let mut result = None;
        let control_rect = |index: f32| {
            Rect::from_min_size(
                pos2(controls_x + index * 44.0, art.top() + 6.0),
                vec2(44.0, 44.0),
            )
        };
        if control(ui, control_rect(0.0), "prev", "Previous track", palette.fg) {
            result = Some(PlayerAction::Step(-1));
        }
        let play = control_rect(1.0);
        p.circle_filled(play.center(), 22.0, palette.accent);
        if control(
            ui,
            play,
            if player.paused { "play" } else { "pause" },
            "Play or pause",
            Color32::WHITE,
        ) {
            player.command(&["cycle", "pause"]);
        }
        if control(ui, control_rect(2.0), "next", "Next track", palette.fg) {
            result = Some(PlayerAction::Step(1));
        }
        let extras = if narrow {
            pos2(bar.right() - 160.0, art.bottom() + 7.0)
        } else {
            pos2(bar.right() - 258.0, art.top() + 8.0)
        };
        volume(
            ui,
            Rect::from_min_size(extras, vec2(38.0, 38.0)),
            player,
            palette,
            if narrow {
                VolumeMode::Hidden
            } else {
                VolumeMode::Always
            },
            &mut self.volume_open,
        );
        let extra = |index: f32| {
            Rect::from_min_size(
                extras + vec2(index * 39.0 + if narrow { 0.0 } else { 84.0 }, 0.0),
                vec2(38.0, 38.0),
            )
        };
        if control(
            ui,
            extra(1.0),
            "queue",
            "Playback queue",
            if self.queue {
                palette.accent
            } else {
                palette.fg
            },
        ) {
            self.queue = !self.queue;
        }
        if control(ui, extra(2.0), "download", "Download track", palette.fg) {
            result = Some(PlayerAction::Download);
        }
        if control(ui, extra(3.0), "close", "Stop", palette.fg) {
            result = Some(PlayerAction::Close);
        }

        let position = design::time(player.position);
        let length = design::time(player.duration.unwrap_or_default());
        let center = if narrow {
            art.bottom() + 28.0
        } else {
            art.center().y
        };
        let left = if narrow {
            bar.left() + 18.0
        } else {
            controls_x + 145.0
        };
        let right = extras.x - 10.0;
        if right - left > 94.0 {
            text(
                &p,
                pos2(left, center),
                Align2::LEFT_CENTER,
                &position,
                13.0,
                palette.muted,
            );
            text(
                &p,
                pos2(right, center),
                Align2::RIGHT_CENTER,
                &length,
                13.0,
                palette.muted,
            );
            let seek = Rect::from_min_max(
                pos2(left + 47.0, center - 13.0),
                pos2(right - 47.0, center + 13.0),
            );
            if let Some(duration) = player.duration.filter(|duration| *duration > 0.0) {
                let value = (player.position / duration).clamp(0.0, 1.0) as f32;
                let track = seek.shrink2(vec2(0.0, 11.0));
                let x = track.left() + value * track.width();
                p.rect_filled(track, 2.0, white(64));
                p.rect_filled(track.with_max_x(x), 2.0, palette.accent);
                p.circle_filled(pos2(x, center), 6.0, palette.accent);
                let response = ui.interact(
                    seek,
                    ui.scope_id().with("music-seek"),
                    Sense::click_and_drag(),
                );
                if (response.clicked() || response.dragged())
                    && let Some(at) = response.interact_pointer_pos()
                {
                    let value = ((at.x - track.left()) / track.width()).clamp(0.0, 1.0);
                    player.command(&[
                        "seek",
                        &(f64::from(value) * duration).to_string(),
                        "absolute+exact",
                    ]);
                }
            }
        }
        if self.queue {
            let width = (window.width() - 28.0).min(420.0);
            let height = (window.height() * 0.48).min(440.0);
            let panel = Rect::from_min_size(
                pos2(window.right() - width - 14.0, bar.top() - height),
                vec2(width, height),
            );
            p.rect_filled(panel, 14.0, Color32::from_rgb(25, 30, 37));
            p.rect_stroke(
                panel,
                14.0,
                egui::Stroke::new(1.0, white(33)),
                egui::StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("music-queue")
                    .max_rect(panel.shrink(12.0)),
            );
            design::label(&mut child, "Playback queue", 16.0, palette.fg);
            design::label(
                &mut child,
                &crate::catalog::plural_count(queue.len(), "track"),
                13.0,
                palette.muted,
            );
            egui::ScrollArea::vertical().show_rows(&mut child, 53.0, queue.len(), |ui, range| {
                for n in range {
                    let item = &queue[n];
                    if ui
                        .push_id(n, |ui| {
                            crate::gallery_ui::list_row(
                                ui,
                                &item.title,
                                item.artist.as_deref().unwrap_or_default(),
                                index == n,
                                palette,
                            )
                            .clicked()
                        })
                        .inner
                    {
                        result = Some(PlayerAction::Open(n));
                    }
                }
            });
        }
        result
    }

    fn zoom(&mut self, player: &Player, delta: f64) {
        self.zoom = (self.zoom + delta).clamp(0.0, 3.0);
        player.command(&["set", "video-zoom", &self.zoom.to_string()]);
    }
}

pub(crate) fn control(
    ui: &mut Ui,
    rect: Rect,
    symbol: &str,
    description: &str,
    color: Color32,
) -> bool {
    let response = control_response(ui, rect, description, None);
    icon(ui.painter(), rect.center(), symbol, 22.0, color);
    response.on_hover_text(description).clicked()
}

enum VolumeMode {
    Hidden,
    Hover,
    Always,
}

fn volume(
    ui: &mut Ui,
    button: Rect,
    player: &Player,
    palette: Palette,
    mode: VolumeMode,
    open: &mut bool,
) -> f32 {
    let id = ui.scope_id().with("volume-slider");
    let mute = player.muted || player.volume <= 0.0;
    let mute_button = control_response(ui, button, "Toggle mute", None);
    let mute_focused = mute_button.has_focus();
    icon(
        ui.painter(),
        button.center(),
        if mute { "mute" } else { "volume" },
        22.0,
        Color32::WHITE,
    );
    if mute_button
        .on_hover_text(if player.muted {
            "Unmute (m)"
        } else {
            "Mute (m)"
        })
        .clicked()
    {
        player.command(&["cycle", "mute"]);
    }
    if matches!(mode, VolumeMode::Hidden) {
        return 0.0;
    }

    let hit = Rect::from_min_size(button.right_top(), vec2(84.0, button.height()));
    let focused = ui.memory(|memory| memory.has_focus(id));
    let pointer = ui.input(|input| input.pointer.interact_pos());
    // Keep the input open while adjusting it or moving between the icon and the track.
    *open = matches!(mode, VolumeMode::Always)
        || focused
        || mute_focused
        || pointer
            .is_some_and(|pointer| button.contains(pointer) || (*open && hit.contains(pointer)))
        || ui.ctx().dragged_id() == Some(id);
    let fraction = if matches!(mode, VolumeMode::Always) {
        1.0
    } else {
        ui.ctx()
            .animate_bool_with_time(id.with("width"), *open, 0.2)
    };
    let width = hit.width() * fraction;
    if width < 1.0 {
        return 0.0;
    }
    let visible = hit.with_max_x(hit.left() + width);
    let response = ui.interact(visible, id, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::slider(
            ui.is_enabled(),
            if player.muted { 0.0 } else { player.volume },
            "Volume",
        )
    });
    let current = if player.muted {
        0.0
    } else {
        player.volume.clamp(0.0, 100.0)
    };
    let track = hit.shrink2(vec2(7.0, (hit.height() - 6.0) / 2.0));
    let mut value = current;
    if (response.clicked() || response.dragged())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        value = f64::from((fraction * 20.0).round() * 5.0);
        response.request_focus();
    }
    if response.has_focus() {
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, Key::Home) {
                value = 0.0;
            }
            if input.consume_key(egui::Modifiers::NONE, Key::End) {
                value = 100.0;
            }
        });
    }
    let value = value.clamp(0.0, 100.0);
    if value != current {
        player.command(&["set", "volume", &value.to_string()]);
        if player.muted {
            player.command(&["set", "mute", "no"]);
        }
    }
    let painter = ui.painter().with_clip_rect(visible);
    let knob = track.left() + (value / 100.0) as f32 * track.width();
    painter.rect_filled(track, 3.0, Color32::from_rgb(74, 74, 78));
    painter.rect_stroke(
        track,
        3.0,
        egui::Stroke::new(1.0, white(85)),
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(track.with_max_x(knob), 3.0, palette.accent);
    painter.circle_filled(pos2(knob, track.center().y), 6.5, palette.accent);
    width
}

fn control_label(ui: &mut Ui, rect: Rect, description: &str, label: &str, color: Color32) -> bool {
    let response = control_response(ui, rect, description, None);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        design::font(13.0, "strong"),
        color,
    );
    response.on_hover_text(description).clicked()
}

fn control_response(
    ui: &mut Ui,
    rect: Rect,
    description: &str,
    selected: Option<bool>,
) -> egui::Response {
    let response = ui.interact(rect, ui.scope_id().with(description), Sense::click());
    response.widget_info(|| match selected {
        Some(selected) => {
            egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), selected, description)
        }
        None => egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), description),
    });
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8.0, white(31));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}
