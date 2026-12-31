//! The log, and what `trim` takes from it: promises 17 to 21.

use super::reading::{everything, in_time, logged, put, transaction, value};
use lotaki_store::{Log, Logged, Lsn, Save, Store, StoreError, Table};
use std::sync::Arc;

/// A store, and the transactions that were written to it.
struct Written {
    store: Arc<dyn Store>,
    all: Vec<Logged>,
}

impl Written {
    /// Writes one group, with one transaction for each list of tenants.
    fn write(&mut self, save: Save, group: &[&[u64]]) {
        let numbered = (self.store.next().0..).zip(group);
        let group: Vec<_> = numbered
            .map(|(lsn, tenants)| {
                let change = put(Table::Row, &lsn.to_be_bytes(), value(lsn, b"row"));
                transaction(lsn, tenants, vec![change])
            })
            .collect();
        self.store.write(&group, save).unwrap();
        self.all.extend(group.iter().map(logged));
    }

    /// `log`, or `log_of` if there's a tenant.
    fn log(&self, tenant: Option<u64>, after: u64) -> Result<Log, StoreError> {
        match tenant {
            None => self.store.log(Lsn(after)),
            Some(tenant) => self.store.log_of(tenant, Lsn(after)),
        }
    }

    /// The same, read to its end.
    fn read(&self, tenant: Option<u64>, after: u64) -> Result<Vec<Logged>, StoreError> {
        Ok(self.log(tenant, after)?.map(Result::unwrap).collect())
    }

    /// Whether this is what the log had to give. A store may flush at any time, so anything goes that
    /// was flushed between `before` and now.
    fn fits(&self, read: &[Logged], tenant: Option<u64>, after: u64, before: Lsn) -> bool {
        let names = |one: &&Logged| tenant.is_none_or(|tenant| one.tenants.contains(&tenant));
        let wanted = self
            .all
            .iter()
            .filter(|one| one.lsn.0 > after)
            .filter(names);
        let wanted: Vec<_> = wanted.collect();
        (before.0..=self.store.flushed().0).any(|flushed| {
            let flushed = wanted.iter().filter(|one| one.lsn.0 <= flushed);
            read.iter().eq(flushed.copied())
        })
    }
}

/// Reads the log after every number, while more and more is in it.
fn reads(store: Arc<dyn Store>, tenants: &[Option<u64>]) {
    let mut written = Written {
        store,
        all: Vec::new(),
    };
    let look = |written: &Written| {
        for after in (0..12).chain([Lsn::LIMIT - 1, Lsn::LIMIT, u64::MAX]) {
            for &tenant in tenants {
                let before = written.store.flushed();
                let read = written.read(tenant, after).unwrap();
                let fits = written.fits(&read, tenant, after, before);
                assert!(fits, "the log after {after} has {read:?}");
            }
        }
    };
    look(&written);
    written.write(Save::Disk, &[&[1]]);
    written.write(Save::Disk, &[&[1, 2], &[0], &[2]]);
    look(&written);
    written.store.skip_to(Lsn(8)).unwrap();
    look(&written);
    written.write(Save::Soon, &[&[2, 7], &[1]]);
    look(&written);
    written.store.flush().unwrap();
    look(&written);
}

/// `log` gives every flushed transaction after a number, as it was written.
pub fn promise_17(open: &dyn Fn() -> Arc<dyn Store>) {
    reads(open(), &[None]);
}

/// `log_of` gives those that name the tenant.
pub fn promise_18(open: &dyn Fn() -> Arc<dyn Store>) {
    reads(open(), &[0, 1, 2, 7, 9, u64::MAX].map(Some));
}

/// Both end at what was flushed when they were called, whatever happens to the store meanwhile.
pub fn promise_19(open: &dyn Fn() -> Arc<dyn Store>) {
    let store = open();
    in_time(move || {
        let mut written = Written {
            store,
            all: Vec::new(),
        };
        written.write(Save::Disk, &[&[1], &[2], &[1, 2], &[2]]);
        let mut logs = Vec::new();
        for (tenant, lsns) in [(None, vec![1, 2, 3, 4]), (Some(2), vec![2, 3, 4])] {
            // One that hasn't begun yet, and one that's in the middle.
            for begun in [0, 1] {
                let mut log = written.log(tenant, 0).unwrap();
                let read: Vec<_> = log.by_ref().take(begun).collect();
                logs.push((read, log, lsns.clone()));
            }
        }
        written.write(Save::Disk, &[&[1, 2]]);
        // This leaves the new one, so a log that reads on would find it.
        written.store.trim(Lsn(5)).unwrap();
        drop(written);
        for (mut read, log, lsns) in logs {
            read.extend(log);
            let read: Vec<_> = read.into_iter().map(|one| one.unwrap().lsn.0).collect();
            assert_eq!(read, lsns, "a log changes while somebody holds it");
        }
    });
}

/// A store with transactions 1 to 3, 8 and 9. Tenant 1 is in none of the last ones.
fn with_a_gap(store: Arc<dyn Store>) -> Written {
    let mut written = Written {
        store,
        all: Vec::new(),
    };
    written.write(Save::Disk, &[&[1], &[2], &[1, 2]]);
    written.store.skip_to(Lsn(8)).unwrap();
    written.write(Save::Disk, &[&[2], &[2]]);
    written
}

/// Up to where the checks trim, one after the other. Some are lower than the one before.
const BEFORE: [u64; 10] = [0, 1, 2, 1, 3, 6, 8, 9, 5, u64::MAX];

/// If a transaction after the number was forgotten, both logs say `Trimmed`.
pub fn promise_20(open: &dyn Fn() -> Arc<dyn Store>) {
    let written = with_a_gap(open());
    for before in BEFORE {
        let oldest = written.store.trim(Lsn(before)).unwrap();
        let trimmed = Err(StoreError::Trimmed { oldest });
        for after in (0..12).chain([Lsn::LIMIT, u64::MAX]) {
            let forgotten = |one: &Logged| one.lsn.0 > after && one.lsn < oldest;
            let forgotten = written.all.iter().any(forgotten);
            for tenant in [None, Some(1), Some(2), Some(5)] {
                let read = written.read(tenant, after);
                if forgotten {
                    assert_eq!(read, trimmed, "a transaction after {after} is forgotten");
                } else if read != trimmed || after.saturating_add(1) >= oldest.0 {
                    let fits = written.fits(&read.unwrap(), tenant, after, Lsn(9));
                    assert!(fits, "nothing after {after} is forgotten");
                }
            }
        }
    }
}

/// `trim` forgets only what's flushed and before the number, and it says where the rest begins.
pub fn promise_21(open: &dyn Fn() -> Arc<dyn Store>) {
    let empty = open();
    for before in [0, 1, 9] {
        assert_eq!(
            empty.trim(Lsn(before)),
            Ok(Lsn(1)),
            "what trim gives in an empty store"
        );
    }
    let mut written = with_a_gap(open());
    let mut oldest = Lsn(1);
    for before in BEFORE {
        // The last round finds one that isn't flushed.
        if before == u64::MAX {
            written.write(Save::Soon, &[&[1]]);
        }
        let rest = |store: &dyn Store| {
            (
                store.newest(),
                store.next(),
                everything(&*store.view().unwrap()),
            )
        };
        let was = rest(&*written.store);
        let flushed_before = written.store.flushed();
        let given = written.store.trim(Lsn(before)).unwrap();
        assert!(given >= oldest, "what trim gives goes down");
        assert!(
            given <= oldest.max(Lsn(before)),
            "trim forgets more than it was asked to"
        );
        assert!(
            given.0 <= flushed_before.0 + 1,
            "trim forgets what isn't flushed"
        );
        assert_eq!(rest(&*written.store), was, "trim changes something else");
        oldest = given;

        // Asking after the last one that's gone could be `Trimmed`, because of the numbers between.
        let from = given.0 - 1;
        let flushed = written.store.flush().unwrap();
        let read = written.read(None, from).unwrap();
        assert!(
            written.fits(&read, None, from, flushed),
            "something from {given:?} on is gone"
        );
        for gone in written.all.iter().filter(|one| one.lsn < given) {
            let read = written.read(None, gone.lsn.0 - 1);
            assert!(read.is_err(), "something before {given:?} is still there");
        }
    }

    // Trimming past the last usable LSN must stay within 1..=Lsn::LIMIT.
    let at_limit = open();
    let last = Lsn::LIMIT - 1;
    at_limit.skip_to(Lsn(last)).unwrap();
    let end = transaction(last, &[1], Vec::new());
    at_limit
        .write(std::slice::from_ref(&end), Save::Disk)
        .unwrap();
    let given = at_limit.trim(Lsn(u64::MAX)).unwrap();
    assert!(
        given >= Lsn(1) && given <= Lsn(Lsn::LIMIT),
        "what trim gives at the limit"
    );
    let read: Vec<_> = at_limit
        .log(Lsn(given.0 - 1))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let expected = if given.0 <= last {
        vec![logged(&end)]
    } else {
        Vec::new()
    };
    assert_eq!(read, expected, "the log after trim at the limit");
}
