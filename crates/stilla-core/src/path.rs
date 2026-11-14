//! `VfsPath`: the one way a path enters Stilla (doc 02).
//!
//! Absolute, `/`-separated, UTF-8, normalised (`.` and empty segments dropped),
//! never containing `..`, never with a trailing slash except the root. A path
//! that cannot be made into one is refused, not repaired: `/a/../b` is an
//! error, because a client that sends it is confused or probing.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Error;

/// The name of the internal directory at a workspace root. Never listed and
/// never reachable through the API.
pub const INTERNAL_DIR: &str = ".stilla";

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VfsPath(String);

impl VfsPath {
    pub fn root() -> VfsPath {
        VfsPath("/".into())
    }

    /// Parse and normalise a client-supplied path. A missing leading slash is
    /// accepted (`a/b` is `/a/b`).
    pub fn parse(raw: &str) -> Result<VfsPath, Error> {
        let invalid = |why: &str| Error::InvalidPath(format!("{raw:?}: {why}"));
        if raw.contains('\0') {
            return Err(invalid("contains a NUL byte"));
        }
        if raw.contains('\\') {
            return Err(invalid("contains a backslash"));
        }
        let mut out = String::with_capacity(raw.len() + 1);
        for segment in raw.split('/') {
            match segment {
                "" | "." => continue,
                ".." => return Err(invalid("contains `..`")),
                s if s.len() > 255 => return Err(invalid("a name is longer than 255 bytes")),
                s if s.chars().any(char::is_control) => {
                    return Err(invalid("contains a control character"));
                }
                s => {
                    out.push('/');
                    out.push_str(s);
                }
            }
        }
        if out.is_empty() {
            return Ok(VfsPath::root());
        }
        let path = VfsPath(out);
        if path.is_internal() {
            return Err(Error::NotFound(path.to_string()));
        }
        Ok(path)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    /// The last segment; empty for the root.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or("")
    }

    pub fn parent(&self) -> Option<VfsPath> {
        if self.is_root() {
            return None;
        }
        match self.0.rfind('/') {
            Some(0) => Some(VfsPath::root()),
            Some(i) => Some(VfsPath(self.0[..i].to_string())),
            None => None,
        }
    }

    /// Append one name. Refused if the name is not a single plain segment.
    pub fn join(&self, name: &str) -> Result<VfsPath, Error> {
        if name.is_empty() || name == "." || name == ".." || name.contains('/') {
            return Err(Error::InvalidPath(format!("{name:?} is not a file name")));
        }
        VfsPath::parse(&format!("{}/{}", self.0, name))
    }

    /// The segments, without the leading root.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|s| !s.is_empty())
    }

    /// Whether `self` is `other` or lies under it.
    pub fn starts_with(&self, other: &VfsPath) -> bool {
        other.is_root()
            || self.0 == other.0
            || (self.0.starts_with(&other.0) && self.0.as_bytes().get(other.0.len()) == Some(&b'/'))
    }

    /// Whether this is the internal directory or something inside it.
    pub fn is_internal(&self) -> bool {
        self.segments().next() == Some(INTERNAL_DIR)
    }

    /// The extension of the name, lower-cased, without the dot.
    pub fn extension(&self) -> Option<String> {
        let name = self.name();
        let dot = name.rfind('.')?;
        (dot > 0 && dot + 1 < name.len()).then(|| name[dot + 1..].to_ascii_lowercase())
    }
}

impl fmt::Display for VfsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for VfsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VfsPath({:?})", self.0)
    }
}

impl Serialize for VfsPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for VfsPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        VfsPath::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> String {
        VfsPath::parse(s).unwrap().to_string()
    }

    #[test]
    fn normalises() {
        assert_eq!(p(""), "/");
        assert_eq!(p("/"), "/");
        assert_eq!(p("a/b"), "/a/b");
        assert_eq!(p("//a/./b/"), "/a/b");
    }

    #[test]
    fn refuses_escapes_and_junk() {
        for bad in [
            "/a/../b",
            "..",
            "a\\b",
            "a\0b",
            "/a/\u{7}",
            "/.stilla",
            "/.stilla/x",
        ] {
            assert!(VfsPath::parse(bad).is_err(), "{bad:?} was accepted");
        }
        // Only the root-level internal dir is hidden.
        assert!(VfsPath::parse("/a/.stilla").is_ok());
    }

    #[test]
    fn navigates() {
        let path = VfsPath::parse("/Work/Spec.sdoc").unwrap();
        assert_eq!(path.name(), "Spec.sdoc");
        assert_eq!(path.extension().as_deref(), Some("sdoc"));
        assert_eq!(path.parent().unwrap().as_str(), "/Work");
        assert_eq!(path.parent().unwrap().parent().unwrap(), VfsPath::root());
        assert!(VfsPath::root().parent().is_none());
        assert!(path.starts_with(&VfsPath::parse("/Work").unwrap()));
        assert!(
            !VfsPath::parse("/Workshop")
                .unwrap()
                .starts_with(&VfsPath::parse("/Work").unwrap())
        );
        assert!(VfsPath::root().join("..").is_err());
        assert!(VfsPath::root().join("a/b").is_err());
        assert_eq!(VfsPath::parse(".bashrc").unwrap().extension(), None);
    }
}
