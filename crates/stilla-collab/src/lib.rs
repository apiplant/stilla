//! Real-time co-editing (doc 07, M2): one Yjs room per open file, spoken to
//! over WebSocket with the y-websocket protocol (sync + awareness), and kept
//! in step with the plain file on disk.
//!
//! - The first editor to open a file loads it into the room through the
//!   plugin's [`CollabCodec`]; later ones sync from the room.
//! - Edits are saved back to the file through [`stilla_platform::Files`]
//!   (so they are versioned, coalesced per author, indexed and announced),
//!   a moment after typing pauses, and when the last editor leaves.
//! - An edit to the file made elsewhere while the room is open: a room with
//!   nothing unsaved reloads from the file and every editor follows; a room
//!   with unsaved edits keeps them and saves over it (the other content is
//!   in the history, captured by the watcher).
//! - The room's Yjs state is kept next to the data (`<data_dir>/.stilla/
//!   collab/<file id>.y`) with the etag of the file it was saved as: reopened
//!   on an unchanged file (after the last editor left, or a restart), the
//!   room has the same history as before, so an editor that reconnects with
//!   its old state merges into it instead of adding a second copy.
//! - An editor whose state comes from another history (the file was
//!   reloaded while it was away) is refused with close code [`STALE`]; it
//!   starts over from the room.
//! - Renames follow the file's stable id; deleting the file closes the room.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use stilla_core::{FsEvent, VfsPath};
use stilla_platform::{Actor, OrgEvent, Stilla, Workspace};
use stilla_plugin_api::CollabCodec;
use stilla_vfs::WriteOpts;
use tokio::sync::mpsc;
use uuid::Uuid;
use yrs::block::ClientID;
use yrs::sync::{Awareness, Message, SyncMessage};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{ReadTxn, Transact, Update};

pub mod ws;

/// Save this long after the last edit.
const SAVE_AFTER: Duration = Duration::from_millis(1200);
/// …but at least this often while edits keep coming.
const SAVE_AT_LEAST: Duration = Duration::from_secs(8);

/// WebSocket close code for an editor whose document is from another
/// history than the room's: it must reconnect with a fresh document.
pub const STALE: u16 = 4409;

/// A connection's outbox: binary y-websocket messages.
pub type Outbox = mpsc::UnboundedSender<Vec<u8>>;

/// Finds the codec for a file, by name and MIME type (the plugin registry).
pub type CodecFor = dyn Fn(&str, &str) -> Option<Arc<dyn CollabCodec>> + Send + Sync;

struct Client {
    outbox: Outbox,
    user: Option<Uuid>,
    /// Awareness client ids this connection announced, removed when it goes.
    awareness_ids: HashSet<ClientID>,
    /// Refused (another history): its updates are ignored.
    stale: bool,
}

/// One open document.
pub struct Room {
    pub org: Uuid,
    pub file_id: Uuid,
    ws: Arc<Workspace>,
    path: Mutex<VfsPath>,
    codec: Arc<dyn CollabCodec>,
    awareness: Mutex<Awareness>,
    clients: Mutex<HashMap<u64, Client>>,
    /// The file as last read or written, and its etag.
    last: Mutex<(Vec<u8>, String)>,
    dirty: AtomicBool,
    /// Who made the latest edit (the author of the next version).
    last_editor: Mutex<Option<Uuid>>,
    save_kick: tokio::sync::Notify,
    closed: AtomicBool,
    /// Where the room's Yjs state is kept between openings.
    state_file: std::path::PathBuf,
}

impl Room {
    pub fn path(&self) -> VfsPath {
        self.path.lock().expect("room path").clone()
    }

    fn doc(&self) -> yrs::Doc {
        self.awareness.lock().expect("awareness").doc().clone()
    }

    fn send_all(&self, msg: &[u8], except: Option<u64>) {
        let clients = self.clients.lock().expect("clients");
        for (id, c) in clients.iter() {
            if Some(*id) != except {
                let _ = c.outbox.send(msg.to_vec());
            }
        }
    }

    /// The messages a new connection gets: the server's state vector (so
    /// the client sends what the server lacks) and everyone's presence.
    pub fn greeting(&self) -> Vec<Vec<u8>> {
        let awareness = self.awareness.lock().expect("awareness");
        let sv = awareness.doc().transact().state_vector();
        let mut out = vec![Message::Sync(SyncMessage::SyncStep1(sv)).encode_v1()];
        if let Ok(update) = awareness.update()
            && !update.clients.is_empty()
        {
            out.push(Message::Awareness(update).encode_v1());
        }
        out
    }

    /// Handle one binary message from connection `conn`; returns the replies
    /// for that connection.
    pub fn receive(&self, conn: u64, bytes: &[u8]) -> Vec<Vec<u8>> {
        let msg = match Message::decode_v1(bytes) {
            Ok(m) => m,
            Err(e) => {
                tracing::debug!(error = %e, "undecodable collab message");
                return Vec::new();
            }
        };
        match msg {
            Message::Sync(SyncMessage::SyncStep1(sv)) => {
                let doc = self.doc();
                // An editor that already has content must share history
                // with the room; otherwise merging would duplicate it all.
                if foreign_history(&doc.transact().state_vector(), &sv) {
                    if let Some(c) = self.clients.lock().expect("clients").get_mut(&conn) {
                        c.stale = true;
                    }
                    tracing::info!(file = %self.file_id, "an editor with another history reconnected; asking it to reload");
                    // An empty message is the writer's cue to close.
                    return vec![Vec::new()];
                }
                let update = doc.transact().encode_state_as_update_v1(&sv);
                vec![Message::Sync(SyncMessage::SyncStep2(update)).encode_v1()]
            }
            Message::Sync(SyncMessage::SyncStep2(update))
            | Message::Sync(SyncMessage::Update(update)) => {
                if self
                    .clients
                    .lock()
                    .expect("clients")
                    .get(&conn)
                    .is_none_or(|c| c.stale)
                {
                    return Vec::new();
                }
                let Ok(decoded) = Update::decode_v1(&update) else {
                    return Vec::new();
                };
                let doc = self.doc();
                let before = doc.transact().state_vector();
                let applied = {
                    let mut txn = doc.transact_mut();
                    txn.apply_update(decoded).is_ok()
                };
                // A client answers the handshake with an update that holds
                // nothing new. That is not an edit: marking the room dirty
                // for it would save over an outside edit that lands in the
                // next second.
                if applied && doc.transact().state_vector() != before {
                    // Relay as an update to everyone else.
                    self.send_all(
                        &Message::Sync(SyncMessage::Update(update)).encode_v1(),
                        Some(conn),
                    );
                    let editor = self
                        .clients
                        .lock()
                        .expect("clients")
                        .get(&conn)
                        .and_then(|c| c.user);
                    *self.last_editor.lock().expect("editor") = editor;
                    self.dirty.store(true, Ordering::SeqCst);
                    self.save_kick.notify_one();
                }
                Vec::new()
            }
            Message::Awareness(update) => {
                let ids: Vec<ClientID> = update.clients.keys().copied().collect();
                if let Some(c) = self.clients.lock().expect("clients").get_mut(&conn) {
                    c.awareness_ids.extend(ids);
                }
                let _ = self
                    .awareness
                    .lock()
                    .expect("awareness")
                    .apply_update(update.clone());
                self.send_all(&Message::Awareness(update).encode_v1(), Some(conn));
                Vec::new()
            }
            Message::AwarenessQuery => {
                let awareness = self.awareness.lock().expect("awareness");
                match awareness.update() {
                    Ok(update) => vec![Message::Awareness(update).encode_v1()],
                    Err(_) => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn join(&self, conn: u64, outbox: Outbox, user: Option<Uuid>) {
        self.clients.lock().expect("clients").insert(
            conn,
            Client {
                outbox,
                user,
                awareness_ids: HashSet::new(),
                stale: false,
            },
        );
    }

    /// A connection went away: forget its presence, tell the others.
    fn leave(&self, conn: u64) -> usize {
        let mut clients = self.clients.lock().expect("clients");
        let Some(client) = clients.remove(&conn) else {
            return clients.len();
        };
        let left = clients.len();
        drop(clients);
        if !client.awareness_ids.is_empty() {
            let mut awareness = self.awareness.lock().expect("awareness");
            for id in &client.awareness_ids {
                awareness.remove_state(*id);
            }
            let ids: Vec<ClientID> = client.awareness_ids.iter().copied().collect();
            if let Ok(update) = awareness.update_with_clients(ids) {
                drop(awareness);
                self.send_all(&Message::Awareness(update).encode_v1(), None);
            }
        }
        left
    }

    /// Write the document to its file if it changed.
    async fn save(&self, files: &stilla_platform::Files) -> stilla_core::Result<()> {
        if !self.dirty.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let path = self.path();
        let (previous, etag) = self.last.lock().expect("last").clone();
        let bytes = self.codec.save(&self.doc(), path.name(), &previous);
        if bytes == previous {
            return Ok(());
        }
        let user = *self.last_editor.lock().expect("editor");
        let actor = Actor {
            user,
            source: "collab",
        };
        // Conditional on the file being as last seen; if it changed under
        // us, keep the room's edits (the other content is in the history).
        let opts = WriteOpts {
            if_match: (!etag.is_empty()).then_some(etag),
            ..Default::default()
        };
        let meta = match files.write_all(&self.ws, &path, &bytes, opts, actor).await {
            Err(stilla_core::Error::PreconditionFailed(_)) => {
                tracing::info!(%path, "file changed while being edited; the editors' version wins (the other is in history)");
                files
                    .write_all(&self.ws, &path, &bytes, WriteOpts::default(), actor)
                    .await?
            }
            other => other?,
        };
        let etag = meta.etag.clone();
        *self.last.lock().expect("last") = (bytes, meta.etag);
        self.persist(&etag).await;
        Ok(())
    }

    /// Keep the Yjs state with the etag of the file it matches.
    async fn persist(&self, etag: &str) {
        let state = self
            .doc()
            .transact()
            .encode_state_as_update_v1(&yrs::StateVector::default());
        let mut out = Vec::with_capacity(state.len() + etag.len() + 1);
        out.extend_from_slice(etag.as_bytes());
        out.push(b'\n');
        out.extend_from_slice(&state);
        if let Some(dir) = self.state_file.parent() {
            let _ = tokio::fs::create_dir_all(dir).await;
        }
        let tmp = self.state_file.with_extension("y.tmp");
        if tokio::fs::write(&tmp, &out).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &self.state_file).await;
        }
    }

    /// The file changed outside the room. Reload if nothing is unsaved.
    async fn external_change(&self) {
        let path = self.path();
        let Ok(meta) = self.ws.fs.stat(&path).await else {
            return;
        };
        if meta.etag == self.last.lock().expect("last").1 {
            return; // our own write
        }
        if self.dirty.load(Ordering::SeqCst) {
            self.save_kick.notify_one();
            return;
        }
        let Ok(host) = self.ws.fs.host_path(&path).await else {
            return;
        };
        let Ok(bytes) = tokio::fs::read(&host).await else {
            return;
        };
        // Our own save, announced before we noted its etag; or a write of
        // what the room already holds.
        if bytes == self.codec.save(&self.doc(), path.name(), &bytes) {
            *self.last.lock().expect("last") = (bytes, meta.etag.clone());
            self.persist(&meta.etag).await;
            return;
        }
        // Load into a fresh document, then send everyone the difference as
        // one update: their editors follow.
        let doc = self.doc();
        let before = doc.transact().state_vector();
        self.codec.load(&doc, path.name(), &bytes);
        let update = doc.transact().encode_state_as_update_v1(&before);
        self.send_all(
            &Message::Sync(SyncMessage::Update(update)).encode_v1(),
            None,
        );
        self.persist(&meta.etag).await;
        *self.last.lock().expect("last") = (bytes, meta.etag);
        tracing::info!(%path, "reloaded an open document after an outside edit");
    }
}

/// Whether an editor's document (by its state vector) has content but
/// none of it from the room's history: merging the two would put
/// everything in twice.
pub fn foreign_history(room: &yrs::StateVector, editor: &yrs::StateVector) -> bool {
    let has = |sv: &yrs::StateVector| sv.iter().any(|(_, clock)| *clock > 0);
    has(room)
        && has(editor)
        && !editor
            .iter()
            .any(|(client, clock)| *clock > 0 && room.get(client) > 0)
}

/// Every open room.
#[derive(Clone)]
pub struct Collab {
    stilla: Arc<Stilla>,
    codecs: Arc<CodecFor>,
    rooms: Arc<tokio::sync::Mutex<HashMap<Uuid, Arc<Room>>>>,
    next_conn: Arc<AtomicU64>,
}

impl Collab {
    pub fn new(
        stilla: Arc<Stilla>,
        codecs: impl Fn(&str, &str) -> Option<Arc<dyn CollabCodec>> + Send + Sync + 'static,
    ) -> Collab {
        let collab = Collab {
            stilla,
            codecs: Arc::new(codecs),
            rooms: Arc::default(),
            next_conn: Arc::new(AtomicU64::new(1)),
        };
        tokio::spawn(collab.clone().follow_files());
        collab
    }

    /// Whether a file can be co-edited.
    pub fn supports(&self, name: &str, mime: &str) -> bool {
        (self.codecs)(name, mime).is_some()
    }

    /// The room for a file (by its stable id), opened and loaded if needed.
    pub async fn open(&self, ws: Arc<Workspace>, file_id: Uuid) -> stilla_core::Result<Arc<Room>> {
        let mut rooms = self.rooms.lock().await;
        if let Some(room) = rooms
            .get(&file_id)
            .filter(|r| r.org == ws.org && !r.closed.load(Ordering::SeqCst))
        {
            return Ok(room.clone());
        }
        let path = self
            .stilla
            .files
            .db
            .file_path(ws.org, file_id)
            .await?
            .ok_or_else(|| stilla_core::Error::NotFound(format!("file {file_id}")))?;
        let path = VfsPath::parse(&path)?;
        let meta = ws.fs.stat(&path).await?;
        let codec = (self.codecs)(path.name(), &meta.mime)
            .ok_or_else(|| stilla_core::Error::BadRequest(format!("{path} cannot be co-edited")))?;
        let host = ws.fs.host_path(&path).await?;
        let bytes = tokio::fs::read(&host).await?;
        let doc = stilla_docmodel::ydoc::new_doc();
        let state_file = self
            .stilla
            .data_dir
            .join(stilla_core::INTERNAL_DIR)
            .join("collab")
            .join(format!("{file_id}.y"));
        // The same history as last time if the file is as the room left it.
        let restored = tokio::fs::read(&state_file)
            .await
            .ok()
            .and_then(|saved| {
                let nl = saved.iter().position(|b| *b == b'\n')?;
                (saved[..nl] == *meta.etag.as_bytes())
                    .then(|| Update::decode_v1(&saved[nl + 1..]).ok())
                    .flatten()
            })
            .is_some_and(|update| doc.transact_mut().apply_update(update).is_ok());
        if !restored {
            codec.load(&doc, path.name(), &bytes);
        }
        let room = Arc::new(Room {
            org: ws.org,
            file_id,
            ws: ws.clone(),
            path: Mutex::new(path),
            codec,
            awareness: Mutex::new(Awareness::new(doc)),
            clients: Mutex::default(),
            last: Mutex::new((bytes, meta.etag)),
            dirty: AtomicBool::new(false),
            last_editor: Mutex::default(),
            save_kick: tokio::sync::Notify::new(),
            closed: AtomicBool::new(false),
            state_file,
        });
        if !restored {
            let etag = room.last.lock().expect("last").1.clone();
            room.persist(&etag).await;
        }
        tokio::spawn(saver(room.clone(), self.stilla.clone()));
        rooms.insert(file_id, room.clone());
        Ok(room)
    }

    pub fn connection_id(&self) -> u64 {
        self.next_conn.fetch_add(1, Ordering::Relaxed)
    }

    pub fn join(&self, room: &Room, conn: u64, outbox: Outbox, user: Option<Uuid>) {
        room.join(conn, outbox, user);
    }

    /// A connection left; the last one out saves and closes the room.
    pub async fn leave(&self, room: &Arc<Room>, conn: u64) {
        if room.leave(conn) > 0 {
            return;
        }
        if let Err(e) = room.save(&self.stilla.files).await {
            tracing::error!(path = %room.path(), error = %e, "could not save a document");
        }
        let mut rooms = self.rooms.lock().await;
        // Someone may have joined while saving.
        if room.clients.lock().expect("clients").is_empty() {
            room.closed.store(true, Ordering::SeqCst);
            room.save_kick.notify_one();
            rooms.remove(&room.file_id);
        }
    }

    /// Follow renames, deletions and outside edits of open files.
    async fn follow_files(self) {
        let mut rx = self.stilla.files.subscribe();
        loop {
            let OrgEvent { org, event } = match rx.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            let rooms: Vec<Arc<Room>> = self
                .rooms
                .lock()
                .await
                .values()
                .filter(|r| r.org == org)
                .cloned()
                .collect();
            for room in rooms {
                let path = room.path();
                match &event {
                    FsEvent::Moved { from, to } if path.starts_with(from) => {
                        let rest = &path.as_str()[from.as_str().len()..];
                        if let Ok(new) = VfsPath::parse(&format!("{to}{rest}")) {
                            *room.path.lock().expect("room path") = new;
                        }
                    }
                    FsEvent::Deleted { path: gone } if path.starts_with(gone) => {
                        room.closed.store(true, Ordering::SeqCst);
                        // Closing every connection makes editors show the
                        // file is gone (they reconnect and get a 404).
                        room.clients.lock().expect("clients").clear();
                        self.rooms.lock().await.remove(&room.file_id);
                    }
                    FsEvent::Modified { path: changed } if *changed == path => {
                        room.external_change().await
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Save a room's edits a moment after typing pauses (and at least every few
/// seconds while it does not), until the room closes.
async fn saver(room: Arc<Room>, stilla: Arc<Stilla>) {
    loop {
        room.save_kick.notified().await;
        if room.closed.load(Ordering::SeqCst) {
            return;
        }
        let started = tokio::time::Instant::now();
        // Wait for a pause, but not forever.
        loop {
            tokio::select! {
                _ = room.save_kick.notified() => {
                    if room.closed.load(Ordering::SeqCst) { return; }
                    if started.elapsed() >= SAVE_AT_LEAST { break; }
                }
                _ = tokio::time::sleep(SAVE_AFTER) => break,
            }
        }
        if let Err(e) = room.save(&stilla.files).await {
            tracing::error!(path = %room.path(), error = %e, "could not save a document");
            room.dirty.store(true, Ordering::SeqCst);
        }
    }
}

/// For tests: the bytes a room would write now.
pub fn render(room: &Room) -> Vec<u8> {
    let path = room.path();
    let previous = room.last.lock().expect("last").0.clone();
    room.codec.save(&room.doc(), path.name(), &previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::{GetString, Text};

    fn doc_with(text: &str) -> yrs::Doc {
        let doc = yrs::Doc::new();
        let t = doc.get_or_insert_text("t");
        t.insert(&mut doc.transact_mut(), 0, text);
        doc
    }

    #[test]
    fn refuses_only_editors_from_another_history() {
        let room = doc_with("hello");
        let sv = |d: &yrs::Doc| d.transact().state_vector();
        // A new editor (empty) and one that synced with the room are fine.
        assert!(!foreign_history(&sv(&room), &sv(&yrs::Doc::new())));
        let editor = yrs::Doc::new();
        let all = room
            .transact()
            .encode_state_as_update_v1(&Default::default());
        editor
            .transact_mut()
            .apply_update(Update::decode_v1(&all).unwrap())
            .unwrap();
        // …even with edits of its own made while away.
        let t = editor.get_or_insert_text("t");
        t.insert(&mut editor.transact_mut(), 5, "!");
        assert!(!foreign_history(&sv(&room), &sv(&editor)));
        // The same file loaded again elsewhere is another history: merging
        // it would read "hellohello".
        let reloaded = doc_with("hello");
        assert!(foreign_history(&sv(&reloaded), &sv(&editor)));
        let merged = doc_with("hello");
        let theirs = editor
            .transact()
            .encode_state_as_update_v1(&Default::default());
        merged
            .transact_mut()
            .apply_update(Update::decode_v1(&theirs).unwrap())
            .unwrap();
        let text = merged.get_or_insert_text("t");
        assert_eq!(text.get_string(&merged.transact()).len(), 11);
    }
}
