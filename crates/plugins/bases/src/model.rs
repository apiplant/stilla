//! The file format and validated operations for a Base (`.sbase`).

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

pub const KIND: &str = "base/1";
const MAX_FIELDS: usize = 128;
const MAX_RECORDS: usize = 50_000;
const MAX_TEXT: usize = 50_000;

type Extra = BTreeMap<String, Value>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Base {
    pub stilla: String,
    pub id: String,
    pub title: String,
    pub description: String,
    pub fields: Vec<Field>,
    pub records: Vec<Record>,
    pub views: Vec<View>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Field {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub required: bool,
    pub options: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Record {
    pub id: String,
    pub created: String,
    pub updated: String,
    pub values: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct View {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub group_by: Option<String>,
    pub date_field: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    UpdateBase {
        title: Option<String>,
        description: Option<String>,
    },
    CreateRecord {
        values: BTreeMap<String, Value>,
    },
    UpdateRecord {
        id: String,
        values: BTreeMap<String, Value>,
    },
    DeleteRecord {
        id: String,
    },
    AddField {
        field: FieldInput,
    },
    UpdateField {
        id: String,
        name: Option<String>,
        required: Option<bool>,
        options: Option<Vec<String>>,
    },
    DeleteField {
        id: String,
    },
    AddView {
        view: ViewInput,
    },
    UpdateView {
        id: String,
        group_by: Option<String>,
        date_field: Option<String>,
    },
    RenameView {
        id: String,
        name: String,
    },
    DeleteView {
        id: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct FieldInput {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub required: bool,
    pub options: Vec<String>,
}

impl Default for FieldInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: "text".into(),
            required: false,
            options: vec![],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ViewInput {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub group_by: Option<String>,
    pub date_field: Option<String>,
}

impl Default for ViewInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: "table".into(),
            group_by: None,
            date_field: None,
        }
    }
}

impl Default for Base {
    fn default() -> Self {
        Self::new("Untitled base")
    }
}

impl Default for Field {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: "text".into(),
            required: false,
            options: vec![],
            extra: Extra::new(),
        }
    }
}

impl Default for Record {
    fn default() -> Self {
        Self {
            id: String::new(),
            created: String::new(),
            updated: String::new(),
            values: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
}

impl Default for View {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: "table".into(),
            group_by: None,
            date_field: None,
            extra: Extra::new(),
        }
    }
}

impl Base {
    pub fn new(title: &str) -> Self {
        let status = Field {
            id: id(),
            name: "Status".into(),
            kind: "select".into(),
            options: vec!["To do".into(), "In progress".into(), "Done".into()],
            ..Field::default()
        };
        let due = Field {
            id: id(),
            name: "Due date".into(),
            kind: "date".into(),
            ..Field::default()
        };
        let owner = Field {
            id: id(),
            name: "Owner".into(),
            kind: "person".into(),
            ..Field::default()
        };
        Self {
            stilla: KIND.into(),
            id: id(),
            title: title.into(),
            description: String::new(),
            fields: vec![
                Field {
                    id: id(),
                    name: "Name".into(),
                    kind: "text".into(),
                    required: true,
                    ..Field::default()
                },
                status,
                due,
                owner,
            ],
            records: vec![],
            views: vec![
                View {
                    id: id(),
                    name: "All records".into(),
                    kind: "table".into(),
                    ..View::default()
                },
                View {
                    id: id(),
                    name: "By status".into(),
                    kind: "kanban".into(),
                    group_by: Some("".into()),
                    ..View::default()
                },
                View {
                    id: id(),
                    name: "Calendar".into(),
                    kind: "calendar".into(),
                    date_field: Some("".into()),
                    ..View::default()
                },
                View {
                    id: id(),
                    name: "New record".into(),
                    kind: "form".into(),
                    ..View::default()
                },
            ],
            extra: Extra::new(),
        }
    }

    pub fn normalize(&mut self) {
        if self.stilla.is_empty() {
            self.stilla = KIND.into();
        }
        if self.id.is_empty() {
            self.id = id();
        }
        for field in &mut self.fields {
            if field.id.is_empty() {
                field.id = id();
            }
        }
        for record in &mut self.records {
            if record.id.is_empty() {
                record.id = id();
            }
        }
        for view in &mut self.views {
            if view.id.is_empty() {
                view.id = id();
            }
        }
        if self.views.is_empty() {
            self.views = Self::new(&self.title).views;
        }
        for view in &mut self.views {
            if view.kind == "kanban" && view.group_by.as_deref() == Some("") {
                view.group_by = self
                    .fields
                    .iter()
                    .find(|f| f.kind == "select")
                    .map(|f| f.id.clone());
            }
            if view.kind == "calendar" && view.date_field.as_deref() == Some("") {
                view.date_field = self
                    .fields
                    .iter()
                    .find(|f| f.kind == "date")
                    .map(|f| f.id.clone());
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.stilla != KIND {
            return Err(format!("Unsupported Base format: {}", self.stilla));
        }
        check_name("Base name", &self.title, 120)?;
        if self.description.len() > MAX_TEXT {
            return Err("Description is too long".into());
        }
        if self.fields.is_empty() {
            return Err("A base needs at least one field".into());
        }
        if self.fields.len() > MAX_FIELDS {
            return Err(format!("A base can have at most {MAX_FIELDS} fields"));
        }
        if self.records.len() > MAX_RECORDS {
            return Err(format!("A base can have at most {MAX_RECORDS} records"));
        }

        let mut ids = BTreeSet::new();
        for field in &self.fields {
            if !ids.insert(field.id.as_str()) {
                return Err("Field IDs must be unique".into());
            }
            check_name("Field name", &field.name, 80)?;
            if !matches!(
                field.kind.as_str(),
                "text" | "long_text" | "number" | "date" | "checkbox" | "select" | "person" | "url"
            ) {
                return Err(format!("{} is not a supported field type", field.kind));
            }
            if field.kind == "select" {
                if field.options.is_empty() || field.options.len() > 100 {
                    return Err(format!("{} needs 1–100 select options", field.name));
                }
                let mut seen = BTreeSet::new();
                for option in &field.options {
                    check_name("Select option", option, 80)?;
                    if !seen.insert(option.to_lowercase()) {
                        return Err(format!("{} has duplicate options", field.name));
                    }
                }
            }
        }
        let mut record_ids = BTreeSet::new();
        for record in &self.records {
            if !record_ids.insert(record.id.as_str()) {
                return Err("Record IDs must be unique".into());
            }
            validate_values(&self.fields, &record.values, false)?;
        }
        let mut view_ids = BTreeSet::new();
        for view in &self.views {
            if !view_ids.insert(view.id.as_str()) {
                return Err("View IDs must be unique".into());
            }
            check_name("View name", &view.name, 80)?;
            if !matches!(view.kind.as_str(), "table" | "kanban" | "calendar" | "form") {
                return Err("Unsupported view type".into());
            }
            if view.kind == "kanban"
                && let Some(field_id) = view.group_by.as_deref().filter(|id| !id.is_empty())
            {
                let Some(field) = self.fields.iter().find(|field| field.id == field_id) else {
                    return Err(format!("{} uses a field that no longer exists", view.name));
                };
                if field.kind != "select" {
                    return Err(format!("{} must group by a select field", view.name));
                }
            }
            if view.kind == "calendar"
                && let Some(field_id) = view.date_field.as_deref().filter(|id| !id.is_empty())
            {
                let Some(field) = self.fields.iter().find(|field| field.id == field_id) else {
                    return Err(format!("{} uses a field that no longer exists", view.name));
                };
                if field.kind != "date" {
                    return Err(format!("{} must use a date field", view.name));
                }
            }
        }
        Ok(())
    }

    pub fn apply(&mut self, op: Op) -> Result<Option<String>, String> {
        let mut outcome = None;
        match op {
            Op::UpdateBase { title, description } => {
                if let Some(title) = title {
                    check_name("Base name", &title, 120)?;
                    self.title = title.trim().to_owned();
                }
                if let Some(description) = description {
                    if description.len() > MAX_TEXT {
                        return Err("Description is too long".into());
                    }
                    self.description = description;
                }
            }
            Op::CreateRecord { values } => {
                if self.records.len() >= MAX_RECORDS {
                    return Err(format!("A base can have at most {MAX_RECORDS} records"));
                }
                validate_values(&self.fields, &values, true)?;
                let now = now();
                let record_id = id();
                self.records.push(Record {
                    id: record_id.clone(),
                    created: now.clone(),
                    updated: now,
                    values,
                    ..Record::default()
                });
                outcome = Some(record_id);
            }
            Op::UpdateRecord { id, values } => {
                let record = self
                    .records
                    .iter_mut()
                    .find(|record| record.id == id)
                    .ok_or("Record no longer exists")?;
                let mut merged = record.values.clone();
                for (key, value) in values {
                    if value.is_null() {
                        merged.remove(&key);
                    } else {
                        merged.insert(key, value);
                    }
                }
                validate_values(&self.fields, &merged, true)?;
                record.values = merged;
                record.updated = now();
                outcome = Some(id);
            }
            Op::DeleteRecord { id } => {
                let before = self.records.len();
                self.records.retain(|record| record.id != id);
                if before == self.records.len() {
                    return Err("Record no longer exists".into());
                }
                outcome = Some(id);
            }
            Op::AddField { field } => {
                if self.fields.len() >= MAX_FIELDS {
                    return Err(format!("A base can have at most {MAX_FIELDS} fields"));
                }
                let field = normalize_field(field)?;
                if self
                    .fields
                    .iter()
                    .any(|current| current.name.eq_ignore_ascii_case(&field.name))
                {
                    return Err("Field names must be unique".into());
                }
                let field_id = field.id.clone();
                self.fields.push(field);
                outcome = Some(field_id);
            }
            Op::UpdateField {
                id,
                name,
                required,
                options,
            } => {
                let saved_name = {
                    let field = self
                        .fields
                        .iter_mut()
                        .find(|field| field.id == id)
                        .ok_or("Field no longer exists")?;
                    if let Some(name) = name {
                        check_name("Field name", &name, 80)?;
                        field.name = name.trim().to_owned();
                    }
                    if let Some(required) = required {
                        field.required = required;
                    }
                    if let Some(options) = options {
                        field.options = options.into_iter().map(|o| o.trim().to_owned()).collect();
                        if field.kind == "select" {
                            validate_select_options(&field.name, &field.options)?;
                        }
                    }
                    field.name.clone()
                };
                if self
                    .fields
                    .iter()
                    .filter(|f| f.id != id)
                    .any(|f| f.name.eq_ignore_ascii_case(&saved_name))
                {
                    return Err("Field names must be unique".into());
                }
                for record in &self.records {
                    validate_values(&self.fields, &record.values, false)?;
                }
                outcome = Some(id);
            }
            Op::DeleteField { id } => {
                if self.fields.len() <= 1 {
                    return Err("A base needs at least one field".into());
                }
                let before = self.fields.len();
                self.fields.retain(|field| field.id != id);
                if self.fields.len() == before {
                    return Err("Field no longer exists".into());
                }
                for record in &mut self.records {
                    record.values.remove(&id);
                }
                for view in &mut self.views {
                    if view.group_by.as_deref() == Some(id.as_str()) {
                        view.group_by = None;
                    }
                    if view.date_field.as_deref() == Some(id.as_str()) {
                        view.date_field = None;
                    }
                }
                outcome = Some(id);
            }
            Op::AddView { view } => {
                let name = view.name.trim();
                check_name("View name", name, 80)?;
                if !matches!(view.kind.as_str(), "table" | "kanban" | "calendar" | "form") {
                    return Err("Unsupported view type".into());
                }
                let group_by = if view.kind == "kanban" {
                    view.group_by.or_else(|| {
                        self.fields
                            .iter()
                            .find(|f| f.kind == "select")
                            .map(|f| f.id.clone())
                    })
                } else {
                    view.group_by
                };
                let date_field = if view.kind == "calendar" {
                    view.date_field.or_else(|| {
                        self.fields
                            .iter()
                            .find(|f| f.kind == "date")
                            .map(|f| f.id.clone())
                    })
                } else {
                    view.date_field
                };
                let v = View {
                    id: id(),
                    name: name.to_owned(),
                    kind: view.kind.clone(),
                    group_by,
                    date_field,
                    ..View::default()
                };
                outcome = Some(v.id.clone());
                self.views.push(v);
            }
            Op::UpdateView {
                id,
                group_by,
                date_field,
            } => {
                let view = self
                    .views
                    .iter_mut()
                    .find(|view| view.id == id)
                    .ok_or("View no longer exists")?;
                view.group_by = group_by;
                view.date_field = date_field;
                outcome = Some(id);
            }
            Op::RenameView { id, name } => {
                check_name("View name", &name, 80)?;
                self.views
                    .iter_mut()
                    .find(|view| view.id == id)
                    .ok_or("View no longer exists")?
                    .name = name.trim().to_owned();
                outcome = Some(id);
            }
            Op::DeleteView { id } => {
                if self.views.len() <= 1 {
                    return Err("A base needs at least one view".into());
                }
                let before = self.views.len();
                self.views.retain(|view| view.id != id);
                if before == self.views.len() {
                    return Err("View no longer exists".into());
                }
                outcome = Some(id);
            }
        }
        self.validate()?;
        Ok(outcome)
    }
}

fn normalize_field(input: FieldInput) -> Result<Field, String> {
    let name = input.name.trim().to_owned();
    check_name("Field name", &name, 80)?;
    let mut options: Vec<String> = input
        .options
        .into_iter()
        .map(|o| o.trim().to_owned())
        .collect();
    if input.kind == "select" {
        validate_select_options(&name, &options)?;
    } else {
        options.clear();
    }
    let field = Field {
        id: id(),
        name,
        kind: input.kind,
        required: input.required,
        options,
        extra: Extra::new(),
    };
    if !matches!(
        field.kind.as_str(),
        "text" | "long_text" | "number" | "date" | "checkbox" | "select" | "person" | "url"
    ) {
        return Err(format!("{} is not a supported field type", field.kind));
    }
    Ok(field)
}

fn validate_select_options(name: &str, options: &[String]) -> Result<(), String> {
    if options.is_empty() || options.len() > 100 {
        return Err(format!("{name} needs 1–100 select options"));
    }
    let mut seen = BTreeSet::new();
    for option in options {
        check_name("Select option", option, 80)?;
        if !seen.insert(option.to_lowercase()) {
            return Err(format!("{name} has duplicate options"));
        }
    }
    Ok(())
}

fn validate_values(
    fields: &[Field],
    values: &BTreeMap<String, Value>,
    enforce_required: bool,
) -> Result<(), String> {
    let by_id: BTreeMap<&str, &Field> = fields
        .iter()
        .map(|field| (field.id.as_str(), field))
        .collect();
    for key in values.keys() {
        if !by_id.contains_key(key.as_str()) {
            return Err("A record refers to a field that no longer exists".into());
        }
    }
    for field in fields {
        let Some(value) = values.get(&field.id) else {
            if enforce_required && field.required {
                return Err(format!("{} is required", field.name));
            }
            continue;
        };
        if value.is_null() {
            if enforce_required && field.required {
                return Err(format!("{} is required", field.name));
            }
            continue;
        }
        let valid = match field.kind.as_str() {
            "text" | "long_text" | "person" => value
                .as_str()
                .is_some_and(|s| s.len() <= MAX_TEXT && (!field.required || !s.trim().is_empty())),
            "number" => value
                .as_number()
                .is_some_and(|n| n.as_f64().is_some_and(f64::is_finite)),
            "date" => value
                .as_str()
                .is_some_and(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()),
            "checkbox" => value.is_boolean(),
            "select" => value
                .as_str()
                .is_some_and(|s| field.options.iter().any(|o| o == s)),
            "url" => value.as_str().is_some_and(|s| {
                s.len() <= 2048 && (s.starts_with("https://") || s.starts_with("http://"))
            }),
            _ => false,
        };
        if !valid {
            return Err(format!("{} has an invalid value", field.name));
        }
    }
    Ok(())
}

fn check_name(label: &str, name: &str, max: usize) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} cannot be empty"));
    }
    if trimmed.len() > max {
        return Err(format!("{label} must be {max} characters or fewer"));
    }
    Ok(())
}

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
