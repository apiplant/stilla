//! Which versions to keep (doc 16): everything recent, then thinner with
//! age — like Time Machine. Pinned versions and each file's newest are
//! always kept.

use serde::{Deserialize, Serialize};

/// A retention rule. The defaults are doc 16's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    /// Keep every version this recent.
    pub keep_all_hours: i64,
    /// Then the newest per hour, for this many days.
    pub hourly_days: i64,
    /// Then the newest per day, for this many days.
    pub daily_days: i64,
    /// Then the newest per week, for this many days.
    pub weekly_days: i64,
    /// Never more than this many per file (pinned ones aside).
    pub max_versions: usize,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy {
            keep_all_hours: 24,
            hourly_days: 7,
            daily_days: 90,
            weekly_days: 365,
            max_versions: 500,
        }
    }
}

/// One version, as retention sees it.
#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub id: i64,
    /// Seconds since the epoch.
    pub created: i64,
    pub pinned: bool,
}

/// The ids to delete. `versions` are one file's, in any order.
pub fn prune(versions: &[Candidate], now: i64, policy: &Policy) -> Vec<i64> {
    let mut sorted: Vec<Candidate> = versions.to_vec();
    sorted.sort_by_key(|v| std::cmp::Reverse((v.created, v.id)));
    let hour = 3600;
    let day = 24 * hour;
    let mut keep = vec![false; sorted.len()];
    let mut seen_buckets = std::collections::HashSet::new();
    for (i, v) in sorted.iter().enumerate() {
        let age = now - v.created;
        let bucket = if i == 0 || v.pinned || age <= policy.keep_all_hours * hour {
            None // kept outright
        } else if age <= policy.hourly_days * day {
            Some(("h", v.created / hour))
        } else if age <= policy.daily_days * day {
            Some(("d", v.created / day))
        } else if age <= policy.weekly_days * day {
            Some(("w", v.created / (7 * day)))
        } else {
            Some(("gone", 0)) // older than any rule: dropped unless pinned
        };
        keep[i] = match bucket {
            None => true,
            Some(("gone", _)) => false,
            // Newest first, so the first one seen in a bucket is its newest.
            Some(b) => seen_buckets.insert(b),
        };
    }
    // The cap counts unpinned survivors, newest first.
    let mut kept_unpinned = 0;
    for (i, v) in sorted.iter().enumerate() {
        if keep[i] && !v.pinned {
            kept_unpinned += 1;
            if kept_unpinned > policy.max_versions && i != 0 {
                keep[i] = false;
            }
        }
    }
    sorted
        .iter()
        .zip(keep)
        .filter(|(_, k)| !k)
        .map(|(v, _)| v.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3600;
    const D: i64 = 24 * H;

    fn v(id: i64, ago: i64) -> Candidate {
        Candidate {
            id,
            created: 1_000_000_000 - ago,
            pinned: false,
        }
    }

    #[test]
    fn thins_with_age() {
        let now = 1_000_000_000;
        let versions = [
            v(1, 60),           // a minute ago: kept (recent)
            v(2, 2 * H),        // kept (recent)
            v(3, 30 * H),       // day 2, hour bucket A
            v(4, 30 * H + 600), // same hour bucket, older: pruned
            v(5, 10 * D),       // daily
            v(6, 10 * D + H),   // same day: pruned
            v(7, 400 * D),      // older than every rule: pruned
        ];
        let mut gone = prune(&versions, now, &Policy::default());
        gone.sort();
        assert_eq!(gone, [4, 6, 7]);
    }

    #[test]
    fn newest_and_pinned_always_stay() {
        let now = 1_000_000_000;
        let mut old = v(1, 1000 * D);
        let mut pinned = v(2, 2000 * D);
        pinned.pinned = true;
        assert!(
            prune(&[old], now, &Policy::default()).is_empty(),
            "the only version is the newest"
        );
        old.id = 3;
        assert_eq!(
            prune(&[v(4, 10), old, pinned], now, &Policy::default()),
            [3]
        );
    }

    #[test]
    fn caps_the_count() {
        let now = 1_000_000_000;
        let versions: Vec<_> = (0..10).map(|i| v(i, i * 60)).collect();
        let policy = Policy {
            max_versions: 3,
            ..Policy::default()
        };
        let mut gone = prune(&versions, now, &policy);
        gone.sort();
        assert_eq!(gone, (3..10).collect::<Vec<_>>());
    }
}
