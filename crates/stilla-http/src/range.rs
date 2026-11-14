//! `Range: bytes=…` (RFC 9110 §14). One range only: a multi-range request is
//! answered with the whole file, which the RFC allows.

/// What to send of a file of `len` bytes.
#[derive(Debug, PartialEq, Eq)]
pub enum Slice {
    Whole,
    /// Inclusive byte offsets.
    Part(u64, u64),
    Unsatisfiable,
}

pub fn parse(header: Option<&str>, len: u64) -> Slice {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Slice::Whole;
    };
    if spec.contains(',') {
        return Slice::Whole;
    }
    let Some((start, end)) = spec.trim().split_once('-') else {
        return Slice::Whole;
    };
    let (start, end) = (start.trim(), end.trim());
    let parsed = match (start.is_empty(), end.is_empty()) {
        // `bytes=-n`: the last n bytes.
        (true, false) => match end.parse::<u64>() {
            Ok(0) => return Slice::Unsatisfiable,
            Ok(n) => (len.saturating_sub(n), len.saturating_sub(1)),
            Err(_) => return Slice::Whole,
        },
        (false, _) => {
            let Ok(first) = start.parse::<u64>() else {
                return Slice::Whole;
            };
            let last = if end.is_empty() {
                len.saturating_sub(1)
            } else {
                match end.parse::<u64>() {
                    Ok(last) if last >= first => last.min(len.saturating_sub(1)),
                    _ => return Slice::Whole,
                }
            };
            (first, last)
        }
        (true, true) => return Slice::Whole,
    };
    if len == 0 || parsed.0 >= len {
        return Slice::Unsatisfiable;
    }
    Slice::Part(parsed.0, parsed.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse(None, 10), Slice::Whole);
        assert_eq!(parse(Some("bytes=0-4"), 10), Slice::Part(0, 4));
        assert_eq!(parse(Some("bytes=5-"), 10), Slice::Part(5, 9));
        assert_eq!(parse(Some("bytes=-3"), 10), Slice::Part(7, 9));
        assert_eq!(parse(Some("bytes=-30"), 10), Slice::Part(0, 9));
        assert_eq!(parse(Some("bytes=8-100"), 10), Slice::Part(8, 9));
        assert_eq!(parse(Some("bytes=10-"), 10), Slice::Unsatisfiable);
        assert_eq!(parse(Some("bytes=0-1,4-5"), 10), Slice::Whole);
        assert_eq!(parse(Some("bytes=5-2"), 10), Slice::Whole);
        assert_eq!(parse(Some("items=0-1"), 10), Slice::Whole);
    }
}
