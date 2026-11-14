//! Types shared by every Stilla crate (doc 01).

mod error;
mod meta;
mod path;

pub use error::{Error, Result};
pub use meta::{FileKind, FileMeta, FsEvent, Listing};
pub use path::{INTERNAL_DIR, VfsPath};
