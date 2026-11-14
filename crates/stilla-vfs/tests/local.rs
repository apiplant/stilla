use stilla_core::{Error, FileKind, VfsPath};
use stilla_vfs::{ListOpts, LocalFs, WriteOpts};

fn p(s: &str) -> VfsPath {
    VfsPath::parse(s).unwrap()
}

async fn fresh() -> (tempfile::TempDir, LocalFs) {
    let dir = tempfile::tempdir().unwrap();
    let fs = LocalFs::open(dir.path().join("ws")).await.unwrap();
    (dir, fs)
}

#[tokio::test]
async fn write_list_read_move_copy_delete() {
    let (_dir, fs) = fresh().await;
    fs.mkdir(&p("/Work")).await.unwrap();
    let meta = fs
        .write_all(&p("/Work/b.txt"), b"hello", WriteOpts::default())
        .await
        .unwrap();
    assert_eq!(meta.size, 5);
    assert_eq!(meta.mime, "text/plain");
    fs.write_all(&p("/Work/A.md"), b"# a", WriteOpts::default())
        .await
        .unwrap();
    fs.mkdir(&p("/Work/zdir")).await.unwrap();

    let listing = fs.list(&p("/Work"), &ListOpts::default()).await.unwrap();
    let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["zdir", "A.md", "b.txt"]);

    // The internal dir is never listed.
    let root = fs
        .list(
            &VfsPath::root(),
            &ListOpts {
                hidden: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(root.entries.len(), 1);

    fs.rename(&p("/Work/b.txt"), &p("/Work/zdir/c.txt"), false)
        .await
        .unwrap();
    assert!(!fs.exists(&p("/Work/b.txt")).await.unwrap());
    fs.copy(&p("/Work/zdir"), &p("/Copy"), false).await.unwrap();
    let (mut file, _) = fs.read(&p("/Copy/c.txt")).await.unwrap();
    let mut body = String::new();
    tokio::io::AsyncReadExt::read_to_string(&mut file, &mut body)
        .await
        .unwrap();
    assert_eq!(body, "hello");

    assert!(matches!(
        fs.copy(&p("/Work"), &p("/Work/zdir/in"), false).await,
        Err(Error::BadRequest(_))
    ));
    assert!(matches!(
        fs.rename(&p("/Work/A.md"), &p("/Copy/c.txt"), false).await,
        Err(Error::AlreadyExists(_))
    ));
    fs.delete(&p("/Work")).await.unwrap();
    assert!(matches!(
        fs.stat(&p("/Work")).await,
        Err(Error::NotFound(_))
    ));
    assert!(fs.delete(&VfsPath::root()).await.is_err());
}

#[tokio::test]
async fn pagination() {
    let (_dir, fs) = fresh().await;
    for i in 0..5 {
        fs.write_all(&p(&format!("/f{i}")), b"", WriteOpts::default())
            .await
            .unwrap();
    }
    let first = fs
        .list(
            &VfsPath::root(),
            &ListOpts {
                limit: 2,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(first.entries.len(), 2);
    assert_eq!(first.total, 5);
    let cursor = first.next_cursor.unwrap();
    let rest = fs
        .list(
            &VfsPath::root(),
            &ListOpts {
                cursor: Some(cursor),
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(rest.entries.len(), 3);
    assert!(rest.next_cursor.is_none());
}

#[tokio::test]
async fn preconditions_and_limits() {
    let (_dir, fs) = fresh().await;
    let v1 = fs
        .write_all(&p("/doc.txt"), b"one", WriteOpts::default())
        .await
        .unwrap();
    let stale = WriteOpts {
        if_match: Some("\"nope\"".into()),
        ..Default::default()
    };
    assert!(matches!(
        fs.write_all(&p("/doc.txt"), b"x", stale).await,
        Err(Error::PreconditionFailed(_))
    ));
    let fresh_tag = WriteOpts {
        if_match: Some(v1.etag),
        ..Default::default()
    };
    fs.write_all(&p("/doc.txt"), b"two!", fresh_tag)
        .await
        .unwrap();
    let create_only = WriteOpts {
        create_only: true,
        ..Default::default()
    };
    assert!(matches!(
        fs.write_all(&p("/doc.txt"), b"x", create_only).await,
        Err(Error::AlreadyExists(_))
    ));

    let small = WriteOpts {
        max_bytes: Some(3),
        ..Default::default()
    };
    assert!(matches!(
        fs.write_all(&p("/big"), b"four", small).await,
        Err(Error::TooLarge(_))
    ));
    // A refused or abandoned write leaves nothing behind.
    let all = fs
        .list(
            &VfsPath::root(),
            &ListOpts {
                hidden: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        all.entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["doc.txt"]
    );
    assert!(matches!(
        fs.write_all(&p("/a/b"), b"", WriteOpts::default()).await,
        Err(Error::NotFound(_))
    ));
    let parents = WriteOpts {
        create_parents: true,
        ..Default::default()
    };
    assert_eq!(
        fs.write_all(&p("/a/b"), b"", parents).await.unwrap().kind,
        FileKind::File
    );
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_are_resolved() {
    let (dir, fs) = fresh().await;
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("secret"), "s").unwrap();
    std::os::unix::fs::symlink(&outside, fs.root().join("escape")).unwrap();
    std::fs::create_dir(fs.root().join("inner")).unwrap();
    std::os::unix::fs::symlink(fs.root().join("inner"), fs.root().join("ok")).unwrap();

    // Links are followed and treated as real files/directories, even when
    // their target sits outside the root.
    assert!(fs.stat(&p("/escape/secret")).await.is_ok());
    let names: Vec<_> = fs
        .list(&VfsPath::root(), &ListOpts::default())
        .await
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert!(names.contains(&"escape".to_string()));
    assert!(names.contains(&"ok".to_string()));
    assert!(names.contains(&"inner".to_string()));
}

#[tokio::test]
async fn unknown_extensions_are_sniffed() {
    let (_dir, fs) = fresh().await;
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
    fs.write_all(&p("/photo"), &png, WriteOpts::default())
        .await
        .unwrap();
    fs.write_all(
        &p("/NOTES"),
        "héllo, plain text".as_bytes(),
        WriteOpts::default(),
    )
    .await
    .unwrap();
    fs.write_all(&p("/blob"), &[0u8, 1, 2, 3], WriteOpts::default())
        .await
        .unwrap();
    assert_eq!(fs.stat(&p("/photo")).await.unwrap().mime, "image/png");
    assert_eq!(fs.stat(&p("/NOTES")).await.unwrap().mime, "text/plain");
    assert_eq!(
        fs.stat(&p("/blob")).await.unwrap().mime,
        "application/octet-stream"
    );
}

#[tokio::test]
async fn local_is_a_provider() {
    use stilla_vfs::VfsProvider;
    let (_dir, fs) = fresh().await;
    let provider: Box<dyn VfsProvider> = Box::new(fs);
    assert_eq!(provider.id(), "local");
    provider.mkdir(&p("/x")).await.unwrap();
    assert_eq!(
        provider
            .list(&VfsPath::root(), &ListOpts::default())
            .await
            .unwrap()
            .total,
        1
    );
}
