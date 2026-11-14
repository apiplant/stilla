//! `kanban` (doc 08): boards as `.kanban` YAML files (or `Name.kanban/`
//! folders), changed through operations applied on the server one at a
//! time per board, so concurrent editors never overwrite each other.
//!
//! Routes (under `/p/kanban`):
//! - `GET  /board?path=` → `{ board, etag }`
//! - `POST /op?path=` (`Op` or `{ "ops": [Op…] }`) → `{ board, etag, outcomes }`
//!
//! Other plugins use [`api`] (`KanbanApi` in doc 08).

pub mod diff;
pub mod model;
pub mod store;

use include_dir::{Dir, include_dir};
use ntex::web::{self, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::json;
use stilla_plugin_api::{
    AppState, Extracted, Extractor, FileHandler, Manifest, Plugin, Registrar, State, Template,
    error_response, path_param, request_workspace,
};

pub use model::{Board, Card, CardInput, CardPatch, Link, Op};

static UI: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../../web/plugins/kanban/dist");

pub struct Kanban;

/// The service other plugins call (doc 08 `KanbanApi`).
pub mod api {
    use std::sync::LazyLock;

    use stilla_plugin_api::{Actor, Caller, Error, Result, VfsPath, Workspace, actor, lock_file};
    use tokio::sync::broadcast;
    use uuid::Uuid;

    use crate::model::{Board, Card, CardInput, CardPatch, Op, Outcome};
    use crate::store;

    /// A card was moved to another column (`on_card_moved`).
    #[derive(Debug, Clone)]
    pub struct CardMoved {
        pub org: Uuid,
        pub board: VfsPath,
        pub card: String,
        pub from: String,
        pub to: String,
        /// The target column is a done column.
        pub done: bool,
    }

    static MOVES: LazyLock<broadcast::Sender<CardMoved>> =
        LazyLock::new(|| broadcast::channel(256).0);

    /// Hear about every card moved, on any board.
    pub fn on_card_moved() -> broadcast::Receiver<CardMoved> {
        MOVES.subscribe()
    }

    /// A card, with where it is.
    #[derive(Debug, Clone, serde::Serialize)]
    pub struct CardRef {
        pub board: String,
        pub id: String,
        pub title: String,
        pub column: String,
        pub column_name: String,
        pub done: bool,
        pub archived: bool,
    }

    pub async fn load(ws: &Workspace, board: &VfsPath) -> Result<Board> {
        Ok(store::load(ws, board).await?.board)
    }

    /// Apply operations to a board, atomically and in order.
    pub async fn apply(
        ws: &Workspace,
        board: &VfsPath,
        ops: Vec<Op>,
        actor: Actor<'_>,
    ) -> Result<(Board, String, Vec<Outcome>)> {
        apply_with_caller(ws, board, ops, actor, None).await
    }

    pub async fn apply_as(
        ws: &Workspace,
        board: &VfsPath,
        ops: Vec<Op>,
        caller: &Caller,
    ) -> Result<(Board, String, Vec<Outcome>)> {
        apply_with_caller(ws, board, ops, actor(caller, "kanban"), Some(caller)).await
    }

    async fn apply_with_caller(
        ws: &Workspace,
        board: &VfsPath,
        ops: Vec<Op>,
        actor: Actor<'_>,
        caller: Option<&Caller>,
    ) -> Result<(Board, String, Vec<Outcome>)> {
        let _held = lock_file(ws, board).await;
        let mut stored = store::load(ws, board).await?;
        let before = stored.board.clone();
        let by = stilla_plugin_api::user_handle(actor.user).await;
        let mut outcomes = Vec::new();
        for op in ops {
            let out = stored
                .board
                .apply(op, by.as_deref())
                .map_err(|e| Error::BadRequest(e.0))?;
            outcomes.push(out);
        }
        if stored.board != before {
            store::save(ws, board, &stored, &before, actor, caller).await?;
            for out in &outcomes {
                if let (Some(card), Some((from, to))) = (&out.card, &out.moved) {
                    let done = stored.board.columns.iter().any(|c| &c.id == to && c.done);
                    let _ = MOVES.send(CardMoved {
                        org: ws.org,
                        board: board.clone(),
                        card: card.clone(),
                        from: from.clone(),
                        to: to.clone(),
                        done,
                    });
                }
            }
        }
        let etag = store::load(ws, board).await?.etag;
        Ok((stored.board, etag, outcomes))
    }

    fn card_ref(path: &VfsPath, b: &Board, c: &Card, archived: bool) -> CardRef {
        CardRef {
            board: path.to_string(),
            id: c.id.clone(),
            title: c.title.clone(),
            column: c.column.clone(),
            column_name: b.column_name(&c.column),
            done: b.is_done(c),
            archived,
        }
    }

    pub async fn create_card(
        ws: &Workspace,
        board: &VfsPath,
        input: CardInput,
        actor: Actor<'_>,
    ) -> Result<CardRef> {
        let (b, _, out) = apply(ws, board, vec![Op::CreateCard(input)], actor).await?;
        let id = out[0].card.clone().unwrap_or_default();
        let card = b.card(&id).ok_or_else(|| Error::NotFound(id.clone()))?;
        Ok(card_ref(board, &b, card, false))
    }

    pub async fn create_card_as(
        ws: &Workspace,
        board: &VfsPath,
        input: CardInput,
        caller: &Caller,
    ) -> Result<CardRef> {
        let (board_data, _, outcomes) =
            apply_as(ws, board, vec![Op::CreateCard(input)], caller).await?;
        let id = outcomes[0].card.clone().unwrap_or_default();
        let card = board_data
            .card(&id)
            .ok_or_else(|| Error::NotFound(id.clone()))?;
        Ok(card_ref(board, &board_data, card, false))
    }

    pub async fn update(
        ws: &Workspace,
        board: &VfsPath,
        id: &str,
        patch: CardPatch,
        actor: Actor<'_>,
    ) -> Result<CardRef> {
        let op = Op::UpdateCard {
            id: id.into(),
            patch,
        };
        let (b, _, _) = apply(ws, board, vec![op], actor).await?;
        let card = b.card(id).ok_or_else(|| Error::NotFound(id.into()))?;
        Ok(card_ref(board, &b, card, false))
    }

    /// Cards with a link whose ref starts with `prefix`.
    pub async fn find_by_link(
        ws: &Workspace,
        board: &VfsPath,
        prefix: &str,
    ) -> Result<Vec<CardRef>> {
        let b = load(ws, board).await?;
        let hit = |c: &&Card| c.links.iter().any(|l| l.reference.starts_with(prefix));
        Ok(b.cards
            .iter()
            .filter(hit)
            .map(|c| card_ref(board, &b, c, false))
            .chain(
                b.archive
                    .iter()
                    .filter(hit)
                    .map(|c| card_ref(board, &b, c, true)),
            )
            .collect())
    }

    /// Cards by id (for live status), archived ones included.
    pub async fn cards(ws: &Workspace, board: &VfsPath, ids: &[String]) -> Result<Vec<CardRef>> {
        let b = load(ws, board).await?;
        Ok(ids
            .iter()
            .filter_map(|id| {
                b.card(id)
                    .map(|c| card_ref(board, &b, c, false))
                    .or_else(|| {
                        b.archive
                            .iter()
                            .find(|c| &c.id == id)
                            .map(|c| card_ref(board, &b, c, true))
                    })
            })
            .collect())
    }
}

async fn get_board(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    let (_, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = match path_param(&req) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    match store::load(&ws, &path).await {
        Ok(s) => HttpResponse::Ok().json(&json!({ "board": s.board, "etag": s.etag })),
        Err(e) => error_response(e),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OpBody {
    Many { ops: Vec<Op> },
    One(Box<Op>),
}

async fn post_op(
    state: State<AppState>,
    req: HttpRequest,
    body: ntex::util::Bytes,
) -> HttpResponse {
    let (caller, ws) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let path = match path_param(&req) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    let ops = match serde_json::from_slice::<OpBody>(&body) {
        Ok(OpBody::Many { ops }) => ops,
        Ok(OpBody::One(op)) => vec![*op],
        Err(e) => {
            return error_response(stilla_plugin_api::Error::BadRequest(format!(
                "not an operation: {e}"
            )));
        }
    };
    match api::apply_as(&ws, &path, ops, &caller).await {
        Ok((board, etag, outcomes)) => {
            HttpResponse::Ok().json(&json!({ "board": board, "etag": etag, "outcomes": outcomes }))
        }
        Err(e) => error_response(e),
    }
}

/// Search sees every card: `STL-12 Implement the VFS`.
struct BoardExtractor;

impl Extractor for BoardExtractor {
    fn matches(&self, name: &str, _mime: &str) -> bool {
        name.to_ascii_lowercase().ends_with(".kanban")
    }

    fn extract(&self, _name: &str, bytes: &[u8]) -> Option<Extracted> {
        let board = Board::parse(bytes).ok()?;
        let mut text = board.title.clone();
        let mut links = Vec::new();
        for c in board.cards.iter().chain(&board.archive) {
            text.push_str(&format!("\n{} {}\n{}", c.id, c.title, c.description));
            for l in &c.links {
                if let Some(id) = l
                    .reference
                    .strip_prefix("stilla://f/")
                    .and_then(|r| uuid::Uuid::parse_str(r.split(['/', '#']).next()?).ok())
                {
                    links.push(id);
                }
            }
        }
        Some(Extracted { text, links })
    }
}

static NEW_BOARD: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| {
    // No id: each board gets its own when first changed.
    let mut b = Board::new("Untitled board", "CARD");
    b.id.clear();
    b.to_yaml()
});

impl Plugin for Kanban {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: "kanban",
            name: "Kanban",
            version: env!("CARGO_PKG_VERSION"),
            api: stilla_plugin_api::API_VERSION,
        }
    }

    fn register(&self, r: &mut Registrar) {
        r.file_handler(FileHandler {
            id: "kanban.board".into(),
            name: "Kanban board".into(),
            mimes: vec![
                "application/vnd.stilla.kanban+yaml".into(),
                "inode/x-stilla-kanban".into(),
            ],
            extensions: vec!["kanban".into()],
            priority: 20,
            edits: true,
            immersive: false,
        })
        .routes(|cfg| {
            cfg.route("/board", web::get().to(get_board));
            cfg.route("/op", web::post().to(post_op));
        })
        .extractor(BoardExtractor)
        .differ(diff::BoardDiffer)
        .template(Template {
            id: "kanban.board".into(),
            label: "Kanban board".into(),
            file_name: "Untitled.kanban".into(),
            content: NEW_BOARD.as_slice(),
        })
        .ui(&UI);
    }
}
