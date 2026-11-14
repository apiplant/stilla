//! Stilla's virtual file system (doc 02). M0 has the `local` provider only;
//! the mount table and plugin providers come with the plugin host.

mod local;
mod provider;
mod types;

pub use local::{ListOpts, LocalFs, PendingWrite, WriteOpts};
pub use provider::{BoxFuture, ProviderCaps, VfsProvider};
pub use types::{dir_mime, dir_mime_blocking, file_mime};
