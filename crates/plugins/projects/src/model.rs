//! A project (doc 09): a product tree of requirements, use cases and
//! actors in one `.sproj` YAML file.
//!
//! Codes are generated once and never reused: `R<n>` at the top of a
//! product, `<parent><TypeLetter><n>` below (`R0F1`), `UC<n>` for use cases.
//! The product path prefixes them (`SHELF.WEB.R0F1`). Priority is not part of
//! a code, so changing it never changes identity.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

pub const KIND: &str = "project/1";

/// What a product holds (and what a flat, hand-written file has at the top).
const PRODUCT_KEYS: [&str; 9] = [
    "name",
    "key",
    "description",
    "actors",
    "board",
    "counters",
    "requirements",
    "use_cases",
    "products",
];

type Extra = BTreeMap<String, Value>;

fn is_empty_str(s: &str) -> bool {
    s.is_empty()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Project {
    #[serde(default)]
    pub stilla: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub product: Product,
    /// How requirement status follows its issues (absent: the defaults).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<Sync>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Requirement status from card status: when every issue is done, `done`;
/// when one reopens on a requirement in `done`, `reopened`. Only statuses in
/// `from` move to `done`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sync {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "implemented")]
    pub done: String,
    #[serde(default = "approved")]
    pub reopened: String,
    #[serde(default = "from_default")]
    pub from: Vec<String>,
}

fn yes() -> bool {
    true
}
fn implemented() -> String {
    "implemented".into()
}
fn approved() -> String {
    "approved".into()
}
fn from_default() -> Vec<String> {
    vec!["draft".into(), "review".into(), "approved".into()]
}

impl Default for Sync {
    fn default() -> Sync {
        Sync {
            enabled: true,
            done: implemented(),
            reopened: approved(),
            from: from_default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Product {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_empty_str")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// The board new issues go to (`stilla://f/<id>` or a path); inherited
    /// by sub-products that have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    /// The next number per code family (`R`, `UC`).
    #[serde(default)]
    pub counters: BTreeMap<String, u64>,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    #[serde(default)]
    pub use_cases: Vec<UseCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub products: Vec<Product>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Actor {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// `human` or `system`.
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Requirement {
    pub code: String,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing_if = "is_empty_str")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance: Vec<String>,
    #[serde(default, skip_serializing_if = "is_empty_str")]
    pub rationale: String,
    #[serde(default, skip_serializing_if = "is_empty_str")]
    pub source: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Requirement>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Step {
    #[serde(default)]
    pub actor: String,
    #[serde(default)]
    pub action: String,
}

/// An alternative flow or an extension, anchored to a step of the main flow.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Branch {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub at_step: u32,
    #[serde(default)]
    pub condition: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// The main-flow step it returns to (none: the use case ends).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejoin: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UseCase {
    pub code: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default, skip_serializing_if = "is_empty_str")]
    pub goal: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preconditions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow: Vec<Step>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternative_flows: Vec<Branch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<Branch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub postconditions: Vec<String>,
    /// Requirements this use case covers (codes in the same product).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<String>,
    /// «include» and «extend» other use cases (codes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub includes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<Value>,
    #[serde(flatten)]
    pub extra: Extra,
}

pub const TYPES: [(&str, char); 4] = [
    ("functional", 'F'),
    ("quality", 'Q'),
    ("performance", 'P'),
    ("constraint", 'C'),
];
pub const PRIORITIES: [&str; 3] = ["mandatory", "desirable", "optional"];
pub const STATUSES: [&str; 6] = [
    "draft",
    "review",
    "approved",
    "implemented",
    "verified",
    "rejected",
];

/// The letter of a requirement type; extensible types use their initial.
pub fn type_letter(kind: &str) -> char {
    TYPES
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, l)| *l)
        .or_else(|| kind.chars().next().map(|c| c.to_ascii_uppercase()))
        .filter(|c| c.is_ascii_alphabetic())
        .unwrap_or('F')
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ReqPatch {
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub priority: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
    pub acceptance: Option<Vec<String>>,
    pub rationale: Option<String>,
    pub source: Option<String>,
    pub tags: Option<Vec<String>>,
    pub issues: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UcPatch {
    pub title: Option<String>,
    pub actors: Option<Vec<String>>,
    pub goal: Option<String>,
    pub preconditions: Option<Vec<String>>,
    pub flow: Option<Vec<Step>>,
    pub alternative_flows: Option<Vec<Branch>>,
    pub extensions: Option<Vec<Branch>>,
    pub postconditions: Option<Vec<String>>,
    pub requirements: Option<Vec<String>>,
    pub includes: Option<Vec<String>>,
    pub extends: Option<Vec<String>>,
    /// `{ kind: custom, path }` to attach a diagram file; `null` clears.
    #[serde(deserialize_with = "nullable")]
    pub diagram: Option<Option<Value>>,
}

fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Every change the projects UI makes. `product` is a key path from the
/// root: `SHELF.WEB` (the root alone: `SHELF`).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    AddProduct {
        parent: String,
        key: String,
        name: String,
    },
    UpdateProduct {
        product: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        board: Option<String>,
    },
    DeleteProduct {
        product: String,
    },
    SetActor {
        product: String,
        id: String,
        name: String,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        persona: Option<String>,
    },
    DeleteActor {
        product: String,
        id: String,
    },
    AddRequirement {
        product: String,
        /// Under this requirement (code); top level when absent.
        #[serde(default)]
        parent: Option<String>,
        title: String,
        #[serde(rename = "type", default)]
        kind: Option<String>,
        #[serde(default)]
        priority: Option<String>,
    },
    UpdateRequirement {
        product: String,
        code: String,
        #[serde(flatten)]
        patch: ReqPatch,
    },
    DeleteRequirement {
        product: String,
        code: String,
    },
    /// Re-parent (to the top with no `parent`). The code stays unless
    /// `renumber`, which gives it (and its children) codes under the new
    /// parent.
    MoveRequirement {
        product: String,
        code: String,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default)]
        before: Option<String>,
        #[serde(default)]
        renumber: bool,
    },
    AddUseCase {
        product: String,
        title: String,
    },
    UpdateUseCase {
        product: String,
        code: String,
        #[serde(flatten)]
        patch: UcPatch,
    },
    DeleteUseCase {
        product: String,
        code: String,
    },
    SetSync(Sync),
}

#[derive(Debug)]
pub struct OpError(pub String);

fn err<T>(m: impl Into<String>) -> Result<T, OpError> {
    Err(OpError(m.into()))
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 16 && k.chars().all(|c| c.is_ascii_alphanumeric())
}

impl Project {
    pub fn new(key: &str, name: &str) -> Project {
        Project {
            stilla: KIND.into(),
            id: uuid::Uuid::new_v4().to_string(),
            product: Product {
                key: key.into(),
                name: name.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub fn parse(bytes: &[u8]) -> Result<Project, OpError> {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Project::new("PROJ", "Untitled project"));
        }
        let mut value: Value =
            serde_yaml_ng::from_slice(bytes).map_err(|e| OpError(format!("not a project: {e}")))?;
        // A hand-written file may be the product itself (`name:`,
        // `requirements:` at the top): wrap it.
        if let Some(map) = value.as_mapping_mut()
            && !map.contains_key("product")
            && ["name", "key", "requirements", "use_cases", "products"]
                .iter()
                .any(|k| map.contains_key(*k))
        {
            let mut product = serde_yaml_ng::Mapping::new();
            for k in [
                "name",
                "key",
                "description",
                "actors",
                "board",
                "counters",
                "requirements",
                "use_cases",
                "products",
            ] {
                if let Some(v) = map.remove(k) {
                    product.insert(k.into(), v);
                }
            }
            map.insert("product".into(), Value::Mapping(product));
        } else if let Some(map) = value.as_mapping_mut() {
            // A product next to stray product keys (what an older Stilla
            // saved from a flat file): fold them in where the product has
            // nothing of its own, so nothing written by hand is lost.
            let stray: Vec<(String, Value)> = PRODUCT_KEYS
                .iter()
                .filter_map(|k| map.get(*k).cloned().map(|v| (k.to_string(), v)))
                .collect();
            if let Some(Value::Mapping(product)) = map.get_mut("product") {
                for (k, v) in &stray {
                    let empty = match product.get(k.as_str()) {
                        None | Some(Value::Null) => true,
                        Some(Value::String(s)) => s.is_empty(),
                        Some(Value::Sequence(q)) => q.is_empty(),
                        _ => false,
                    };
                    if empty {
                        product.insert(k.as_str().into(), v.clone());
                    } else if let (Some(Value::Sequence(mine)), Value::Sequence(theirs)) =
                        (product.get_mut(k.as_str()), v)
                    {
                        // Both have entries: keep both, the stray ones first.
                        let mut all = theirs.clone();
                        all.append(mine);
                        *mine = all;
                    }
                }
                for (k, _) in &stray {
                    map.remove(k.as_str());
                }
            }
        }
        let mut p: Project =
            serde_yaml_ng::from_value(value).map_err(|e| OpError(format!("not a project: {e}")))?;
        if p.stilla.is_empty() {
            p.stilla = KIND.into();
        }
        if p.id.is_empty() {
            p.id = uuid::Uuid::new_v4().to_string();
        }
        if p.product.key.is_empty() {
            p.product.key = key_from(&p.product.name);
        }
        defaults(&mut p.product);
        fix_counters(&mut p.product);
        Ok(p)
    }

    pub fn to_yaml(&self) -> Vec<u8> {
        serde_yaml_ng::to_string(self)
            .unwrap_or_default()
            .into_bytes()
    }

    pub fn product(&self, path: &str) -> Result<&Product, OpError> {
        let mut keys = path.split('.');
        if keys.next() != Some(self.product.key.as_str()) {
            return err(format!("no product {path}"));
        }
        let mut p = &self.product;
        for k in keys {
            p = p
                .products
                .iter()
                .find(|c| c.key == k)
                .ok_or_else(|| OpError(format!("no product {path}")))?;
        }
        Ok(p)
    }

    pub fn product_mut(&mut self, path: &str) -> Result<&mut Product, OpError> {
        let mut keys = path.split('.');
        if keys.next() != Some(self.product.key.as_str()) {
            return err(format!("no product {path}"));
        }
        let mut p = &mut self.product;
        for k in keys {
            p = p
                .products
                .iter_mut()
                .find(|c| c.key == k)
                .ok_or_else(|| OpError(format!("no product {path}")))?;
        }
        Ok(p)
    }

    /// The board for a product: its own, else the nearest ancestor's.
    pub fn board_for(&self, path: &str) -> Option<String> {
        let mut best = self.product.board.clone();
        let mut p = &self.product;
        for k in path.split('.').skip(1) {
            match p.products.iter().find(|c| c.key == k) {
                Some(c) => {
                    p = c;
                    if c.board.is_some() {
                        best = c.board.clone();
                    }
                }
                None => break,
            }
        }
        best
    }

    /// The actors a product can use: its own and its ancestors'.
    pub fn actors_for(&self, path: &str) -> Vec<Actor> {
        let mut out: Vec<Actor> = self.product.actors.clone();
        let mut p = &self.product;
        for k in path.split('.').skip(1) {
            match p.products.iter().find(|c| c.key == k) {
                Some(c) => {
                    p = c;
                    for a in &c.actors {
                        out.retain(|x| x.id != a.id);
                        out.push(a.clone());
                    }
                }
                None => break,
            }
        }
        out
    }

    /// Every product with its key path, depth first.
    pub fn products(&self) -> Vec<(String, &Product)> {
        fn walk<'a>(p: &'a Product, prefix: &str, out: &mut Vec<(String, &'a Product)>) {
            let path = if prefix.is_empty() {
                p.key.clone()
            } else {
                format!("{prefix}.{}", p.key)
            };
            out.push((path.clone(), p));
            for c in &p.products {
                walk(c, &path, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.product, "", &mut out);
        out
    }

    pub fn apply(&mut self, op: Op) -> Result<Option<String>, OpError> {
        match op {
            Op::AddProduct { parent, key, name } => {
                let key = key.trim().to_ascii_uppercase();
                if !valid_key(&key) {
                    return err("a product key is letters and digits");
                }
                let p = self.product_mut(&parent)?;
                if p.products.iter().any(|c| c.key == key) {
                    return err(format!("{parent}.{key} exists"));
                }
                p.products.push(Product {
                    key: key.clone(),
                    name: if name.trim().is_empty() {
                        key.clone()
                    } else {
                        name.trim().into()
                    },
                    ..Default::default()
                });
                return Ok(Some(format!("{parent}.{key}")));
            }
            Op::UpdateProduct {
                product,
                name,
                key,
                description,
                board,
            } => {
                let is_root = !product.contains('.');
                let parent = product.rsplit_once('.').map(|(p, _)| p.to_string());
                if let Some(k) = &key {
                    let k = k.trim().to_ascii_uppercase();
                    if !valid_key(&k) {
                        return err("a product key is letters and digits");
                    }
                    let taken = match &parent {
                        Some(pp) => self.product(pp)?.products.iter().any(|c| c.key == k),
                        None => false,
                    };
                    if taken && !product.ends_with(&format!(".{k}")) {
                        return err(format!("{k} is taken"));
                    }
                }
                let _ = is_root;
                let p = self.product_mut(&product)?;
                if let Some(n) = name {
                    p.name = n.trim().into();
                }
                if let Some(k) = key {
                    p.key = k.trim().to_ascii_uppercase();
                }
                if let Some(d) = description {
                    p.description = d;
                }
                if let Some(b) = board {
                    p.board = Some(b).filter(|b| !b.trim().is_empty());
                }
            }
            Op::DeleteProduct { product } => {
                let Some((parent, key)) = product.rsplit_once('.') else {
                    return err("the root product stays");
                };
                let p = self.product_mut(parent)?;
                p.products.retain(|c| c.key != key);
            }
            Op::SetActor {
                product,
                id,
                name,
                kind,
                persona,
            } => {
                let p = self.product_mut(&product)?;
                let id = slug(if id.is_empty() { &name } else { &id });
                match p.actors.iter_mut().find(|a| a.id == id) {
                    Some(a) => {
                        a.name = name;
                        if let Some(k) = kind {
                            a.kind = k;
                        }
                        if persona.is_some() {
                            a.persona = persona.filter(|s| !s.is_empty());
                        }
                    }
                    None => p.actors.push(Actor {
                        id: id.clone(),
                        name,
                        kind: kind.unwrap_or_else(|| "human".into()),
                        persona: persona.filter(|s| !s.is_empty()),
                        ..Default::default()
                    }),
                }
                return Ok(Some(id));
            }
            Op::DeleteActor { product, id } => {
                let p = self.product_mut(&product)?;
                p.actors.retain(|a| a.id != id);
                for uc in &mut p.use_cases {
                    uc.actors.retain(|a| *a != id);
                }
            }
            Op::AddRequirement {
                product,
                parent,
                title,
                kind,
                priority,
            } => {
                if title.trim().is_empty() {
                    return err("a requirement needs a title");
                }
                let kind = kind.unwrap_or_else(|| "functional".into());
                let priority = priority.unwrap_or_else(|| "mandatory".into());
                let p = self.product_mut(&product)?;
                let code = match &parent {
                    None => {
                        let n = p.counters.entry("R".into()).or_insert(0);
                        let code = format!("R{n}");
                        *n += 1;
                        code
                    }
                    Some(pc) => {
                        let parent = find_req_mut(&mut p.requirements, pc)
                            .ok_or_else(|| OpError(format!("no requirement {pc}")))?;
                        next_child_code(parent, &kind)
                    }
                };
                let req = Requirement {
                    code: code.clone(),
                    title: title.trim().into(),
                    kind,
                    priority,
                    status: "draft".into(),
                    ..Default::default()
                };
                match &parent {
                    None => p.requirements.push(req),
                    Some(pc) => find_req_mut(&mut p.requirements, pc)
                        .expect("found above")
                        .children
                        .push(req),
                }
                return Ok(Some(code));
            }
            Op::UpdateRequirement {
                product,
                code,
                patch,
            } => {
                let p = self.product_mut(&product)?;
                let r = find_req_mut(&mut p.requirements, &code)
                    .ok_or_else(|| OpError(format!("no requirement {code}")))?;
                if let Some(t) = patch.title {
                    if t.trim().is_empty() {
                        return err("a requirement needs a title");
                    }
                    r.title = t.trim().into();
                }
                if let Some(v) = patch.kind {
                    r.kind = v;
                }
                if let Some(v) = patch.priority {
                    if !PRIORITIES.contains(&v.as_str()) {
                        return err(format!("priority is one of {}", PRIORITIES.join(", ")));
                    }
                    r.priority = v;
                }
                if let Some(v) = patch.status {
                    if !STATUSES.contains(&v.as_str()) {
                        return err(format!("status is one of {}", STATUSES.join(", ")));
                    }
                    r.status = v;
                }
                if let Some(v) = patch.description {
                    r.description = v;
                }
                if let Some(v) = patch.acceptance {
                    r.acceptance = v.into_iter().filter(|s| !s.trim().is_empty()).collect();
                }
                if let Some(v) = patch.rationale {
                    r.rationale = v;
                }
                if let Some(v) = patch.source {
                    r.source = v;
                }
                if let Some(v) = patch.tags {
                    r.tags = v;
                }
                if let Some(v) = patch.issues {
                    r.issues = v;
                }
            }
            Op::DeleteRequirement { product, code } => {
                let p = self.product_mut(&product)?;
                if remove_req(&mut p.requirements, &code).is_none() {
                    return err(format!("no requirement {code}"));
                }
                // Codes are never reused; references go.
                for uc in &mut p.use_cases {
                    uc.requirements
                        .retain(|c| *c != code && !c.starts_with(&code));
                }
            }
            Op::MoveRequirement {
                product,
                code,
                parent,
                before,
                renumber,
            } => {
                let p = self.product_mut(&product)?;
                let moving = find_req(&p.requirements, &code)
                    .ok_or_else(|| OpError(format!("no requirement {code}")))?
                    .clone();
                if let Some(pc) = &parent {
                    if find_req(std::slice::from_ref(&moving), pc).is_some() {
                        return err("a requirement cannot go under itself");
                    }
                    if find_req(&p.requirements, pc).is_none() {
                        return err(format!("no requirement {pc}"));
                    }
                }
                let mut req = remove_req(&mut p.requirements, &code).expect("found above");
                if renumber {
                    let new = match &parent {
                        Some(pc) => next_child_code(
                            find_req_mut(&mut p.requirements, pc).expect("checked"),
                            &req.kind,
                        ),
                        None => {
                            let n = p.counters.entry("R".into()).or_insert(0);
                            let new = format!("R{n}");
                            *n += 1;
                            new
                        }
                    };
                    recode(&mut req, &new);
                }
                let new_code = req.code.clone();
                let siblings = match &parent {
                    None => &mut p.requirements,
                    Some(pc) => {
                        &mut find_req_mut(&mut p.requirements, pc)
                            .expect("found")
                            .children
                    }
                };
                let at = before
                    .and_then(|b| siblings.iter().position(|r| r.code == b))
                    .unwrap_or(siblings.len());
                siblings.insert(at, req);
                if new_code != code {
                    for uc in &mut p.use_cases {
                        for c in &mut uc.requirements {
                            if let Some(rest) = c.strip_prefix(&code) {
                                *c = format!("{new_code}{rest}");
                            }
                        }
                    }
                }
                return Ok(Some(new_code));
            }
            Op::AddUseCase { product, title } => {
                if title.trim().is_empty() {
                    return err("a use case needs a title");
                }
                let p = self.product_mut(&product)?;
                let n = p.counters.entry("UC".into()).or_insert(1);
                let code = format!("UC{n}");
                *n += 1;
                p.use_cases.push(UseCase {
                    code: code.clone(),
                    title: title.trim().into(),
                    ..Default::default()
                });
                return Ok(Some(code));
            }
            Op::UpdateUseCase {
                product,
                code,
                patch,
            } => {
                let p = self.product_mut(&product)?;
                let uc = p
                    .use_cases
                    .iter_mut()
                    .find(|u| u.code == code)
                    .ok_or_else(|| OpError(format!("no use case {code}")))?;
                macro_rules! set {
                    ($($f:ident),*) => { $( if let Some(v) = patch.$f { uc.$f = v; } )* };
                }
                if let Some(t) = &patch.title
                    && t.trim().is_empty()
                {
                    return err("a use case needs a title");
                }
                set!(
                    title,
                    actors,
                    goal,
                    preconditions,
                    flow,
                    alternative_flows,
                    extensions,
                    postconditions,
                    requirements,
                    includes,
                    extends
                );
                if let Some(d) = patch.diagram {
                    uc.diagram = d;
                }
                uc.includes.retain(|c| *c != code);
                uc.extends.retain(|c| *c != code);
            }
            Op::SetSync(sync) => {
                for st in [&sync.done, &sync.reopened].into_iter().chain(&sync.from) {
                    if !STATUSES.contains(&st.as_str()) {
                        return err(format!("{st} is not a status"));
                    }
                }
                self.sync = (sync != Sync::default()).then_some(sync);
            }
            Op::DeleteUseCase { product, code } => {
                let p = self.product_mut(&product)?;
                p.use_cases.retain(|u| u.code != code);
                for uc in &mut p.use_cases {
                    uc.includes.retain(|c| *c != code);
                    uc.extends.retain(|c| *c != code);
                }
            }
        }
        Ok(None)
    }
}

/// `Website` → `WEBSITE`, at most 8 letters and digits.
fn key_from(name: &str) -> String {
    let k: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_uppercase();
    if k.is_empty() { "PROJ".into() } else { k }
}

/// What a hand-written requirement leaves out, and sub-product keys.
fn defaults(p: &mut Product) {
    fn reqs(list: &mut [Requirement]) {
        for r in list {
            if r.kind.is_empty() {
                r.kind = "functional".into();
            }
            if r.priority.is_empty() {
                r.priority = "mandatory".into();
            }
            if r.status.is_empty() {
                r.status = "draft".into();
            }
            reqs(&mut r.children);
        }
    }
    reqs(&mut p.requirements);
    for c in &mut p.products {
        if c.key.is_empty() {
            c.key = key_from(&c.name);
        }
        defaults(c);
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "actor".into() } else { out }
}

fn next_child_code(parent: &mut Requirement, kind: &str) -> String {
    let letter = type_letter(kind);
    let n = parent.counters.entry(letter.to_string()).or_insert(1);
    let code = format!("{}{letter}{n}", parent.code);
    *n += 1;
    code
}

/// A requirement and its children take a new code prefix.
fn recode(r: &mut Requirement, new: &str) {
    let old = std::mem::replace(&mut r.code, new.to_string());
    for c in &mut r.children {
        let rest = c.code.strip_prefix(&old).unwrap_or(&c.code).to_string();
        recode(c, &format!("{new}{rest}"));
    }
}

/// Counters past every code in the file, so a hand edit never makes a
/// generated code collide.
fn fix_counters(p: &mut Product) {
    let top = p
        .requirements
        .iter()
        .filter_map(|r| r.code.strip_prefix('R')?.parse::<u64>().ok())
        .max();
    if let Some(m) = top {
        let n = p.counters.entry("R".into()).or_insert(0);
        *n = (*n).max(m + 1);
    }
    let uc = p
        .use_cases
        .iter()
        .filter_map(|u| u.code.strip_prefix("UC")?.parse::<u64>().ok())
        .max();
    if let Some(m) = uc {
        let n = p.counters.entry("UC".into()).or_insert(1);
        *n = (*n).max(m + 1);
    }
    fn reqs(list: &mut [Requirement]) {
        for r in list {
            for c in &r.children {
                if let Some(rest) = c.code.strip_prefix(&r.code) {
                    let mut chars = rest.chars();
                    if let Some(letter) = chars.next()
                        && let Ok(n) = chars.as_str().parse::<u64>()
                    {
                        let e = r.counters.entry(letter.to_string()).or_insert(1);
                        *e = (*e).max(n + 1);
                    }
                }
            }
            reqs(&mut r.children);
        }
    }
    reqs(&mut p.requirements);
    for c in &mut p.products {
        fix_counters(c);
    }
}

pub fn find_req<'a>(list: &'a [Requirement], code: &str) -> Option<&'a Requirement> {
    for r in list {
        if r.code == code {
            return Some(r);
        }
        if let Some(found) = find_req(&r.children, code) {
            return Some(found);
        }
    }
    None
}

pub fn find_req_mut<'a>(list: &'a mut [Requirement], code: &str) -> Option<&'a mut Requirement> {
    for r in list {
        if r.code == code {
            return Some(r);
        }
        if let Some(found) = find_req_mut(&mut r.children, code) {
            return Some(found);
        }
    }
    None
}

fn remove_req(list: &mut Vec<Requirement>, code: &str) -> Option<Requirement> {
    if let Some(i) = list.iter().position(|r| r.code == code) {
        return Some(list.remove(i));
    }
    for r in list.iter_mut() {
        if let Some(found) = remove_req(&mut r.children, code) {
            return Some(found);
        }
    }
    None
}

/// Every requirement in a product, depth first, with its depth.
pub fn all_reqs(p: &Product) -> Vec<(usize, &Requirement)> {
    fn walk<'a>(list: &'a [Requirement], depth: usize, out: &mut Vec<(usize, &'a Requirement)>) {
        for r in list {
            out.push((depth, r));
            walk(&r.children, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(&p.requirements, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(json: &str) -> Op {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn codes_follow_the_scheme_and_are_never_reused() {
        let mut p = Project::new("SHELF", "ShelfApp");
        assert_eq!(
            p.apply(op(
                r#"{"op":"add_product","parent":"SHELF","key":"web","name":"WebApp"}"#
            ))
            .unwrap(),
            Some("SHELF.WEB".into())
        );
        let add = |p: &mut Project, json: &str| p.apply(op(json)).unwrap().unwrap();
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","title":"User can sign in"}"#
            ),
            "R0"
        );
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","title":"Search"}"#
            ),
            "R1"
        );
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","parent":"R0","title":"OAuth"}"#
            ),
            "R0F1"
        );
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","parent":"R0","title":"Fast","type":"quality"}"#
            ),
            "R0Q1"
        );
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","parent":"R0F1","title":"p95","type":"performance"}"#
            ),
            "R0F1P1"
        );
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_use_case","product":"SHELF.WEB","title":"Borrow a book"}"#
            ),
            "UC1"
        );
        // Priority never changes a code.
        p.apply(op(r#"{"op":"update_requirement","product":"SHELF.WEB","code":"R0F1","priority":"desirable"}"#)).unwrap();
        assert!(find_req(&p.product("SHELF.WEB").unwrap().requirements, "R0F1").is_some());
        // Deleted codes are not given out again.
        p.apply(op(
            r#"{"op":"delete_requirement","product":"SHELF.WEB","code":"R1"}"#,
        ))
        .unwrap();
        assert_eq!(
            add(
                &mut p,
                r#"{"op":"add_requirement","product":"SHELF.WEB","title":"Again"}"#
            ),
            "R2"
        );
        // Round trip, and counters survive a hand edit that drops them.
        let again = Project::parse(&p.to_yaml()).unwrap();
        assert_eq!(again, p);
        let yaml = String::from_utf8(p.to_yaml())
            .unwrap()
            .replace("counters:", "old_counters:");
        let mut hand = Project::parse(yaml.as_bytes()).unwrap();
        assert_eq!(
            add(
                &mut hand,
                r#"{"op":"add_requirement","product":"SHELF.WEB","title":"Next"}"#
            ),
            "R3"
        );
        assert_eq!(
            add(
                &mut hand,
                r#"{"op":"add_requirement","product":"SHELF.WEB","parent":"R0","title":"x"}"#
            ),
            "R0F2"
        );
    }

    #[test]
    fn a_flat_hand_written_file_is_the_product() {
        let p = Project::parse(b"# Requirements project (doc 09).\nname: Website\nrequirements:\n  - code: R1\n    title: Fast\n    children:\n      - code: R1F1\n        title: Cached\n").unwrap();
        assert_eq!(
            (p.product.key.as_str(), p.product.name.as_str()),
            ("WEBSITE", "Website")
        );
        let r = &p.product.requirements[0];
        assert_eq!(
            (r.kind.as_str(), r.priority.as_str(), r.status.as_str()),
            ("functional", "mandatory", "draft")
        );
        assert_eq!(p.product.counters["R"], 2);
        assert_eq!(r.counters["F"], 2);
    }

    #[test]
    fn stray_product_keys_are_folded_back() {
        let p = Project::parse(b"stilla: project/1\nproduct:\n  key: PROJ\n  name: ''\n  requirements: []\n  use_cases:\n  - code: UC1\n    title: New\nname: Website\nrequirements:\n- code: R1\n  title: Fast\n").unwrap();
        assert_eq!(p.product.name, "Website");
        assert_eq!(p.product.requirements[0].code, "R1");
        assert_eq!(p.product.use_cases[0].code, "UC1");
        assert!(!p.extra.contains_key("requirements"));
    }

    #[test]
    fn moving_keeps_codes_unless_renumbered() {
        let mut p = Project::new("S", "S");
        for t in ["a", "b"] {
            p.apply(Op::AddRequirement {
                product: "S".into(),
                parent: None,
                title: t.into(),
                kind: None,
                priority: None,
            })
            .unwrap();
        }
        p.apply(Op::AddRequirement {
            product: "S".into(),
            parent: Some("R0".into()),
            title: "child".into(),
            kind: None,
            priority: None,
        })
        .unwrap();
        p.apply(Op::AddUseCase {
            product: "S".into(),
            title: "u".into(),
        })
        .unwrap();
        p.apply(op(
            r#"{"op":"update_use_case","product":"S","code":"UC1","requirements":["R0F1"]}"#,
        ))
        .unwrap();
        // Keep the code.
        p.apply(op(
            r#"{"op":"move_requirement","product":"S","code":"R0","parent":"R1"}"#,
        ))
        .unwrap();
        assert_eq!(p.product.requirements[0].children[0].code, "R0");
        // Renumber: R0 → R1F1, its child R0F1 → R1F1F1, links follow.
        let new = p.apply(op(r#"{"op":"move_requirement","product":"S","code":"R0","parent":"R1","renumber":true}"#)).unwrap();
        assert_eq!(new.as_deref(), Some("R1F1"));
        assert_eq!(
            p.product.requirements[0].children[0].children[0].code,
            "R1F1F1"
        );
        assert_eq!(p.product.use_cases[0].requirements, ["R1F1F1"]);
        // Not under itself.
        assert!(
            p.apply(op(
                r#"{"op":"move_requirement","product":"S","code":"R1","parent":"R1F1"}"#
            ))
            .is_err()
        );
    }
}
