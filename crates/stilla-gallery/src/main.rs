mod artwork;
mod artwork_edit;
mod auth_store;
mod catalog;
mod credentials;
mod design;
mod ebook;
mod gallery_ui;
mod panels;
mod playback_menu;
mod playback_ui;
mod player;
mod retro;
mod retro_io;
mod server;
mod streaming;
mod wake_lock;

use std::collections::HashSet;
use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use anyhow::Result;
use clap::Parser;
use eframe::egui::{self, Align, Button, Color32, Layout, RichText, ScrollArea, TextEdit, Ui};
use reqwest::Url;
use tokio::runtime::Runtime;

use artwork::Artwork;
use catalog::{Catalog, Mode, Section, Sort, Zoom};
use design::Palette;
use gallery_ui::{Action, Browser, View};
use playback_ui::{Controls, PlayerAction};
use player::{Display, Player};
use raw_window_handle::HasDisplayHandle;
use server::{CollectionResponse, FolderLocked, Gallery, Item, Progress, Row, Server, Stream};

#[derive(serde::Deserialize, serde::Serialize)]
struct SavedGallery {
    workspace: String,
    path: String,
    collection: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum GalleryMenu {
    Workspace,
    Server,
}

#[derive(Default)]
struct GalleryBrowser {
    menu: Option<GalleryMenu>,
    scope: Option<String>,
    address: String,
    error: Option<String>,
}

#[derive(Clone)]
struct Entry {
    workspace: Row,
    gallery: Gallery,
}

struct Playback {
    engine: Player,
    queue: Vec<Item>,
    index: usize,
    controls: Controls,
    slideshow: bool,
    photo: bool,
    opened: std::time::Instant,
    wake_lock: Option<wake_lock::WakeLock>,
}

impl Playback {
    fn music(&self) -> bool {
        self.queue[self.index].kind == "track"
    }

    fn update_wake_lock(&mut self, runtime: &Runtime) {
        let playing = !self.engine.loading
            && !self.engine.ended
            && if self.photo {
                self.slideshow
            } else {
                !self.engine.paused
            };
        if playing {
            self.wake_lock
                .get_or_insert_with(|| wake_lock::WakeLock::acquire(runtime));
        } else {
            self.wake_lock = None;
        }
    }
}

#[derive(Parser)]
#[command(about = "Browse and play Stilla galleries on Linux")]
struct Args {
    /// Stilla server origin
    server: Option<String>,
    /// Account email
    #[arg(long, env = "STILLA_EMAIL")]
    email: Option<String>,
    /// Start the gallery in fullscreen
    #[arg(long)]
    fullscreen: bool,
}

#[derive(Clone)]
enum Screen {
    Servers,
    Login,
    Galleries,
    Streaming,
    Library,
    Unlock { entry: Entry, path: String },
}

enum Reply {
    SignedIn(Server, Vec<Row>, bool, bool, Option<String>),
    CredentialsRemoved(Result<(), String>),
    RememberedCredentials(Result<Option<(String, Option<String>)>, String>),
    SessionExpired,
    Galleries(Vec<Entry>, bool),
    StreamingProviders(Vec<streaming::Provider>, Option<String>, bool),
    StreamingPage(streaming::Page, bool),
    StreamingDetail(streaming::Detail),
    Library(Entry, Box<Catalog>),
    Locked(Entry, String),
    Playing(Vec<Item>, usize, Stream, f64, bool),
    PlayingGame(PathBuf, retro::Rom, String),
    Reading(Box<ebook::Reader>),
    Progress(String, Progress),
    Collected(CollectionResponse),
    RestoreCollectionUnavailable,
    ArtworkFit(bool),
    ArtworkPicked(Option<artwork_edit::PickedArtwork>),
    ArtworkPickerUnavailable(String),
    Favourite(String, bool),
    PhotoQuery(String, HashSet<String>),
    DownloadSearch(server::DownloadSearch),
    SubtitleSearch(Result<server::SubtitleSearch, String>),
    SubtitleDownload(Result<Url, String>),
    DownloadJobs(Vec<server::DownloadJob>),
    Matches(server::Matches),
    Collections(Vec<server::Collection>),
    Notice(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Drawer {
    Galleries,
    Settings,
    Downloads,
    Metadata,
    Match,
    AddTo,
}

#[derive(Default)]
struct ItemForm {
    index: usize,
    title: String,
    year: String,
    overview: String,
    artist: String,
    genres: String,
    collection: String,
    matches: Option<server::Matches>,
    artwork: artwork_edit::EditArtwork,
}

#[derive(Default)]
struct Downloads {
    query: String,
    results: Option<server::DownloadSearch>,
    jobs: Vec<server::DownloadJob>,
    own_folder: bool,
    selected: HashSet<usize>,
    last_poll: Option<std::time::Instant>,
}

struct GalleryApp {
    runtime: Runtime,
    pending: Option<Receiver<Result<Reply>>>,
    activity: &'static str,
    screen: Screen,
    server: Option<Server>,
    address: String,
    selected_server: Option<Url>,
    saved_servers: Vec<String>,
    email: String,
    password: String,
    remember_me: bool,
    workspaces: Vec<Row>,
    workspace: Option<Row>,
    restore_gallery: Option<SavedGallery>,
    gallery_browser: GalleryBrowser,
    galleries: Vec<Entry>,
    gallery: Option<Entry>,
    catalog: Option<Box<Catalog>>,
    streaming: streaming::Streaming,
    display: Display,
    images: Artwork,
    view: View,
    previous: Vec<View>,
    mode: Mode,
    sort: Sort,
    zoom: Zoom,
    photo_group: Option<String>,
    photo_hits: Option<HashSet<String>>,
    photo_query_at: Option<std::time::Instant>,
    search_focus: bool,
    query: String,
    sections: Vec<Section>,
    backdrop: Option<String>,
    scroll_id: u64,
    theme: usize,
    ebook_preferences: ebook::Preferences,
    drawer: Option<Drawer>,
    appearance: bool,
    downloads: Downloads,
    item_form: ItemForm,
    trash: Option<usize>,
    notice: Option<String>,
    player: Option<Playback>,
    last_volume: f64,
    game: Option<retro::Game>,
    reader: Option<Box<ebook::Reader>>,
    book_save: Option<tokio::task::JoinHandle<()>>,
    save_tasks: Vec<tokio::task::JoinHandle<()>>,
    gallery_warning: bool,
    error: Option<String>,
}

impl GalleryApp {
    fn new(args: Args, runtime: Runtime, display: Display, ctx: &egui::Context) -> Self {
        let selected = args
            .server
            .as_deref()
            .map(Server::parse_address)
            .transpose();
        let (selected_server, error) = match selected {
            Ok(server) => (server, None),
            Err(error) => (None, Some(error.to_string())),
        };
        let screen = if selected_server.is_some() {
            Screen::Login
        } else {
            Screen::Servers
        };
        let mut app = Self {
            runtime,
            pending: None,
            activity: "",
            screen,
            server: None,
            address: args.server.unwrap_or_default(),
            selected_server,
            saved_servers: load_addresses(),
            email: args.email.unwrap_or_default(),
            password: String::new(),
            remember_me: false,
            workspaces: Vec::new(),
            workspace: None,
            restore_gallery: None,
            gallery_browser: GalleryBrowser::default(),
            galleries: Vec::new(),
            gallery: None,
            catalog: None,
            streaming: streaming::Streaming::default(),
            display,
            images: Artwork::default(),
            view: View::default(),
            previous: Vec::new(),
            mode: Mode::Home,
            sort: Sort::default(),
            zoom: Zoom::default(),
            photo_group: None,
            photo_hits: None,
            photo_query_at: None,
            search_focus: false,
            query: String::new(),
            sections: Vec::new(),
            backdrop: None,
            scroll_id: 0,
            theme: load_theme(),
            ebook_preferences: load_ebook_preferences(),
            drawer: None,
            appearance: false,
            downloads: Downloads::default(),
            item_form: ItemForm::default(),
            trash: None,
            notice: None,
            player: None,
            last_volume: 100.0,
            game: None,
            reader: None,
            book_save: None,
            save_tasks: Vec::new(),
            gallery_warning: false,
            error,
        };
        if let Some(address) = app.selected_server.clone() {
            app.load_remembered_login(ctx, &address);
        } else if app.error.is_none()
            && let Some(address) = app
                .saved_servers
                .first()
                .and_then(|address| Server::parse_address(address).ok())
            && (auth_store::exists(&address) || credentials::exists(&address))
        {
            app.selected_server = Some(address);
            app.screen = Screen::Login;
            if let Some(address) = app.selected_server.clone() {
                app.load_remembered_login(ctx, &address);
            }
        }
        app
    }

    fn request(
        &mut self,
        ctx: &egui::Context,
        activity: &'static str,
        task: impl Future<Output = Result<Reply>> + Send + 'static,
    ) {
        let (send, receive) = mpsc::channel();
        self.error = None;
        self.notice = None;
        self.activity = activity;
        self.pending = Some(receive);
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let _ = send.send(task.await);
            ctx.request_repaint();
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending else {
            return;
        };
        let reply = match pending.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("The operation ended unexpectedly."))
            }
        };
        self.pending = None;
        match reply {
            Ok(Reply::RememberedCredentials(result)) => {
                let mut credential_issue = None;
                match result {
                    Ok(Some((email, password))) => {
                        self.email = email;
                        self.password = password.unwrap_or_default();
                        self.remember_me = true;
                    }
                    Ok(None) => self.remember_me = false,
                    Err(error) => {
                        credential_issue =
                            Some(format!("Could not load remembered credentials: {error}"));
                    }
                }
                self.resume_session(ctx);
                if let Some(issue) = credential_issue {
                    self.error = Some(issue);
                }
            }
            Ok(Reply::SignedIn(server, workspaces, fresh, remember, credential_issue)) => {
                let mut warnings = Vec::new();
                let remember = remember && credential_issue.is_none();
                if let Some(url) = &self.selected_server {
                    let address = url.origin().ascii_serialization();
                    self.saved_servers.retain(|saved| saved != &address);
                    self.saved_servers.insert(0, address);
                    self.saved_servers.truncate(12);
                    save_addresses(&self.saved_servers);
                    if fresh {
                        let session_result = if remember {
                            auth_store::save(url, server.token())
                        } else {
                            auth_store::remove(url)
                        };
                        if let Err(error) = session_result {
                            warnings.push(format!("Could not update the saved session: {error}"));
                        }
                    }
                }
                if let Some(issue) = credential_issue {
                    self.remember_me = false;
                    warnings.push(issue);
                } else if fresh {
                    self.remember_me = remember;
                }
                self.error =
                    (!warnings.is_empty()).then(|| format!("Signed in. {}", warnings.join(" ")));
                self.server = Some(server);
                self.workspaces = workspaces;
                self.screen = Screen::Galleries;
                let remembered = self.selected_server.as_ref().and_then(|origin| {
                    let path = server_config_file("workspace", origin)?;
                    std::fs::read_to_string(path).ok()
                });
                let workspace = self
                    .workspaces
                    .iter()
                    .find(|workspace| Some(workspace.id.as_str()) == remembered.as_deref())
                    .or_else(|| self.workspaces.first())
                    .cloned();
                if let Some(workspace) = workspace {
                    let save_error = self.error.take();
                    let last: Option<SavedGallery> =
                        self.selected_server.as_ref().and_then(|origin| {
                            let path = server_config_file("gallery", origin)?;
                            serde_json::from_slice(&std::fs::read(path).ok()?).ok()
                        });
                    let last = last.filter(|last| last.workspace == workspace.id);
                    self.open_workspace(ctx, workspace);
                    self.restore_gallery = last;
                    self.error = save_error;
                }
            }
            Ok(Reply::CredentialsRemoved(result)) => {
                if let Err(error) = result {
                    self.error = Some(error);
                }
            }
            Ok(Reply::SessionExpired) => {
                self.error = Some("The saved session has expired. Sign in again.".into());
            }
            Ok(Reply::Galleries(galleries, warning)) => {
                self.gallery_warning = warning;
                self.galleries = galleries;
                if let Some(last) = &self.restore_gallery {
                    if let Some(entry) = self
                        .galleries
                        .iter()
                        .find(|entry| {
                            entry.workspace.id == last.workspace && entry.gallery.path == last.path
                        })
                        .cloned()
                    {
                        self.open_gallery(ctx, entry);
                    } else {
                        self.restore_gallery = None;
                    }
                }
            }
            Ok(Reply::StreamingProviders(providers, preferred, browse)) => {
                self.select_streaming_providers(ctx, providers, preferred, browse);
            }
            Ok(Reply::StreamingPage(page, append)) => self.show_streaming_page(page, append),
            Ok(Reply::StreamingDetail(detail)) => self.show_streaming_detail(detail),
            Ok(Reply::Library(entry, catalog)) => {
                let same = self.gallery.as_ref().is_some_and(|old| {
                    old.workspace.id == entry.workspace.id && old.gallery.path == entry.gallery.path
                });
                let detail =
                    if same && let (View::Item(index), Some(old)) = (&self.view, &self.catalog) {
                        catalog.item_index(&old.library.items[*index].id)
                    } else {
                        None
                    };
                self.set_workspace(entry.workspace.clone());
                self.gallery = Some(entry);
                self.catalog = Some(catalog);
                self.images = Artwork::default();
                self.mode = Mode::Home;
                self.view = detail.map_or(View::Browse, View::Item);
                self.previous.clear();
                self.photo_group = None;
                self.photo_hits = None;
                self.photo_query_at = None;
                self.query.clear();
                self.backdrop = None;
                self.refresh_sections();
                self.scroll_id += 1;
                self.drawer = None;
                self.screen = Screen::Library;
                if let Some(restored) = self.restore_gallery.take() {
                    if let Some(id) = restored.collection {
                        self.open_collection(ctx, id, true);
                    }
                } else if !same {
                    self.remember_gallery(None);
                }
            }
            Ok(Reply::Locked(entry, path)) => {
                self.drawer = None;
                self.screen = Screen::Unlock { entry, path };
            }
            Ok(Reply::Playing(queue, index, stream, position, slideshow)) => {
                match Player::open(ctx, &self.display, stream, position, self.last_volume) {
                    Ok(engine) => {
                        let photo = queue[index].kind == "photo";
                        self.player = Some(Playback {
                            engine,
                            queue,
                            index,
                            controls: Controls::default(),
                            photo,
                            slideshow,
                            opened: std::time::Instant::now(),
                            wake_lock: None,
                        });
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            Ok(Reply::PlayingGame(core, rom, title)) => {
                match retro::Game::open(ctx, &core, rom, title) {
                    Ok(game) => {
                        self.game = Some(game);
                        ctx.request_repaint();
                    }
                    Err(error) => self.error = Some(format!("{error:#}")),
                }
            }
            Ok(Reply::Reading(reader)) => {
                self.reader = Some(reader);
            }
            Ok(Reply::Progress(id, progress)) => {
                if let Some(catalog) = &mut self.catalog {
                    catalog.progress.insert(id, progress);
                    self.refresh_sections();
                }
            }
            Ok(Reply::Collected(collection)) => {
                self.remember_gallery(Some(&collection.collection.id));
                self.open_view(View::Collection(Box::new(collection)));
            }
            Ok(Reply::RestoreCollectionUnavailable) => {}
            Ok(Reply::ArtworkFit(crop)) => {
                if let Some(catalog) = &mut self.catalog {
                    catalog.crop = crop;
                }
            }
            Ok(Reply::ArtworkPicked(image)) => {
                if self.drawer == Some(Drawer::Metadata)
                    && let Some(image) = image
                {
                    self.item_form.artwork.replace(ctx, image);
                }
            }
            Ok(Reply::ArtworkPickerUnavailable(error)) => {
                if self.drawer == Some(Drawer::Metadata) {
                    self.item_form.artwork.path.get_or_insert_with(String::new);
                    self.error = Some(error);
                }
            }
            Ok(Reply::Favourite(id, on)) => {
                if let Some(catalog) = &mut self.catalog {
                    if on {
                        catalog.favourites.insert(id);
                    } else {
                        catalog.favourites.remove(&id);
                    }
                    self.refresh_sections();
                }
            }
            Ok(Reply::PhotoQuery(query, hits)) if self.query.trim() == query => {
                self.photo_hits = Some(hits);
                self.refresh_sections();
            }
            Ok(Reply::PhotoQuery(..)) => {}
            Ok(Reply::DownloadSearch(results)) => self.downloads.results = Some(results),
            Ok(Reply::SubtitleSearch(result)) => {
                if let Some(playback) = &mut self.player {
                    playback.controls.menus.finish_search(result);
                }
            }
            Ok(Reply::SubtitleDownload(result)) => {
                if let Some(playback) = &mut self.player {
                    playback
                        .controls
                        .menus
                        .finish_download(result, &playback.engine);
                }
            }
            Ok(Reply::DownloadJobs(jobs)) => self.downloads.jobs = jobs,
            Ok(Reply::Matches(matches)) => self.item_form.matches = Some(matches),
            Ok(Reply::Collections(collections)) => {
                if let Some(catalog) = &mut self.catalog {
                    catalog.collections = collections;
                    self.refresh_sections();
                }
            }
            Ok(Reply::Notice(notice)) => self.notice = Some(notice),
            Err(error) => {
                if !matches!(self.screen, Screen::Unlock { .. }) {
                    self.restore_gallery = None;
                }
                self.error = Some(error.to_string());
            }
        }
    }

    fn refresh_sections(&mut self) {
        if let Some(catalog) = &self.catalog {
            self.sections = catalog.sections(
                self.mode,
                self.sort,
                &self.query,
                self.zoom,
                self.photo_group.as_deref(),
                self.photo_hits.as_ref(),
            );
        }
    }

    fn gallery_server(&self) -> Option<Server> {
        Some(
            self.server
                .as_ref()?
                .in_workspace(&self.gallery.as_ref()?.workspace.id),
        )
    }

    fn sign_out(&mut self) {
        let error = self
            .selected_server
            .as_ref()
            .and_then(|url| auth_store::remove(url).err());
        self.switch_server();
        if let Some(error) = error {
            self.error = Some(error.to_string());
        }
    }

    fn switch_server(&mut self) {
        self.finish_playback();
        self.streaming = streaming::Streaming::default();
        self.server = None;
        self.workspaces.clear();
        self.workspace = None;
        self.restore_gallery = None;
        self.gallery_browser = GalleryBrowser::default();
        self.galleries.clear();
        self.gallery = None;
        self.catalog = None;
        self.images = Artwork::default();
        self.sections.clear();
        self.error = None;
        self.drawer = None;
        self.screen = Screen::Servers;
        self.selected_server = None;
        self.password.clear();
        self.remember_me = false;
    }

    fn load_remembered_login(&mut self, ctx: &egui::Context, address: &Url) {
        self.password.clear();
        self.remember_me = credentials::exists(address);
        let address = address.clone();
        self.request(ctx, "Loading saved account…", async move {
            let result =
                match tokio::task::spawn_blocking(move || credentials::load(&address)).await {
                    Ok(result) => result.map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
            Ok(Reply::RememberedCredentials(result))
        });
    }

    fn choose_server(&mut self, ctx: &egui::Context, address: &str) {
        match Server::parse_address(address) {
            Ok(url) => {
                self.error = None;
                self.load_remembered_login(ctx, &url);
                self.selected_server = Some(url);
                self.screen = Screen::Login;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn resume_session(&mut self, ctx: &egui::Context) {
        let Some(address) = self.selected_server.clone() else {
            return;
        };
        match auth_store::load(&address) {
            Ok(Some(token)) => self.request(ctx, "Restoring session…", async move {
                Ok(match Server::restore(address, token).await? {
                    Some((server, workspaces)) => {
                        Reply::SignedIn(server, workspaces, false, false, None)
                    }
                    None => Reply::SessionExpired,
                })
            }),
            Ok(None) => {}
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn servers_ui(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Choose a server").size(25.0).strong());
        ui.label("Open a saved Stilla server or enter its address.");
        ui.add_space(16.0);
        ui.label(RichText::new("Saved servers").strong());
        let mut selected = None;
        ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
            for address in &self.saved_servers {
                let label = RichText::new(address).size(14.0);
                let server = Button::new(label)
                    .truncate()
                    .min_size(egui::vec2(ui.available_width(), 36.0));
                if ui.add(server).on_hover_text(address).clicked() {
                    selected = Some(address.clone());
                }
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Server address").strong());
        let address = ui.add(
            TextEdit::singleline(&mut self.address)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(12, 9))
                .hint_text("https://stilla.example.org"),
        );
        let valid = !self.address.trim().is_empty();
        ui.add_space(4.0);
        if ui
            .add_enabled(valid, primary_button("Continue", ui.available_width()))
            .clicked()
            || (valid
                && address.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter)))
        {
            selected = Some(self.address.clone());
        }
        if let Some(address) = selected {
            self.choose_server(ui.ctx(), &address);
        }
    }

    fn login_ui(&mut self, ui: &mut Ui) {
        let palette = Palette::theme(self.theme);
        ui.label(RichText::new("Sign in").font(design::font(27.0, "strong")));
        ui.add_space(5.0);
        if let Some(server) = &self.selected_server {
            server_identity(ui, server, palette);
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Email").font(design::font(14.0, "strong")));
        ui.add(
            TextEdit::singleline(&mut self.email)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(12, 9)),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Password").font(design::font(14.0, "strong")));
        let password = ui.add(
            TextEdit::singleline(&mut self.password)
                .password(true)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(12, 9)),
        );
        ui.add_space(7.0);
        let remember_changed = ui
            .checkbox(
                &mut self.remember_me,
                RichText::new("Remember me").font(design::font(14.0, "strong")),
            )
            .changed();
        ui.label(
            RichText::new(
                "Save your password in the desktop password store and keep this device signed in.",
            )
            .size(12.0)
            .color(Palette::theme(self.theme).muted),
        );
        if remember_changed
            && !self.remember_me
            && let Some(address) = self.selected_server.clone()
            && credentials::exists(&address)
        {
            self.password.clear();
            self.request(ui.ctx(), "Removing saved password…", async move {
                let result = match tokio::task::spawn_blocking(move || {
                    let credentials = credentials::remove(&address);
                    let session = auth_store::remove(&address);
                    credentials.and(session)
                })
                .await
                {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(error)) => {
                        Err(format!("Could not remove remembered credentials: {error}"))
                    }
                    Err(error) => Err(format!("Could not remove remembered credentials: {error}")),
                };
                Ok(Reply::CredentialsRemoved(result))
            });
        }
        let valid = self.selected_server.is_some()
            && !self.email.trim().is_empty()
            && !self.password.is_empty();
        ui.add_space(4.0);
        if (ui
            .add_enabled(valid, primary_button("Sign in", ui.available_width()))
            .clicked()
            || (valid
                && password.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))))
            && let Some(address) = self.selected_server.clone()
        {
            let email = self.email.trim().to_owned();
            let password = std::mem::take(&mut self.password);
            let remember = self.remember_me;
            self.request(ui.ctx(), "Signing in", async move {
                let (server, workspaces) =
                    Server::login(address.clone(), &email, &password).await?;
                let credential_address = address;
                let stored = tokio::task::spawn_blocking(move || {
                    if remember {
                        credentials::save(&credential_address, &email, &password)
                    } else {
                        credentials::remove(&credential_address)
                    }
                })
                .await;
                let credential_issue = match stored {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(format!(
                        "Could not {} remembered credentials: {error}",
                        if remember { "save" } else { "clear" }
                    )),
                    Err(error) => Some(format!("Could not update remembered credentials: {error}")),
                };
                Ok(Reply::SignedIn(
                    server,
                    workspaces,
                    true,
                    remember,
                    credential_issue,
                ))
            });
        }
    }

    fn set_workspace(&mut self, workspace: Row) {
        if self
            .workspace
            .as_ref()
            .is_some_and(|current| current.id == workspace.id)
        {
            return;
        }
        if let Some(origin) = &self.selected_server
            && let Err(error) = save_workspace(origin, &workspace.id)
        {
            eprintln!("Could not save the selected workspace: {error}");
        }
        self.workspace = Some(workspace);
    }

    fn open_workspace(&mut self, ctx: &egui::Context, workspace: Row) {
        self.finish_playback();
        self.streaming = streaming::Streaming::default();
        self.restore_gallery = None;
        self.gallery_browser = GalleryBrowser::default();
        self.drawer = None;
        self.catalog = None;
        self.gallery = None;
        self.images = Artwork::default();
        self.set_workspace(workspace.clone());
        self.screen = Screen::Galleries;
        self.galleries.clear();
        self.gallery_warning = false;
        self.find_galleries(ctx, vec![workspace]);
    }

    fn return_to_galleries(&mut self, ctx: &egui::Context) {
        if let Some(workspace) = self.workspace.clone() {
            self.open_workspace(ctx, workspace);
        }
    }

    fn galleries_ui(&mut self, ui: &mut Ui) {
        ui.heading("Media galleries");
        ui.add_space(12.0);
        let width = ui.available_width().min(348.0);
        ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
            ui.set_width(width);
            self.gallery_context_ui(ui, false);
        });
        ui.add_space(12.0);
        if !matches!(self.screen, Screen::Galleries) {
            return;
        }
        if self.workspace.is_none() {
            ui.label("This account has no workspaces.");
        } else if self.pending.is_none()
            && !self.streaming_entry(ui)
            && let Some(entry) = self.list_galleries(ui, None)
        {
            self.open_gallery(ui.ctx(), entry);
        }
    }

    fn open_collection(&mut self, ctx: &egui::Context, id: String, restoring: bool) {
        if let (Some(server), Some(entry)) = (self.gallery_server(), self.gallery.as_ref()) {
            let path = entry.gallery.path.clone();
            self.request(ctx, "Opening collection…", async move {
                match server.collection(&id, &path).await {
                    Ok(collection) => Ok(Reply::Collected(collection)),
                    Err(_) if restoring => Ok(Reply::RestoreCollectionUnavailable),
                    Err(error) => Err(error),
                }
            });
        }
    }

    fn remember_gallery(&self, collection: Option<&str>) {
        let (Some(origin), Some(entry)) = (&self.selected_server, &self.gallery) else {
            return;
        };
        let Some(file) = server_config_file("gallery", origin) else {
            return;
        };
        let location = SavedGallery {
            workspace: entry.workspace.id.clone(),
            path: entry.gallery.path.clone(),
            collection: collection.map(str::to_owned),
        };
        if let Err(error) = serde_json::to_vec(&location)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| write_config(&file, &bytes))
        {
            eprintln!("Could not save the selected gallery: {error}");
        }
    }

    fn find_galleries(&mut self, ctx: &egui::Context, workspaces: Vec<Row>) {
        let Some(server) = self.server.clone() else {
            return;
        };
        self.request(ctx, "Loading galleries…", async move {
            let tasks = workspaces.into_iter().map(|workspace| {
                let server = server.clone();
                async move {
                    let results = server.galleries(&workspace.id).await;
                    results.map(|(_, galleries)| {
                        galleries
                            .into_iter()
                            .map(|gallery| Entry {
                                workspace: workspace.clone(),
                                gallery,
                            })
                            .collect::<Vec<_>>()
                    })
                }
            });
            let mut entries = Vec::new();
            let mut warning = false;
            for result in futures_util::future::join_all(tasks).await {
                match result {
                    Ok(galleries) => entries.extend(galleries),
                    Err(_) => warning = true,
                }
            }
            entries.sort_by(|a, b| {
                a.gallery
                    .title
                    .to_lowercase()
                    .cmp(&b.gallery.title.to_lowercase())
                    .then_with(|| a.workspace.name.cmp(&b.workspace.name))
                    .then_with(|| a.gallery.path.cmp(&b.gallery.path))
            });
            Ok(Reply::Galleries(entries, warning))
        });
    }

    fn list_galleries(&self, ui: &mut Ui, workspace: Option<&str>) -> Option<Entry> {
        let palette = Palette::theme(self.theme);
        if self.gallery_warning {
            design::label(
                ui,
                "Some workspaces could not be loaded.",
                14.0,
                palette.muted,
            );
        }
        if self.pending.is_some() {
            design::label(ui, "Loading galleries…", 15.0, palette.muted);
        }
        let entries: Vec<_> = self
            .galleries
            .iter()
            .filter(|entry| workspace.is_none_or(|id| entry.workspace.id == id))
            .collect();
        if self.pending.is_none() && entries.is_empty() {
            design::label(ui, "No galleries found.", 15.0, palette.muted);
        }
        let mut selected = None;
        ScrollArea::vertical().show_rows(ui, 53.0, entries.len(), |ui, range| {
            for (i, &entry) in entries[range.clone()].iter().enumerate() {
                let current = self.gallery.as_ref().is_some_and(|active| {
                    active.workspace.id == entry.workspace.id
                        && active.gallery.path == entry.gallery.path
                });
                let subtitle = format!(
                    "{} · {}{}",
                    entry.workspace.name,
                    entry.gallery.path,
                    if entry.gallery.locked {
                        " · Locked"
                    } else {
                        ""
                    }
                );
                let clicked = ui
                    .push_id(range.start + i, |ui| {
                        panels::gallery_sidebar_row(
                            ui,
                            catalog::kind(&entry.gallery.kind).1,
                            &entry.gallery.title,
                            &subtitle,
                            current,
                            if current {
                                Some("check")
                            } else {
                                entry.gallery.locked.then_some("lock")
                            },
                            palette,
                        )
                        .clicked()
                    })
                    .inner;
                if clicked {
                    selected = Some(entry.clone());
                }
            }
        });
        selected
    }

    fn open_gallery(&mut self, ctx: &egui::Context, entry: Entry) {
        self.finish_playback();
        let Some(server) = self
            .server
            .as_ref()
            .map(|s| s.in_workspace(&entry.workspace.id))
        else {
            return;
        };
        self.drawer = None;
        self.request(ctx, "Loading gallery…", load_gallery(server, entry));
    }

    fn unlock_ui(&mut self, ui: &mut Ui, entry: Entry, path: String) {
        ui.heading("Folder password");
        ui.label(&path);
        let password = ui.add(
            TextEdit::singleline(&mut self.password)
                .password(true)
                .hint_text("Password")
                .desired_width(f32::INFINITY),
        );
        let valid = !self.password.is_empty();
        if (ui
            .add_enabled(valid, primary_button("Unlock", ui.available_width()))
            .clicked()
            || (valid
                && password.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))))
            && let Some(server) = self
                .server
                .as_ref()
                .map(|s| s.in_workspace(&entry.workspace.id))
        {
            let password = std::mem::take(&mut self.password);
            self.request(ui.ctx(), "Unlocking gallery…", async move {
                server.unlock(path, password).await?;
                load_gallery(server, entry).await
            });
        }
    }

    fn open_view(&mut self, view: View) {
        self.previous.push(std::mem::replace(&mut self.view, view));
        self.scroll_id += 1;
    }

    fn open_player(
        &mut self,
        ctx: &egui::Context,
        mut queue: Vec<Item>,
        mut index: usize,
        from_start: bool,
        slideshow: bool,
    ) {
        self.finish_playback();
        let (Some(server), Some(entry), Some(item)) = (
            self.gallery_server(),
            self.gallery.clone(),
            queue.get(index),
        ) else {
            return;
        };
        if (item.library.as_deref().unwrap_or(&entry.gallery.path) == entry.gallery.path)
            && let Some((episodes, start)) = self
                .catalog
                .as_ref()
                .and_then(|catalog| catalog.episode_queue(item))
        {
            queue = episodes;
            index = start;
        }
        let item = &queue[index];
        if item.kind == "game" {
            let Some(file) = item.file.clone() else {
                return;
            };
            let core = match retro::find_core(&file) {
                Ok(core) => core,
                Err(error) => {
                    self.error = Some(error.to_string());
                    return;
                }
            };
            let title = item.title.clone();
            self.request(ctx, "Downloading game…", async move {
                match server.game_rom(&file).await {
                    Ok(rom) => Ok(Reply::PlayingGame(core, rom, title)),
                    Err(error) => match error.downcast::<FolderLocked>() {
                        Ok(error) => Ok(Reply::Locked(entry, error.0)),
                        Err(error) => Err(error),
                    },
                }
            });
            return;
        }
        let library = item.library.as_deref().unwrap_or(&entry.gallery.path);
        let progress = match &self.view {
            View::Collection(collection) => {
                collection.progress.get(&format!("{library}#{}", item.id))
            }
            _ => self
                .catalog
                .as_ref()
                .and_then(|catalog| catalog.progress.get(&item.id)),
        };
        if item.kind == "ebook" {
            let library = library.to_owned();
            let item = item.clone();
            let ebook_preferences = self.ebook_preferences;
            let (position, duration) = progress
                .filter(|_| !from_start)
                .map_or((0.0, 0.0), |progress| {
                    (progress.position, progress.duration.unwrap_or_default())
                });
            self.request(ctx, "Opening book…", async move {
                match ebook::Reader::open(
                    server,
                    library,
                    item,
                    position,
                    duration,
                    ebook_preferences,
                )
                .await
                {
                    Ok(reader) => Ok(Reply::Reading(Box::new(reader))),
                    Err(error) => match error.downcast::<FolderLocked>() {
                        Ok(error) => Ok(Reply::Locked(entry, error.0)),
                        Err(error) => Err(error),
                    },
                }
            });
            return;
        }
        let position = if from_start {
            0.0
        } else {
            progress.filter(|p| !p.watched).map_or(0.0, |p| p.position)
        };
        self.request(ctx, "Opening media…", async move {
            match server.stream(&queue[index]).await {
                Ok(stream) => Ok(Reply::Playing(queue, index, stream, position, slideshow)),
                Err(error) => match error.downcast::<FolderLocked>() {
                    Ok(error) => Ok(Reply::Locked(entry, error.0)),
                    Err(error) => Err(error),
                },
            }
        });
    }

    fn close_book(&mut self) {
        let Some(reader) = self.reader.take() else {
            return;
        };
        let Some((position, duration)) = reader.progress() else {
            return;
        };
        let (server, library, id) = (
            reader.server.clone(),
            reader.library.clone(),
            reader.item.id.clone(),
        );
        if let Some(catalog) = &mut self.catalog {
            catalog.progress.insert(
                id.clone(),
                Progress {
                    position,
                    duration: Some(duration),
                    watched: false,
                    updated: chrono::Utc::now().timestamp_millis() as f64,
                },
            );
            self.refresh_sections();
        }
        let previous = self.book_save.take();
        self.book_save = Some(self.runtime.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            if let Err(error) = server
                .progress(&library, &id, position, Some(duration), Some(false))
                .await
            {
                eprintln!("Could not save reading progress: {error}");
            }
        }));
    }

    fn finish_playback(&mut self) -> Option<Playback> {
        let playback = self.player.take()?;
        self.last_volume = playback.engine.volume.clamp(0.0, 100.0);
        let item = &playback.queue[playback.index];
        let position = playback.engine.position;
        let duration = playback.engine.duration;
        if !playback.photo
            && !matches!(self.screen, Screen::Streaming)
            && let Some(server) = self.gallery_server()
            && let Some(entry) = &self.gallery
            && duration.is_some_and(|length| length > 0.0)
            && position.is_finite()
        {
            let path = item
                .library
                .clone()
                .unwrap_or_else(|| entry.gallery.path.clone());
            let id = item.id.clone();
            let finished = duration.is_some_and(|length| {
                position / length > 0.95 || (length > 120.0 && position >= length - 30.0)
            });
            let progress = Progress {
                position: if finished { 0.0 } else { position },
                duration,
                watched: finished,
                updated: chrono::Utc::now().timestamp_millis() as f64,
            };
            if let View::Collection(collection) = &mut self.view {
                collection
                    .progress
                    .insert(format!("{path}#{id}"), progress.clone());
            }
            if entry.gallery.path == path
                && let Some(catalog) = &mut self.catalog
            {
                catalog.progress.insert(id.clone(), progress);
                self.refresh_sections();
            }
            self.save_tasks.retain(|task| !task.is_finished());
            self.save_tasks.push(self.runtime.spawn(async move {
                if let Err(error) = server.progress(&path, &id, position, duration, None).await {
                    eprintln!("Could not save playback progress: {error}");
                }
            }));
        }
        Some(playback)
    }

    fn select_mode(&mut self, mode: Mode, ctx: &egui::Context) {
        self.mode = mode;
        self.view = View::Browse;
        self.previous.clear();
        self.photo_group = None;
        self.photo_query_at = None;
        self.photo_hits = None;
        self.query.clear();
        self.refresh_sections();
        self.scroll_id += 1;
        ctx.request_repaint();
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: Action) {
        if self.pending.is_some() && !matches!(action, Action::PhotoQuery | Action::Refresh) {
            return;
        }
        match action {
            Action::Mode(mode) => self.select_mode(mode, ctx),
            Action::Search => {
                let mode = if self
                    .catalog
                    .as_ref()
                    .is_some_and(|c| matches!(c.library.kind.as_str(), "photos" | "ebooks"))
                {
                    Mode::Home
                } else {
                    Mode::Title
                };
                self.select_mode(mode, ctx);
                self.search_focus = true;
            }
            Action::BrowseGalleries => {
                self.drawer = Some(Drawer::Galleries);
                self.gallery_browser = GalleryBrowser::default();
                self.find_galleries(ctx, self.workspaces.clone());
            }
            Action::Settings => {
                self.appearance = false;
                self.drawer = Some(Drawer::Settings);
            }
            Action::Downloads => {
                self.drawer = Some(Drawer::Downloads);
                self.downloads = Downloads {
                    own_folder: self
                        .catalog
                        .as_ref()
                        .is_some_and(|c| c.library.kind == "movies"),
                    ..Default::default()
                };
            }
            Action::Rescan => {
                if let (Some(server), Some(entry)) = (self.gallery_server(), self.gallery.clone()) {
                    self.request(ctx, "Scanning…", async move {
                        server.rescan(&entry.gallery.path).await?;
                        server.wait_for_scan(&entry.gallery.path).await?;
                        load_gallery(server, entry).await
                    });
                }
            }
            Action::Fullscreen => toggle_fullscreen(ctx),
            Action::Open(index) => self.open_view(View::Item(index)),
            Action::Collection(id) => self.open_collection(ctx, id, false),
            Action::ExpandPhotos(group) => {
                self.photo_group = Some(group);
                self.refresh_sections();
                self.scroll_id += 1;
            }
            Action::Play(queue, index, from_start) => {
                let slideshow =
                    queue.get(index).is_some_and(|item| item.kind == "photo") && from_start;
                self.open_player(ctx, queue, index, from_start, slideshow);
            }
            Action::Back => {
                if matches!(self.view, View::Collection(_)) {
                    self.remember_gallery(None);
                }
                if let Some(view) = self.previous.pop() {
                    self.view = view;
                } else {
                    self.photo_group = None;
                    self.view = View::Browse;
                    self.refresh_sections();
                }
                self.scroll_id += 1;
            }
            Action::Watched(index) => {
                if let (Some(server), Some(entry), Some(catalog)) =
                    (self.gallery_server(), &self.gallery, &self.catalog)
                {
                    let item = catalog.library.items[index].clone();
                    let path = entry.gallery.path.clone();
                    let watched = !catalog.progress.get(&item.id).is_some_and(|p| p.watched);
                    self.request(ctx, "Saving…", async move {
                        let progress = server
                            .progress(&path, &item.id, 0.0, item.duration, Some(watched))
                            .await?;
                        Ok(Reply::Progress(item.id, progress))
                    });
                }
            }
            Action::Edit(index) => self.open_item_form(index, Drawer::Metadata),
            Action::FixMatch(index) => {
                self.open_item_form(index, Drawer::Match);
                self.search_matches(ctx);
            }
            Action::AddTo(index) => self.open_item_form(index, Drawer::AddTo),
            Action::Trash(index) => self.trash = Some(index),
            Action::Download(index) => {
                if let (Some(server), Some(catalog)) = (self.gallery_server(), &self.catalog) {
                    let item = catalog.library.items[index].clone();
                    self.request(ctx, "Downloading…", async move {
                        Ok(Reply::Notice(format!(
                            "Saved to {}",
                            server.download_file(&item).await?
                        )))
                    });
                }
            }
            Action::PhotoQuery => {
                self.photo_hits = None;
                self.photo_query_at = (!self.query.trim().is_empty())
                    .then(|| std::time::Instant::now() + std::time::Duration::from_millis(220));
                self.refresh_sections();
            }
            Action::Refresh => self.refresh_sections(),
        }
        ctx.request_repaint();
    }

    fn library_ui(&mut self, ui: &mut Ui) {
        let Some(server) = self.gallery_server() else {
            return;
        };
        let Some(catalog) = &self.catalog else { return };
        let playing_music = self.player.as_ref().is_some_and(Playback::music);
        let browser = Browser {
            catalog,
            server: &server,
            runtime: &self.runtime,
            images: &mut self.images,
            palette: Palette::theme(self.theme),
            view: &self.view,
            mode: self.mode,
            sections: &self.sections,
            zoom: &mut self.zoom,
            sort: &mut self.sort,
            query: &mut self.query,
            search_focus: &mut self.search_focus,
            backdrop: &mut self.backdrop,
            photo_group: self.photo_group.as_deref(),
            scroll_id: self.scroll_id,
            playing_music,
            activity: if self.pending.is_some() {
                self.activity
            } else {
                self.notice.as_deref().unwrap_or("")
            },
            error: self.error.as_deref(),
        };
        // The drawers consume input above the gallery, as the web scrim does.
        let action = if self.drawer.is_some() {
            ui.scope(|ui| {
                ui.disable();
                browser.show(ui)
            })
            .inner
        } else {
            browser.show(ui)
        };
        if let Some(action) = action {
            self.handle_action(ui.ctx(), action);
        }
        if playing_music && self.player.is_some() {
            if self.drawer.is_some() {
                ui.scope(|ui| {
                    ui.disable();
                    self.player_ui(ui);
                });
            } else {
                self.player_ui(ui);
            }
        }
        if self.drawer.is_some() {
            self.show_drawer(ui);
        } else if self.trash.is_some() {
            self.trash_modal(ui);
        } else if (!matches!(self.view, View::Browse) || self.photo_group.is_some())
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.handle_action(ui.ctx(), Action::Back);
        }
        if let Some(at) = self.photo_query_at {
            if let Some(delay) = at.checked_duration_since(std::time::Instant::now()) {
                ui.ctx().request_repaint_after(delay);
            } else if self.pending.is_none() {
                self.photo_query_at = None;
                if let Some(entry) = &self.gallery {
                    let path = entry.gallery.path.clone();
                    let query = self.query.trim().to_owned();
                    self.request(ui.ctx(), "Searching…", async move {
                        let hits = server
                            .photo_search(&path, &query)
                            .await?
                            .into_iter()
                            .collect();
                        Ok(Reply::PhotoQuery(query, hits))
                    });
                }
            }
        }
    }
}

impl GalleryApp {
    fn player_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let server = self.gallery_server();
        let player = self.player.as_mut().expect("active player");
        let result = player.engine.poll();
        if let Err(error) = result {
            self.player = None;
            self.error = Some(error.to_string());
            ctx.request_repaint();
            return;
        }
        player.update_wake_lock(&self.runtime);
        let item = &player.queue[player.index];
        let favourite = self
            .catalog
            .as_ref()
            .is_some_and(|catalog| catalog.favourites.contains(&item.id));
        let palette = Palette::theme(self.theme);
        let season = self
            .catalog
            .as_ref()
            .and_then(|catalog| item.parent.as_deref().and_then(|id| catalog.item(id)))
            .filter(|parent| parent.kind == "season");
        let series = self.catalog.as_ref().and_then(|catalog| {
            season
                .and_then(|season| season.parent.as_deref())
                .and_then(|id| catalog.item(id))
        });
        let mut action = if player.music() {
            let album = self
                .catalog
                .as_ref()
                .and_then(|catalog| item.parent.as_deref().and_then(|id| catalog.item(id)));
            let source = item
                .poster
                .as_deref()
                .or_else(|| album.and_then(|album| album.poster.as_deref()));
            let artwork = source.zip(server.as_ref()).and_then(|(source, server)| {
                self.images
                    .get(&ctx, &self.runtime, server, source, 160, false)
            });
            player.controls.music(
                ui,
                &player.engine,
                &player.queue,
                player.index,
                album.map(|album| album.title.as_str()),
                artwork,
                palette,
            )
        } else {
            player.controls.show(
                ui,
                &player.engine,
                &player.queue,
                player.index,
                player.slideshow,
                favourite,
                series.map_or(item.title.as_str(), |series| &series.title),
                palette,
            )
        };
        if action.is_none() && player.engine.ended {
            action = if player.index + 1 == player.queue.len() {
                Some(PlayerAction::Close)
            } else {
                Some(PlayerAction::Step(1))
            };
        }
        if player.slideshow && !player.engine.loading && action.is_none() {
            let interval = std::time::Duration::from_secs(5);
            if let Some(delay) = interval.checked_sub(player.opened.elapsed()) {
                ctx.request_repaint_after(delay);
            } else {
                action = Some(PlayerAction::Step(1));
            }
        }
        let Some(action) = action else { return };
        match action {
            PlayerAction::Close => {
                self.finish_playback();
            }
            PlayerAction::Step(step) => {
                let next = if player.photo {
                    (player.index as isize + step).rem_euclid(player.queue.len() as isize) as usize
                } else {
                    player
                        .index
                        .saturating_add_signed(step)
                        .min(player.queue.len() - 1)
                };
                if next != player.index || player.slideshow {
                    let playback = self.finish_playback().unwrap();
                    self.open_player(&ctx, playback.queue, next, false, playback.slideshow);
                }
            }
            PlayerAction::Open(next) => {
                if next != player.index {
                    let playback = self.finish_playback().unwrap();
                    self.open_player(&ctx, playback.queue, next, false, false);
                }
            }
            PlayerAction::Slideshow => {
                player.slideshow = !player.slideshow;
                player.opened = std::time::Instant::now();
                player.update_wake_lock(&self.runtime);
            }
            PlayerAction::SearchSubtitles { title, languages } => {
                if let (Some(server), Some(path)) = (server, item.file.clone()) {
                    let source = series.unwrap_or(item);
                    let query = server::SubtitleQuery {
                        path,
                        kind: item.kind.clone(),
                        title,
                        year: source.year,
                        season: season.and_then(|season| season.number).or(item.disc),
                        episode: (item.kind == "episode").then_some(item.number).flatten(),
                        imdb: source.ids.get("imdb").cloned(),
                        languages,
                    };
                    self.request(&ctx, "Searching for subtitles…", async move {
                        Ok(Reply::SubtitleSearch(
                            server
                                .search_subtitles(query)
                                .await
                                .map_err(|e| e.to_string()),
                        ))
                    });
                } else {
                    player
                        .controls
                        .menus
                        .finish_search(Err("The media file is unavailable.".into()));
                }
            }
            PlayerAction::DownloadSubtitle(candidate) => {
                if let (Some(server), Some(path)) = (server, item.file.clone()) {
                    self.request(&ctx, "Downloading subtitles…", async move {
                        Ok(Reply::SubtitleDownload(
                            server
                                .fetch_subtitle(&path, &candidate)
                                .await
                                .map_err(|e| e.to_string()),
                        ))
                    });
                } else {
                    player.controls.menus.finish_download(
                        Err("The media file is unavailable.".into()),
                        &player.engine,
                    );
                }
            }
            PlayerAction::Download => {
                if self.pending.is_none()
                    && let Some(server) = server
                {
                    let item = item.clone();
                    self.request(&ctx, "Downloading…", async move {
                        Ok(Reply::Notice(format!(
                            "Saved to {}",
                            server.download_file(&item).await?
                        )))
                    });
                }
            }
            PlayerAction::Favourite => {
                let (id, library) = (item.id.clone(), item.library.clone());
                if self.pending.is_none()
                    && let (Some(server), Some(entry)) = (self.gallery_server(), &self.gallery)
                {
                    let path = library.unwrap_or_else(|| entry.gallery.path.clone());
                    self.request(&ctx, "Saving…", async move {
                        server.set_favourite(&path, &id, !favourite).await?;
                        Ok(Reply::Favourite(id, !favourite))
                    });
                }
            }
        }
        ctx.request_repaint();
    }
}

fn toggle_fullscreen(ctx: &egui::Context) {
    let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
}

fn primary_button(label: &str, width: f32) -> Button<'_> {
    Button::new((
        egui::Atom::grow(),
        RichText::new(label)
            .font(design::font(15.0, "strong"))
            .color(Color32::from_rgb(14, 25, 38)),
        egui::Atom::grow(),
    ))
    .gap(0.0)
    .fill(Color32::from_rgb(127, 198, 255))
    .corner_radius(9)
    .min_size(egui::vec2(width, 42.0))
}

fn server_identity(ui: &mut Ui, server: &Url, palette: Palette) {
    use egui::{Rect, Stroke, pos2, vec2};

    let origin = server.origin().ascii_serialization();
    let authority = origin
        .split_once("://")
        .map_or(origin.as_str(), |(_, host)| host);
    let transport = server.scheme().to_ascii_uppercase();
    egui::Frame::new()
        .fill(design::mix(palette.card, palette.fg, 0.035))
        .stroke(Stroke::new(1.0, design::white(27)))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 11.0;
                let (_, rect) = ui.allocate_space(vec2(38.0, 38.0));
                let painter = ui.painter();
                painter.rect_filled(rect, 9.0, design::mix(palette.card, palette.accent, 0.16));
                let center = rect.center();
                for offset in [-4.5, 4.5] {
                    let rack = Rect::from_center_size(center + vec2(0.0, offset), vec2(18.0, 7.0));
                    painter.rect_stroke(
                        rack,
                        1.5,
                        Stroke::new(1.3, palette.accent),
                        egui::StrokeKind::Inside,
                    );
                    painter.circle_filled(
                        pos2(rack.left() + 4.0, rack.center().y),
                        0.9,
                        palette.accent,
                    );
                }
                let protocol_width = 42.0;
                ui.allocate_ui_with_layout(
                    vec2(
                        (ui.available_width() - protocol_width - 11.0).max(60.0),
                        38.0,
                    ),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        design::label(ui, "Server", 11.0, palette.muted);
                        ui.add(
                            egui::Label::new(
                                RichText::new(authority).font(design::font(15.0, "strong")),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(protocol_width, 38.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        design::label(ui, &transport, 11.0, palette.muted);
                    },
                );
            });
        })
        .response
        .on_hover_text(origin);
}

fn auth_header_button(label: &str) -> Button<'_> {
    Button::new(RichText::new(label).size(14.0))
        .corner_radius(8)
        .min_size(egui::vec2(64.0, 36.0))
}

fn connection_card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().show(ui, |ui| {
        let width = (ui.available_width() - 24.0).clamp(268.0, 480.0);
        let inset = 30;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.11).clamp(12.0, 56.0));
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(27, 38, 53))
                        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(57, 76, 99)))
                        .corner_radius(14)
                        .inner_margin(inset)
                        .show(ui, |ui| {
                            ui.set_width(width - (2 * inset + 2) as f32);
                            ui.spacing_mut().item_spacing.y = 10.0;
                            content(ui);
                        });
                },
            );
            ui.add_space(12.0);
        });
    });
}

async fn load_gallery(server: Server, entry: Entry) -> Result<Reply> {
    match Catalog::load(&server, &entry.gallery.path).await {
        Ok(catalog) => Ok(Reply::Library(entry, Box::new(catalog))),
        Err(error) => match error.downcast::<FolderLocked>() {
            Ok(error) => Ok(Reply::Locked(entry, error.0)),
            Err(error) => Err(error),
        },
    }
}

impl eframe::App for GalleryApp {
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.receive(&ctx);
        if self.game.is_none() {
            self.images.update(&ctx);
        }
        let palette = Palette::theme(self.theme);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.bg))
            .show(root, |ui| {
                if let Some(reader) = self.reader.as_mut() {
                    let previous_preferences = self.ebook_preferences;
                    let close =
                        reader.show(ui, &self.runtime, palette, &mut self.ebook_preferences);
                    if self.ebook_preferences != previous_preferences {
                        save_ebook_preferences(self.ebook_preferences);
                    }
                    if close {
                        self.close_book();
                        ctx.request_repaint();
                    }
                    return;
                }
                if let Some(game) = self.game.as_mut() {
                    if game.show(ui) {
                        let game = self.game.take().unwrap();
                        if let Err(error) = game.save() {
                            self.error = Some(format!("Could not save the game. {error:#}"));
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                            game.was_fullscreen,
                        ));
                        ctx.request_repaint();
                    }
                    return;
                }
                if self
                    .player
                    .as_ref()
                    .is_some_and(|playback| !playback.music())
                {
                    self.player_ui(ui);
                    return;
                }
                if matches!(self.screen, Screen::Library) {
                    self.library_ui(ui);
                    return;
                }
                palette.background(ui.painter(), ui.max_rect());
                egui::Frame::new().inner_margin(16).show(ui, |ui| {
                    let compact = ui.available_width() < 440.0;
                    ui.horizontal(|ui| {
                        design::label(
                            ui,
                            "Stilla Gallery",
                            if compact { 20.0 } else { 26.0 },
                            palette.fg,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = if compact { 5.0 } else { 9.0 };
                            ui.spacing_mut().button_padding =
                                egui::vec2(if compact { 9.0 } else { 15.0 }, 8.0);
                            if self.server.is_some()
                                && ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        auth_header_button("Sign out"),
                                    )
                                    .clicked()
                            {
                                self.sign_out();
                            }
                            if self.server.is_some()
                                && matches!(self.screen, Screen::Unlock { .. })
                                && ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        auth_header_button("Switch server"),
                                    )
                                    .clicked()
                            {
                                self.switch_server();
                            }
                            if matches!(self.screen, Screen::Login)
                                && ui.add(auth_header_button("Change server")).clicked()
                            {
                                self.pending = None;
                                self.switch_server();
                            }
                            if matches!(self.screen, Screen::Unlock { .. })
                                && ui
                                    .add_enabled(self.pending.is_none(), auth_header_button("Back"))
                                    .clicked()
                            {
                                self.password.clear();
                                self.error = None;
                                self.restore_gallery = None;
                                if self.catalog.is_some() {
                                    self.screen = Screen::Library;
                                } else {
                                    self.return_to_galleries(ui.ctx());
                                }
                            }
                        });
                    });
                    ui.separator();
                    ui.add_space(8.0);
                    if let Some(error) = &self.error {
                        ui.colored_label(Color32::from_rgb(255, 166, 148), error);
                    }
                    if self.pending.is_some() {
                        ui.label(self.activity);
                    }
                    ui.add_enabled_ui(self.pending.is_none(), |ui| match self.screen.clone() {
                        Screen::Servers => connection_card(ui, |ui| self.servers_ui(ui)),
                        Screen::Login => connection_card(ui, |ui| self.login_ui(ui)),
                        Screen::Galleries => self.galleries_ui(ui),
                        Screen::Streaming => self.streaming_ui(ui),
                        Screen::Unlock { entry, path } => {
                            connection_card(ui, |ui| self.unlock_ui(ui, entry, path))
                        }
                        Screen::Library => {}
                    });
                });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.close_book();
        self.save_tasks.extend(self.book_save.take());
        if let Some(game) = self.game.take()
            && let Err(error) = game.save()
        {
            eprintln!("Could not save the game. {error:#}");
        }
        self.finish_playback();
        let tasks = std::mem::take(&mut self.save_tasks);
        self.runtime.block_on(async {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(3),
                futures_util::future::join_all(tasks),
            )
            .await;
        });
    }
}

fn config_dir() -> Option<PathBuf> {
    let directory = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(directory.join("stilla-gallery"))
}

fn server_config_file(section: &str, origin: &Url) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let key = Sha256::digest(origin.origin().ascii_serialization().as_bytes());
    Some(config_dir()?.join(section).join(format!("{key:x}")))
}

fn save_workspace(origin: &Url, id: &str) -> Result<()> {
    if let Some(path) = server_config_file("workspace", origin) {
        write_config(&path, id.as_bytes())?;
    }
    Ok(())
}

fn write_config(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().expect("config file has a directory");
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.persist(path)?;
    Ok(())
}

fn address_file() -> Option<PathBuf> {
    Some(config_dir()?.join("servers.json"))
}

fn load_theme() -> usize {
    address_file()
        .and_then(|path| std::fs::read_to_string(path.with_file_name("theme")).ok())
        .and_then(|theme| design::THEMES.iter().position(|name| *name == theme.trim()))
        .unwrap_or_default()
}

fn save_theme(theme: usize) {
    if let Some(path) = address_file().map(|path| path.with_file_name("theme"))
        && let Some(parent) = path.parent()
    {
        let _ = std::fs::create_dir_all(parent)
            .and_then(|()| std::fs::write(path, design::THEMES[theme]));
    }
}

fn load_ebook_preferences() -> ebook::Preferences {
    address_file()
        .and_then(|path| std::fs::read(path.with_file_name("ebook-reading.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_ebook_preferences(preferences: ebook::Preferences) {
    let Ok(bytes) = serde_json::to_vec_pretty(&preferences) else {
        return;
    };
    if let Some(path) = address_file().map(|path| path.with_file_name("ebook-reading.json")) {
        let _ = write_config(&path, &bytes);
    }
}

fn load_addresses() -> Vec<String> {
    let mut addresses = address_file()
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
        .unwrap_or_default();
    addresses.retain(|address| Server::parse_address(address).is_ok());
    addresses.truncate(12);
    if !addresses
        .iter()
        .any(|address| address == "http://localhost:8640")
    {
        addresses.push("http://localhost:8640".into());
    }
    addresses
}

fn save_addresses(addresses: &[String]) {
    let persist = || -> Result<()> {
        let Some(path) = address_file() else {
            return Ok(());
        };
        let Some(directory) = path.parent() else {
            return Ok(());
        };
        std::fs::create_dir_all(directory)?;
        let mut temp = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(&mut temp, addresses)?;
        temp.persist(path)?;
        Ok(())
    };
    if let Err(error) = persist() {
        eprintln!("Could not save Stilla server addresses: {error}");
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_fullscreen(args.fullscreen)
            .with_min_inner_size([420.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Stilla Gallery",
        options,
        Box::new(move |context| {
            let gl = context
                .get_proc_address
                .clone()
                .ok_or("OpenGL is required for embedded playback")?;
            let raw = context
                .display_handle()
                .ok()
                .map(|display| display.as_raw());
            let app = GalleryApp::new(args, runtime, Display::new(gl, raw), &context.egui_ctx);
            design::install_fonts(&context.egui_ctx);
            Palette::theme(app.theme).apply(&context.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}
