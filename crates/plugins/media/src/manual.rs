// Portable metadata and raster artwork overrides. File sidecars include the
// original extension so two files with the same stem can be edited separately.
use std::{
    collections::{BTreeMap, HashMap},
    io::Cursor,
    path::{Path, PathBuf},
};

use ntex::web::{self, HttpRequest, HttpResponse};
use serde_json::{Map, Value};
use stilla_plugin_api::{
    AppState, Caller, Error, State, VfsPath, Workspace,
    access::{self, Access},
    error_response, query_param, request_workspace, write_file_as,
};

use crate::{
    names,
    scan::{Item, Kind, Library},
};

pub const METADATA: &str = ".metadata.json";
pub const ICON: &str = ".icon.webp";
const IMAGE_EXTS: &[&str] = &["webp", "png", "jpg", "jpeg", "gif"];
const MAX_METADATA: usize = 64 << 10;
const MAX_IMAGE: usize = 20 << 20;
static ALBUM_EDITS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
type Fields = Map<String, Value>;

fn editable(item: &Item) -> bool {
    matches!(
        item.kind.as_str(),
        "movie" | "video" | "episode" | "photo" | "track" | "album" | "show" | "game" | "ebook"
    )
}

fn album_prefix(path: &str, id: &str) -> Option<String> {
    let (dir, _) = path.rsplit_once('/')?;
    let disc_folder = dir.rsplit('/').next()?.to_ascii_lowercase();
    let disc_number = disc_folder
        .trim_start_matches("disc")
        .trim_start_matches("cd")
        .trim();
    let dir = if disc_number != disc_folder && disc_number.parse::<u32>().is_ok() {
        dir.rsplit_once('/')
            .map(|(parent, _)| parent)
            .unwrap_or(dir)
    } else {
        dir
    };
    Some(format!("{dir}/.album-{id}"))
}

fn grouped_prefixes(lib: &Library) -> HashMap<&str, String> {
    let seasons: HashMap<_, _> = lib
        .items
        .iter()
        .filter(|item| item.kind == "season")
        .filter_map(|item| Some((item.id.as_str(), item.parent.as_deref()?)))
        .collect();
    let mut first = HashMap::<&str, (&str, &str)>::new();
    for item in &lib.items {
        let (Some(parent), Some(file)) = (item.parent.as_deref(), item.file.as_deref()) else {
            continue;
        };
        let (group, kind) = match item.kind.as_str() {
            "track" => (parent, "album"),
            "episode" => {
                let Some(show) = seasons.get(parent) else {
                    continue;
                };
                (*show, "show")
            }
            _ => continue,
        };
        let anchor = first.entry(group).or_insert((kind, file));
        if file < anchor.1 {
            anchor.1 = file;
        }
    }
    first
        .into_iter()
        .filter_map(|(id, (kind, file))| {
            let prefix = if kind == "album" {
                album_prefix(file, id)?
            } else {
                let library = lib.path.trim_end_matches('/');
                let rel = file.strip_prefix(library)?.strip_prefix('/')?;
                match rel.split_once('/') {
                    Some((folder, _)) => format!("{library}/{folder}/.show-{id}"),
                    None => format!("{library}/.show-{id}"),
                }
            };
            Some((id, prefix))
        })
        .collect()
}

fn prefix(lib: &Library, item: &Item) -> Option<String> {
    if !editable(item) {
        return None;
    }
    item.file
        .clone()
        .or_else(|| grouped_prefixes(lib).remove(item.id.as_str()))
}

fn bad(message: &str) -> Error {
    Error::BadRequest(message.into())
}

fn valid_date(date: &str) -> bool {
    let date = date.as_bytes();
    date.len() == 10
        && date.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn edited(item: &Item, fields: &Fields) -> stilla_plugin_api::Result<Item> {
    const FIELDS: &[&str] = &[
        "title",
        "year",
        "overview",
        "genres",
        "people",
        "artist",
        "rating",
        "date",
        "number",
        "disc",
        "ids",
        "link",
        "photo",
        "track_order",
    ];
    const PHOTO_FIELDS: &[&str] = &[
        "description",
        "tags",
        "taken",
        "gps",
        "camera",
        "lens",
        "exposure",
        "aperture",
        "iso",
        "focal",
        "software",
        "artist",
        "copyright",
        "program",
        "metering",
        "white_balance",
        "flash",
    ];
    let mut value = serde_json::to_value(item).map_err(|e| bad(&e.to_string()))?;
    for (key, field) in fields {
        if !FIELDS.contains(&key.as_str()) {
            return Err(bad("unknown editable metadata field"));
        }
        if key == "track_order" && item.kind != "album" {
            return Err(bad("only albums have a custom track order"));
        }
        if key == "photo" {
            if item.kind != "photo" {
                return Err(bad("only photos have editable EXIF metadata"));
            }
            let updates = field
                .as_object()
                .ok_or_else(|| bad("photo metadata must be an object"))?;
            let mut photo = value["photo"].as_object().cloned().unwrap_or_default();
            for (k, v) in updates {
                if !PHOTO_FIELDS.contains(&k.as_str()) {
                    return Err(bad("unknown editable photo field"));
                }
                photo.insert(k.clone(), v.clone());
            }
            value[key] = Value::Object(photo);
        } else {
            value[key] = field.clone();
        }
    }
    let mut out: Item = serde_json::from_value(value).map_err(|e| bad(&e.to_string()))?;
    out.title = out.title.trim().to_string();
    if out.title.is_empty() {
        return Err(bad("enter a title"));
    }
    if out.date.as_deref().is_some_and(|date| !valid_date(date)) && fields.contains_key("date") {
        return Err(bad("use YYYY-MM-DD for the date"));
    }
    if let Some(taken) = fields
        .get("photo")
        .and_then(|photo| photo.get("taken"))
        .and_then(Value::as_str)
    {
        let date = taken
            .get(..10)
            .filter(|date| valid_date(date))
            .ok_or_else(|| bad("use an ISO date or date and time"))?;
        if !fields.contains_key("date") {
            out.date = Some(date.into());
        }
    }
    if let Some(gps) = out.photo.as_ref().and_then(|photo| photo.gps)
        && (!(-90.0..=90.0).contains(&gps[0]) || !(-180.0..=180.0).contains(&gps[1]))
    {
        return Err(bad("latitude or longitude is out of range"));
    }
    if fields.contains_key("link")
        && out
            .link
            .as_deref()
            .is_some_and(|link| !link.starts_with("https://") && !link.starts_with("http://"))
    {
        return Err(bad("reference URLs must start with https:// or http://"));
    }
    if fields.contains_key("title") && !matches!(item.kind.as_str(), "photo" | "track" | "episode")
    {
        out.sort = names::sort_title(&out.title);
    }
    if item.kind == "track" {
        out.sort = format!(
            "{:03}-{:04}",
            out.disc.unwrap_or(1),
            out.number.unwrap_or(0)
        );
    }
    if item.kind == "photo" && out.date != item.date {
        let date = out.date.as_deref().unwrap_or("Undated");
        out.sort = format!("{date}|{}", item.file.as_deref().unwrap_or_default());
    }
    Ok(out)
}

pub fn read_fields(path: &Path) -> Fields {
    let Ok(meta) = path.symlink_metadata() else {
        return Fields::new();
    };
    if !meta.is_file() || meta.len() > MAX_METADATA as u64 {
        return Fields::new();
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn version(file: &std::fs::Metadata) -> u128 {
    file.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|time| time.as_nanos())
        .unwrap_or_default()
}

pub fn is_icon(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    IMAGE_EXTS
        .iter()
        .any(|ext| name.ends_with(&format!(".icon.{ext}")))
}

fn sidecar_host(root: &Path, library: &str, prefix: &str, suffix: &str) -> Option<PathBuf> {
    let rel = prefix
        .strip_prefix(library.trim_end_matches('/'))?
        .strip_prefix('/')?;
    Some(root.join(format!("{rel}{suffix}")))
}

fn photo_folders(library: &Library) -> BTreeMap<String, Item> {
    let mut folders = BTreeMap::new();
    if library.kind != Some(Kind::Photos) {
        return folders;
    }
    for folder in library
        .items
        .iter()
        .filter_map(|item| item.parent.as_deref())
    {
        folders.entry(folder.to_string()).or_insert_with(|| {
            let title = folder.rsplit('/').next().unwrap_or(folder).to_string();
            Item {
                id: crate::scan::id(&format!("photo-folder:{folder}")),
                kind: "album".into(),
                sort: names::sort_title(&title),
                title,
                ..Default::default()
            }
        });
    }
    folders
}

fn folder_prefix(library: &str, folder: &str) -> String {
    format!("{}/{folder}/.album", library.trim_end_matches('/'))
}

enum Entry {
    Item(usize),
    Folder(String),
}

struct Sidecars {
    entry: Entry,
    fields: Fields,
    metadata: String,
    icon: Option<(String, u128)>,
}

pub async fn apply(
    ws: &Workspace,
    path: &VfsPath,
    mut library: Library,
    caller: Option<&Caller>,
) -> Library {
    let Ok(root) = ws.fs.host_path(path).await else {
        return library;
    };
    library.folder_albums = photo_folders(&library);
    let groups = grouped_prefixes(&library);
    let mut entries: Vec<_> = library
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            if !editable(item) {
                return None;
            }
            let prefix = item
                .file
                .clone()
                .or_else(|| groups.get(item.id.as_str()).cloned())?;
            Some((Entry::Item(index), prefix))
        })
        .collect();
    entries.extend(library.folder_albums.keys().map(|folder| {
        (
            Entry::Folder(folder.clone()),
            folder_prefix(&library.path, folder),
        )
    }));
    let library_path = library.path.clone();
    let candidates = tokio::task::spawn_blocking(move || {
        let mut directory_files = HashMap::new();
        let mut found = Vec::new();
        for (entry, prefix) in entries {
            let Some(path) = sidecar_host(&root, &library_path, &prefix, "") else {
                continue;
            };
            let Some(dir) = path.parent() else { continue };
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let files = directory_files.entry(dir.to_path_buf()).or_insert_with(|| {
                std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| {
                        let entry = entry.ok()?;
                        let name = entry.file_name().into_string().ok()?;
                        (name.ends_with(METADATA) || is_icon(&name)).then_some(name)
                    })
                    .collect::<std::collections::HashSet<_>>()
            });
            let metadata_name = format!("{name}{METADATA}");
            let fields = if files.contains(&metadata_name) {
                read_fields(&dir.join(metadata_name))
            } else {
                Fields::new()
            };
            let icon = IMAGE_EXTS.iter().find_map(|ext| {
                let suffix = format!(".icon.{ext}");
                let file = format!("{name}{suffix}");
                if !files.contains(&file) {
                    return None;
                }
                let meta = dir.join(file).symlink_metadata().ok()?;
                meta.is_file()
                    .then(|| (format!("{prefix}{suffix}"), version(&meta)))
            });
            if !fields.is_empty() || icon.is_some() {
                found.push(Sidecars {
                    entry,
                    fields,
                    metadata: format!("{prefix}{METADATA}"),
                    icon,
                });
            }
        }
        found
    })
    .await
    .unwrap_or_default();
    let mut date_changed = false;
    for sidecar in candidates {
        let item = match sidecar.entry {
            Entry::Item(i) => &mut library.items[i],
            Entry::Folder(folder) => library
                .folder_albums
                .get_mut(&folder)
                .expect("indexed photo folder"),
        };
        if !sidecar.fields.is_empty()
            && readable(ws, caller, &sidecar.metadata).await
            && let Ok(update) = edited(item, &sidecar.fields)
        {
            date_changed |= item.kind == "photo" && update.date != item.date;
            *item = update;
        }
        if let Some((file, version)) = sidecar.icon
            && readable(ws, caller, &file).await
        {
            if item.kind == "photo" {
                item.source_art = item.poster.clone();
            }
            item.poster = Some(format!("icon:{version}:{file}"));
        }
    }
    if date_changed {
        library.items.sort_by(|a, b| b.sort.cmp(&a.sort));
    }
    library
}

async fn readable(ws: &Workspace, caller: Option<&Caller>, path: &str) -> bool {
    let Some(caller) = caller else { return true };
    let Ok(path) = VfsPath::parse(path) else {
        return false;
    };
    access::access(caller, ws.org, &path).await >= Access::Read
}

async fn target(
    ws: &Workspace,
    caller: &Caller,
    req: &HttpRequest,
    need: Access,
) -> stilla_plugin_api::Result<(VfsPath, Item, String)> {
    let library = stilla_plugin_api::path_param(req)?;
    access::require(caller, ws.org, &library, Access::Read).await?;
    let id = query_param(req, "id").ok_or_else(|| bad("missing media item"))?;
    let index = super::read_index(ws, &library)
        .await
        .ok_or_else(|| Error::NotFound("library is not indexed yet".into()))?;
    let (item, prefix) = if let Some(item) = index.items.iter().find(|item| item.id == id) {
        let prefix = prefix(&index, item).ok_or_else(|| bad("this media item cannot be edited"))?;
        if let Some(file) = &item.file {
            access::require(caller, ws.org, &VfsPath::parse(file)?, need).await?;
        }
        (item.clone(), prefix)
    } else {
        let (folder, item) = photo_folders(&index)
            .into_iter()
            .find(|(_, item)| item.id == id)
            .ok_or_else(|| Error::NotFound("no such media item".into()))?;
        (item, folder_prefix(&index.path, &folder))
    };
    access::require(caller, ws.org, &VfsPath::parse(&prefix)?, need).await?;
    Ok((library, item, prefix))
}

pub async fn get(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let (library, item, prefix) = ok_or_respond!(target(&ws, &caller, &req, Access::Read).await);
    let path = ok_or_respond!(VfsPath::parse(&format!("{prefix}{METADATA}")));
    ok_or_respond!(access::require(&caller, ws.org, &path, Access::Read).await);
    let fields = read_sidecar(&ws, &path).await;
    let detected = if item.kind == "photo" {
        Some(crate::tags::of(&ws, library.as_str(), &item.id).await)
    } else {
        None
    };
    HttpResponse::Ok()
        .json(&serde_json::json!({ "fields": fields, "path": path.as_str(), "detected": detected }))
}

async fn read_sidecar(ws: &Workspace, path: &VfsPath) -> Fields {
    match ws.fs.host_path(path).await {
        Ok(host) => tokio::task::spawn_blocking(move || read_fields(&host))
            .await
            .unwrap_or_default(),
        Err(_) => Fields::new(),
    }
}

pub async fn save(
    state: State<AppState>,
    req: HttpRequest,
    body: web::types::Json<Fields>,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let (library, item, prefix) = ok_or_respond!(target(&ws, &caller, &req, Access::Write).await);
    let path = ok_or_respond!(VfsPath::parse(&format!("{prefix}{METADATA}")));
    let mut fields = body.into_inner();
    if item.kind == "album" {
        let _edit = ALBUM_EDITS.lock().await;
        ok_or_respond!(access::require(&caller, ws.org, &path, Access::Write).await);
        let stored = read_sidecar(&ws, &path).await;
        if fields.len() == 1
            && let Some(order) = fields.remove("track_order")
        {
            let Some(index) = super::read_index(&ws, &library).await else {
                return error_response(Error::NotFound("library is not indexed yet".into()));
            };
            if index.kind != Some(Kind::Music) {
                return error_response(bad("only music albums have a custom track order"));
            }
            fields = stored;
            if order.is_null() {
                fields.remove("track_order");
            } else {
                let ids: Vec<String> = ok_or_respond!(
                    serde_json::from_value(order.clone())
                        .map_err(|_| bad("track order must be a list of song IDs"))
                );
                let tracks: std::collections::HashSet<_> = index
                    .items
                    .iter()
                    .filter(|track| {
                        track.kind == "track" && track.parent.as_deref() == Some(item.id.as_str())
                    })
                    .map(|track| track.id.as_str())
                    .collect();
                let requested: std::collections::HashSet<_> =
                    ids.iter().map(String::as_str).collect();
                if tracks != requested || ids.len() != requested.len() {
                    return error_response(bad(
                        "the album's tracks changed. Reopen the editor and try again",
                    ));
                }
                fields.insert("track_order".into(), order);
            }
        } else {
            fields.remove("track_order");
            if let Some(order) = stored.get("track_order") {
                fields.insert("track_order".into(), order.clone());
            }
        }
        ok_or_respond!(write_metadata(&ws, &caller, &path, &item, &fields).await);
    } else {
        ok_or_respond!(write_metadata(&ws, &caller, &path, &item, &fields).await);
    }
    super::start_scan(ws, library);
    HttpResponse::Ok().json(&serde_json::json!({ "path": path.as_str() }))
}

async fn write_metadata(
    ws: &Workspace,
    caller: &Caller,
    path: &VfsPath,
    item: &Item,
    fields: &Fields,
) -> stilla_plugin_api::Result<()> {
    edited(item, fields)?;
    let bytes = serde_json::to_vec_pretty(fields).map_err(|e| bad(&e.to_string()))?;
    if bytes.len() > MAX_METADATA {
        return Err(Error::TooLarge("media metadata is limited to 64 KB".into()));
    }
    write_file_as(ws, path, &bytes, caller, "media").await?;
    Ok(())
}

pub async fn image_bytes(mut payload: web::types::Payload) -> stilla_plugin_api::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = payload.recv().await {
        let chunk = chunk.map_err(|_| bad("the image upload was interrupted"))?;
        if bytes.len() + chunk.len() > MAX_IMAGE {
            return Err(Error::TooLarge("artwork is limited to 20 MB".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| bad("could not read the image"))?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(128 << 20);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(|_| bad("choose a supported raster image up to 8192 pixels wide or tall"))?;
        let mut webp = Cursor::new(Vec::new());
        image
            .thumbnail(1200, 1200)
            .write_to(&mut webp, image::ImageFormat::WebP)
            .map_err(|e| Error::Io(std::io::Error::other(e)))?;
        Ok(webp.into_inner())
    })
    .await
    .map_err(|e| Error::Io(std::io::Error::other(e)))?
}

pub async fn upload(
    state: State<AppState>,
    req: HttpRequest,
    payload: web::types::Payload,
) -> HttpResponse {
    let (caller, ws) = ws_or_refuse!(state, req);
    let (library, _, prefix) = ok_or_respond!(target(&ws, &caller, &req, Access::Write).await);
    let path = ok_or_respond!(VfsPath::parse(&format!("{prefix}{ICON}")));
    ok_or_respond!(access::require(&caller, ws.org, &path, Access::Write).await);
    let bytes = ok_or_respond!(image_bytes(payload).await);
    ok_or_respond!(write_file_as(&ws, &path, &bytes, &caller, "media").await);
    super::start_scan(ws, library);
    HttpResponse::Ok().json(&serde_json::json!({ "path": path.as_str() }))
}

pub async fn serve_image(path: &Path) -> HttpResponse {
    if !tokio::fs::symlink_metadata(path)
        .await
        .is_ok_and(|m| m.is_file() && m.len() <= MAX_IMAGE as u64)
    {
        return HttpResponse::NotFound().body("");
    }
    let Ok(bytes) = tokio::fs::read(path).await else {
        return HttpResponse::NotFound().body("");
    };
    let mime = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::WebP) => "image/webp",
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::Jpeg) => "image/jpeg",
        Ok(image::ImageFormat::Gif) => "image/gif",
        _ => return HttpResponse::NotFound().body(""),
    };
    HttpResponse::Ok()
        .header("content-type", mime)
        .header("x-content-type-options", "nosniff")
        .header("cache-control", "private, no-cache")
        .body(bytes)
}
