//! A small, key-free catalog of openly licensed Blender films and a series.

use stilla_plugin_api::services::{BoxFut, KeyNeed, ServiceCtx, ServiceInfo};
use stilla_plugin_api::streaming::{
    Browse, Category, Detail, Episode, Kind, Page, Playback, Season, StreamingProvider, Title,
};
use stilla_plugin_api::{Error, Result};

pub struct OpenMovies;

struct Pick {
    id: &'static str,
    title: &'static str,
    summary: &'static str,
    artwork: &'static str,
    source: &'static str,
    stream: Option<&'static str>,
}

const PICKS: [Pick; 3] = [
    Pick {
        id: "big-buck-bunny",
        title: "Big Buck Bunny",
        summary: "Three forest bullies pick on a gentle rabbit and learn how inventive he can be.",
        artwork: "https://media.w3.org/2010/05/bunny/poster.png",
        source: "https://studio.blender.org/films/big-buck-bunny/",
        stream: Some("https://media.w3.org/2010/05/bunny/movie.mp4"),
    },
    Pick {
        id: "caminandes",
        title: "Caminandes",
        summary: "Follow Koro, a stubborn guanaco braving the Patagonian wilds in three animated shorts.",
        artwork: "https://i.ytimg.com/vi/SkVqJ1SGeL0/hqdefault.jpg",
        source: "https://caminandes.com/",
        stream: None,
    },
    Pick {
        id: "sintel-trailer",
        title: "Sintel · Trailer",
        summary: "A young adventurer searches for a dragon she rescued. A preview of Blender’s fantasy short.",
        artwork: "https://media.w3.org/2010/05/sintel/poster.png",
        source: "https://studio.blender.org/films/sintel/",
        stream: Some("https://media.w3.org/2010/05/sintel/trailer.mp4"),
    },
];

impl Pick {
    fn title(&self) -> Title {
        Title {
            id: self.id.into(),
            title: self.title.into(),
            kind: if self.stream.is_some() {
                Kind::Video
            } else {
                Kind::Series
            },
            summary: self.summary.into(),
            byline: "Blender Open Movies".into(),
            artwork: Some(self.artwork.into()),
        }
    }

    fn category(&self) -> &'static str {
        if self.stream.is_some() {
            "films"
        } else {
            "series"
        }
    }

    fn detail(&self) -> Detail {
        let episodes = [
            ("Llama Drama", "JOhiWY7XmoY"),
            ("Gran Dillama", "Z4C82eyhwgU"),
            ("Llamigos", "SkVqJ1SGeL0"),
        ];
        Detail {
            title: self.title(),
            playback: self.stream.map(|url| Playback::Direct { url: url.into() }),
            seasons: if self.stream.is_some() {
                vec![]
            } else {
                vec![Season {
                    number: 1,
                    title: "Season 1".into(),
                    episodes: episodes
                        .iter()
                        .enumerate()
                        .map(|(index, (title, id))| Episode {
                            number: index as u32 + 1,
                            title: (*title).into(),
                            playback: super::youtube::playback(id, true),
                        })
                        .collect(),
                }]
            },
            source: Some(self.source.into()),
        }
    }
}

impl StreamingProvider for OpenMovies {
    fn info(&self) -> ServiceInfo {
        ServiceInfo {
            id: "open-movies",
            name: "Open Movies",
            description: "A curated sample of Creative Commons animation from Blender.",
            kinds: vec!["video", "series"],
            key: KeyNeed::None,
            key_help: "",
            homepage: "https://studio.blender.org/films/",
            default_enabled: true,
        }
    }

    fn categories(&self) -> Vec<Category> {
        vec![
            Category {
                id: "films",
                title: "Films & trailers",
            },
            Category {
                id: "series",
                title: "Series",
            },
        ]
    }

    fn browse(&self, _: ServiceCtx, browse: Browse) -> BoxFut<'_, Result<Page>> {
        Box::pin(async move {
            let query = browse.query.to_lowercase();
            let items = PICKS
                .iter()
                .filter(|pick| {
                    browse
                        .category
                        .as_deref()
                        .is_none_or(|category| pick.category() == category)
                })
                .filter(|pick| {
                    query.split_whitespace().all(|word| {
                        pick.title.to_lowercase().contains(word)
                            || pick.summary.to_lowercase().contains(word)
                    })
                })
                .map(Pick::title)
                .collect();
            Ok(Page { items, next: None })
        })
    }

    fn detail(&self, _: ServiceCtx, id: String) -> BoxFut<'_, Result<Detail>> {
        Box::pin(async move {
            PICKS
                .iter()
                .find(|pick| pick.id == id)
                .map(Pick::detail)
                .ok_or_else(|| Error::NotFound("open movie".into()))
        })
    }
}
