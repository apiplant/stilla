use super::*;

impl GalleryApp {
    pub(super) fn show_drawer(&mut self, ui: &mut Ui) {
        let Some(drawer) = self.drawer else { return };
        let palette = Palette::theme(self.theme);
        let rect = ui.max_rect();
        let (title, width, left) = match drawer {
            Drawer::Galleries => ("Media galleries", 400.0, true),
            Drawer::Settings => ("Settings", 560.0, false),
            Drawer::Downloads => ("Downloader", 980.0, false),
            Drawer::Metadata => ("Edit metadata", 560.0, false),
            Drawer::Match => ("Fix match", 980.0, false),
            Drawer::AddTo => ("Add to collection", 560.0, false),
        };
        let width = rect.width().min(width);
        let x = if left {
            rect.left()
        } else {
            rect.right() - width
        };
        let body =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        let scrim = if left {
            rect.with_min_x(body.right())
        } else {
            rect.with_max_x(body.left())
        };
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
        let metadata_blocked = drawer == Drawer::Metadata
            && (self.item_form.artwork.selecting() || self.pending.is_some());
        if !metadata_blocked
            && (ui
                .interact(
                    scrim,
                    ui.scope_id().with("drawer-scrim"),
                    egui::Sense::click(),
                )
                .clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            self.drawer = None;
            return;
        }
        ui.painter().add(
            egui::epaint::Shadow {
                offset: [if left { 8 } else { -8 }, 0],
                blur: 44,
                spread: 0,
                color: Color32::from_black_alpha(113),
            }
            .as_shape(body, 0),
        );
        let fill = if left {
            palette.card
        } else {
            design::mix(palette.bg, palette.card, 0.35)
        };
        ui.painter().rect_filled(body, 0.0, fill);
        let r = body.shrink2(egui::vec2(26.0, 20.0));
        let mut panel = ui.new_child(egui::UiBuilder::new().id_salt(title).max_rect(r));
        panel.set_clip_rect(body);
        panel.horizontal(|ui| {
            design::label(ui, title, 26.0, palette.fg);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled_ui(!metadata_blocked, |ui| {
                        design::icon_button(ui, "close", "Close", palette, false).clicked()
                    })
                    .inner
                {
                    self.drawer = None;
                }
            });
        });
        panel.add_space(12.0);
        if self.drawer.is_none() {
            return;
        }
        if drawer == Drawer::Galleries {
            self.gallery_context_ui(&mut panel, true);
            panel.add_space(15.0);
            if self.drawer != Some(Drawer::Galleries) {
                return;
            }
            if self.pending.is_none() && self.streaming_entry(&mut panel) {
                return;
            }
            if let Some(entry) =
                self.list_galleries(&mut panel, self.gallery_browser.scope.as_deref())
            {
                if self.gallery.as_ref().is_some_and(|active| {
                    active.gallery.path == entry.gallery.path
                        && active.workspace.id == entry.workspace.id
                }) {
                    self.drawer = None;
                } else if self.pending.is_none() {
                    self.open_gallery(ui.ctx(), entry);
                }
            }
        } else {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut panel, |ui| {
                    if let Some(error) = &self.error {
                        design::label(ui, error, 14.0, Color32::from_rgb(255, 138, 128));
                    }
                    match drawer {
                        Drawer::Settings => self.settings_ui(ui, palette),
                        Drawer::Downloads => self.downloads_ui(ui, palette),
                        Drawer::Metadata => self.metadata_ui(ui, palette),
                        Drawer::Match => self.match_ui(ui, palette),
                        Drawer::AddTo => self.add_to_ui(ui, palette),
                        Drawer::Galleries => {}
                    }
                });
        }
    }

    pub(super) fn gallery_context_ui(&mut self, ui: &mut Ui, drawer: bool) {
        let palette = Palette::theme(self.theme);
        let active = self.workspace.as_ref();
        let scope = self.gallery_browser.scope.as_ref();
        let workspace_name = scope
            .and_then(|id| self.workspaces.iter().find(|workspace| workspace.id == *id))
            .map(|workspace| workspace.name.clone())
            .or_else(|| {
                active.map(|workspace| {
                    if drawer && self.workspaces.len() > 1 {
                        format!("{} · All galleries", workspace.name)
                    } else {
                        workspace.name.clone()
                    }
                })
            })
            .unwrap_or_else(|| "No workspace".into());
        let server_name = self
            .selected_server
            .as_ref()
            .map(server_authority)
            .unwrap_or_default();
        let mut select_workspace = None;
        let mut select_server = None;
        egui::Frame::new()
            .fill(design::mix(palette.bg, palette.card, 0.42))
            .stroke(egui::Stroke::new(1.0, design::white(28)))
            .inner_margin(6)
            .corner_radius(14)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let many = self.workspaces.len() > 1;
                let workspace_open = self.gallery_browser.menu == Some(GalleryMenu::Workspace);
                if gallery_sidebar_row(
                    ui,
                    "files",
                    &workspace_name,
                    "Workspace",
                    workspace_open,
                    many.then_some(if workspace_open { "up" } else { "down" }),
                    palette,
                )
                .clicked()
                    && many
                {
                    self.gallery_browser.menu = (!workspace_open).then_some(GalleryMenu::Workspace);
                }
                if workspace_open && many {
                    if drawer
                        && context_option(ui, "All workspaces", "", scope.is_none(), palette)
                            .clicked()
                    {
                        select_workspace = Some(None);
                    }
                    for workspace in &self.workspaces {
                        let current = active.is_some_and(|active| active.id == workspace.id);
                        let selected = if drawer {
                            scope == Some(&workspace.id)
                        } else {
                            current
                        };
                        let response = ui
                            .push_id(&workspace.id, |ui| {
                                context_option(
                                    ui,
                                    &workspace.name,
                                    if current { "Current" } else { "" },
                                    selected,
                                    palette,
                                )
                            })
                            .inner;
                        if response.clicked() {
                            select_workspace = Some(Some(workspace.clone()));
                        }
                    }
                }
                let server_open = self.gallery_browser.menu == Some(GalleryMenu::Server);
                if gallery_sidebar_row(
                    ui,
                    "server",
                    &server_name,
                    "Server",
                    server_open,
                    Some(if server_open { "up" } else { "down" }),
                    palette,
                )
                .clicked()
                {
                    self.gallery_browser.menu = (!server_open).then_some(GalleryMenu::Server);
                }
                if server_open {
                    let current = self
                        .selected_server
                        .as_ref()
                        .map(|server| server.origin().ascii_serialization());
                    for address in &self.saved_servers {
                        let selected = current.as_ref() == Some(address);
                        let name = address
                            .split_once("://")
                            .map_or(address.as_str(), |(_, host)| host);
                        if ui
                            .push_id(address, |ui| {
                                context_option(
                                    ui,
                                    name,
                                    if selected { "Current" } else { "" },
                                    selected,
                                    palette,
                                )
                            })
                            .inner
                            .on_hover_text(address)
                            .clicked()
                        {
                            select_server = Some(address.clone());
                        }
                    }
                    ui.add_space(4.0);
                    design::label(ui, "Server address", 12.0, palette.muted);
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            TextEdit::singleline(&mut self.gallery_browser.address)
                                .desired_width((ui.available_width() - 82.0).max(90.0))
                                .margin(egui::Margin::symmetric(9, 7))
                                .hint_text("http://localhost:8640"),
                        );
                        if field.changed() {
                            self.gallery_browser.error = None;
                        }
                        let open = ui
                            .add_enabled(
                                !self.gallery_browser.address.trim().is_empty(),
                                auth_header_button("Open"),
                            )
                            .clicked();
                        if open
                            || field.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                        {
                            select_server = Some(self.gallery_browser.address.clone());
                        }
                    });
                    if let Some(error) = &self.gallery_browser.error {
                        design::label(ui, error, 13.0, Color32::from_rgb(255, 138, 128));
                    }
                }
            });
        if let Some(workspace) = select_workspace {
            self.gallery_browser.menu = None;
            if drawer {
                self.gallery_browser.scope = workspace.map(|workspace| workspace.id);
            } else if let Some(workspace) = workspace
                && active.is_none_or(|active| active.id != workspace.id)
            {
                self.open_workspace(ui.ctx(), workspace);
            }
        }
        if let Some(address) = select_server {
            match Server::parse_address(&address) {
                Ok(origin) if self.selected_server.as_ref() == Some(&origin) => {
                    self.gallery_browser.menu = None;
                }
                Ok(origin) => {
                    self.pending = None;
                    self.switch_server();
                    self.choose_server(ui.ctx(), origin.as_str());
                }
                Err(error) => self.gallery_browser.error = Some(error.to_string()),
            }
        }
    }

    fn settings_ui(&mut self, ui: &mut Ui, palette: Palette) {
        if let Some(catalog) = &self.catalog {
            design::label(ui, &catalog.library.title, 14.0, palette.muted);
            ui.add_space(8.0);
        }
        egui::Frame::new()
            .fill(design::white(15))
            .corner_radius(9)
            .inner_margin(4)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 4.0) / 2.0;
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (appearance, title) in [(false, "General"), (true, "Appearance")] {
                        let r = design::button(ui, egui::vec2(width, 36.0), title);
                        if self.appearance == appearance || r.hovered() {
                            ui.painter().rect_filled(r.rect, 6.0, palette.card);
                        }
                        if self.appearance == appearance {
                            ui.painter().hline(
                                r.rect.shrink(5.0).x_range(),
                                r.rect.bottom(),
                                egui::Stroke::new(2.0, palette.accent),
                            );
                        }
                        design::text(
                            ui.painter(),
                            r.rect.center(),
                            egui::Align2::CENTER_CENTER,
                            title,
                            15.0,
                            if self.appearance == appearance {
                                palette.fg
                            } else {
                                palette.muted
                            },
                        );
                        if r.clicked() {
                            self.appearance = appearance;
                        }
                    }
                });
            });
        ui.add_space(16.0);
        if !self.appearance {
            design::label(ui, "Library", 18.0, palette.fg);
            if let (Some(catalog), Some(entry)) = (&self.catalog, &self.gallery) {
                design::label(ui, &catalog.library.title, 16.0, palette.fg);
                design::label(ui, &entry.gallery.path, 14.0, palette.muted);
            }
            ui.add_space(16.0);
            if self.pending.is_none()
                && gallery_ui::pill(ui, "Rescan library", Some("rescan"), palette, false).clicked()
            {
                self.drawer = None;
                self.handle_action(ui.ctx(), Action::Rescan);
            }
            ui.add_space(24.0);
            design::label(ui, "Server", 18.0, palette.fg);
            if let Some(address) = &self.selected_server {
                design::label(
                    ui,
                    &address.origin().ascii_serialization(),
                    14.0,
                    palette.muted,
                );
            }
            if gallery_ui::pill(ui, "Sign out", None, palette, false).clicked()
                && self.pending.is_none()
            {
                self.sign_out();
            }
            return;
        }
        design::label(ui, "Gallery theme", 16.0, palette.fg);
        design::label(
            ui,
            "Applies to every gallery on this device.",
            14.0,
            palette.muted,
        );
        ui.add_space(10.0);
        for (row, themes) in design::THEMES.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 9.0;
                let width = (ui.available_width() - 9.0) / 2.0;
                for (column, title) in themes.iter().enumerate() {
                    let index = row * 2 + column;
                    let colors = Palette::theme(index);
                    let details = [
                        "Signature blue",
                        "Deep blue and aqua",
                        "Berry and lilac",
                        "Charcoal and copper",
                        "Pine and mint",
                        "Graphite and silver",
                        "Ink and periwinkle",
                    ];
                    if theme_preview(
                        ui,
                        title,
                        details[index],
                        width,
                        palette,
                        self.theme == index,
                        Some(colors),
                        false,
                    ) {
                        self.theme = index;
                        save_theme(index);
                        colors.apply(ui.ctx());
                        ui.ctx().request_repaint();
                    }
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(20.0);
        design::label(ui, "Gallery artwork", 16.0, palette.fg);
        design::label(
            ui,
            "Controls how artwork fits its cards across this workspace.",
            14.0,
            palette.muted,
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 9.0;
            let width = (ui.available_width() - 9.0) / 2.0;
            let current = self.catalog.as_ref().is_some_and(|c| c.crop);
            for (crop, title, detail) in [
                (false, "Centered", "Show the entire image."),
                (true, "Fill & crop", "Fill the card, trimming the edges."),
            ] {
                if theme_preview(
                    ui,
                    title,
                    detail,
                    width,
                    palette,
                    current == crop,
                    None,
                    crop,
                ) && current != crop
                    && self.pending.is_none()
                    && let Some(server) = self.gallery_server()
                {
                    self.request(ui.ctx(), "Saving appearance…", async move {
                        server.set_artwork_fit(crop).await?;
                        Ok(Reply::ArtworkFit(crop))
                    });
                }
            }
        });
        if self
            .catalog
            .as_ref()
            .is_some_and(|catalog| catalog.library.kind == "ebooks")
        {
            ui.add_space(20.0);
            design::label(ui, "eBook reading", 16.0, palette.fg);
            design::label(
                ui,
                "Choose how books open and how page turns feel.",
                14.0,
                palette.muted,
            );
            ui.add_space(10.0);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .selectable_value(&mut self.ebook_preferences.two_page, true, "Two pages")
                    .changed();
                changed |= ui
                    .selectable_value(&mut self.ebook_preferences.two_page, false, "One page")
                    .changed();
            });
            changed |= ui
                .checkbox(&mut self.ebook_preferences.page_turn, "Animate page turns")
                .changed();
            if changed {
                save_ebook_preferences(self.ebook_preferences);
            }
            ui.add_space(20.0);
        }
    }

    fn downloads_ui(&mut self, ui: &mut Ui, palette: Palette) {
        let Some(server) = self.gallery_server() else {
            return;
        };
        let Some(entry) = self.gallery.as_ref() else {
            return;
        };
        let path = entry.gallery.path.clone();
        let kind = entry.gallery.kind.clone();
        let mut search = false;
        ui.horizontal(|ui| {
            let input = ui.add(
                TextEdit::singleline(&mut self.downloads.query)
                    .desired_width((ui.available_width() - 86.0).max(100.0))
                    .hint_text("Search, or paste a link"),
            );
            search = gallery_ui::pill(ui, "Search", None, palette, true).clicked()
                || input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if self.pending.is_none() && search && !self.downloads.query.trim().is_empty() {
            let query = self.downloads.query.trim().to_owned();
            self.downloads.selected.clear();
            self.downloads.results = None;
            self.request(ui.ctx(), "Searching…", async move {
                Ok(Reply::DownloadSearch(
                    server.search_downloads(&query, &kind).await?,
                ))
            });
            return;
        }
        ui.add_space(10.0);
        let mut start = false;
        if let Some(results) = &self.downloads.results {
            for error in &results.errors {
                design::label(
                    ui,
                    &format!("{} · {}", error.source, error.error),
                    14.0,
                    Color32::from_rgb(255, 138, 128),
                );
            }
            if results.candidates.is_empty() {
                design::label(ui, "Nothing found.", 15.0, palette.muted);
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.downloads.own_folder, "Each in its own folder");
                    let label = format!(
                        "Download {} into {}",
                        self.downloads.selected.len(),
                        entry.gallery.title
                    );
                    if !self.downloads.selected.is_empty()
                        && gallery_ui::pill(ui, &label, None, palette, true).clicked()
                    {
                        start = true;
                    }
                });
                for (n, result) in results.candidates.iter().enumerate() {
                    let active = self.downloads.selected.contains(&n);
                    let detail = [&result.subtitle, &result.source]
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if ui
                        .push_id(n, |ui| {
                            gallery_ui::list_row(ui, &result.title, &detail, active, palette)
                                .clicked()
                        })
                        .inner
                    {
                        if active {
                            self.downloads.selected.remove(&n);
                        } else {
                            self.downloads.selected.insert(n);
                        }
                    }
                }
            }
        }
        if start
            && self.pending.is_none()
            && let Some(results) = &self.downloads.results
        {
            let entries: Vec<_> = self
                .downloads
                .selected
                .drain()
                .filter_map(|n| results.candidates.get(n).cloned())
                .collect();
            let query = self.downloads.query.trim().to_owned();
            let own_folder = self.downloads.own_folder;
            self.request(ui.ctx(), "Queuing downloads…", async move {
                for item in entries {
                    server
                        .start_download(&path, &query, &item, own_folder)
                        .await?;
                }
                Ok(Reply::DownloadJobs(server.download_jobs(&path).await?))
            });
            return;
        }
        let mut command = None;
        if !self.downloads.jobs.is_empty() {
            ui.add_space(15.0);
            design::label(ui, "Downloads", 18.0, palette.fg);
            for job in &self.downloads.jobs {
                ui.horizontal_wrapped(|ui| {
                    design::label(ui, &job.title, 15.0, palette.fg);
                    design::label(ui, &job.status, 14.0, palette.muted);
                    let resume = matches!(job.status.as_str(), "failed" | "cancelled");
                    if (resume || job.status == "running")
                        && ui
                            .button(if resume { "Resume" } else { "Cancel" })
                            .clicked()
                    {
                        command = Some((job.id.clone(), resume));
                    }
                });
                if let Some(pct) = job.percent {
                    ui.add(egui::ProgressBar::new((pct / 100.0).clamp(0.0, 1.0)));
                }
                if let Some(error) = &job.error {
                    design::label(ui, error, 14.0, palette.muted);
                }
            }
        }
        if self.pending.is_none()
            && let Some((id, resume)) = command
        {
            self.request(ui.ctx(), "Updating download…", async move {
                server.download_command(&id, resume).await?;
                Ok(Reply::DownloadJobs(server.download_jobs(&path).await?))
            });
            return;
        }
        let interval = std::time::Duration::from_millis(1500);
        let waiting = self
            .downloads
            .jobs
            .iter()
            .any(|job| matches!(job.status.as_str(), "running" | "queued"));
        if self.pending.is_none() && (self.downloads.last_poll.is_none() || waiting) {
            if let Some(delay) = self
                .downloads
                .last_poll
                .and_then(|last| interval.checked_sub(last.elapsed()))
            {
                ui.ctx().request_repaint_after(delay);
            } else {
                self.downloads.last_poll = Some(std::time::Instant::now());
                self.request(ui.ctx(), "Loading downloads…", async move {
                    Ok(Reply::DownloadJobs(server.download_jobs(&path).await?))
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn theme_preview(
    ui: &mut Ui,
    name: &str,
    detail: &str,
    width: f32,
    palette: Palette,
    selected: bool,
    colors: Option<Palette>,
    crop: bool,
) -> bool {
    use egui::{Align2, Pos2, Rect, Stroke, pos2, vec2};
    let height = (width / 2.0).max(84.0);
    let r = design::button(ui, vec2(width, height + 53.0), name);
    let p = ui.painter();
    p.rect_filled(r.rect, 10.0, palette.bg);
    p.rect_stroke(
        r.rect,
        10.0,
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                palette.accent
            } else {
                design::white(30)
            },
        ),
        egui::StrokeKind::Inside,
    );
    let preview = Rect::from_min_size(
        r.rect.min + vec2(5.0, 5.0),
        vec2(width - 10.0, height - 5.0),
    );
    p.rect_filled(preview, 6.0, colors.map_or(palette.card, |c| c.bg));
    if let Some(colors) = colors {
        colors.background(p, preview.shrink(3.0));
        design::icon(
            p,
            preview.min + vec2(16.0, 14.0),
            "film",
            13.0,
            colors.accent,
        );
        design::text(
            p,
            preview.min + vec2(28.0, 14.0),
            Align2::LEFT_CENTER,
            "Gallery",
            10.0,
            colors.fg,
        );
        design::icon(
            p,
            preview.right_top() + vec2(-14.0, 14.0),
            "search",
            11.0,
            colors.muted,
        );
        let tile = Rect::from_min_max(preview.min + vec2(7.0, 26.0), preview.max - vec2(7.0, 21.0));
        design::gradient(p, tile, |x, _| {
            design::mix(colors.card, colors.accent, (x - 0.25).max(0.0) * 0.60)
        });
        for (i, (length, color)) in [(0.39, colors.fg), (0.29, colors.muted)]
            .into_iter()
            .enumerate()
        {
            p.rect_filled(
                Rect::from_min_size(
                    tile.min + vec2(5.0, 7.0 + i as f32 * 6.0),
                    vec2(tile.width() * length, 2.0),
                ),
                1.0,
                color,
            );
        }
        let button = Rect::from_min_size(tile.min + vec2(5.0, 20.0), vec2(29.0, 13.0));
        p.rect_filled(button, 3.0, colors.accent);
        design::text(
            p,
            button.center(),
            Align2::CENTER_CENTER,
            "▶ Play",
            8.0,
            colors.bg,
        );
        let shelf_width = (tile.width() - 8.0) / 3.0;
        for i in 0..3 {
            p.rect_filled(
                Rect::from_min_size(
                    pos2(
                        tile.left() + (shelf_width + 4.0) * i as f32,
                        tile.bottom() + 4.0,
                    ),
                    vec2(shelf_width, 11.0),
                ),
                3.0,
                design::mix(colors.card, colors.accent, 0.3 + i as f32 * 0.15),
            );
        }
    } else {
        let landscape = Rect::from_center_size(
            preview.center(),
            vec2(
                if crop {
                    preview.width() * 1.5
                } else {
                    preview.width()
                },
                if crop {
                    preview.height()
                } else {
                    preview.width() / 3.0
                },
            ),
        );
        let p = p.with_clip_rect(preview);
        design::gradient(&p, landscape, |_, y| {
            design::mix(
                Color32::from_rgb(183, 120, 117),
                Color32::from_rgb(241, 174, 129),
                y,
            )
        });
        p.circle_filled(
            landscape.lerp_inside(vec2(0.83, 0.31)),
            landscape.height() * 0.13,
            Color32::from_rgb(255, 229, 169),
        );
        let hills = |points: &[(f32, f32)]| -> Vec<Pos2> {
            points
                .iter()
                .map(|&(x, y)| landscape.lerp_inside(vec2(x, y)))
                .collect()
        };
        for (color, points) in [
            (
                Color32::from_rgb(129, 77, 115),
                &[
                    (0.0, 0.84),
                    (0.24, 0.27),
                    (0.39, 0.60),
                    (0.58, 0.14),
                    (0.78, 0.74),
                    (0.92, 0.50),
                    (1.0, 0.71),
                ][..],
            ),
            (
                Color32::from_rgb(64, 55, 80),
                &[
                    (0.0, 0.72),
                    (0.15, 0.65),
                    (0.34, 0.91),
                    (0.57, 0.65),
                    (0.80, 0.87),
                    (1.0, 0.63),
                ][..],
            ),
        ] {
            let points = hills(points);
            for segment in points.windows(2) {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        segment[0],
                        segment[1],
                        pos2(segment[1].x, landscape.bottom()),
                        pos2(segment[0].x, landscape.bottom()),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }
    design::text(
        p,
        pos2(r.rect.left() + 11.0, preview.bottom() + 17.0),
        Align2::LEFT_CENTER,
        name,
        13.0,
        palette.fg,
    );
    design::text(
        p,
        pos2(r.rect.left() + 11.0, preview.bottom() + 34.0),
        Align2::LEFT_CENTER,
        detail,
        11.0,
        palette.muted,
    );
    if selected {
        let check = r.rect.right_bottom() - vec2(19.0, 25.0);
        p.circle_filled(check, 9.5, palette.accent);
        design::icon(p, check, "check", 12.0, palette.bg);
    }
    r.clicked()
}

impl GalleryApp {
    pub(super) fn open_item_form(&mut self, index: usize, drawer: Drawer) {
        let Some(catalog) = &self.catalog else { return };
        let item = &catalog.library.items[index];
        self.item_form = ItemForm {
            index,
            title: item.title.clone(),
            year: item.year.map(|year| year.to_string()).unwrap_or_default(),
            overview: item.overview.clone().unwrap_or_default(),
            artist: item.artist.clone().unwrap_or_default(),
            genres: item.genres.join(", "),
            ..Default::default()
        };
        if drawer == Drawer::Metadata {
            self.item_form.artwork.crop = catalog.crops.items.get(&item.id).copied();
            self.error = None;
        }
        self.drawer = Some(drawer);
    }

    fn metadata_ui(&mut self, ui: &mut Ui, palette: Palette) {
        let (Some(server), Some(entry), Some(catalog)) =
            (self.gallery_server(), self.gallery.clone(), &self.catalog)
        else {
            return;
        };
        let item = &catalog.library.items[self.item_form.index];
        let preview = item.poster.as_deref().and_then(|src| {
            self.images
                .get(ui.ctx(), &self.runtime, &server, src, 1200, false)
                .cloned()
        });
        let form = &mut self.item_form;
        let (mut pick, save) = ui
            .add_enabled_ui(self.pending.is_none() && !form.artwork.selecting(), |ui| {
                let mut pick = form.artwork.card(ui, preview.as_ref(), palette);
                if let Some(path) = &mut form.artwork.path {
                    design::label(ui, "Image path", 15.0, palette.fg);
                    let path_input = ui.add(
                        TextEdit::singleline(path)
                            .hint_text("/path/to/image.png")
                            .desired_width(f32::INFINITY),
                    );
                    if !path.trim().is_empty()
                        && (gallery_ui::pill(ui, "Open image", None, palette, false).clicked()
                            || path_input.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
                    {
                        pick = Some(artwork_edit::Pick::File(PathBuf::from(path.trim())));
                    }
                }
                ui.add_space(14.0);
                for (label, value) in [
                    ("Title", &mut form.title),
                    ("Year", &mut form.year),
                    ("Genres (comma separated)", &mut form.genres),
                ] {
                    design::label(ui, label, 15.0, palette.fg);
                    ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY));
                    ui.add_space(8.0);
                }
                if matches!(item.kind.as_str(), "album" | "track" | "ebook") {
                    let label = if item.kind == "ebook" {
                        "Author"
                    } else {
                        "Artist"
                    };
                    design::label(ui, label, 15.0, palette.fg);
                    ui.add(TextEdit::singleline(&mut form.artist).desired_width(f32::INFINITY));
                    ui.add_space(8.0);
                }
                design::label(ui, "Description", 15.0, palette.fg);
                ui.add(
                    TextEdit::multiline(&mut form.overview)
                        .desired_width(f32::INFINITY)
                        .desired_rows(5),
                );
                ui.add_space(12.0);
                (
                    pick,
                    gallery_ui::pill(ui, "Save changes", None, palette, true).clicked(),
                )
            })
            .inner;
        form.artwork
            .crop_dialog(ui, preview.as_ref(), &form.title, palette);
        if let Some(pick) = pick.take() {
            self.request(ui.ctx(), "Opening artwork…", async move {
                let image = match pick {
                    artwork_edit::Pick::Dialog => {
                        let path = match artwork_edit::choose_file().await {
                            Ok(Some(path)) => path,
                            Ok(None) => return Ok(Reply::ArtworkPicked(None)),
                            Err(error) => {
                                return Ok(Reply::ArtworkPickerUnavailable(error.to_string()));
                            }
                        };
                        tokio::task::spawn_blocking(move || {
                            artwork_edit::PickedArtwork::file(&path)
                        })
                        .await??
                    }
                    artwork_edit::Pick::File(path) => {
                        tokio::task::spawn_blocking(move || {
                            artwork_edit::PickedArtwork::file(&path)
                        })
                        .await??
                    }
                    artwork_edit::Pick::Clipboard => {
                        tokio::task::spawn_blocking(artwork_edit::PickedArtwork::clipboard)
                            .await??
                    }
                    artwork_edit::Pick::Pasted(image) => {
                        tokio::task::spawn_blocking(move || {
                            artwork_edit::PickedArtwork::pasted(&image)
                        })
                        .await??
                    }
                };
                Ok(Reply::ArtworkPicked(Some(image)))
            });
            return;
        }
        if !save {
            return;
        }
        let year = if form.year.trim().is_empty() {
            None
        } else if let Ok(year) = form.year.trim().parse::<u32>() {
            Some(year)
        } else {
            self.error = Some("Enter a year as a whole number.".into());
            return;
        };
        if form.title.trim().is_empty() {
            self.error = Some("Enter a title.".into());
            return;
        }
        let mut changes = serde_json::Map::new();
        if year != item.year {
            changes.insert("year".into(), serde_json::json!(year));
        }
        let genres: Vec<_> = form
            .genres
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if genres != item.genres {
            changes.insert("genres".into(), serde_json::json!(genres));
        }
        for (name, value, old) in [
            ("title", form.title.trim(), Some(item.title.as_str())),
            ("overview", form.overview.trim(), item.overview.as_deref()),
            ("artist", form.artist.trim(), item.artist.as_deref()),
        ] {
            if value != old.unwrap_or_default() {
                changes.insert(name.into(), serde_json::json!(value));
            }
        }
        let artwork = form.artwork.bytes.clone();
        let crop = form.artwork.crop_changed.then_some(form.artwork.crop);
        if changes.is_empty() && artwork.is_none() && crop.is_none() {
            self.drawer = None;
            return;
        }
        let id = item.id.clone();
        self.request(ui.ctx(), "Saving metadata…", async move {
            let path = &entry.gallery.path;
            if !changes.is_empty() {
                let stored = server.metadata(path, &id).await?;
                let mut fields = stored.as_object().cloned().unwrap_or_default();
                fields.extend(changes);
                server
                    .set_metadata(path, &id, serde_json::Value::Object(fields))
                    .await?;
            }
            if let Some(artwork) = artwork {
                server.set_artwork(path, &id, artwork).await?;
            }
            if let Some(crop) = crop {
                server.set_artwork_crop(path, &id, crop).await?;
            }
            load_gallery(server, entry).await
        });
    }

    pub(super) fn search_matches(&mut self, ctx: &egui::Context) {
        let (Some(server), Some(entry), Some(catalog)) =
            (self.gallery_server(), &self.gallery, &self.catalog)
        else {
            return;
        };
        let item = &catalog.library.items[self.item_form.index];
        let (path, id, title, year) = (
            entry.gallery.path.clone(),
            item.id.clone(),
            self.item_form.title.clone(),
            self.item_form.year.clone(),
        );
        self.request(ctx, "Searching metadata providers…", async move {
            Ok(Reply::Matches(
                server.find_matches(&path, &id, &title, &year).await?,
            ))
        });
    }

    fn match_ui(&mut self, ui: &mut Ui, palette: Palette) {
        let (Some(server), Some(entry), Some(catalog)) =
            (self.gallery_server(), self.gallery.clone(), &self.catalog)
        else {
            return;
        };
        let mut search = false;
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.item_form.title)
                    .desired_width(260.0)
                    .hint_text("Title"),
            );
            ui.add(
                TextEdit::singleline(&mut self.item_form.year)
                    .desired_width(85.0)
                    .hint_text("Year"),
            );
            search = gallery_ui::pill(ui, "Search", None, palette, true).clicked();
        });
        if search && self.pending.is_none() {
            self.search_matches(ui.ctx());
            return;
        }
        ui.add_space(12.0);
        if let Some(matches) = &self.item_form.matches {
            let item = &catalog.library.items[self.item_form.index];
            for (n, result) in matches.candidates.iter().enumerate() {
                let id = format!("{}:{}", result.provider, result.id);
                let detail = result.year.map_or_else(
                    || result.provider.clone(),
                    |year| format!("{year} · {}", result.provider),
                );
                let current = item.matched.as_deref() == Some(id.as_str());
                if ui
                    .push_id(n, |ui| {
                        gallery_ui::list_row(ui, &result.title, &detail, current, palette).clicked()
                    })
                    .inner
                {
                    choice = Some(Some(id));
                }
            }
            for error in &matches.errors {
                design::label(
                    ui,
                    &format!("{} · {}", error.provider, error.error),
                    14.0,
                    palette.muted,
                );
            }
        }
        if gallery_ui::pill(ui, "Reset match", None, palette, false).clicked() {
            choice = Some(None);
        }
        if let Some(choice) = choice
            && self.pending.is_none()
        {
            let id = catalog.library.items[self.item_form.index].id.clone();
            self.request(ui.ctx(), "Updating match…", async move {
                server
                    .set_match(&entry.gallery.path, &id, choice.as_deref())
                    .await?;
                server.wait_for_scan(&entry.gallery.path).await?;
                load_gallery(server, entry).await
            });
        }
    }

    fn add_to_ui(&mut self, ui: &mut Ui, palette: Palette) {
        let (Some(server), Some(entry), Some(catalog)) =
            (self.gallery_server(), self.gallery.clone(), &self.catalog)
        else {
            return;
        };
        let item = &catalog.library.items[self.item_form.index];
        let kind = match item.kind.as_str() {
            "video" | "episode" | "track" => "playlist",
            _ => "collection",
        };
        design::label(ui, &item.title, 16.0, palette.fg);
        ui.add_space(10.0);
        let mut change = None;
        for collection in catalog
            .collections
            .iter()
            .filter(|c| c.kind == kind && c.mine)
        {
            let contains = collection.has.contains(&item.id);
            if ui
                .push_id(&collection.id, |ui| {
                    gallery_ui::list_row(
                        ui,
                        &collection.name,
                        if contains { "Added" } else { "Add" },
                        contains,
                        palette,
                    )
                    .clicked()
                })
                .inner
            {
                change = Some((collection.id.clone(), !contains));
            }
        }
        let mut create = false;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.item_form.collection)
                    .hint_text(format!("New {kind} name")),
            );
            create = gallery_ui::pill(ui, "Create and add", Some("plus"), palette, true).clicked()
                && !self.item_form.collection.trim().is_empty();
        });
        if self.pending.is_none() && (change.is_some() || create) {
            let name = self.item_form.collection.trim().to_owned();
            let id = item.id.clone();
            self.request(ui.ctx(), "Updating collection…", async move {
                if let Some((collection, add)) = change {
                    server
                        .add_to_collection(&collection, &entry.gallery.path, &id, add)
                        .await?;
                } else {
                    server
                        .create_collection(&name, kind, &entry.gallery.path, &id)
                        .await?;
                }
                Ok(Reply::Collections(
                    server.collections(&entry.gallery.path).await?.collections,
                ))
            });
        }
    }

    pub(super) fn trash_modal(&mut self, ui: &mut Ui) {
        let (Some(index), Some(server), Some(entry), Some(catalog)) = (
            self.trash,
            self.gallery_server(),
            self.gallery.clone(),
            &self.catalog,
        ) else {
            return;
        };
        let item = &catalog.library.items[index];
        let palette = Palette::theme(self.theme);
        let modal = egui::Modal::new(egui::Id::unique("stilla-gallery-trash"))
            .backdrop_color(Color32::from_black_alpha(140))
            .show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().content_rect().width() - 50.0).min(460.0));
                design::label(ui, "Move to trash?", 22.0, palette.fg);
                ui.add_space(8.0);
                design::label(
                    ui,
                    &format!("“{}” will be moved to the workspace trash.", item.title),
                    15.0,
                    palette.muted,
                );
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut danger = palette;
                    danger.accent = Color32::from_rgb(176, 50, 45);
                    let confirm =
                        gallery_ui::pill(ui, "Move to trash", Some("trash"), danger, true)
                            .clicked();
                    if gallery_ui::pill(ui, "Cancel", None, palette, false).clicked() {
                        ui.close();
                    }
                    confirm
                })
                .inner
            });
        if modal.should_close() || modal.inner {
            self.trash = None;
        }
        if modal.inner && self.pending.is_none() {
            let item = item.clone();
            self.request(ui.ctx(), "Moving to trash…", async move {
                server.trash(&item).await?;
                server.rescan(&entry.gallery.path).await?;
                server.wait_for_scan(&entry.gallery.path).await?;
                load_gallery(server, entry).await
            });
        }
    }
}

fn server_authority(server: &Url) -> String {
    let origin = server.origin().ascii_serialization();
    origin
        .split_once("://")
        .map_or(origin.as_str(), |(_, host)| host)
        .to_owned()
}

fn context_option(
    ui: &mut Ui,
    title: &str,
    detail: &str,
    selected: bool,
    palette: Palette,
) -> egui::Response {
    use egui::{Align2, Rect, pos2, vec2};
    let (_, space) = ui.allocate_space(vec2(ui.available_width(), 34.0));
    let rect = Rect::from_min_max(space.min + vec2(46.0, 0.0), space.max);
    let response = ui.interact(
        rect,
        ui.scope_id().with(("option", title)),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
    if response.hovered() || response.has_focus() || selected {
        ui.painter().rect_filled(rect, 7.0, design::white(21));
    }
    let detail_width = if detail.is_empty() { 0.0 } else { 49.0 };
    let painter = ui
        .painter()
        .with_clip_rect(rect.with_max_x(rect.right() - 25.0 - detail_width));
    design::text(
        &painter,
        rect.left_center() + vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        14.0,
        palette.fg,
    );
    design::text(
        ui.painter(),
        rect.right_center() - vec2(30.0, 0.0),
        Align2::RIGHT_CENTER,
        detail,
        12.0,
        palette.muted,
    );
    if selected {
        design::icon(
            ui.painter(),
            pos2(rect.right() - 14.0, rect.center().y),
            "check",
            15.0,
            palette.accent,
        );
    }
    response
}

pub(super) fn gallery_sidebar_row(
    ui: &mut Ui,
    symbol: &str,
    title: &str,
    detail: &str,
    active: bool,
    suffix: Option<&str>,
    palette: Palette,
) -> egui::Response {
    use egui::{Align2, Rect, vec2};
    let response = design::button(
        ui,
        vec2(ui.available_width(), 53.0),
        &format!("{title} · {detail}"),
    );
    let p = ui.painter();
    let rect = response.rect;
    if active || response.hovered() || response.has_focus() {
        p.rect_filled(
            rect,
            10.0,
            if active {
                design::mix(palette.card, palette.accent, 0.12)
            } else {
                design::white(20)
            },
        );
    }
    let icon = Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), vec2(36.0, 36.0));
    p.rect_filled(icon, 9.0, design::mix(palette.card, palette.accent, 0.14));
    design::icon(p, icon.center(), symbol, 19.0, palette.accent);
    if let Some(suffix) = suffix {
        design::icon(
            p,
            rect.right_center() - vec2(17.0, 0.0),
            suffix,
            15.0,
            palette.accent,
        );
    }
    let p = p.with_clip_rect(rect.with_max_x(rect.right() - 32.0));
    p.text(
        rect.left_center() + vec2(54.0, -8.0),
        Align2::LEFT_CENTER,
        title,
        design::font(14.0, "strong"),
        palette.fg,
    );
    design::text(
        &p,
        rect.left_center() + vec2(54.0, 9.0),
        Align2::LEFT_CENTER,
        detail,
        12.0,
        palette.muted,
    );
    response
}
