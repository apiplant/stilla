//! Where a board lives: one `.kanban` file, or a `Name.kanban/` folder with
//! `board.yaml` and one `cards/<ID>.md` per card (front matter + the
//! description as Markdown), which diffs better in git (doc 08).

use stilla_plugin_api::{
    Actor, Caller, Error, VfsPath, Workspace, read_file, write_file, write_file_as,
};

use crate::model::{Board, Card};

pub const BOARD_FILE: &str = "board.yaml";

/// A loaded board and how to write it back.
pub struct Stored {
    pub board: Board,
    pub etag: String,
    folder: bool,
}

fn bad(e: crate::model::OpError) -> Error {
    Error::BadRequest(e.0)
}

/// Whether `path` is the folder form.
pub async fn is_folder(ws: &Workspace, path: &VfsPath) -> bool {
    matches!(ws.fs.stat(path).await, Ok(m) if m.kind == stilla_plugin_api::FileKind::Dir)
}

/// A card file: YAML front matter, then the description.
pub fn card_to_md(card: &Card) -> Vec<u8> {
    let mut front = card.clone();
    let body = std::mem::take(&mut front.description);
    let yaml = serde_yaml_ng::to_string(&front).unwrap_or_default();
    let mut out = format!("---\n{yaml}---\n");
    if !body.is_empty() {
        out.push('\n');
        out.push_str(&body);
        if !body.ends_with('\n') {
            out.push('\n');
        }
    }
    out.into_bytes()
}

pub fn card_from_md(text: &str) -> Option<Card> {
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---\n").map(|i| (i + 1, i + 5)).or_else(|| {
        rest.ends_with("\n---")
            .then(|| (rest.len() - 3, rest.len()))
    })?;
    let mut card: Card = serde_yaml_ng::from_str(&rest[..end.0]).ok()?;
    card.description = rest[end.1..].trim_start_matches('\n').to_string();
    Some(card)
}

pub async fn load(ws: &Workspace, path: &VfsPath) -> stilla_plugin_api::Result<Stored> {
    if !is_folder(ws, path).await {
        let (bytes, meta) = read_file(ws, path).await?;
        return Ok(Stored {
            board: Board::parse(&bytes).map_err(bad)?,
            etag: meta.etag,
            folder: false,
        });
    }
    let (bytes, meta) = read_file(ws, &path.join(BOARD_FILE)?).await?;
    let mut board = Board::parse(&bytes).map_err(bad)?;
    let mut etag = meta.etag;
    let cards_dir = path.join("cards")?;
    if let Ok(host) = ws.fs.host_path(&cards_dir).await
        && let Ok(mut dir) = tokio::fs::read_dir(host).await
    {
        let mut files = Vec::new();
        while let Ok(Some(entry)) = dir.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") {
                files.push(name);
            }
        }
        files.sort();
        for name in files {
            let (bytes, meta) = read_file(ws, &cards_dir.join(&name)?).await?;
            etag.push_str(&meta.etag);
            match card_from_md(&String::from_utf8_lossy(&bytes)) {
                Some(card) if card.archived() => board.archive.push(card.unarchived()),
                Some(card) => board.cards.push(card),
                None => tracing::warn!(%name, "skipping a card file that does not parse"),
            }
        }
    }
    board.normalize();
    Ok(Stored {
        board,
        etag: short(&etag),
        folder: true,
    })
}

fn short(s: &str) -> String {
    if s.len() <= 32 {
        return s.to_string();
    }
    // Several etags folded into one.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

async fn save_file(
    ws: &Workspace,
    path: &VfsPath,
    bytes: &[u8],
    actor: Actor<'_>,
    caller: Option<&Caller>,
) -> stilla_plugin_api::Result<()> {
    match caller {
        Some(caller) => write_file_as(ws, path, bytes, caller, "kanban").await?,
        None => write_file(ws, path, bytes, actor).await?,
    };
    Ok(())
}

/// Write back what changed since `before`.
pub async fn save(
    ws: &Workspace,
    path: &VfsPath,
    stored: &Stored,
    before: &Board,
    actor: Actor<'_>,
    caller: Option<&Caller>,
) -> stilla_plugin_api::Result<()> {
    if !stored.folder {
        save_file(ws, path, &stored.board.to_yaml(), actor, caller).await?;
        return Ok(());
    }
    let board = &stored.board;
    let mut head = board.clone();
    head.cards.clear();
    head.archive.clear();
    let mut old_head = before.clone();
    old_head.cards.clear();
    old_head.archive.clear();
    if head != old_head {
        save_file(ws, &path.join(BOARD_FILE)?, &head.to_yaml(), actor, caller).await?;
    }
    let cards_dir = path.join("cards")?;
    let all = |b: &Board| -> Vec<Card> {
        b.cards
            .iter()
            .cloned()
            .chain(b.archive.iter().map(|c| c.clone().archive_marked()))
            .collect()
    };
    let (new, old) = (all(board), all(before));
    for card in &new {
        if old.iter().find(|c| c.id == card.id) != Some(card) {
            let file = cards_dir.join(&format!("{}.md", card.id))?;
            save_file(ws, &file, &card_to_md(card), actor, caller).await?;
        }
    }
    for card in &old {
        if !new.iter().any(|c| c.id == card.id) {
            let file = cards_dir.join(&format!("{}.md", card.id))?;
            stilla_plugin_api::host()
                .files
                .delete(ws, &file, actor)
                .await?;
        }
    }
    Ok(())
}

impl Card {
    fn archived(&self) -> bool {
        self.extra.get("archived").and_then(|v| v.as_bool()) == Some(true)
    }
    fn unarchived(mut self) -> Card {
        self.extra.remove("archived");
        self
    }
    fn archive_marked(mut self) -> Card {
        self.extra
            .insert("archived".into(), serde_yaml_ng::Value::Bool(true));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_files_round_trip() {
        let card = Card {
            id: "STL-3".into(),
            column: "todo".into(),
            rank: "V".into(),
            title: "Write: tests".into(),
            description: "Some **markdown**\n\n---\n\nwith a rule\n".into(),
            ..Default::default()
        };
        let md = card_to_md(&card);
        assert_eq!(card_from_md(std::str::from_utf8(&md).unwrap()), Some(card));
    }
}
