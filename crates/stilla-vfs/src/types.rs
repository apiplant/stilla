//! File-type resolution (doc 02): directory kinds first, then the extension.

use std::path::Path;

/// The MIME of a directory: a kind when its markers say so, else a folder.
/// Only `stat`-cheap checks, since this runs for every directory listed.
pub async fn dir_mime(host: &Path, name: &str) -> &'static str {
    let exists =
        |p: std::path::PathBuf| async move { tokio::fs::try_exists(p).await.unwrap_or(false) };
    if exists(host.join(".stilla-media.toml")).await {
        return "inode/x-stilla-media";
    }
    if name.ends_with(".sproj") && exists(host.join("project.yaml")).await {
        return "inode/x-stilla-project";
    }
    if name.ends_with(".kanban") && exists(host.join("board.yaml")).await {
        return "inode/x-stilla-kanban";
    }
    if name.ends_with(".flow") && exists(host.join("flow.yaml")).await {
        return "inode/x-stilla-automation";
    }
    if exists(host.join(".git")).await {
        return "inode/x-git-repo";
    }
    if name.ends_with(".git")
        && exists(host.join("HEAD")).await
        && exists(host.join("objects")).await
        && exists(host.join("refs")).await
    {
        return "inode/x-git-repo";
    }
    "inode/directory"
}

/// [`dir_mime`] for blocking code.
pub fn dir_mime_blocking(host: &Path, name: &str) -> &'static str {
    let exists = |p: std::path::PathBuf| p.exists();
    if exists(host.join(".stilla-media.toml")) {
        return "inode/x-stilla-media";
    }
    if name.ends_with(".sproj") && exists(host.join("project.yaml")) {
        return "inode/x-stilla-project";
    }
    if name.ends_with(".kanban") && exists(host.join("board.yaml")) {
        return "inode/x-stilla-kanban";
    }
    if name.ends_with(".flow") && exists(host.join("flow.yaml")) {
        return "inode/x-stilla-automation";
    }
    if exists(host.join(".git")) {
        return "inode/x-git-repo";
    }
    if name.ends_with(".git")
        && exists(host.join("HEAD"))
        && exists(host.join("objects"))
        && exists(host.join("refs"))
    {
        return "inode/x-git-repo";
    }
    "inode/directory"
}

/// The MIME of a file, from its name. Stilla's own formats first.
pub fn file_mime(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".todo.md") {
        return "application/vnd.stilla.todo".into();
    }
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let native = match ext {
        "sdoc" => Some("application/vnd.stilla.doc+json"),
        "ssheet" => Some("application/vnd.stilla.sheet+json"),
        "sbase" => Some("application/vnd.stilla.base+json"),
        "todo" => Some("application/vnd.stilla.todo"),
        "kanban" => Some("application/vnd.stilla.kanban+yaml"),
        "sproj" => Some("application/vnd.stilla.project+yaml"),
        "mount" => Some("application/vnd.stilla.mount+toml"),
        "md" | "markdown" => Some("text/markdown"),
        _ => None,
    };
    if let Some(mime) = native {
        return mime.into();
    }
    mime_guess::from_ext(ext)
        .first_raw()
        .unwrap_or("application/octet-stream")
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_formats_win() {
        assert_eq!(file_mime("Spec.sdoc"), "application/vnd.stilla.doc+json");
        assert_eq!(file_mime("week.todo.md"), "application/vnd.stilla.todo");
        assert_eq!(file_mime("README.md"), "text/markdown");
        assert_eq!(file_mime("a.PNG"), "image/png");
        assert_eq!(file_mime("noext"), "application/octet-stream");
    }

    #[tokio::test]
    async fn directory_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("proj");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        assert_eq!(dir_mime(&repo, "proj").await, "inode/x-git-repo");
        let flow = dir.path().join("nightly.flow");
        std::fs::create_dir_all(&flow).unwrap();
        assert_eq!(dir_mime(&flow, "nightly.flow").await, "inode/directory");
        std::fs::write(flow.join("flow.yaml"), "steps: []").unwrap();
        assert_eq!(
            dir_mime(&flow, "nightly.flow").await,
            "inode/x-stilla-automation"
        );
    }
}
