use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;

use crate::server::{Collection, Crops, Item, Library, Progress, Server};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Home,
    Title,
    Genres,
    Year,
    Unwatched,
    Recent,
    Lists,
    NextUp,
    Artists,
    Albums,
    Places,
    Favourites,
    People,
    Videos,
}

use Mode::*;

pub fn nodes(kind: &str) -> &'static [(Mode, &'static str, &'static str)] {
    match kind {
        "tv" => &[
            (Home, "home", "Home"),
            (NextUp, "nextup", "Next up"),
            (Title, "shows", "Shows"),
            (Genres, "genres", "Genres"),
            (Unwatched, "unwatched", "Unwatched"),
            (Recent, "recent", "Recently added"),
            (Lists, "stack", "Collections"),
        ],
        "music" => &[
            (Home, "home", "Home"),
            (Title, "albums", "Albums"),
            (Artists, "artists", "Artists"),
            (Genres, "genres", "Genres"),
            (Year, "year", "Years"),
            (Recent, "recent", "Recently added"),
            (Lists, "queue", "Playlists"),
        ],
        "videos" => &[
            (Home, "home", "Timeline"),
            (Recent, "recent", "Recently added"),
            (Unwatched, "unwatched", "Unwatched"),
            (Lists, "queue", "Playlists"),
        ],
        "photos" => &[
            (Home, "image", "Photos"),
            (Albums, "stack", "Albums"),
            (Places, "pin", "Places"),
            (Favourites, "star", "Favourites"),
            (People, "people", "People"),
            (Videos, "clips", "Videos"),
        ],
        "games" => &[
            (Home, "home", "Home"),
            (Title, "gamepad", "Games"),
            (Recent, "recent", "Recently added"),
            (Lists, "stack", "Collections"),
        ],
        "ebooks" => &[
            (Home, "book", "eBooks"),
            (Recent, "recent", "Recently added"),
        ],
        _ => &[
            (Home, "home", "Home"),
            (Genres, "genres", "Genres"),
            (Title, "az", "Title"),
            (Year, "year", "Year"),
            (Unwatched, "unwatched", "Unwatched"),
            (Recent, "recent", "Recently added"),
            (Lists, "stack", "Collections"),
        ],
    }
}

pub fn kind(kind: &str) -> (&'static str, &'static str, &'static str) {
    match kind {
        "tv" => ("show", "tv", "shows"),
        "music" => ("album", "music", "albums"),
        "videos" => ("video", "clips", "videos"),
        "photos" => ("photo", "image", "photos"),
        "games" => ("game", "gamepad", "games"),
        "ebooks" => ("ebook", "book", "eBooks"),
        _ => ("movie", "film", "films"),
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Title,
    Year,
    Added,
}
impl Sort {
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "A–Z",
            Self::Year => "Year",
            Self::Added => "Recently added",
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub enum Zoom {
    #[default]
    Day,
    Month,
    Year,
}
impl Zoom {
    pub fn height(self) -> f32 {
        match self {
            Self::Day => 220.0,
            Self::Month => 140.0,
            Self::Year => 84.0,
        }
    }
    fn length(self) -> usize {
        match self {
            Self::Day => 10,
            Self::Month => 7,
            Self::Year => 4,
        }
    }
}

pub struct Section {
    pub title: String,
    pub indices: Vec<usize>,
    pub kind: Layout,
    pub filter: bool,
    pub single_row: bool,
    pub immediate: bool,
}
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Layout {
    Poster,
    Wide,
    Square,
    Photos,
    Collection,
}

pub struct Catalog {
    pub library: Library,
    pub progress: HashMap<String, Progress>,
    pub collections: Vec<Collection>,
    pub crops: Crops,
    pub crop: bool,
    pub favourites: HashSet<String>,
    pub people: Vec<crate::server::Person>,
    by_id: HashMap<String, usize>,
    children: HashMap<String, Vec<usize>>,
}

impl Catalog {
    pub async fn load(server: &Server, path: &str) -> Result<Self> {
        let (result, collections, crops, fit, favourites, people) = tokio::join!(
            server.library(path),
            server.collections(path),
            server.crops(path),
            server.artwork_fit(),
            server.favourites(path),
            server.people(path),
        );
        let result = result?;
        let library = result.library.expect("ready library");
        let mut by_id = HashMap::new();
        let mut children: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, item) in library.items.iter().enumerate() {
            by_id.insert(item.id.clone(), index);
            if let Some(parent) = &item.parent {
                children.entry(parent.clone()).or_default().push(index);
            }
        }
        Ok(Self {
            library,
            progress: result.progress,
            collections: collections
                .map(|result| result.collections)
                .unwrap_or_default(),
            crops: crops.unwrap_or_default(),
            crop: fit,
            favourites: favourites.unwrap_or_default().into_iter().collect(),
            people: people.unwrap_or_default(),
            by_id,
            children,
        })
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.by_id.get(id).map(|&index| &self.library.items[index])
    }

    pub fn item_index(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    pub fn ordered_children(&self, item: &Item) -> Vec<usize> {
        let mut indices = self.children.get(&item.id).cloned().unwrap_or_default();
        let items = &self.library.items;
        indices.sort_by(|&a, &b| {
            let (a, b) = (&items[a], &items[b]);
            (a.disc, a.number, &a.sort).cmp(&(b.disc, b.number, &b.sort))
        });
        indices
    }

    fn watched(&self, item: &Item) -> bool {
        if item.kind == "show" {
            self.episodes(item)
                .iter()
                .all(|&i| self.watched(&self.library.items[i]))
        } else {
            self.progress.get(&item.id).is_some_and(|p| p.watched)
        }
    }

    pub fn episodes(&self, show: &Item) -> Vec<usize> {
        self.ordered_children(show)
            .into_iter()
            .flat_map(|i| self.ordered_children(&self.library.items[i]))
            .collect()
    }

    pub fn episode_queue(&self, item: &Item) -> Option<(Vec<Item>, usize)> {
        if item.kind != "episode" {
            return None;
        }
        let season = self.item(item.parent.as_deref()?)?;
        let show = self.item(season.parent.as_deref()?)?;
        let queue = if season.number == Some(0) {
            self.ordered_children(season)
        } else {
            self.ordered_children(show)
                .into_iter()
                .filter(|&i| self.library.items[i].number != Some(0))
                .flat_map(|i| self.ordered_children(&self.library.items[i]))
                .collect()
        };
        let index = queue
            .iter()
            .position(|&i| self.library.items[i].id == item.id)?;
        Some((
            queue
                .into_iter()
                .map(|i| self.library.items[i].clone())
                .collect(),
            index,
        ))
    }

    pub fn subtitle(&self, item: &Item) -> String {
        match item.kind.as_str() {
            "video" => item.date.as_deref().unwrap_or_default().to_owned(),
            "game" => item
                .parent
                .as_deref()
                .and_then(|id| self.item(id))
                .map(|system| system.title.clone())
                .unwrap_or_default(),
            "ebook" => item
                .file
                .as_deref()
                .and_then(|file| std::path::Path::new(file).extension())
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_ascii_uppercase())
                .unwrap_or_default(),
            "episode" => {
                let show = item
                    .parent
                    .as_deref()
                    .and_then(|id| self.item(id))
                    .and_then(|season| season.parent.as_deref())
                    .and_then(|id| self.item(id));
                format!(
                    "{} · S{}E{}",
                    show.map_or("", |show| &show.title),
                    item.disc.unwrap_or(1),
                    item.number.unwrap_or(0)
                )
            }
            "artist" => plural_count(item.count.unwrap_or(0), "album"),
            "show" => plural_count(self.children.get(&item.id).map_or(0, Vec::len), "season"),
            "album" => [item.artist.clone(), item.year.map(|year| year.to_string())]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            _ => item.year.map(|year| year.to_string()).unwrap_or_default(),
        }
    }

    pub fn sections(
        &self,
        mode: Mode,
        sort: Sort,
        query: &str,
        zoom: Zoom,
        photo_group: Option<&str>,
        photo_hits: Option<&HashSet<String>>,
    ) -> Vec<Section> {
        let lib = &self.library;
        let items = &lib.items;
        let top = kind(&lib.kind).0;
        let layout = match top {
            "video" => Layout::Wide,
            "album" => Layout::Square,
            _ => Layout::Poster,
        };
        let all = |kind| {
            items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.kind == kind)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        let mut tops = all(top);
        let title_order = |a: &usize, b: &usize| items[*a].sort.cmp(&items[*b].sort);
        tops.sort_by(title_order);
        let recent = |mut indices: Vec<usize>, count| {
            indices.sort_by_key(|&i| std::cmp::Reverse(items[i].added));
            indices.truncate(count);
            indices
        };
        let mut sections = Vec::new();
        let mut add = |title: &str, indices: Vec<usize>, kind, filter, single_row, immediate| {
            if !indices.is_empty() || filter {
                sections.push(Section {
                    title: title.into(),
                    indices,
                    kind,
                    filter,
                    single_row,
                    immediate,
                });
            }
        };
        let list_kind = match top {
            "photo" => "album",
            "album" | "video" => "playlist",
            _ => "collection",
        };
        let list_label = match list_kind {
            "album" => "Albums",
            "playlist" => "Playlists",
            _ => "Collections",
        };
        let collections = || {
            self.collections
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == list_kind)
                .map(|(i, _)| i)
                .collect()
        };
        let count = tops.len();
        let wall_label = match top {
            "movie" => "Title",
            "show" => "Shows",
            "album" => "Albums",
            "video" => "Videos",
            "game" => "Games",
            "ebook" => "eBooks",
            _ => "Photos",
        };
        let filtered = |mut items_in_view: Vec<usize>| {
            let query = query.trim().to_lowercase();
            items_in_view.retain(|&i| {
                let item = &items[i];
                item.title.to_lowercase().contains(&query)
                    || item
                        .artist
                        .as_ref()
                        .is_some_and(|artist| artist.to_lowercase().contains(&query))
            });
            match sort {
                Sort::Title => items_in_view.sort_by(title_order),
                Sort::Year => items_in_view.sort_by(|&a, &b| {
                    items[b]
                        .year
                        .cmp(&items[a].year)
                        .then_with(|| title_order(&a, &b))
                }),
                Sort::Added => items_in_view.sort_by_key(|&i| std::cmp::Reverse(items[i].added)),
            }
            items_in_view
        };
        let next_up = || {
            let mut next = tops
                .iter()
                .filter_map(|&i| {
                    let episodes = self.episodes(&items[i]);
                    let last = episodes
                        .iter()
                        .enumerate()
                        .filter_map(|(n, &i)| self.progress.get(&items[i].id).map(|p| (n, p)))
                        .max_by(|(_, a), (_, b)| a.updated.total_cmp(&b.updated))?;
                    let current = if last.1.watched { last.0 + 1 } else { last.0 };
                    episodes.get(current).map(|&i| (i, last.1.updated))
                })
                .collect::<Vec<_>>();
            next.sort_by(|a, b| b.1.total_cmp(&a.1));
            next.into_iter().map(|(i, _)| i).collect()
        };
        if top == "photo" {
            if mode == Albums && photo_group.is_none() {
                add(
                    list_label,
                    collections(),
                    Layout::Collection,
                    false,
                    false,
                    false,
                );
                return sections;
            }
            let all = items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.kind == "photo" || item.kind == "video")
                .filter(|(_, item)| match mode {
                    Favourites => self.favourites.contains(&item.id),
                    Videos => item.kind == "video",
                    Places => item.photo.as_ref().is_some_and(|photo| photo.gps.is_some()),
                    Albums => item.parent.as_deref() == photo_group,
                    People => self
                        .people
                        .iter()
                        .find(|person| Some(person.id.as_str()) == photo_group)
                        .is_some_and(|person| person.photos.contains(&item.id)),
                    _ => true,
                });
            let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (i, item) in all {
                let date = item
                    .photo
                    .as_ref()
                    .and_then(|p| p.taken.as_deref())
                    .or(item.date.as_deref());
                let key = date
                    .and_then(|date| date.get(..zoom.length()))
                    .unwrap_or("");
                groups.entry(key.into()).or_default().push(i);
            }
            if let Some(hits) = photo_hits {
                add(
                    "What's in the photos",
                    items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| hits.contains(&item.id))
                        .map(|(i, _)| i)
                        .collect(),
                    Layout::Poster,
                    false,
                    false,
                    true,
                );
            }
            for (date, indices) in groups.into_iter().rev() {
                add(
                    &date_label(&date),
                    indices,
                    Layout::Photos,
                    false,
                    false,
                    true,
                );
            }
            return sections;
        }
        match mode {
            Lists => add(
                list_label,
                collections(),
                Layout::Collection,
                false,
                false,
                false,
            ),
            Title => add(
                &format!("{wall_label} · {count}"),
                filtered(tops),
                layout,
                true,
                false,
                false,
            ),
            Recent => add(
                "Recently added",
                recent(tops, usize::MAX),
                layout,
                false,
                false,
                false,
            ),
            Unwatched => add(
                "Unwatched",
                tops.into_iter()
                    .filter(|&i| !self.watched(&items[i]))
                    .collect(),
                layout,
                false,
                false,
                false,
            ),
            NextUp => add("Next up", next_up(), Layout::Wide, false, false, true),
            Artists => add(
                "Artists",
                filtered(all("artist")),
                layout,
                true,
                false,
                false,
            ),
            Genres | Year => {
                let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for i in tops {
                    let item = &items[i];
                    let keys = match mode {
                        Genres if item.genres.is_empty() => vec!["No genre".into()],
                        Genres => item.genres.iter().map(|g| title_case(g)).collect(),
                        _ => vec![
                            item.year
                                .map(|year| format!("{}s", year / 10 * 10))
                                .unwrap_or_else(|| "Unknown year".into()),
                        ],
                    };
                    for key in keys {
                        groups.entry(key).or_default().push(i);
                    }
                }
                let mut groups: Vec<_> = groups.into_iter().collect();
                if mode == Year {
                    groups.sort_by_key(|(title, _)| {
                        std::cmp::Reverse(
                            title
                                .trim_end_matches('s')
                                .parse::<u32>()
                                .unwrap_or_default(),
                        )
                    });
                }
                for (title, indices) in groups {
                    add(&title, indices, layout, false, false, false);
                }
            }
            Home => match top {
                "movie" => {
                    let mut ongoing: Vec<_> = items
                        .iter()
                        .enumerate()
                        .filter_map(|(i, item)| {
                            let progress = self.progress.get(&item.id)?;
                            (item.file.is_some() && !progress.watched && progress.position > 0.0)
                                .then_some((i, progress.updated))
                        })
                        .collect();
                    ongoing.sort_by(|(_, a), (_, b)| b.total_cmp(a));
                    add(
                        "Continue watching",
                        ongoing.into_iter().map(|(i, _)| i).collect(),
                        layout,
                        false,
                        false,
                        true,
                    );
                    add(
                        "Recently added",
                        recent(tops.clone(), 14),
                        layout,
                        false,
                        true,
                        false,
                    );
                    add(
                        list_label,
                        collections(),
                        Layout::Collection,
                        false,
                        false,
                        false,
                    );
                    add("All movies", tops, layout, false, false, false);
                }
                "show" => {
                    add("Next up", next_up(), Layout::Wide, false, false, true);
                    add(
                        "Recently added",
                        recent(all("episode"), 14),
                        Layout::Wide,
                        false,
                        false,
                        false,
                    );
                    add(
                        list_label,
                        collections(),
                        Layout::Collection,
                        false,
                        false,
                        false,
                    );
                    add(
                        &format!("Shows · {count}"),
                        filtered(tops),
                        layout,
                        true,
                        false,
                        false,
                    );
                }
                "album" => {
                    add(
                        list_label,
                        collections(),
                        Layout::Collection,
                        false,
                        false,
                        false,
                    );
                    add(
                        "Recently added",
                        recent(tops.clone(), 14),
                        layout,
                        false,
                        false,
                        false,
                    );
                    add("Artists", all("artist"), layout, false, false, false);
                    add(
                        &format!("Albums · {count}"),
                        filtered(tops),
                        layout,
                        true,
                        false,
                        false,
                    );
                }
                "video" => {
                    add(
                        list_label,
                        collections(),
                        Layout::Collection,
                        false,
                        false,
                        false,
                    );
                    let mut months: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                    let mut tops = tops;
                    tops.sort_by_key(|&i| std::cmp::Reverse(items[i].added));
                    for i in tops {
                        let month = items[i]
                            .date
                            .as_deref()
                            .and_then(|date| date.get(..7))
                            .unwrap_or("");
                        months.entry(month.into()).or_default().push(i);
                    }
                    for (date, indices) in months.into_iter().rev() {
                        add(
                            &date_label(&date),
                            indices,
                            Layout::Wide,
                            false,
                            false,
                            true,
                        );
                    }
                }
                "ebook" => {
                    let mut reading = tops
                        .iter()
                        .copied()
                        .filter_map(|i| {
                            self.progress
                                .get(&items[i].id)
                                .filter(|progress| progress.position > 0.0)
                                .map(|progress| (i, progress.updated))
                        })
                        .collect::<Vec<_>>();
                    reading.sort_by(|a, b| b.1.total_cmp(&a.1));
                    add(
                        "Continue reading",
                        reading.into_iter().map(|(i, _)| i).collect(),
                        layout,
                        false,
                        true,
                        false,
                    );
                    add(
                        &format!("{wall_label} · {count}"),
                        filtered(tops),
                        layout,
                        count > 0,
                        false,
                        false,
                    );
                }
                "game" => {
                    add(
                        list_label,
                        collections(),
                        Layout::Collection,
                        false,
                        false,
                        false,
                    );
                    let mut systems = all("system");
                    systems.sort_by(title_order);
                    for i in systems {
                        let system = &items[i];
                        add(
                            &system.title,
                            self.ordered_children(system),
                            layout,
                            false,
                            true,
                            false,
                        );
                    }
                    add(
                        &format!("{wall_label} · {count}"),
                        filtered(tops),
                        layout,
                        true,
                        false,
                        false,
                    );
                }
                _ => {}
            },
            _ => {}
        }
        sections
    }
}

pub fn plural_count(count: usize, singular: &str) -> String {
    format!("{count} {singular}{}", if count == 1 { "" } else { "s" })
}

fn title_case(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn date_label(date: &str) -> String {
    match date.len() {
        10 => chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .ok()
            .map(|d| d.format("%a, %b %-d, %Y").to_string()),
        7 => chrono::NaiveDate::parse_from_str(&format!("{date}-01"), "%Y-%m-%d")
            .ok()
            .map(|d| d.format("%B %Y").to_string()),
        4 => Some(date.into()),
        _ => None,
    }
    .unwrap_or_else(|| "Undated".into())
}
