use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Method, StatusCode, Url};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

#[derive(Clone, Deserialize)]
pub struct Row {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
struct Galleries {
    galleries: Vec<Gallery>,
}

#[derive(Clone, Deserialize)]
pub struct Gallery {
    pub title: String,
    pub path: String,
    pub kind: String,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Clone, Deserialize)]
pub struct LibraryResponse {
    status: String,
    pub library: Option<Library>,
    #[serde(default)]
    pub progress: std::collections::HashMap<String, Progress>,
}

#[derive(Clone, Deserialize)]
pub struct Library {
    pub title: String,
    pub kind: String,
    pub items: Vec<Item>,
    #[serde(default)]
    pub folder_albums: std::collections::HashMap<String, Item>,
}

#[derive(Clone, Deserialize, Default)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub file: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub parent: Option<String>,
    pub number: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    pub artist: Option<String>,
    pub overview: Option<String>,
    pub date: Option<String>,
    pub duration: Option<f64>,
    pub count: Option<usize>,
    pub library: Option<String>,
    pub photo: Option<Photo>,
    pub tech: Option<Tech>,
    pub matched: Option<String>,
    #[serde(default)]
    pub ids: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default)]
    pub subtitles: Vec<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub added: i64,
    #[serde(default)]
    pub sort: String,
}

#[derive(Clone, Deserialize)]
pub struct Tech {
    pub height: Option<u32>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub channels: Option<u32>,
    pub hdr: bool,
}

#[derive(Deserialize)]
pub struct Matches {
    pub candidates: Vec<Match>,
    pub errors: Vec<MatchError>,
}

#[derive(Deserialize)]
pub struct Match {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub year: Option<u32>,
}

#[derive(Deserialize)]
pub struct MatchError {
    pub provider: String,
    pub error: String,
}

#[derive(Clone, Deserialize)]
pub struct Photo {
    pub taken: Option<String>,
    pub gps: Option<[f64; 2]>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<u32>,
}

#[derive(Clone, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: Option<String>,
    pub photos: Vec<String>,
}

#[derive(Clone, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub overview: Option<String>,
    #[serde(default)]
    pub covers: Vec<String>,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub mine: bool,
    #[serde(default)]
    pub has: Vec<String>,
}

#[derive(Deserialize)]
pub struct Collections {
    pub collections: Vec<Collection>,
}

#[derive(Deserialize)]
pub struct CollectionResponse {
    pub collection: Collection,
    pub items: Vec<Item>,
    #[serde(default)]
    pub progress: std::collections::HashMap<String, Progress>,
}

#[derive(Clone, Copy, Deserialize, serde::Serialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Default, Deserialize)]
pub struct Crops {
    #[serde(deserialize_with = "read_crops")]
    pub items: std::collections::HashMap<String, Crop>,
}

fn read_crops<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> std::result::Result<std::collections::HashMap<String, Crop>, D::Error> {
    let items = std::collections::HashMap::<String, Value>::deserialize(value)?;
    Ok(items
        .into_iter()
        .filter_map(|(id, value)| {
            if let Some(zoom) = value["zoom"].as_f64().filter(|zoom| *zoom >= 1.0) {
                let size = (1.0 / zoom) as f32;
                let at = |axis| {
                    ((value[axis].as_f64().unwrap_or(50.0) / 100.0) as f32 - size / 2.0)
                        .clamp(0.0, 1.0 - size)
                };
                Some((
                    id,
                    Crop {
                        x: at("x"),
                        y: at("y"),
                        w: size,
                        h: size,
                    },
                ))
            } else {
                serde_json::from_value(value).ok().map(|crop| (id, crop))
            }
        })
        .collect())
}

pub struct Stream {
    pub url: Url,
    pub authorization: String,
    pub subtitles: Vec<Url>,
}

#[derive(Clone, Deserialize)]
pub struct Progress {
    pub position: f64,
    pub watched: bool,
    pub duration: Option<f64>,
    #[serde(default)]
    pub updated: f64,
}

#[derive(Deserialize)]
pub struct Book {
    pub pages: u32,
    pub reflowable: bool,
    pub chapters: Vec<Chapter>,
}

#[derive(Deserialize)]
pub struct Chapter {
    pub title: String,
    pub page: u32,
    pub depth: usize,
}

#[derive(Clone, Deserialize)]
pub struct SubtitleCandidate {
    pub provider: String,
    pub id: String,
    pub language: String,
    pub name: String,
    pub downloads: Option<u64>,
    pub hash_match: bool,
    pub hearing_impaired: bool,
}

#[derive(Deserialize)]
pub struct SubtitleSearch {
    pub candidates: Vec<SubtitleCandidate>,
    pub errors: Vec<MatchError>,
    pub unconfigured: Vec<SubtitleProvider>,
}

#[derive(Deserialize)]
pub struct SubtitleProvider {
    pub name: String,
}

pub struct SubtitleQuery {
    pub path: String,
    pub kind: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub imdb: Option<String>,
    pub languages: String,
}

#[derive(Deserialize)]
pub struct DownloadSearch {
    pub candidates: Vec<DownloadCandidate>,
    pub errors: Vec<DownloadError>,
}

#[derive(Clone, Deserialize)]
pub struct DownloadCandidate {
    pub title: String,
    pub subtitle: String,
    pub source: String,
    pub id: String,
    pub year: Option<u32>,
    pub page: Option<String>,
}

#[derive(Deserialize)]
pub struct DownloadError {
    pub source: String,
    pub error: String,
}

#[derive(Deserialize)]
pub struct DownloadJob {
    pub id: String,
    pub title: String,
    pub status: String,
    pub percent: Option<f32>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Server {
    base: Url,
    client: Client,
    token: String,
    workspace: Option<String>,
}

impl Server {
    pub fn parse_address(address: &str) -> Result<Url> {
        let base = Url::parse(address.trim()).context("Enter a Stilla server URL")?;
        ensure!(
            matches!(base.scheme(), "http" | "https")
                && base.host().is_some()
                && base.username().is_empty()
                && base.password().is_none()
                && base.path() == "/"
                && base.query().is_none()
                && base.fragment().is_none(),
            "Use a Stilla server origin, such as https://stilla.example.org"
        );
        Ok(base)
    }

    fn new(base: Url) -> Result<Self> {
        Ok(Self {
            base,
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            token: String::new(),
            workspace: None,
        })
    }

    fn valid_token(token: &str) -> bool {
        !token.is_empty()
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    }

    pub async fn login(base: Url, email: &str, password: &str) -> Result<(Self, Vec<Row>)> {
        let mut server = Self::new(base)?;
        let login: Value = server
            .send(
                Method::POST,
                "/api/platform/auth/login",
                &[],
                Some(json!({ "email": email, "password": password })),
            )
            .await?;
        server.token = login["token"]
            .as_str()
            .filter(|token| Self::valid_token(token))
            .context("The server did not return a valid login token")?
            .to_owned();
        let workspaces = server.workspaces().await?;
        Ok((server, workspaces))
    }

    pub async fn restore(base: Url, token: String) -> Result<Option<(Self, Vec<Row>)>> {
        if !Self::valid_token(&token) {
            return Ok(None);
        }
        let mut server = Self::new(base)?;
        let response = server
            .client
            .get(server.base.join("/api/platform/auth/me")?)
            .bearer_auth(&token)
            .send()
            .await
            .context("Could not reach the Stilla server")?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        ensure!(
            response.status().is_success(),
            "Stilla returned {}",
            response.status()
        );
        server.token = token;
        let workspaces = server.workspaces().await?;
        Ok(Some((server, workspaces)))
    }

    async fn workspaces(&self) -> Result<Vec<Row>> {
        self.send(Method::GET, "/api/platform/organization", &[], None)
            .await
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn in_workspace(&self, workspace: &str) -> Self {
        let mut server = self.clone();
        server.workspace = Some(workspace.to_owned());
        server
    }

    pub async fn galleries(&self, workspace: &str) -> Result<(Self, Vec<Gallery>)> {
        let mut server = self.clone();
        server.workspace = Some(workspace.to_owned());
        let response: Galleries = server
            .send(Method::GET, "/p/media/galleries", &[], None)
            .await?;
        Ok((server, response.galleries))
    }

    pub async fn unlock(&self, path: String, password: String) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/api/folder-password/unlock",
            &[],
            Some(json!({
                "path": path, "password": password,
            })),
        )
        .await?;
        Ok(())
    }

    async fn send<T: DeserializeOwned>(
        &self,
        method: Method,
        route: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<T> {
        let mut request = self
            .client
            .request(method, self.base.join(route)?)
            .query(query);
        if !self.token.is_empty() {
            request = request.bearer_auth(&self.token);
        }
        if let Some(workspace) = &self.workspace {
            request = request.header("X-Organization", workspace);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .context("Could not reach the Stilla server")?;
        Self::json_response(response).await
    }

    async fn json_response<T: DeserializeOwned>(response: reqwest::Response) -> Result<T> {
        let status = response.status();
        if !status.is_success() {
            let error: Value = response.json().await.unwrap_or_default();
            if status.as_u16() == 423
                && let Some(path) = error["locked_path"].as_str()
            {
                return Err(FolderLocked(path.to_string()).into());
            }
            bail!(
                "{}",
                error["error"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Stilla returned {status}"))
            );
        }
        response
            .json()
            .await
            .context("Invalid response from Stilla")
    }

    pub async fn library(&self, path: &str) -> Result<LibraryResponse> {
        for _ in 0..120 {
            match self
                .send::<LibraryResponse>(Method::GET, "/p/media/library", &[("path", path)], None)
                .await
            {
                Ok(result) if result.library.is_some() => return Ok(result),
                Ok(result) if result.status == "scanning" => {
                    tokio::time::sleep(Duration::from_secs(1)).await
                }
                Ok(_) => bail!("The gallery is unavailable."),
                Err(err) => return Err(err),
            }
        }
        bail!("The gallery is still scanning. Open it again once the scan finishes.")
    }

    fn raw_url(&self, path: &str) -> Result<Url> {
        let mut url = self.base.join("/api/fs/raw")?;
        url.query_pairs_mut().append_pair("path", path).append_pair(
            "ws",
            self.workspace.as_deref().context("Select a workspace")?,
        );
        Ok(url)
    }

    pub async fn stream(&self, item: &Item) -> Result<Stream> {
        let file = item.file.as_deref().context("No media path")?;
        self.send::<Value>(Method::GET, "/api/fs/stat", &[("path", file)], None)
            .await?;
        Ok(Stream {
            url: self.raw_url(file)?,
            authorization: format!("Authorization: Bearer {}", self.token),
            subtitles: item
                .subtitles
                .iter()
                .filter_map(|path| self.raw_url(path).ok())
                .collect(),
        })
    }

    async fn ebook_response(
        &self,
        path: &str,
        font: u8,
        page: Option<u32>,
    ) -> Result<reqwest::Response> {
        let mut request = self
            .client
            .get(self.base.join("/p/media/ebook")?)
            .bearer_auth(&self.token)
            .query(&[("path", path)])
            .query(&[("font", font)])
            .timeout(Duration::from_secs(125));
        if let Some(workspace) = &self.workspace {
            request = request.header("X-Organization", workspace);
        }
        if let Some(page) = page {
            request = request.query(&[("page", page)]);
        }
        let response = request
            .send()
            .await
            .context("Could not reach the Stilla server")?;
        if !response.status().is_success() {
            Self::json_response::<Value>(response).await?;
            unreachable!("failed ebook response returned success");
        }
        Ok(response)
    }

    pub async fn ebook(&self, path: &str, font: u8) -> Result<Book> {
        Self::json_response(self.ebook_response(path, font, None).await?).await
    }

    pub async fn ebook_page(&self, path: &str, font: u8, page: u32) -> Result<Vec<u8>> {
        Ok(self
            .ebook_response(path, font, Some(page))
            .await?
            .bytes()
            .await?
            .to_vec())
    }

    pub async fn search_subtitles(&self, query: SubtitleQuery) -> Result<SubtitleSearch> {
        let mut params = vec![
            ("path", query.path),
            ("kind", query.kind),
            ("title", query.title),
            ("lang", query.languages),
        ];
        for (name, value) in [
            ("year", query.year),
            ("season", query.season),
            ("episode", query.episode),
        ] {
            if let Some(value) = value {
                params.push((name, value.to_string()));
            }
        }
        if let Some(imdb) = query.imdb {
            params.push(("imdb", imdb));
        }
        let params: Vec<(&str, &str)> = params
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        self.send(Method::GET, "/p/media/subs/search", &params, None)
            .await
    }

    pub async fn fetch_subtitle(&self, path: &str, candidate: &SubtitleCandidate) -> Result<Url> {
        #[derive(Deserialize)]
        struct SavedSubtitle {
            path: String,
        }
        let saved: SavedSubtitle = self.send(Method::POST, "/p/media/subs/fetch", &[], Some(json!({
            "path": path, "provider": candidate.provider, "id": candidate.id, "language": candidate.language,
        }))).await?;
        self.raw_url(&saved.path)
    }

    async fn download_to(&self, source: &str, mut output: tokio::fs::File) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let mut response = self
            .client
            .get(self.raw_url(source)?)
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(3600))
            .send()
            .await?
            .error_for_status()?;
        while let Some(chunk) = response.chunk().await? {
            output.write_all(&chunk).await?;
        }
        output.flush().await?;
        Ok(())
    }

    pub async fn game_rom(&self, source: &str) -> Result<crate::retro::Rom> {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::PermissionsExt;
        let name = std::path::Path::new(source)
            .file_name()
            .context("Invalid game filename")?;
        self.send::<Value>(Method::GET, "/api/fs/stat", &[("path", source)], None)
            .await?;
        let account = self
            .send::<Value>(Method::GET, "/api/platform/auth/me", &[], None)
            .await?;
        let user = account["user_id"]
            .as_str()
            .context("Could not identify the signed-in account")?;
        let workspace = self.workspace.as_deref().context("Select a workspace")?;
        let identity = serde_json::to_vec(&(
            self.base.origin().ascii_serialization(),
            user,
            workspace,
            source,
        ))?;
        let save_key = Sha256::digest(identity);
        let save_dir = super::config_dir()
            .context("Could not locate the game save directory")?
            .join("game-saves")
            .join(format!("{save_key:x}"));
        let directory = tempfile::Builder::new()
            .prefix("stilla-game-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let path = directory.path().join(name);
        self.download_to(source, tokio::fs::File::create(&path).await?)
            .await?;
        Ok(crate::retro::Rom {
            _directory: directory,
            path,
            save_dir,
        })
    }

    pub async fn download_file(&self, item: &Item) -> Result<String> {
        use std::path::{Path, PathBuf};
        let source = item.file.as_deref().context("No media path")?;
        let name = Path::new(source)
            .file_name()
            .and_then(|name| name.to_str())
            .context("Invalid filename")?;
        let home = std::env::var_os("HOME").context("Could not find the home directory")?;
        let directory = PathBuf::from(home).join("Downloads");
        std::fs::create_dir_all(&directory)?;
        let mut temp = tempfile::NamedTempFile::new_in(&directory)?;
        self.download_to(source, tokio::fs::File::from_std(temp.reopen()?))
            .await?;
        let name_path = Path::new(name);
        let stem = name_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(name);
        let ext = name_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|ext| format!(".{ext}"))
            .unwrap_or_default();
        for index in 0..1000 {
            let candidate = if index == 0 {
                name.to_owned()
            } else {
                format!("{stem} ({index}){ext}")
            };
            let path = directory.join(candidate);
            match temp.persist_noclobber(&path) {
                Ok(_) => return Ok(path.display().to_string()),
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    temp = error.file
                }
                Err(error) => return Err(error.error.into()),
            }
        }
        bail!("Could not find an unused filename in Downloads")
    }

    pub async fn trash(&self, item: &Item) -> Result<()> {
        let file = item.file.as_deref().context("No media path")?;
        let paths: Vec<&str> = std::iter::once(file)
            .chain(
                item.subtitles
                    .iter()
                    .map(String::as_str)
                    .filter(|path| *path != file),
            )
            .collect();
        let result: Value = self
            .send(
                Method::POST,
                "/api/fs/delete",
                &[],
                Some(json!({
                    "paths": paths, "permanent": false,
                })),
            )
            .await?;
        ensure!(
            result["results"][0]["ok"].as_bool() == Some(true),
            "{}",
            result["results"][0]["error"]
                .as_str()
                .unwrap_or("The file could not be moved to the trash")
        );
        Ok(())
    }

    pub async fn metadata(&self, path: &str, item: &str) -> Result<Value> {
        let result: Value = self
            .send(
                Method::GET,
                "/p/media/item/metadata",
                &[("path", path), ("id", item)],
                None,
            )
            .await?;
        Ok(result["fields"].clone())
    }

    pub async fn set_metadata(&self, path: &str, item: &str, fields: Value) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/p/media/item/metadata",
            &[("path", path), ("id", item)],
            Some(fields),
        )
        .await?;
        Ok(())
    }

    pub async fn set_artwork(&self, path: &str, item: &str, bytes: Vec<u8>) -> Result<()> {
        let mut request = self
            .client
            .post(self.base.join("/p/media/item/icon")?)
            .query(&[("path", path), ("id", item)])
            .bearer_auth(&self.token)
            .body(bytes);
        if let Some(workspace) = &self.workspace {
            request = request.header("X-Organization", workspace);
        }
        Self::json_response::<Value>(request.send().await?).await?;
        Ok(())
    }

    pub async fn set_artwork_crop(&self, path: &str, item: &str, crop: Option<Crop>) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/p/media/artwork-crop",
            &[],
            Some(json!({ "path": path, "item": item, "crop": crop })),
        )
        .await?;
        Ok(())
    }

    pub async fn find_matches(
        &self,
        path: &str,
        item: &str,
        query: &str,
        year: &str,
    ) -> Result<Matches> {
        self.send(
            Method::GET,
            "/p/media/match/search",
            &[("path", path), ("item", item), ("q", query), ("year", year)],
            None,
        )
        .await
    }

    pub async fn set_match(&self, path: &str, item: &str, value: Option<&str>) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/p/media/match",
            &[],
            Some(json!({ "path": path, "item": item, "value": value })),
        )
        .await?;
        Ok(())
    }

    pub async fn create_collection(
        &self,
        name: &str,
        kind: &str,
        path: &str,
        item: &str,
    ) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/p/media/collections",
            &[],
            Some(json!({
                "name": name, "kind": kind, "gallery": (kind == "playlist").then_some(path),
                "items": [{ "library": path, "item": item }],
            })),
        )
        .await?;
        Ok(())
    }

    pub async fn add_to_collection(
        &self,
        id: &str,
        path: &str,
        item: &str,
        add: bool,
    ) -> Result<()> {
        let route = if add {
            "/p/media/collection/add"
        } else {
            "/p/media/collection/remove"
        };
        self.send::<Value>(
            Method::POST,
            route,
            &[],
            Some(json!({
                "id": id, "items": [{ "library": path, "item": item }],
            })),
        )
        .await?;
        Ok(())
    }

    pub async fn progress(
        &self,
        path: &str,
        item: &str,
        position: f64,
        duration: Option<f64>,
        watched: Option<bool>,
    ) -> Result<Progress> {
        let mut progress =
            json!({ "path": path, "item": item, "position": position, "duration": duration });
        if let Some(watched) = watched {
            progress["watched"] = json!(watched);
        }
        let mut result: Progress = self
            .send(Method::POST, "/p/media/progress", &[], Some(progress))
            .await?;
        result.duration = duration;
        result.updated = chrono::Utc::now().timestamp_millis() as f64;
        Ok(result)
    }

    pub async fn rescan(&self, path: &str) -> Result<()> {
        self.send::<Value>(Method::POST, "/p/media/scan", &[("path", path)], None)
            .await?;
        Ok(())
    }

    pub async fn wait_for_scan(&self, path: &str) -> Result<()> {
        for _ in 0..120 {
            let result: LibraryResponse = self
                .send(Method::GET, "/p/media/library", &[("path", path)], None)
                .await?;
            if result.status != "scanning" {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        bail!("The gallery is still scanning.")
    }

    pub async fn search_downloads(&self, query: &str, kind: &str) -> Result<DownloadSearch> {
        let kind = if kind == "music" { "audio" } else { "video" };
        self.send(
            Method::GET,
            "/p/downloads/search",
            &[("q", query), ("kind", kind)],
            None,
        )
        .await
    }

    pub async fn start_download(
        &self,
        path: &str,
        query: &str,
        item: &DownloadCandidate,
        own_folder: bool,
    ) -> Result<()> {
        let original = Url::parse(query)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(|url| url.to_string())
            .or_else(|| item.page.clone());
        let subfolder = own_folder.then(|| {
            item.year
                .map(|year| format!("{} ({year})", item.title))
                .unwrap_or_else(|| item.title.clone())
        });
        self.send::<Value>(
            Method::POST,
            "/p/downloads/start",
            &[],
            Some(json!({
                "source": item.source, "id": item.id, "folder": path, "subfolder": subfolder,
                "title": item.title, "original_url": original,
            })),
        )
        .await?;
        Ok(())
    }

    pub async fn download_jobs(&self, path: &str) -> Result<Vec<DownloadJob>> {
        #[derive(Deserialize)]
        struct Jobs {
            jobs: Vec<DownloadJob>,
        }
        let jobs: Jobs = self
            .send(Method::GET, "/p/downloads/jobs", &[("folder", path)], None)
            .await?;
        Ok(jobs.jobs)
    }

    pub async fn download_command(&self, id: &str, resume: bool) -> Result<()> {
        let route = if resume {
            "/p/downloads/resume"
        } else {
            "/p/downloads/cancel"
        };
        self.send::<Value>(Method::POST, route, &[], Some(json!({ "id": id })))
            .await?;
        Ok(())
    }

    pub async fn collections(&self, path: &str) -> Result<Collections> {
        self.send(
            Method::GET,
            "/p/media/collections",
            &[("library", path)],
            None,
        )
        .await
    }

    pub async fn collection(&self, id: &str, path: &str) -> Result<CollectionResponse> {
        self.send(
            Method::GET,
            "/p/media/collection",
            &[("id", id), ("library", path)],
            None,
        )
        .await
    }

    pub async fn crops(&self, path: &str) -> Result<Crops> {
        self.send(
            Method::GET,
            "/p/media/artwork-crops",
            &[("path", path)],
            None,
        )
        .await
    }

    pub async fn people(&self, path: &str) -> Result<Vec<Person>> {
        #[derive(Deserialize)]
        struct People {
            people: Vec<Person>,
        }
        let list: People = self
            .send(Method::GET, "/p/media/people", &[("path", path)], None)
            .await?;
        Ok(list.people)
    }

    pub async fn favourites(&self, path: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Favourites {
            items: Vec<String>,
        }
        let list: Favourites = self
            .send(Method::GET, "/p/media/favourites", &[("path", path)], None)
            .await?;
        Ok(list.items)
    }

    pub async fn set_favourite(&self, path: &str, item: &str, on: bool) -> Result<()> {
        self.send::<Value>(
            Method::POST,
            "/p/media/favourite",
            &[],
            Some(json!({
                "path": path, "item": item, "on": on,
            })),
        )
        .await?;
        Ok(())
    }

    pub async fn photo_search(&self, path: &str, query: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Search {
            items: Vec<String>,
        }
        let list: Search = self
            .send(
                Method::GET,
                "/p/media/tags/search",
                &[("path", path), ("q", query)],
                None,
            )
            .await?;
        Ok(list.items)
    }

    pub async fn artwork_fit(&self) -> bool {
        self.send::<Value>(Method::GET, "/p/media/prefs", &[("scope", "gallery")], None)
            .await
            .ok()
            .is_some_and(|r| r["scope"]["artwork_fit"] == "crop")
    }

    pub async fn set_artwork_fit(&self, crop: bool) -> Result<()> {
        self.send::<Value>(Method::POST, "/p/media/prefs", &[], Some(json!({
            "scope": "gallery", "prefs": { "artwork_fit": if crop { "crop" } else { "center" } },
        }))).await?;
        Ok(())
    }

    pub async fn streaming_providers(&self) -> Result<Vec<crate::streaming::Provider>> {
        #[derive(Deserialize)]
        struct Providers {
            providers: Vec<crate::streaming::Provider>,
        }
        let result: Providers = self
            .send(Method::GET, "/p/media/streaming/providers", &[], None)
            .await?;
        Ok(result.providers)
    }

    pub async fn browse_streaming(
        &self,
        provider: &str,
        search: &str,
        category: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<crate::streaming::Page> {
        let mut query = vec![("provider", provider), ("q", search)];
        query.extend(category.map(|category| ("category", category)));
        query.extend(cursor.map(|cursor| ("cursor", cursor)));
        self.send(Method::GET, "/p/media/streaming/browse", &query, None)
            .await
    }

    pub async fn streaming_detail(
        &self,
        provider: &str,
        id: &str,
    ) -> Result<crate::streaming::Detail> {
        self.send(
            Method::GET,
            "/p/media/streaming/detail",
            &[("provider", provider), ("id", id)],
            None,
        )
        .await
    }

    pub async fn save_streaming_provider(
        &self,
        id: &str,
        key: Option<&str>,
        enabled: Option<bool>,
    ) -> Result<()> {
        let _: Value = self
            .send(
                Method::POST,
                "/p/media/services",
                &[],
                Some(json!({
                    "id": id,
                    "key": key,
                    "enabled": enabled,
                })),
            )
            .await?;
        Ok(())
    }

    pub async fn artwork(&self, src: &str, size: u32) -> Result<Vec<u8>> {
        if src.starts_with("https://") {
            let url = crate::streaming::public_url(src)?;
            // External catalog artwork must never receive the Stilla bearer token.
            return Self::artwork_bytes(self.client.get(url).send().await?).await;
        }
        let special = [
            "embedded:",
            "frame:",
            "remote:",
            "raw:",
            "icon:",
            "collection:",
        ]
        .iter()
        .any(|prefix| src.starts_with(prefix));
        let route = if special {
            "/p/media/art"
        } else {
            "/api/fs/thumb"
        };
        let size = size.to_string();
        let mut request = self
            .client
            .get(self.base.join(route)?)
            .bearer_auth(&self.token);
        if let Some(workspace) = &self.workspace {
            request = request.header("X-Organization", workspace);
        }
        let response = if special {
            request.query(&[("src", src)])
        } else {
            request.query(&[("path", src), ("size", &size)])
        }
        .send()
        .await?;
        Self::artwork_bytes(response).await
    }

    async fn artwork_bytes(response: reqwest::Response) -> Result<Vec<u8>> {
        let mut response = response.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 8 * 1024 * 1024,
                "Artwork is too large"
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

#[derive(Debug)]
pub struct FolderLocked(pub String);

impl std::fmt::Display for FolderLocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Folder password required for {}", self.0)
    }
}
impl std::error::Error for FolderLocked {}
