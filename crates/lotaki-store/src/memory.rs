//! A store that keeps everything in memory. It does what the one with files does, as if it had a disk
//! that never fails, so the two can be compared.

use crate::check::{self, Named};
use crate::{
    Change, Expect, Log, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value, View,
};
use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Included, Unbounded};
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What's in one table.
type Tree = BTreeMap<Vec<u8>, Value>;
/// All tables that something was written to. A table is copied when a write changes it, so whoever
/// still holds the old one sees nothing of that.
type Trees = BTreeMap<Table, Arc<Tree>>;

/// A store in memory. It's gone when it's dropped.
#[derive(Default)]
pub struct Memory {
    state: Mutex<State>,
}

struct State {
    trees: Trees,
    /// Every transaction that isn't forgotten, flushed or not.
    log: BTreeMap<Lsn, Arc<Logged>>,
    newest: Lsn,
    flushed: Lsn,
    next: Lsn,
    /// What `trim` gave last.
    oldest: Lsn,
    /// The newest transaction that `trim` took away, or 0.
    forgotten: Lsn,
}

impl Default for State {
    fn default() -> State {
        State {
            trees: Trees::new(),
            log: BTreeMap::new(),
            newest: Lsn(0),
            flushed: Lsn(0),
            next: Lsn(1),
            oldest: Lsn(1),
            forgotten: Lsn(0),
        }
    }
}

impl Memory {
    /// An empty store.
    #[must_use]
    pub fn new() -> Memory {
        Memory::default()
    }

    /// Nothing in here can panic while it holds the lock, so a poisoned one is as good as any.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The flushed transactions after this one that `wanted` takes.
    fn read(&self, after: Lsn, wanted: impl Fn(&Logged) -> bool) -> Result<Log, StoreError> {
        let state = self.state();
        if after < state.forgotten {
            return Err(StoreError::Trimmed {
                oldest: state.oldest,
            });
        }
        let found: Vec<Arc<Logged>> = state
            .log
            .range((Excluded(after), Unbounded))
            .map(|(_, logged)| logged)
            .take_while(|logged| logged.lsn <= state.flushed)
            .filter(|logged| wanted(logged))
            .cloned()
            .collect();
        Ok(Box::new(
            found
                .into_iter()
                .map(|logged| Ok(Arc::unwrap_or_clone(logged))),
        ))
    }
}

impl Store for Memory {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let Some(last) = group.last() else {
            return Ok(());
        };
        let mut state = self.state();
        // Everything happens to a copy, which takes the place of the old tables at the end.
        let mut trees = state.trees.clone();
        let mut next = state.next;
        for transaction in group {
            check::head(transaction, next)?;
            let mut named = Named::default();
            for change in &transaction.changes {
                named.add(change, transaction.lsn)?;
                apply(&mut trees, change)?;
            }
            next = following(transaction.lsn);
        }
        state.trees = trees;
        state.next = next;
        state.newest = last.lsn;
        state.log.extend(group.iter().map(logged));
        let mut changes = group.iter().flat_map(|transaction| &transaction.changes);
        if save == Save::Disk || changes.any(|change| matches!(change, Change::DropRange { .. })) {
            state.flushed = state.newest;
        }
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let state = self.state();
        Ok(Arc::new(Held {
            lsn: state.newest,
            trees: state.trees.clone(),
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.read(after, |_| true)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        self.read(after, |logged| logged.tenants.contains(&tenant))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut state = self.state();
        state.flushed = state.newest;
        Ok(state.flushed)
    }

    fn newest(&self) -> Lsn {
        self.state().newest
    }

    fn flushed(&self) -> Lsn {
        self.state().flushed
    }

    fn next(&self) -> Lsn {
        self.state().next
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut state = self.state();
        if next.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        if next < state.next {
            return Err(StoreError::Backwards { next: state.next });
        }
        state.next = next;
        Ok(())
    }

    fn trim(&self, before: Lsn) -> Result<Lsn, StoreError> {
        let mut state = self.state();
        state.oldest = before.min(following(state.flushed)).max(state.oldest);
        let oldest = state.oldest;
        let kept = state.log.split_off(&oldest);
        let gone = std::mem::replace(&mut state.log, kept);
        state.forgotten = gone.into_keys().next_back().unwrap_or(state.forgotten);
        Ok(oldest)
    }
}

/// The number after this one. It can be the limit, and then there's no transaction with it.
fn following(lsn: Lsn) -> Lsn {
    Lsn(lsn.0.saturating_add(1))
}

fn logged(transaction: &Transaction) -> (Lsn, Arc<Logged>) {
    let Transaction {
        lsn,
        tenants,
        records,
        ..
    } = transaction;
    let (tenants, records) = (tenants.clone(), records.clone());
    (
        *lsn,
        Arc::new(Logged {
            lsn: *lsn,
            tenants,
            records,
        }),
    )
}

/// Does one change to the tables, if what's there is what it relies on.
fn apply(trees: &mut Trees, change: &Change) -> Result<(), StoreError> {
    match change {
        Change::Put {
            table,
            key,
            expect,
            value,
        } => {
            let tree = Arc::make_mut(trees.entry(*table).or_default());
            compare(*table, key, *expect, tree.get(key))?;
            tree.insert(key.clone(), value.clone());
        }
        Change::Delete { table, key, expect } => {
            let tree = Arc::make_mut(trees.entry(*table).or_default());
            compare(*table, key, *expect, tree.get(key))?;
            tree.remove(key);
        }
        Change::DropRange { table, from, to } => {
            let tree = Arc::make_mut(trees.entry(*table).or_default());
            // With `from` at or above `to`, every key is on one of the two sides.
            tree.retain(|key, _| key < from || key >= to);
        }
    }
    Ok(())
}

fn compare(
    table: Table,
    key: &[u8],
    expect: Expect,
    there: Option<&Value>,
) -> Result<(), StoreError> {
    let there = there.map(|value| value.lsn);
    let fits = match expect {
        Expect::Any => true,
        Expect::Absent => there.is_none(),
        Expect::At(lsn) => there == Some(lsn),
    };
    if fits {
        return Ok(());
    }
    Err(StoreError::Replaced {
        table,
        key: key.to_vec(),
        there,
    })
}

/// The tables at one moment. It shares them with the store until a write changes them.
struct Held {
    lsn: Lsn,
    trees: Trees,
}

impl View for Held {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        Ok(self
            .trees
            .get(&table)
            .and_then(|tree| tree.get(key))
            .cloned())
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        // `range` panics if it begins after its end.
        if to.is_some_and(|to| from >= to) {
            return Ok(());
        }
        let Some(tree) = self.trees.get(&table) else {
            return Ok(());
        };
        let mut found = tree.range::<[u8], _>((Included(from), to.map_or(Unbounded, Excluded)));
        while let Some((key, value)) = if backwards {
            found.next_back()
        } else {
            found.next()
        } {
            if each(key, value).is_break() {
                break;
            }
        }
        Ok(())
    }
}
