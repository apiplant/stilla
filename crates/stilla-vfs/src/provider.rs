//! The provider interface (doc 02). The mount table resolves a path to a
//! provider and hands it the rest of the path; `local` is the first one, and
//! plugin providers (YouTube, podcasts, …) implement the same trait.
//!
//! Object-safe on purpose (`Box<dyn VfsProvider>` in the mount table), so the
//! methods return boxed futures rather than being `async fn`.

use std::future::Future;
use std::pin::Pin;

use stilla_core::{FileMeta, Listing, Result, VfsPath};

use crate::{ListOpts, LocalFs};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a provider can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCaps {
    pub write: bool,
    pub rename: bool,
    /// Ranged reads (seek).
    pub seek: bool,
    /// Whether its files are indexed for search unless the mount says not.
    pub index_by_default: bool,
}

pub trait VfsProvider: Send + Sync {
    fn id(&self) -> &str;
    fn capabilities(&self) -> ProviderCaps;
    fn stat<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<FileMeta>>;
    fn list<'a>(&'a self, path: &'a VfsPath, opts: &'a ListOpts) -> BoxFuture<'a, Result<Listing>>;
    fn mkdir<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<FileMeta>>;
    fn rename<'a>(
        &'a self,
        from: &'a VfsPath,
        to: &'a VfsPath,
        overwrite: bool,
    ) -> BoxFuture<'a, Result<FileMeta>>;
    fn delete<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<()>>;
}

impl VfsProvider for LocalFs {
    fn id(&self) -> &str {
        "local"
    }

    fn capabilities(&self) -> ProviderCaps {
        ProviderCaps {
            write: true,
            rename: true,
            seek: true,
            index_by_default: true,
        }
    }

    fn stat<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<FileMeta>> {
        Box::pin(LocalFs::stat(self, path))
    }

    fn list<'a>(&'a self, path: &'a VfsPath, opts: &'a ListOpts) -> BoxFuture<'a, Result<Listing>> {
        Box::pin(LocalFs::list(self, path, opts))
    }

    fn mkdir<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<FileMeta>> {
        Box::pin(LocalFs::mkdir(self, path))
    }

    fn rename<'a>(
        &'a self,
        from: &'a VfsPath,
        to: &'a VfsPath,
        overwrite: bool,
    ) -> BoxFuture<'a, Result<FileMeta>> {
        Box::pin(LocalFs::rename(self, from, to, overwrite))
    }

    fn delete<'a>(&'a self, path: &'a VfsPath) -> BoxFuture<'a, Result<()>> {
        Box::pin(LocalFs::delete(self, path))
    }
}
