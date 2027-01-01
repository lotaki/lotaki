//! Bundled static IANA time zone subset and Link alias table.

use crate::error::SchemaError;
use crate::time::{civil_from_days, days_from_civil};

#[derive(Clone, Copy)]
enum DstRule {
    None,
    Us,
    Eu,
    Au,
}

#[derive(Clone, Copy)]
struct ZoneEntry {
    name: &'static str,
    std_secs: i64,
    dst_secs: i64,
    rule: DstRule,
}

const UTC_ENTRY: ZoneEntry = ZoneEntry {
    name: "UTC",
    std_secs: 0,
    dst_secs: 0,
    rule: DstRule::None,
};

const ZONES: &[ZoneEntry] = &[
    UTC_ENTRY,
    ZoneEntry {
        name: "Etc/GMT+12",
        std_secs: -12 * 3_600,
        dst_secs: -12 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+11",
        std_secs: -11 * 3_600,
        dst_secs: -11 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+10",
        std_secs: -10 * 3_600,
        dst_secs: -10 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+9",
        std_secs: -9 * 3_600,
        dst_secs: -9 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+8",
        std_secs: -8 * 3_600,
        dst_secs: -8 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+7",
        std_secs: -7 * 3_600,
        dst_secs: -7 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+6",
        std_secs: -6 * 3_600,
        dst_secs: -6 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+5",
        std_secs: -5 * 3_600,
        dst_secs: -5 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+4",
        std_secs: -4 * 3_600,
        dst_secs: -4 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+3",
        std_secs: -3 * 3_600,
        dst_secs: -3 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+2",
        std_secs: -2 * 3_600,
        dst_secs: -2 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT+1",
        std_secs: -3_600,
        dst_secs: -3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-1",
        std_secs: 3_600,
        dst_secs: 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-2",
        std_secs: 2 * 3_600,
        dst_secs: 2 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-3",
        std_secs: 3 * 3_600,
        dst_secs: 3 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-4",
        std_secs: 4 * 3_600,
        dst_secs: 4 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-5",
        std_secs: 5 * 3_600,
        dst_secs: 5 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-6",
        std_secs: 6 * 3_600,
        dst_secs: 6 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-7",
        std_secs: 7 * 3_600,
        dst_secs: 7 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-8",
        std_secs: 8 * 3_600,
        dst_secs: 8 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-9",
        std_secs: 9 * 3_600,
        dst_secs: 9 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-10",
        std_secs: 10 * 3_600,
        dst_secs: 10 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-11",
        std_secs: 11 * 3_600,
        dst_secs: 11 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-12",
        std_secs: 12 * 3_600,
        dst_secs: 12 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-13",
        std_secs: 13 * 3_600,
        dst_secs: 13 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Etc/GMT-14",
        std_secs: 14 * 3_600,
        dst_secs: 14 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Africa/Lagos",
        std_secs: 3_600,
        dst_secs: 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Asia/Tokyo",
        std_secs: 9 * 3_600,
        dst_secs: 9 * 3_600,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "Asia/Kolkata",
        std_secs: 5 * 3_600 + 1_800,
        dst_secs: 5 * 3_600 + 1_800,
        rule: DstRule::None,
    },
    ZoneEntry {
        name: "America/New_York",
        std_secs: -5 * 3_600,
        dst_secs: -4 * 3_600,
        rule: DstRule::Us,
    },
    ZoneEntry {
        name: "America/Chicago",
        std_secs: -6 * 3_600,
        dst_secs: -5 * 3_600,
        rule: DstRule::Us,
    },
    ZoneEntry {
        name: "America/Los_Angeles",
        std_secs: -8 * 3_600,
        dst_secs: -7 * 3_600,
        rule: DstRule::Us,
    },
    ZoneEntry {
        name: "Europe/London",
        std_secs: 0,
        dst_secs: 3_600,
        rule: DstRule::Eu,
    },
    ZoneEntry {
        name: "Europe/Berlin",
        std_secs: 3_600,
        dst_secs: 2 * 3_600,
        rule: DstRule::Eu,
    },
    ZoneEntry {
        name: "Europe/Paris",
        std_secs: 3_600,
        dst_secs: 2 * 3_600,
        rule: DstRule::Eu,
    },
    ZoneEntry {
        name: "Australia/Sydney",
        std_secs: 10 * 3_600,
        dst_secs: 11 * 3_600,
        rule: DstRule::Au,
    },
];

const fn nth_sunday_day(year: i64, month: u8, nth: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let dow = first.wrapping_add(4).rem_euclid(7);
    let offset = 7_i64.wrapping_sub(dow).rem_euclid(7);
    first
        .wrapping_add(offset)
        .wrapping_add(nth.wrapping_sub(1).wrapping_mul(7))
}

const fn last_sunday_day(year: i64, month: u8) -> i64 {
    let last = days_from_civil(year, month, 31);
    let dow = last.wrapping_add(4).rem_euclid(7);
    last.wrapping_sub(dow)
}

fn is_dst_utc(entry: ZoneEntry, utc_secs: i64) -> bool {
    let (year, _, _) = civil_from_days(utc_secs.div_euclid(86_400));
    match entry.rule {
        DstRule::None => false,
        DstRule::Us => {
            let start = nth_sunday_day(year, 3, 2)
                .wrapping_mul(86_400)
                .wrapping_add(2 * 3_600)
                .wrapping_sub(entry.std_secs);
            let end = nth_sunday_day(year, 11, 1)
                .wrapping_mul(86_400)
                .wrapping_add(2 * 3_600)
                .wrapping_sub(entry.dst_secs);
            utc_secs >= start && utc_secs < end
        }
        DstRule::Eu => {
            let start = last_sunday_day(year, 3)
                .wrapping_mul(86_400)
                .wrapping_add(3_600);
            let end = last_sunday_day(year, 10)
                .wrapping_mul(86_400)
                .wrapping_add(3_600);
            utc_secs >= start && utc_secs < end
        }
        DstRule::Au => {
            let end = nth_sunday_day(year, 4, 1)
                .wrapping_mul(86_400)
                .wrapping_add(3 * 3_600)
                .wrapping_sub(entry.dst_secs);
            let start = nth_sunday_day(year, 10, 1)
                .wrapping_mul(86_400)
                .wrapping_add(2 * 3_600)
                .wrapping_sub(entry.std_secs);
            utc_secs >= start || utc_secs < end
        }
    }
}

/// Named IANA time zone backed by a compact bundled subset of IANA `2026f` modern rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Zone {
    id: u16,
}

impl Zone {
    /// Parses a supported IANA time zone name or Link alias.
    ///
    /// All zero-offset aliases (`"Etc/UTC"`, `"Etc/GMT"`, `"Etc/GMT0"`, `"Etc/GMT+0"`, and
    /// `"Etc/GMT-0"`) canonicalize to `"UTC"`.
    pub fn parse(name: &str) -> Result<Self, SchemaError> {
        let canonical = match name {
            "Etc/UTC" | "Etc/GMT" | "Etc/GMT0" | "Etc/GMT+0" | "Etc/GMT-0" => "UTC",
            "Asia/Calcutta" => "Asia/Kolkata",
            other => other,
        };
        ZONES
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.name == canonical)
            .and_then(|(idx, _)| u16::try_from(idx).ok())
            .map(|id| Self { id })
            .ok_or(SchemaError::InvalidZone)
    }

    fn entry(self) -> ZoneEntry {
        ZONES
            .get(usize::from(self.id))
            .copied()
            .unwrap_or(UTC_ENTRY)
    }

    /// Returns the canonical IANA zone name.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.entry().name
    }

    /// Returns the bundled time zone rule table version identifier.
    ///
    /// The bundled table carries modern rules only (`2009` onward); historical DST transitions
    /// before `2009` are omitted.
    #[must_use]
    pub fn data_version() -> &'static str {
        "2026f-core"
    }

    pub(crate) fn end_of_day_utc(self, days: i32) -> i64 {
        let entry = self.entry();
        let local_secs = i64::from(days).wrapping_mul(86_400).wrapping_add(86_399);
        let dst_cand = local_secs.wrapping_sub(entry.dst_secs);
        let std_cand = local_secs.wrapping_sub(entry.std_secs);
        let use_dst = is_dst_utc(entry, dst_cand) && is_dst_utc(entry, std_cand);
        let offset_secs = if use_dst {
            entry.dst_secs
        } else {
            entry.std_secs
        };
        local_secs
            .wrapping_sub(offset_secs)
            .wrapping_mul(1_000_000)
            .wrapping_add(999_999)
    }
}
