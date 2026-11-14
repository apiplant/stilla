//! Where a project lives (doc 09): one `.sproj` file, or a `Name.sproj/`
//! folder that diffs better in git:
//!
//! ```text
//! Name.sproj/project.yaml                         the product tree, without requirements and use cases
//! Name.sproj/products/SHELF.WEB/requirements/R0F1.md   front matter + description
//! Name.sproj/products/SHELF.WEB/use-cases/UC1.md       front matter + goal
//! ```
//!
//! A requirement file names its `parent` and its `position` among its
//! siblings. Saving rewrites only the files whose content changed.

use std::collections::BTreeMap;

use serde_yaml_ng::Value;
use stilla_plugin_api::{
    Actor, Caller, Error, FileKind, FileMeta, Result, VfsPath, Workspace, host, read_file,
    write_file, write_file_as,
};

use crate::model::{Product, Project, Requirement, UseCase};

pub const PROJECT_FILE: &str = "project.yaml";

fn bad(e: crate::model::OpError) -> Error {
    Error::BadRequest(e.0)
}

/// `a/b/c.md` under `root`, one checked segment at a time.
fn join(root: &VfsPath, rel: &str) -> Result<VfsPath> {
    rel.split('/').try_fold(root.clone(), |p, seg| p.join(seg))
}

pub async fn is_folder(ws: &Workspace, path: &VfsPath) -> bool {
    matches!(ws.fs.stat(path).await, Ok(m) if m.kind == FileKind::Dir)
}

fn front(yaml: &Value, body: &str) -> Vec<u8> {
    let mut out = format!(
        "---\n{}---\n",
        serde_yaml_ng::to_string(yaml).unwrap_or_default()
    );
    if !body.trim().is_empty() {
        out.push('\n');
        out.push_str(body.trim_end());
        out.push('\n');
    }
    out.into_bytes()
}

fn split(text: &str) -> Option<(Value, String)> {
    let rest = text.strip_prefix("---\n")?;
    let (yaml, body) = match rest.find("\n---\n") {
        Some(i) => (&rest[..i + 1], &rest[i + 5..]),
        None => (
            rest.strip_suffix("---\n")
                .or_else(|| rest.strip_suffix("\n---"))?,
            "",
        ),
    };
    Some((
        serde_yaml_ng::from_str(yaml).ok()?,
        body.trim_start_matches('\n').to_string(),
    ))
}

/// The folder's files for a project: relative path → bytes.
pub fn render(project: &Project) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut head = project.clone();
    fn strip(p: &mut Product) {
        p.requirements.clear();
        p.use_cases.clear();
        p.products.iter_mut().for_each(strip);
    }
    strip(&mut head.product);
    files.insert(PROJECT_FILE.to_string(), head.to_yaml());
    for (path, product) in project.products() {
        fn reqs(
            list: &[Requirement],
            parent: Option<&str>,
            dir: &str,
            files: &mut BTreeMap<String, Vec<u8>>,
        ) {
            for (i, r) in list.iter().enumerate() {
                let mut flat = r.clone();
                flat.children.clear();
                let body = std::mem::take(&mut flat.description);
                let mut v = serde_yaml_ng::to_value(&flat).unwrap_or(Value::Null);
                if let Some(m) = v.as_mapping_mut() {
                    if let Some(p) = parent {
                        m.insert("parent".into(), p.into());
                    }
                    m.insert("position".into(), (i as u64).into());
                }
                files.insert(
                    format!("{dir}/requirements/{}.md", r.code),
                    front(&v, &body),
                );
                reqs(&r.children, Some(&r.code), dir, files);
            }
        }
        let dir = format!("products/{path}");
        reqs(&product.requirements, None, &dir, &mut files);
        for (i, u) in product.use_cases.iter().enumerate() {
            let mut flat = u.clone();
            let body = std::mem::take(&mut flat.goal);
            let mut v = serde_yaml_ng::to_value(&flat).unwrap_or(Value::Null);
            if let Some(m) = v.as_mapping_mut() {
                m.insert("position".into(), (i as u64).into());
            }
            files.insert(format!("{dir}/use-cases/{}.md", u.code), front(&v, &body));
        }
    }
    files
}

/// A project from its folder's files (relative path → text).
pub fn assemble(files: &BTreeMap<String, String>) -> Result<Project> {
    let head = files
        .get(PROJECT_FILE)
        .ok_or_else(|| Error::BadRequest(format!("no {PROJECT_FILE} in the project folder")))?;
    let mut project = Project::parse(head.as_bytes()).map_err(bad)?;
    let paths: Vec<String> = project.products().into_iter().map(|(p, _)| p).collect();
    for path in paths {
        let dir = format!("products/{path}/");
        let mut reqs: Vec<(Option<String>, u64, Requirement)> = Vec::new();
        let mut ucs: Vec<(u64, UseCase)> = Vec::new();
        for (name, text) in files.range(dir.clone()..) {
            let Some(rest) = name.strip_prefix(&dir) else {
                break;
            };
            let Some((mut v, body)) = split(text) else {
                tracing::warn!(%name, "skipping a project file that does not parse");
                continue;
            };
            let take = |v: &mut Value, k: &str| v.as_mapping_mut().and_then(|m| m.remove(k));
            let position = take(&mut v, "position")
                .and_then(|p| p.as_u64())
                .unwrap_or(u64::MAX);
            if rest.starts_with("requirements/") {
                let parent = take(&mut v, "parent").and_then(|p| p.as_str().map(str::to_string));
                if let Ok(mut r) = serde_yaml_ng::from_value::<Requirement>(v) {
                    r.description = body.trim_end().to_string();
                    reqs.push((parent, position, r));
                }
            } else if rest.starts_with("use-cases/")
                && let Ok(mut u) = serde_yaml_ng::from_value::<UseCase>(v)
            {
                u.goal = body.trim().to_string();
                ucs.push((position, u));
            }
        }
        reqs.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.code.cmp(&b.2.code)));
        ucs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.code.cmp(&b.1.code)));
        fn tree(
            parent: Option<&str>,
            all: &mut Vec<(Option<String>, u64, Requirement)>,
        ) -> Vec<Requirement> {
            let mine: Vec<_> = {
                let (m, rest): (Vec<_>, Vec<_>) = std::mem::take(all)
                    .into_iter()
                    .partition(|x| x.0.as_deref() == parent);
                *all = rest;
                m
            };
            mine.into_iter()
                .map(|(_, _, mut r)| {
                    r.children = tree(Some(&r.code.clone()), all);
                    r
                })
                .collect()
        }
        let mut top = tree(None, &mut reqs);
        // A parent that no longer exists: keep its orphans at the top.
        top.extend(reqs.into_iter().map(|(_, _, r)| r));
        let product = project.product_mut(&path).map_err(bad)?;
        product.requirements = top;
        product.use_cases = ucs.into_iter().map(|(_, u)| u).collect();
    }
    // Counters past every code read from the files.
    Project::parse(&project.to_yaml()).map_err(bad)
}

/// Every file under a folder, relative path → text.
async fn read_tree(ws: &Workspace, root: &VfsPath) -> Result<(BTreeMap<String, String>, String)> {
    let host_root = ws.fs.host_path(root).await?;
    let mut files = BTreeMap::new();
    let mut etag = String::new();
    let mut stack = vec![(host_root, String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let mut rd = tokio::fs::read_dir(&dir).await.map_err(Error::Io)?;
        while let Some(e) = rd.next_entry().await.map_err(Error::Io)? {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let ty = e.file_type().await.map_err(Error::Io)?;
            if ty.is_dir() {
                stack.push((e.path(), child));
            } else if child == PROJECT_FILE || child.ends_with(".md") {
                let (bytes, meta) = read_file(ws, &join(root, &child)?).await?;
                etag.push_str(&meta.etag);
                files.insert(child, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    Ok((files, etag))
}

fn fold(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("\"{h:016x}\"")
}

pub async fn load(ws: &Workspace, path: &VfsPath) -> Result<(Project, String)> {
    if !is_folder(ws, path).await {
        let (bytes, meta) = read_file(ws, path).await?;
        return Ok((Project::parse(&bytes).map_err(bad)?, meta.etag));
    }
    let (files, etags) = read_tree(ws, path).await?;
    Ok((assemble(&files)?, fold(&etags)))
}

async fn save_file(
    ws: &Workspace,
    path: &VfsPath,
    bytes: &[u8],
    caller: Option<&Caller>,
) -> Result<FileMeta> {
    match caller {
        Some(caller) => write_file_as(ws, path, bytes, caller, "projects").await,
        None => {
            write_file(
                ws,
                path,
                bytes,
                Actor {
                    user: None,
                    source: "projects",
                },
            )
            .await
        }
    }
}

/// Write back what changed since `before`; returns the new etag.
pub async fn save(
    ws: &Workspace,
    path: &VfsPath,
    project: &Project,
    before: &Project,
    caller: Option<&Caller>,
) -> Result<String> {
    if !is_folder(ws, path).await {
        return Ok(save_file(ws, path, &project.to_yaml(), caller).await?.etag);
    }
    let (new, old) = (render(project), render(before));
    for (rel, bytes) in &new {
        if old.get(rel) != Some(bytes) {
            save_file(ws, &join(path, rel)?, bytes, caller).await?;
        }
    }
    for rel in old.keys() {
        if !new.contains_key(rel) {
            let file = join(path, rel)?;
            if ws.fs.exists(&file).await? {
                host()
                    .files
                    .delete(
                        ws,
                        &file,
                        Actor {
                            user: caller.and_then(|caller| caller.user_id()),
                            source: "projects",
                        },
                    )
                    .await?;
            }
        }
    }
    Ok(load(ws, path).await?.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_round_trip() {
        let p = Project::parse(crate::export::EXAMPLE.as_bytes()).unwrap();
        let files: BTreeMap<String, String> = render(&p)
            .into_iter()
            .map(|(k, v)| (k, String::from_utf8(v).unwrap()))
            .collect();
        assert!(files.contains_key("products/SHELF.WEB/requirements/R0F1.md"));
        assert!(files["products/SHELF.WEB/requirements/R0F1.md"].contains("parent: R0"));
        assert!(
            files["products/SHELF.WEB/use-cases/UC1.md"].ends_with("Member takes a book home\n")
        );
        assert!(!files[PROJECT_FILE].contains("Borrow a book"));
        let back = assemble(&files).unwrap();
        assert_eq!(back.product, p.product);
    }
}
