//! A todo list (doc 08) is a Markdown file: front matter, `##` sections and
//! `- [ ]` tasks with tokens — `@due(2026-11-15)`, `#tag`, `!high`,
//! `@user`, `^id`. Lines that are not tasks are kept exactly as written.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Task(Task),
    Section(String),
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Task {
    /// `^id`, added when a task is first changed.
    pub id: String,
    /// Nesting: 0 for a top-level task.
    pub depth: usize,
    pub done: bool,
    /// The text without tokens.
    pub title: String,
    pub due: Option<String>,
    pub priority: Option<String>,
    pub tags: Vec<String>,
    pub assignees: Vec<String>,
    /// The text as written, tokens included (what an edit replaces).
    pub raw: String,
    /// The bullet used (`-`, `*`, `+`), kept.
    #[serde(skip)]
    bullet: char,
    #[serde(skip)]
    indent_unit: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TodoList {
    /// Front matter lines (without the `---` fences), kept as written.
    pub front: Option<Vec<String>>,
    pub lines: Vec<Line>,
}

/// What the UI gets.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    Section { name: String },
    Task(Task),
    Note { text: String },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// A new task from what was typed ("buy milk tomorrow #shop"): after
    /// `after`, as a child of `parent`, or last in `section` (or the list).
    Add {
        text: String,
        #[serde(default)]
        after: Option<String>,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default)]
        section: Option<String>,
    },
    Toggle {
        id: String,
        done: bool,
    },
    /// Replace the text, tokens included.
    Edit {
        id: String,
        text: String,
    },
    SetDue {
        id: String,
        due: Option<String>,
    },
    SetPriority {
        id: String,
        priority: Option<String>,
    },
    /// The task and its subtasks.
    Delete {
        id: String,
    },
    /// The task and its subtasks: just before `before`, or last in
    /// `section`, at `before`'s depth.
    Move {
        id: String,
        #[serde(default)]
        before: Option<String>,
        #[serde(default)]
        section: Option<String>,
    },
    /// Tab / Shift+Tab.
    Indent {
        id: String,
        delta: i32,
    },
    AddSection {
        name: String,
    },
    RenameSection {
        from: String,
        to: String,
    },
    ClearDone,
    SetTitle {
        title: String,
    },
}

#[derive(Debug)]
pub struct OpError(pub String);

fn err<T>(m: impl Into<String>) -> Result<T, OpError> {
    Err(OpError(m.into()))
}

const PRIORITIES: [&str; 3] = ["high", "med", "low"];

fn parse_task(line: &str) -> Option<Task> {
    let trimmed = line.trim_start_matches([' ', '\t']);
    let lead = &line[..line.len() - trimmed.len()];
    let width: usize = lead.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let mut chars = trimmed.chars();
    let bullet = chars.next()?;
    if !matches!(bullet, '-' | '*' | '+') {
        return None;
    }
    let rest = chars.as_str();
    let (done, text) = if let Some(t) = rest.strip_prefix(" [ ] ") {
        (false, t)
    } else if let Some(t) = rest
        .strip_prefix(" [x] ")
        .or_else(|| rest.strip_prefix(" [X] "))
    {
        (true, t)
    } else if rest == " [ ]" {
        (false, "")
    } else if rest == " [x]" || rest == " [X]" {
        (true, "")
    } else {
        return None;
    };
    let mut t = tokens(text);
    t.done = done;
    t.bullet = bullet;
    t.indent_unit = width;
    Some(t)
}

/// The tokens in a task's text.
fn tokens(text: &str) -> Task {
    let mut t = Task {
        id: String::new(),
        depth: 0,
        done: false,
        title: String::new(),
        due: None,
        priority: None,
        tags: vec![],
        assignees: vec![],
        raw: String::new(),
        bullet: '-',
        indent_unit: 0,
    };
    let mut words = Vec::new();
    let mut raw_words = Vec::new();
    for w in text.split_whitespace() {
        if let Some(d) = w.strip_prefix("@due(").and_then(|d| d.strip_suffix(')')) {
            t.due = Some(d.to_string());
        } else if let Some(id) = w.strip_prefix('^').filter(|i| valid_id(i)) {
            t.id = id.to_string();
            continue; // not part of the editable text
        } else if let Some(p) = w.strip_prefix('!').filter(|p| PRIORITIES.contains(p)) {
            t.priority = Some(p.to_string());
        } else if let Some(tag) = w.strip_prefix('#').filter(|g| is_word(g)) {
            t.tags.push(tag.to_string());
        } else if let Some(u) = w.strip_prefix('@').filter(|u| is_word(u)) {
            t.assignees.push(u.to_string());
        } else {
            words.push(w);
        }
        raw_words.push(w);
    }
    t.title = words.join(" ");
    t.raw = raw_words.join(" ");
    t
}

fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        && !s.ends_with('.')
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

impl TodoList {
    pub fn parse(text: &str) -> TodoList {
        let text = text.replace("\r\n", "\n");
        let mut rest: &str = &text;
        let mut front = None;
        if let Some(after) = rest.strip_prefix("---\n")
            && let Some(end) = after
                .find("\n---\n")
                .or_else(|| after.ends_with("\n---").then(|| after.len() - 4))
        {
            front = Some(after[..end].lines().map(str::to_string).collect());
            rest = after.get(end + 5..).unwrap_or("");
        }
        let mut lines = Vec::new();
        // Depth from indentation: a task deeper than the one before nests.
        let mut stack: Vec<usize> = Vec::new();
        for l in rest.lines() {
            if let Some(mut task) = parse_task(l) {
                while stack.last().is_some_and(|&w| w >= task.indent_unit) {
                    stack.pop();
                }
                task.depth = stack.len();
                stack.push(task.indent_unit);
                lines.push(Line::Task(task));
            } else if let Some(h) = l.strip_prefix("## ") {
                stack.clear();
                lines.push(Line::Section(h.trim().to_string()));
            } else {
                if !l.trim().is_empty() {
                    stack.clear();
                }
                lines.push(Line::Other(l.to_string()));
            }
        }
        TodoList { front, lines }
    }

    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        if let Some(front) = &self.front {
            out.push_str("---\n");
            for l in front {
                out.push_str(l);
                out.push('\n');
            }
            out.push_str("---\n");
        }
        for l in &self.lines {
            match l {
                Line::Task(t) => {
                    out.push_str(&"  ".repeat(t.depth));
                    out.push(t.bullet);
                    out.push_str(if t.done { " [x] " } else { " [ ] " });
                    out.push_str(&t.raw);
                    if !t.id.is_empty() {
                        if !t.raw.is_empty() {
                            out.push(' ');
                        }
                        out.push('^');
                        out.push_str(&t.id);
                    }
                    let len = out.trim_end_matches(' ').len();
                    out.truncate(len);
                }
                Line::Section(s) => {
                    out.push_str("## ");
                    out.push_str(s);
                }
                Line::Other(o) => out.push_str(o),
            }
            out.push('\n');
        }
        out
    }

    pub fn title(&self) -> String {
        self.front
            .iter()
            .flatten()
            .find_map(|l| l.strip_prefix("title:"))
            .map(|t| t.trim().trim_matches(['"', '\'']).to_string())
            .or_else(|| {
                self.lines.iter().find_map(|l| match l {
                    Line::Other(o) => o.strip_prefix("# ").map(|t| t.trim().to_string()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    }

    /// Give every task an id (done before any change, so the UI can
    /// address them; only written when something else changes too).
    pub fn ensure_ids(&mut self) {
        let mut used: std::collections::HashSet<String> = self
            .tasks()
            .filter(|t| !t.id.is_empty())
            .map(|t| t.id.clone())
            .collect();
        for l in &mut self.lines {
            if let Line::Task(t) = l
                && t.id.is_empty()
            {
                let mut n = used.len() as u64 + 1;
                loop {
                    let id = short_id(&format!("{}{}", t.raw, n));
                    if used.insert(id.clone()) {
                        t.id = id;
                        break;
                    }
                    n += 7919;
                }
            }
        }
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.lines.iter().filter_map(|l| match l {
            Line::Task(t) => Some(t),
            _ => None,
        })
    }

    pub fn view(&self) -> View {
        let mut items = Vec::new();
        let mut in_front_title = false;
        for l in &self.lines {
            match l {
                Line::Task(t) => items.push(Item::Task(t.clone())),
                Line::Section(s) => items.push(Item::Section { name: s.clone() }),
                Line::Other(o) => {
                    let t = o.trim();
                    if t.is_empty() || (!in_front_title && t.starts_with("# ")) {
                        in_front_title = true;
                        continue;
                    }
                    items.push(Item::Note {
                        text: t.to_string(),
                    });
                }
            }
        }
        View {
            title: self.title(),
            items,
        }
    }

    fn index_of(&self, id: &str) -> Result<usize, OpError> {
        self.lines
            .iter()
            .position(|l| matches!(l, Line::Task(t) if t.id == id))
            .ok_or_else(|| OpError(format!("no task {id}")))
    }

    fn task_mut(&mut self, id: &str) -> Result<&mut Task, OpError> {
        let i = self.index_of(id)?;
        match &mut self.lines[i] {
            Line::Task(t) => Ok(t),
            _ => unreachable!(),
        }
    }

    /// The lines of a task and its subtasks: `start..end`.
    fn block(&self, start: usize) -> std::ops::Range<usize> {
        let depth = match &self.lines[start] {
            Line::Task(t) => t.depth,
            _ => return start..start + 1,
        };
        let mut end = start + 1;
        while let Some(Line::Task(t)) = self.lines.get(end) {
            if t.depth <= depth {
                break;
            }
            end += 1;
        }
        end = end.max(start + 1);
        start..end
    }

    /// Where a section's tasks end (before trailing blank lines); with no
    /// section, the end of the list.
    fn section_end(&self, name: Option<&str>) -> Result<usize, OpError> {
        let (start, mut end): (usize, usize) = match name {
            None => (0, self.lines.len()),
            Some(n) => {
                let start = self
                    .lines
                    .iter()
                    .position(|l| matches!(l, Line::Section(s) if s == n))
                    .ok_or_else(|| OpError(format!("no section {n}")))?
                    + 1;
                let end = self.lines[start..]
                    .iter()
                    .position(|l| matches!(l, Line::Section(_)))
                    .map(|i| start + i)
                    .unwrap_or(self.lines.len());
                // After its last task (notes below the tasks stay below).
                let last = self.lines[start..end]
                    .iter()
                    .rposition(|l| matches!(l, Line::Task(_)));
                return Ok(match last {
                    Some(i) => start + i + 1,
                    None => start,
                });
            }
        };
        while end > start && matches!(&self.lines[end - 1], Line::Other(o) if o.trim().is_empty()) {
            end -= 1;
        }
        Ok(end)
    }

    fn new_task(&self, text: &str, depth: usize) -> Task {
        let mut t = tokens(&natural(text, chrono::Local::now().date_naive()));
        t.depth = depth;
        let used: std::collections::HashSet<&str> = self.tasks().map(|t| t.id.as_str()).collect();
        let mut n = 0u64;
        loop {
            let id = short_id(&format!(
                "{text}{n}{}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            if !used.contains(id.as_str()) {
                t.id = id;
                break;
            }
            n += 1;
        }
        t
    }

    /// Returns the id of a task created.
    pub fn apply(&mut self, op: Op) -> Result<Option<String>, OpError> {
        self.ensure_ids();
        match op {
            Op::Add {
                text,
                after,
                parent,
                section,
            } => {
                // Empty is fine: the UI adds a row, then the text is typed.
                let (at, depth) = if let Some(a) = after {
                    let i = self.index_of(&a)?;
                    let depth = match &self.lines[i] {
                        Line::Task(t) => t.depth,
                        _ => 0,
                    };
                    (self.block(i).end, depth)
                } else if let Some(p) = parent {
                    let i = self.index_of(&p)?;
                    let depth = match &self.lines[i] {
                        Line::Task(t) => t.depth + 1,
                        _ => 1,
                    };
                    (self.block(i).end, depth)
                } else {
                    (self.section_end(section.as_deref())?, 0)
                };
                let task = self.new_task(&text, depth);
                let id = task.id.clone();
                self.lines.insert(at, Line::Task(task));
                return Ok(Some(id));
            }
            Op::Toggle { id, done } => {
                let i = self.index_of(&id)?;
                let range = self.block(i);
                // Done marks the subtasks done too; undone only the task.
                for l in &mut self.lines[if done { range } else { i..i + 1 }] {
                    if let Line::Task(t) = l {
                        t.done = done;
                    }
                }
            }
            Op::Edit { id, text } => {
                let t = self.task_mut(&id)?;
                let mut fresh = tokens(&text);
                fresh.id = t.id.clone();
                fresh.depth = t.depth;
                fresh.done = t.done;
                fresh.bullet = t.bullet;
                *t = fresh;
            }
            Op::SetDue { id, due } => {
                let t = self.task_mut(&id)?;
                let mut text: Vec<String> = t
                    .raw
                    .split_whitespace()
                    .filter(|w| !w.starts_with("@due("))
                    .map(str::to_string)
                    .collect();
                if let Some(d) = due.filter(|d| !d.is_empty()) {
                    text.push(format!("@due({d})"));
                }
                let text = text.join(" ");
                self.apply(Op::Edit { id, text })?;
            }
            Op::SetPriority { id, priority } => {
                let t = self.task_mut(&id)?;
                let mut text: Vec<String> = t
                    .raw
                    .split_whitespace()
                    .filter(|w| !w.strip_prefix('!').is_some_and(|p| PRIORITIES.contains(&p)))
                    .map(str::to_string)
                    .collect();
                if let Some(p) = priority.filter(|p| PRIORITIES.contains(&p.as_str())) {
                    text.push(format!("!{p}"));
                }
                let text = text.join(" ");
                self.apply(Op::Edit { id, text })?;
            }
            Op::Delete { id } => {
                let i = self.index_of(&id)?;
                let r = self.block(i);
                self.lines.drain(r);
            }
            Op::Move {
                id,
                before,
                section,
            } => {
                let i = self.index_of(&id)?;
                if before.as_deref() == Some(id.as_str()) {
                    return Ok(None);
                }
                let r = self.block(i);
                let mut moving: Vec<Line> = self.lines.drain(r.clone()).collect();
                let (at, depth) = match before {
                    Some(b) => {
                        let j = match self.index_of(&b) {
                            Ok(j) => j,
                            Err(e) => {
                                // Inside its own block: put it back.
                                self.lines.splice(r.start..r.start, moving);
                                return Err(e);
                            }
                        };
                        let depth = match &self.lines[j] {
                            Line::Task(t) => t.depth,
                            _ => 0,
                        };
                        (j, depth)
                    }
                    None => match self.section_end(section.as_deref()) {
                        Ok(e) => (e, 0),
                        Err(e) => {
                            self.lines.splice(r.start..r.start, moving);
                            return Err(e);
                        }
                    },
                };
                let shift = depth as i64
                    - match &moving[0] {
                        Line::Task(t) => t.depth as i64,
                        _ => 0,
                    };
                for l in &mut moving {
                    if let Line::Task(t) = l {
                        t.depth = (t.depth as i64 + shift).max(0) as usize;
                    }
                }
                self.lines.splice(at..at, moving);
            }
            Op::Indent { id, delta } => {
                let i = self.index_of(&id)?;
                let r = self.block(i);
                let depth = match &self.lines[i] {
                    Line::Task(t) => t.depth,
                    _ => 0,
                };
                // At most one deeper than the task above.
                let max = match i.checked_sub(1).map(|j| &self.lines[j]) {
                    Some(Line::Task(t)) => t.depth + 1,
                    _ => 0,
                };
                let new = (depth as i64 + delta as i64).clamp(0, max as i64) as usize;
                for l in &mut self.lines[r] {
                    if let Line::Task(t) = l {
                        t.depth = (t.depth + new).saturating_sub(depth);
                    }
                }
            }
            Op::AddSection { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return err("a section needs a name");
                }
                if !matches!(self.lines.last(), Some(Line::Other(o)) if o.trim().is_empty())
                    && !self.lines.is_empty()
                {
                    self.lines.push(Line::Other(String::new()));
                }
                self.lines.push(Line::Section(name));
            }
            Op::RenameSection { from, to } => {
                let to = to.trim().to_string();
                if to.is_empty() {
                    return err("a section needs a name");
                }
                for l in &mut self.lines {
                    if let Line::Section(s) = l
                        && *s == from
                    {
                        *s = to.clone();
                    }
                }
            }
            Op::ClearDone => {
                let mut i = 0;
                while i < self.lines.len() {
                    if matches!(&self.lines[i], Line::Task(t) if t.done) {
                        let r = self.block(i);
                        // Only when the whole block is done.
                        if self.lines[r.clone()]
                            .iter()
                            .all(|l| matches!(l, Line::Task(t) if t.done))
                        {
                            self.lines.drain(r);
                            continue;
                        }
                    }
                    i += 1;
                }
            }
            Op::SetTitle { title } => {
                let title = title.trim().replace('\n', " ");
                let front = self.front.get_or_insert_with(Vec::new);
                match front.iter_mut().find(|l| l.starts_with("title:")) {
                    Some(l) => *l = format!("title: {title}"),
                    None => front.insert(0, format!("title: {title}")),
                }
            }
        }
        Ok(None)
    }
}

fn short_id(seed: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in seed.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    const A: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";
    (0..5)
        .map(|i| A[((h >> (i * 6)) % A.len() as u64) as usize] as char)
        .collect()
}

/// Quick add: dates in words become `@due(…)`, `!urgent`-ish words a
/// priority. "buy milk tomorrow #shop" → "buy milk #shop @due(2026-11-16)".
pub fn natural(text: &str, today: chrono::NaiveDate) -> String {
    use chrono::{Datelike, Duration, Weekday};
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut keep = Vec::new();
    let mut due: Option<chrono::NaiveDate> = None;
    let weekday = |w: &str| -> Option<Weekday> {
        Some(match w.to_ascii_lowercase().as_str() {
            "monday" | "mon" => Weekday::Mon,
            "tuesday" | "tue" => Weekday::Tue,
            "wednesday" | "wed" => Weekday::Wed,
            "thursday" | "thu" => Weekday::Thu,
            "friday" | "fri" => Weekday::Fri,
            "saturday" | "sat" => Weekday::Sat,
            "sunday" | "sun" => Weekday::Sun,
            _ => return None,
        })
    };
    let next = |wd: Weekday| {
        let mut d = today + Duration::days(1);
        while d.weekday() != wd {
            d += Duration::days(1);
        }
        d
    };
    let mut i = 0;
    let has_due = text.contains("@due(");
    while i < words.len() {
        let w = words[i];
        let lower = w.to_ascii_lowercase();
        let lower = lower.trim_end_matches([',', '.']);
        let next_word = words.get(i + 1).map(|w| w.to_ascii_lowercase());
        if !has_due && due.is_none() {
            let found = match lower {
                "today" | "tonight" => Some((today, 1)),
                "tomorrow" | "tmrw" => Some((today + Duration::days(1), 1)),
                "next" if next_word.as_deref() == Some("week") => Some((next(Weekday::Mon), 2)),
                "next" if next_word.as_deref().and_then(weekday).is_some() => {
                    Some((next(weekday(next_word.as_deref().unwrap()).unwrap()), 2))
                }
                "in" => next_word
                    .as_deref()
                    .and_then(|n| n.parse::<i64>().ok())
                    .and_then(|n| {
                        let unit = words.get(i + 2)?.to_ascii_lowercase();
                        let days = match unit.trim_end_matches('s') {
                            "day" => n,
                            "week" => n * 7,
                            _ => return None,
                        };
                        Some((today + Duration::days(days), 3))
                    }),
                "on" => next_word
                    .as_deref()
                    .and_then(weekday)
                    .map(|wd| (next(wd), 2)),
                _ => weekday(lower).map(|wd| (next(wd), 1)).or_else(|| {
                    chrono::NaiveDate::parse_from_str(lower, "%Y-%m-%d")
                        .ok()
                        .map(|d| (d, 1))
                }),
            };
            if let Some((d, n)) = found {
                due = Some(d);
                i += n;
                continue;
            }
        }
        keep.push(w.to_string());
        i += 1;
    }
    if let Some(d) = due {
        keep.push(format!("@due({})", d.format("%Y-%m-%d")));
    }
    keep.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "---\ntitle: Groceries\n---\n## Today\n- [ ] Milk @due(2026-11-15) #shop !high\n- [x] Bread\n  - [ ] subtask\n\nSome note.\n\n## Later\n* [ ] Eggs @ana ^abc12\n";

    #[test]
    fn parses_tokens_and_round_trips() {
        let l = TodoList::parse(SAMPLE);
        assert_eq!(l.to_markdown(), SAMPLE);
        assert_eq!(l.title(), "Groceries");
        let tasks: Vec<_> = l.tasks().collect();
        assert_eq!(tasks[0].title, "Milk");
        assert_eq!(tasks[0].due.as_deref(), Some("2026-11-15"));
        assert_eq!(tasks[0].tags, ["shop"]);
        assert_eq!(tasks[0].priority.as_deref(), Some("high"));
        assert_eq!(tasks[2].depth, 1);
        assert_eq!(tasks[3].id, "abc12");
        assert_eq!(tasks[3].assignees, ["ana"]);
    }

    #[test]
    fn ops_keep_the_file_readable() {
        let mut l = TodoList::parse(SAMPLE);
        let id = l
            .apply(Op::Add {
                text: "Cheese".into(),
                after: None,
                parent: None,
                section: Some("Today".into()),
            })
            .unwrap()
            .unwrap();
        let md = l.to_markdown();
        assert!(md.contains("  - [ ] subtask ^"), "{md}");
        assert!(
            md.contains(&format!("- [ ] Cheese ^{id}\n\nSome note.")),
            "{md}"
        );
        let bread = l.tasks().find(|t| t.title == "Bread").unwrap().id.clone();
        l.apply(Op::Toggle {
            id: bread.clone(),
            done: false,
        })
        .unwrap();
        l.apply(Op::Indent {
            id: id.clone(),
            delta: 1,
        })
        .unwrap();
        assert_eq!(l.tasks().find(|t| t.id == id).unwrap().depth, 1);
        // Move Bread (with its subtask) to Later.
        l.apply(Op::Move {
            id: bread.clone(),
            before: None,
            section: Some("Later".into()),
        })
        .unwrap();
        let md = l.to_markdown();
        let later = &md[md.find("## Later").unwrap()..];
        assert!(
            later.contains(&format!("- [ ] Bread ^{bread}\n  - [ ] subtask ^")),
            "{md}"
        );
        assert!(
            later.contains(&format!("  - [ ] Cheese ^{id}")),
            "indented under Bread, moved with it: {md}"
        );
        l.apply(Op::SetDue {
            id: id.clone(),
            due: Some("2026-12-01".into()),
        })
        .unwrap();
        assert_eq!(
            l.tasks().find(|t| t.id == id).unwrap().due.as_deref(),
            Some("2026-12-01")
        );
        l.apply(Op::Toggle {
            id: "abc12".into(),
            done: true,
        })
        .unwrap();
        l.apply(Op::ClearDone).unwrap();
        assert!(!l.to_markdown().contains("Eggs"));
    }

    #[test]
    fn quick_add_understands_dates() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(); // a Sunday
        assert_eq!(
            natural("buy milk tomorrow #shop", today),
            "buy milk #shop @due(2026-11-16)"
        );
        assert_eq!(
            natural("call mum on friday", today),
            "call mum @due(2026-11-20)"
        );
        assert_eq!(
            natural("report in 2 weeks", today),
            "report @due(2026-11-29)"
        );
        assert_eq!(natural("plan next week", today), "plan @due(2026-11-16)");
        assert_eq!(natural("nothing here", today), "nothing here");
    }

    #[test]
    fn plain_markdown_lists_work() {
        let mut l = TodoList::parse("# Week\n\n- [ ] a\n- [ ] b\n");
        assert_eq!(l.title(), "Week");
        let a = {
            l.ensure_ids();
            l.tasks().next().unwrap().id.clone()
        };
        let b = l.tasks().nth(1).unwrap().id.clone();
        l.apply(Op::Move {
            id: b.clone(),
            before: Some(a.clone()),
            section: None,
        })
        .unwrap();
        assert_eq!(l.tasks().next().unwrap().id, b);
        l.apply(Op::Add {
            text: "c".into(),
            after: None,
            parent: None,
            section: None,
        })
        .unwrap();
        assert!(l.to_markdown().contains("- [ ] a ^"));
        assert_eq!(l.tasks().last().unwrap().title, "c");
    }
}
