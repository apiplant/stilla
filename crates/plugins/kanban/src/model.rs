//! The board (doc 08): what a `.kanban` file holds, and every change to it.
//!
//! Unknown keys are kept (`extra`), so a newer Stilla or a hand edit never
//! loses data when an older one saves.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

pub const KIND: &str = "kanban/1";
/// Activity kept per card.
const HISTORY_KEEP: usize = 50;

type Extra = BTreeMap<String, Value>;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Board {
    #[serde(default)]
    pub stilla: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Card numbers: `STL` → `STL-1`, `STL-2`…
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub next_number: u64,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub cards: Vec<Card>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archive: Vec<Card>,
    /// Card templates ("New card from template").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<CardTemplate>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Column {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wip: Option<u32>,
    /// Cards here count as finished.
    #[serde(default, skip_serializing_if = "is_false")]
    pub done: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Label {
    pub id: String,
    #[serde(default)]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Field {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// To something elsewhere: a requirement, a commit, a file.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Link {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CardComment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub at: String,
    pub body: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Activity {
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    pub what: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Card {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub column: String,
    #[serde(default)]
    pub rank: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checklist: Vec<Check>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<CardComment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Activity>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub updated: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A card to start from: its fields are copied into the new card.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct CardTemplate {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checklist: Vec<Check>,
}

/// What a new card starts with (KanbanApi `create_card`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CardInput {
    pub title: String,
    /// The first column when absent.
    pub column: Option<String>,
    pub description: String,
    pub assignees: Vec<String>,
    pub labels: Vec<String>,
    pub priority: Option<String>,
    pub due: Option<String>,
    pub links: Vec<Link>,
    /// Put it first in its column (default: last).
    pub top: bool,
    /// Start from this template (by name); what is given here wins.
    pub template: Option<String>,
    /// Filled from a template.
    #[serde(skip)]
    pub checklist: Vec<Check>,
}

/// A change to some of a card's fields; `None` leaves a field as it is.
/// `due`/`priority` take `Some(None)` (JSON `null`) to clear.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CardPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub assignees: Option<Vec<String>>,
    pub labels: Option<Vec<String>>,
    #[serde(deserialize_with = "nullable")]
    pub priority: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub due: Option<Option<String>>,
    pub checklist: Option<Vec<Check>>,
    pub links: Option<Vec<Link>>,
    pub values: Option<BTreeMap<String, Value>>,
}

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Every change the board UI (or another plugin) makes.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    CreateCard(CardInput),
    UpdateCard {
        id: String,
        #[serde(flatten)]
        patch: CardPatch,
    },
    /// To `column`, just before `before` (or last when `None`).
    MoveCard {
        id: String,
        column: String,
        #[serde(default)]
        before: Option<String>,
    },
    ArchiveCard {
        id: String,
    },
    RestoreCard {
        id: String,
    },
    DeleteCard {
        id: String,
    },
    Comment {
        id: String,
        body: String,
    },
    AddColumn {
        name: String,
        #[serde(default)]
        done: bool,
    },
    UpdateColumn {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default, deserialize_with = "nullable")]
        wip: Option<Option<u32>>,
        #[serde(default)]
        done: Option<bool>,
    },
    MoveColumn {
        id: String,
        index: usize,
    },
    /// Its cards go to `to` (default: the first other column).
    DeleteColumn {
        id: String,
        #[serde(default)]
        to: Option<String>,
    },
    SetBoard {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        key: Option<String>,
    },
    SetLabel {
        id: String,
        color: String,
        #[serde(default)]
        name: Option<String>,
    },
    DeleteLabel {
        id: String,
    },
    /// Add or replace a template (by name).
    SetTemplate(CardTemplate),
    /// Save a card as a template.
    TemplateFromCard {
        id: String,
        name: String,
    },
    DeleteTemplate {
        name: String,
    },
}

/// What an op did, for the caller.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    /// The card created or changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    /// A card moved: from which column to which.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved: Option<(String, String)>,
}

#[derive(Debug)]
pub struct OpError(pub String);

fn err<T>(msg: impl Into<String>) -> Result<T, OpError> {
    Err(OpError(msg.into()))
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// A slug for column and label ids: `In progress` → `in-progress`.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() { "column".into() } else { s }
}

/// A hand-written board may list cards under their column
/// (`columns: [{ name: To do, cards: [{ title: … }] }]`): move them to the
/// top-level `cards`, in their column.
fn lift_nested_cards(v: &mut Value) {
    let Some(map) = v.as_mapping_mut() else {
        return;
    };
    let mut lifted = Vec::new();
    if let Some(cols) = map.get_mut("columns").and_then(Value::as_sequence_mut) {
        for (i, col) in cols.iter_mut().enumerate() {
            let Some(col) = col.as_mapping_mut() else {
                continue;
            };
            let Some(Value::Sequence(cards)) = col.remove("cards") else {
                continue;
            };
            // Name the column now so its cards can point at it.
            let id = match col.get("id").and_then(Value::as_str) {
                Some(id) => id.to_string(),
                None => {
                    let name = col.get("name").and_then(Value::as_str).unwrap_or("column");
                    let id = format!(
                        "{}{}",
                        slug(name),
                        if i > 0 && slug(name) == "column" {
                            format!("-{i}")
                        } else {
                            String::new()
                        }
                    );
                    col.insert("id".into(), Value::String(id.clone()));
                    id
                }
            };
            for mut card in cards {
                if let Some(m) = card.as_mapping_mut() {
                    m.entry("column".into())
                        .or_insert(Value::String(id.clone()));
                }
                lifted.push(card);
            }
        }
    }
    if lifted.is_empty() {
        return;
    }
    match map.get_mut("cards").and_then(Value::as_sequence_mut) {
        Some(cards) => cards.extend(lifted),
        None => {
            map.insert("cards".into(), Value::Sequence(lifted));
        }
    }
}

// --- ranks: fractional indexing over base-62 digits ----------------------

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn digit(c: u8) -> usize {
    DIGITS.iter().position(|&d| d == c).unwrap_or(0)
}

/// A rank strictly between `a` and `b` (either open). Ranks compare as
/// plain strings, so the file sorts the same in any tool; none ends in `0`,
/// so there is always room below one.
pub fn rank_between(a: Option<&str>, b: Option<&str>) -> String {
    let a = a.unwrap_or("").as_bytes();
    let b = b.map(str::as_bytes).filter(|b| !b.is_empty());
    String::from_utf8(midpoint(a, b)).expect("ascii")
}

fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        // A shared prefix (a padded with zeros) stays.
        let n = b
            .iter()
            .enumerate()
            .take_while(|&(i, &c)| a.get(i).copied().unwrap_or(b'0') == c)
            .count();
        if n > 0 {
            let mut out = b[..n].to_vec();
            out.extend(midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..])));
            return out;
        }
    }
    let da = a.first().map(|&c| digit(c)).unwrap_or(0);
    let db = b.map(|b| digit(b[0])).unwrap_or(DIGITS.len());
    if db - da > 1 {
        return vec![DIGITS[(da + db).div_ceil(2).min(db - 1)]];
    }
    match b {
        // b is longer: its first digit alone sits between.
        Some(b) if b.len() > 1 => vec![b[0]],
        _ => {
            let mut out = vec![DIGITS[da]];
            out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
            out
        }
    }
}

impl Board {
    pub fn new(title: &str, key: &str) -> Board {
        let col = |id: &str, name: &str, done: bool| Column {
            id: id.into(),
            name: name.into(),
            done,
            ..Default::default()
        };
        Board {
            stilla: KIND.into(),
            id: uuid::Uuid::new_v4().to_string(),
            title: title.into(),
            key: key.into(),
            next_number: 1,
            columns: vec![
                col("backlog", "Backlog", false),
                col("todo", "To do", false),
                col("doing", "In progress", false),
                col("done", "Done", true),
            ],
            ..Default::default()
        }
    }

    /// Parse YAML; an empty file is an empty board.
    pub fn parse(bytes: &[u8]) -> Result<Board, OpError> {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Board::new("Board", "CARD"));
        }
        let mut value: Value =
            serde_yaml_ng::from_slice(bytes).map_err(|e| OpError(format!("not a board: {e}")))?;
        lift_nested_cards(&mut value);
        let mut board: Board =
            serde_yaml_ng::from_value(value).map_err(|e| OpError(format!("not a board: {e}")))?;
        board.normalize();
        Ok(board)
    }

    pub fn to_yaml(&self) -> Vec<u8> {
        serde_yaml_ng::to_string(self)
            .unwrap_or_default()
            .into_bytes()
    }

    /// Fill what a hand-written file may leave out.
    pub fn normalize(&mut self) {
        if self.stilla.is_empty() {
            self.stilla = KIND.into();
        }
        if self.id.is_empty() {
            self.id = uuid::Uuid::new_v4().to_string();
        }
        if self.key.is_empty() {
            self.key = "CARD".into();
        }
        if self.columns.is_empty() {
            self.columns = Board::new("", "").columns;
        }
        // Hand-written columns may have only a name.
        for i in 0..self.columns.len() {
            if self.columns[i].id.is_empty() {
                let base = slug(&self.columns[i].name);
                let mut id = base.clone();
                let mut n = 2;
                while self.columns.iter().any(|c| c.id == id) {
                    id = format!("{base}-{n}");
                    n += 1;
                }
                self.columns[i].id = id;
            }
        }
        let first = self.columns[0].id.clone();
        for c in &mut self.cards {
            if !self.columns.iter().any(|col| col.id == c.column) {
                c.column = first.clone();
            }
        }
        // Next number past every card seen, so ids are never reused.
        let prefix = format!("{}-", self.key);
        let highest = self
            .cards
            .iter()
            .chain(&self.archive)
            .filter_map(|c| c.id.strip_prefix(&prefix)?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        self.next_number = self.next_number.max(highest + 1);
        // Cards without an id get the next numbers.
        for c in self.cards.iter_mut().chain(self.archive.iter_mut()) {
            if c.id.is_empty() {
                c.id = format!("{}-{}", self.key, self.next_number);
                self.next_number += 1;
            }
        }
        // Missing ranks: keep the file's order.
        if self.cards.iter().any(|c| c.rank.is_empty()) {
            let mut last: Option<String> = None;
            for c in &mut self.cards {
                if c.rank.is_empty() || last.as_deref().is_some_and(|l| c.rank.as_str() <= l) {
                    c.rank = rank_between(last.as_deref(), None);
                }
                last = Some(c.rank.clone());
            }
        }
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    fn card_mut(&mut self, id: &str) -> Result<&mut Card, OpError> {
        match self.cards.iter_mut().find(|c| c.id == id) {
            Some(c) => Ok(c),
            None => err(format!("no card {id}")),
        }
    }

    /// The cards of a column, in order.
    pub fn column_cards(&self, column: &str) -> Vec<&Card> {
        let mut cards: Vec<&Card> = self.cards.iter().filter(|c| c.column == column).collect();
        cards.sort_by(|a, b| a.rank.cmp(&b.rank));
        cards
    }

    pub fn column_name(&self, id: &str) -> String {
        self.columns
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    /// Whether a card is in a done column.
    pub fn is_done(&self, card: &Card) -> bool {
        self.columns.iter().any(|c| c.id == card.column && c.done)
    }

    fn rank_at_end(&self, column: &str, top: bool) -> String {
        let cards = self.column_cards(column);
        if top {
            rank_between(None, cards.first().map(|c| c.rank.as_str()))
        } else {
            rank_between(cards.last().map(|c| c.rank.as_str()), None)
        }
    }

    /// Apply one change. `by` names who did it, for the card's activity.
    pub fn apply(&mut self, op: Op, by: Option<&str>) -> Result<Outcome, OpError> {
        let at = now();
        let by = by.map(str::to_string);
        let log = |card: &mut Card, what: String| {
            card.history.push(Activity {
                at: at.clone(),
                by: by.clone(),
                what,
            });
            if card.history.len() > HISTORY_KEEP {
                let drop = card.history.len() - HISTORY_KEEP;
                card.history.drain(..drop);
            }
            card.updated = at.clone();
        };
        let mut out = Outcome::default();
        match op {
            Op::CreateCard(mut input) => {
                if let Some(name) = input.template.take() {
                    let t = self
                        .templates
                        .iter()
                        .find(|t| t.name == name)
                        .cloned()
                        .ok_or_else(|| OpError(format!("no template {name}")))?;
                    if input.title.trim().is_empty() {
                        input.title = if t.title.is_empty() {
                            t.name.clone()
                        } else {
                            t.title.clone()
                        };
                    }
                    if input.description.is_empty() {
                        input.description = t.description.clone();
                    }
                    if input.labels.is_empty() {
                        input.labels = t.labels.clone();
                    }
                    if input.assignees.is_empty() {
                        input.assignees = t.assignees.clone();
                    }
                    if input.priority.is_none() {
                        input.priority = t.priority.clone();
                    }
                    input.checklist = t.checklist.clone();
                }
                let title = input.title.trim();
                if title.is_empty() {
                    return err("a card needs a title");
                }
                let column = match input.column {
                    Some(c) if self.columns.iter().any(|col| col.id == c) => c,
                    Some(c) => return err(format!("no column {c}")),
                    None => self.columns[0].id.clone(),
                };
                let id = format!("{}-{}", self.key, self.next_number);
                self.next_number += 1;
                let mut card = Card {
                    id: id.clone(),
                    rank: self.rank_at_end(&column, input.top),
                    column,
                    title: title.to_string(),
                    description: input.description,
                    assignees: input.assignees,
                    labels: input.labels,
                    priority: input.priority,
                    due: input.due,
                    links: input.links,
                    checklist: input.checklist,
                    created: at.clone(),
                    ..Default::default()
                };
                log(&mut card, "created".into());
                self.cards.push(card);
                out.card = Some(id);
            }
            Op::UpdateCard { id, patch } => {
                let card = self.card_mut(&id)?;
                let mut changed = Vec::new();
                if let Some(t) = patch.title {
                    if t.trim().is_empty() {
                        return err("a card needs a title");
                    }
                    if card.title != t {
                        card.title = t.trim().to_string();
                        changed.push("title");
                    }
                }
                macro_rules! set {
                    ($field:ident, $name:literal) => {
                        if let Some(v) = patch.$field {
                            if card.$field != v {
                                card.$field = v;
                                changed.push($name);
                            }
                        }
                    };
                }
                set!(description, "description");
                set!(assignees, "assignees");
                set!(labels, "labels");
                set!(priority, "priority");
                set!(due, "due date");
                set!(checklist, "checklist");
                set!(links, "links");
                set!(values, "fields");
                if !changed.is_empty() {
                    log(card, format!("changed {}", changed.join(", ")));
                }
                out.card = Some(id);
            }
            Op::MoveCard { id, column, before } => {
                if !self.columns.iter().any(|c| c.id == column) {
                    return err(format!("no column {column}"));
                }
                let from = self.card_mut(&id)?.column.clone();
                // Neighbours in the target column, without the card itself.
                let cards: Vec<(String, String)> = self
                    .column_cards(&column)
                    .into_iter()
                    .filter(|c| c.id != id)
                    .map(|c| (c.id.clone(), c.rank.clone()))
                    .collect();
                let at_index = match &before {
                    Some(b) => match cards.iter().position(|(cid, _)| cid == b) {
                        Some(i) => i,
                        None => return err(format!("no card {b} in {column}")),
                    },
                    None => cards.len(),
                };
                let lo = at_index.checked_sub(1).map(|i| cards[i].1.as_str());
                let hi = cards.get(at_index).map(|(_, r)| r.as_str());
                let rank = rank_between(lo, hi);
                let from_name = self.column_name(&from);
                let to_name = self.column_name(&column);
                let card = self.card_mut(&id)?;
                card.rank = rank;
                if from != column {
                    card.column = column.clone();
                    log(card, format!("moved from {from_name} to {to_name}"));
                    out.moved = Some((from, column));
                }
                out.card = Some(id);
            }
            Op::ArchiveCard { id } => {
                let i = self
                    .cards
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(|| OpError(format!("no card {id}")))?;
                let mut card = self.cards.remove(i);
                log(&mut card, "archived".into());
                self.archive.push(card);
                out.card = Some(id);
            }
            Op::RestoreCard { id } => {
                let i = self
                    .archive
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(|| OpError(format!("no archived card {id}")))?;
                let mut card = self.archive.remove(i);
                if !self.columns.iter().any(|c| c.id == card.column) {
                    card.column = self.columns[0].id.clone();
                }
                card.rank = self.rank_at_end(&card.column, false);
                log(&mut card, "restored".into());
                self.cards.push(card);
                out.card = Some(id);
            }
            Op::DeleteCard { id } => {
                let before = self.cards.len() + self.archive.len();
                self.cards.retain(|c| c.id != id);
                self.archive.retain(|c| c.id != id);
                if before == self.cards.len() + self.archive.len() {
                    return err(format!("no card {id}"));
                }
            }
            Op::Comment { id, body } => {
                if body.trim().is_empty() {
                    return err("an empty comment");
                }
                let card = self.card_mut(&id)?;
                card.comments.push(CardComment {
                    by: by.clone(),
                    at: at.clone(),
                    body: body.trim().to_string(),
                });
                card.updated = at.clone();
                out.card = Some(id);
            }
            Op::AddColumn { name, done } => {
                let name = name.trim();
                if name.is_empty() {
                    return err("a column needs a name");
                }
                let base = slug(name);
                let mut id = base.clone();
                let mut n = 2;
                while self.columns.iter().any(|c| c.id == id) {
                    id = format!("{base}-{n}");
                    n += 1;
                }
                self.columns.push(Column {
                    id,
                    name: name.into(),
                    done,
                    ..Default::default()
                });
            }
            Op::UpdateColumn {
                id,
                name,
                wip,
                done,
            } => {
                let col = self
                    .columns
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or_else(|| OpError(format!("no column {id}")))?;
                if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
                    col.name = n.trim().into();
                }
                if let Some(w) = wip {
                    col.wip = w.filter(|&w| w > 0);
                }
                if let Some(d) = done {
                    col.done = d;
                }
            }
            Op::MoveColumn { id, index } => {
                let i = self
                    .columns
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(|| OpError(format!("no column {id}")))?;
                let col = self.columns.remove(i);
                let index = index.min(self.columns.len());
                self.columns.insert(index, col);
            }
            Op::DeleteColumn { id, to } => {
                if self.columns.len() == 1 {
                    return err("a board keeps at least one column");
                }
                let i = self
                    .columns
                    .iter()
                    .position(|c| c.id == id)
                    .ok_or_else(|| OpError(format!("no column {id}")))?;
                self.columns.remove(i);
                let to = match to {
                    Some(t) if self.columns.iter().any(|c| c.id == t) => t,
                    _ => self.columns[i.saturating_sub(1).min(self.columns.len() - 1)]
                        .id
                        .clone(),
                };
                let moving: Vec<String> = self
                    .column_cards(&id)
                    .iter()
                    .map(|c| c.id.clone())
                    .collect();
                for cid in moving {
                    let rank = self.rank_at_end(&to, false);
                    let card = self.card_mut(&cid)?;
                    card.column = to.clone();
                    card.rank = rank;
                }
            }
            Op::SetBoard { title, key } => {
                if let Some(t) = title {
                    self.title = t.trim().into();
                }
                if let Some(k) = key {
                    let k = k.trim().to_ascii_uppercase();
                    if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return err("a key is letters and digits");
                    }
                    // Existing cards keep their ids; new ones use the key.
                    self.key = k;
                }
            }
            Op::SetLabel { id, color, name } => {
                let id = slug(&id);
                match self.labels.iter_mut().find(|l| l.id == id) {
                    Some(l) => {
                        l.color = color;
                        l.name = name;
                    }
                    None => self.labels.push(Label { id, color, name }),
                }
            }
            Op::SetTemplate(t) => {
                if t.name.trim().is_empty() {
                    return err("a template needs a name");
                }
                match self.templates.iter_mut().find(|x| x.name == t.name) {
                    Some(x) => *x = t,
                    None => self.templates.push(t),
                }
            }
            Op::TemplateFromCard { id, name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return err("a template needs a name");
                }
                let c = self
                    .card(&id)
                    .ok_or_else(|| OpError(format!("no card {id}")))?;
                let t = CardTemplate {
                    name: name.clone(),
                    title: c.title.clone(),
                    description: c.description.clone(),
                    labels: c.labels.clone(),
                    assignees: c.assignees.clone(),
                    priority: c.priority.clone(),
                    // Unticked: a template is a fresh start.
                    checklist: c
                        .checklist
                        .iter()
                        .map(|x| Check {
                            text: x.text.clone(),
                            done: false,
                        })
                        .collect(),
                };
                match self.templates.iter_mut().find(|x| x.name == name) {
                    Some(x) => *x = t,
                    None => self.templates.push(t),
                }
            }
            Op::DeleteTemplate { name } => self.templates.retain(|t| t.name != name),
            Op::DeleteLabel { id } => {
                self.labels.retain(|l| l.id != id);
                for c in &mut self.cards {
                    c.labels.retain(|l| *l != id);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(json: &str) -> Op {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn ranks_sort_between() {
        let mut ranks = vec![rank_between(None, None)];
        for _ in 0..200 {
            let r = rank_between(Some(ranks.last().unwrap()), None);
            assert!(r > *ranks.last().unwrap());
            ranks.push(r);
        }
        for _ in 0..200 {
            let r = rank_between(None, Some(&ranks[0]));
            assert!(r < ranks[0], "{r} < {}", ranks[0]);
            ranks.insert(0, r);
        }
        // Repeatedly between two neighbours.
        let (mut a, b) = (ranks[10].clone(), ranks[11].clone());
        for _ in 0..200 {
            let m = rank_between(Some(&a), Some(&b));
            assert!(a < m && m < b, "{a} < {m} < {b}");
            a = m;
        }
        let (a, mut b) = (ranks[20].clone(), ranks[21].clone());
        for _ in 0..200 {
            let m = rank_between(Some(&a), Some(&b));
            assert!(a < m && m < b, "{a} < {m} < {b}");
            b = m;
        }
    }

    #[test]
    fn cards_get_numbers_move_and_log() {
        let mut b = Board::new("Dev", "STL");
        let one = b
            .apply(op(r#"{"op":"create_card","title":"One"}"#), Some("ana"))
            .unwrap()
            .card
            .unwrap();
        let two = b
            .apply(op(r#"{"op":"create_card","title":"Two"}"#), None)
            .unwrap()
            .card
            .unwrap();
        assert_eq!((one.as_str(), two.as_str()), ("STL-1", "STL-2"));
        let out = b
            .apply(
                op(r#"{"op":"move_card","id":"STL-2","column":"doing"}"#),
                Some("ana"),
            )
            .unwrap();
        assert_eq!(out.moved, Some(("backlog".into(), "doing".into())));
        b.apply(
            op(r#"{"op":"move_card","id":"STL-1","column":"doing","before":"STL-2"}"#),
            None,
        )
        .unwrap();
        let order: Vec<_> = b
            .column_cards("doing")
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(order, ["STL-1", "STL-2"]);
        assert_eq!(
            b.card("STL-2").unwrap().history.last().unwrap().what,
            "moved from Backlog to In progress"
        );
        // Round trip.
        let again = Board::parse(&b.to_yaml()).unwrap();
        assert_eq!(again, b);
        // Numbers are never reused.
        b.apply(op(r#"{"op":"delete_card","id":"STL-2"}"#), None)
            .unwrap();
        let three = b
            .apply(op(r#"{"op":"create_card","title":"Three"}"#), None)
            .unwrap()
            .card
            .unwrap();
        assert_eq!(three, "STL-3");
    }

    #[test]
    fn hand_written_files_load() {
        let b = Board::parse(
            b"title: Mine\nkey: ABC\ncolumns:\n  - { id: a, name: A }\n  - { id: b, name: B, done: true }\ncards:\n  - { id: ABC-7, column: b, title: Late }\n  - { id: ABC-2, column: zz, title: Lost }\nfuture_key: kept\n",
        )
        .unwrap();
        assert_eq!(b.next_number, 8);
        assert_eq!(b.card("ABC-2").unwrap().column, "a");
        assert!(b.is_done(b.card("ABC-7").unwrap()));
        assert!(
            String::from_utf8(b.to_yaml())
                .unwrap()
                .contains("future_key: kept")
        );
    }

    #[test]
    fn cards_nested_under_named_columns() {
        let b = Board::parse(
            b"columns:\n  - name: To do\n    cards:\n      - title: Docs plugin\n      - title: Search\n  - name: Done\n    cards:\n      - title: File manager\n",
        )
        .unwrap();
        let cols: Vec<_> = b.columns.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(cols, ["to-do", "done"]);
        let cards: Vec<_> = b
            .cards
            .iter()
            .map(|c| (c.id.as_str(), c.column.as_str(), c.title.as_str()))
            .collect();
        assert_eq!(
            cards,
            [
                ("CARD-1", "to-do", "Docs plugin"),
                ("CARD-2", "to-do", "Search"),
                ("CARD-3", "done", "File manager")
            ]
        );
        assert_eq!(b.column_cards("to-do")[0].title, "Docs plugin");
        assert_eq!(b.next_number, 4);
    }

    #[test]
    fn cards_from_templates() {
        let mut b = Board::new("B", "S");
        b.apply(
            op(r#"{"op":"create_card","title":"Bug in X","labels":["bug"],"priority":"high"}"#),
            None,
        )
        .unwrap();
        b.apply(op(r#"{"op":"update_card","id":"S-1","checklist":[{"text":"Reproduce","done":true},{"text":"Fix"}]}"#), None).unwrap();
        b.apply(
            op(r#"{"op":"template_from_card","id":"S-1","name":"Bug"}"#),
            None,
        )
        .unwrap();
        let id = b.apply(op(r#"{"op":"create_card","title":"Crash on save","template":"Bug","column":"todo"}"#), None).unwrap().card.unwrap();
        let c = b.card(&id).unwrap();
        assert_eq!(
            (c.title.as_str(), c.labels.clone(), c.priority.as_deref()),
            ("Crash on save", vec!["bug".to_string()], Some("high"))
        );
        assert_eq!(
            c.checklist.iter().map(|x| x.done).collect::<Vec<_>>(),
            [false, false]
        );
        assert_eq!(Board::parse(&b.to_yaml()).unwrap().templates.len(), 1);
    }

    #[test]
    fn columns_delete_into_a_neighbour() {
        let mut b = Board::new("Dev", "S");
        b.apply(
            op(r#"{"op":"create_card","title":"x","column":"todo"}"#),
            None,
        )
        .unwrap();
        b.apply(op(r#"{"op":"delete_column","id":"todo"}"#), None)
            .unwrap();
        assert_eq!(b.card("S-1").unwrap().column, "backlog");
        b.apply(op(r#"{"op":"add_column","name":"Doing"}"#), None)
            .unwrap();
        assert_eq!(b.columns.last().unwrap().id, "doing-2");
    }
}
