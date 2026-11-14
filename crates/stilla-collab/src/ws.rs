//! `GET /api/collab/{file_id}?ws=<org>`: the y-websocket endpoint.

use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};

use ntex::service::{Ctx, Service};
use ntex::web::{self, HttpRequest, HttpResponse, ws};
use stilla_plugin_api::{
    AppState, Caller, State, error_response, folder_passwords::Check, request_workspace,
};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{Collab, Room};

static COLLAB: OnceLock<Collab> = OnceLock::new();

/// Set the rooms before serving.
pub fn install(collab: Collab) {
    let _ = COLLAB.set(collab);
}

pub fn collab() -> &'static Collab {
    COLLAB
        .get()
        .expect("stilla_collab::ws::install was not called")
}

/// One editor's connection.
struct Conn {
    room: Arc<Room>,
    id: u64,
    outbox: crate::Outbox,
    inbox: RefCell<Option<mpsc::UnboundedReceiver<Vec<u8>>>>,
    started: Cell<bool>,
    /// Sees the document and others' cursors, cannot change it (doc 12).
    read_only: bool,
    caller: Option<Caller>,
}

async fn unlocked(room: &Room, caller: Option<&Caller>) -> bool {
    match Check::load(room.org, caller).await {
        Ok(check) => check.require(&room.path()).await.is_ok(),
        Err(_) => false,
    }
}

/// A y-protocol sync step 2 or update: a change to the document.
fn is_edit(bytes: &[u8]) -> bool {
    bytes.first() == Some(&0) && matches!(bytes.get(1), Some(1) | Some(2))
}

impl Service<ws::WsSink, ws::Frame> for Conn {
    type Res = Option<ws::Message>;
    type Error = std::io::Error;

    async fn call(
        &self,
        frame: ws::Frame,
        ctx: Ctx<'_, Self, ws::WsSink>,
    ) -> Result<Self::Res, Self::Error> {
        if !self.started.replace(true) {
            // Start the writer: everything for this connection (replies,
            // other editors' updates, presence) goes out through it.
            let sink = ctx.st().clone();
            let mut inbox = self.inbox.borrow_mut().take().expect("inbox");
            for greeting in self.room.greeting() {
                let _ = self.outbox.send(greeting);
            }
            let room = self.room.clone();
            let caller = self.caller.clone();
            ntex::rt::spawn(async move {
                while let Some(bytes) = inbox.recv().await {
                    if bytes.is_empty() || !unlocked(&room, caller.as_ref()).await {
                        let _ = sink
                            .send(ws::Message::Close(Some(ws::CloseReason {
                                code: ws::CloseCode::Other(crate::STALE),
                                description: Some("stale document".into()),
                            })))
                            .await;
                        break;
                    }
                    if sink.send(ws::Message::Binary(bytes.into())).await.is_err() {
                        break;
                    }
                }
            });
        }
        if let ws::Frame::Binary(bytes) = frame {
            if !unlocked(&self.room, self.caller.as_ref()).await {
                let _ = self.outbox.send(Vec::new());
                return Ok(None);
            }
            if self.read_only && is_edit(&bytes) {
                return Ok(None);
            }
            for reply in self.room.receive(self.id, &bytes) {
                let _ = self.outbox.send(reply);
            }
        }
        // Pings and closes are answered by the dispatcher.
        Ok(None)
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        let (room, id) = (self.room.clone(), self.id);
        ntex::rt::spawn(async move { collab().leave(&room, id).await });
    }
}

/// A browser only connects from the page's own origin: refuse others, so a
/// third-party page cannot open a socket with the user's cookie.
fn same_origin(req: &HttpRequest) -> bool {
    let Some(origin) = req.headers().get("origin").and_then(|v| v.to_str().ok()) else {
        return true; // not a browser
    };
    let host = req
        .headers()
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    origin.split("://").nth(1).is_some_and(|o| o == host)
}

async fn connect(state: State<AppState>, req: HttpRequest) -> HttpResponse {
    if !same_origin(&req) {
        return error_response(stilla_core::Error::Forbidden(
            "cross-origin websocket".into(),
        ));
    }
    let (caller, ws_) = match request_workspace(&state, &req).await {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let Some(file_id) = req
        .match_info()
        .get("file_id")
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return error_response(stilla_core::Error::NotFound("document".into()));
    };
    // Who may open it, and whether they may change it (doc 12).
    let Some(path) = stilla_plugin_api::host()
        .files
        .db
        .file_path(ws_.org, file_id)
        .await
        .ok()
        .flatten()
        .and_then(|p| stilla_core::VfsPath::parse(&p).ok())
    else {
        return error_response(stilla_core::Error::NotFound("document".into()));
    };
    let access = stilla_plugin_api::access::access(&caller, ws_.org, &path).await;
    if access == stilla_plugin_api::access::Access::None {
        return error_response(stilla_core::Error::NotFound("document".into()));
    }
    join(
        &req,
        ws_,
        file_id,
        access < stilla_plugin_api::access::Access::Write,
        Some(caller),
    )
    .await
}

/// Join a document's room on this websocket request: as `user` (none for a
/// guest with a share link), read-only or not. Access is the caller's to
/// check; this is shared by `/api/collab` and edit share links.
pub async fn join(
    req: &HttpRequest,
    ws_: std::sync::Arc<stilla_plugin_api::Workspace>,
    file_id: Uuid,
    read_only: bool,
    caller: Option<Caller>,
) -> HttpResponse {
    if !same_origin(req) {
        return error_response(stilla_core::Error::Forbidden(
            "cross-origin websocket".into(),
        ));
    }
    let room = match collab().open(ws_, file_id).await {
        Ok(room) => room,
        Err(e) => return error_response(e),
    };
    let id = collab().connection_id();
    let (outbox, inbox) = mpsc::unbounded_channel();
    collab().join(
        &room,
        id,
        outbox.clone(),
        caller.as_ref().and_then(|caller| caller.user_id()),
    );
    let conn = Conn {
        room,
        id,
        outbox,
        inbox: RefCell::new(Some(inbox)),
        started: Cell::new(false),
        read_only,
        caller,
    };
    if let Err(e) = ws::start(req, None, conn).await {
        tracing::debug!(error = ?e, "collab connection ended");
    }
    HttpResponse::Ok().build()
}

pub fn routes(cfg: &mut web::ServiceConfig<apiplant_server::Shared>) {
    cfg.route("/api/collab/{file_id}", web::get().to(connect));
}
