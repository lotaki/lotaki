//! A small store that keeps every promise, and breaks one of them if it's asked to.
//!
//! It's slow and simple on purpose. A fault is a name, and `is` says whether it's the one to break.

use lotaki_store::{
    Change, Expect, Kind, Log, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value,
    View,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    sync::{
        Barrier,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::Duration,
};

/// Keys from here on belong to the store.
const RESERVED: [u8; 8] = [0xFF; 8];

type Rows = BTreeMap<(Table, Vec<u8>), Value>;

/// Everything a store knows.
#[derive(Clone)]
struct State {
    rows: Rows,
    log: Vec<Logged>,
    newest: Lsn,
    flushed: Lsn,
    next: Lsn,
    /// What `trim` gave last.
    oldest: Lsn,
    /// The newest transaction that was forgotten, or 0.
    forgotten: Lsn,
}

/// The right store.
pub struct Right {
    fault: &'static str,
    state: Mutex<State>,
    shared: Arc<Shared>,
}

/// The tables at one moment.
struct Held {
    fault: &'static str,
    lsn: Lsn,
    rows: Rows,
    shared: Arc<Shared>,
}

/// What the faults in reading need. A right store has nothing like it.
struct Shared {
    /// The newest state, for views and logs that don't hold still.
    now: Mutex<State>,
    /// Whether the store was dropped.
    gone: AtomicBool,
    /// How many scans haven't ended, or ended with a panic, and how many logs were given.
    open: AtomicUsize,
    /// How many scans are currently running (decremented even on panic).
    depth: AtomicUsize,
    /// How many views were made.
    views: AtomicUsize,
    /// How many called `write`, and where the first two of them meet.
    writers: AtomicUsize,
    /// How many of the first two writers in `"two writers meet"` have finished.
    met_done: AtomicUsize,
    both: Barrier,
}

/// A view that doesn't hold still.
struct Loose(Held);

impl Right {
    /// One that keeps every promise.
    pub fn new() -> Right {
        Right::with("")
    }

    /// One with this fault.
    pub fn with(fault: &'static str) -> Right {
        let state = State {
            rows: Rows::new(),
            log: Vec::new(),
            newest: Lsn(0),
            flushed: Lsn(0),
            next: Lsn(1),
            oldest: Lsn(1),
            forgotten: Lsn(0),
        };
        let shared = Arc::new(Shared {
            now: Mutex::new(state.clone()),
            gone: AtomicBool::new(false),
            open: AtomicUsize::new(0),
            depth: AtomicUsize::new(0),
            views: AtomicUsize::new(0),
            writers: AtomicUsize::new(0),
            met_done: AtomicUsize::new(0),
            both: Barrier::new(2),
        });
        Right {
            fault,
            state: Mutex::new(state),
            shared,
        }
    }

    fn is(&self, fault: &str) -> bool {
        self.fault == fault
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether it has this fault, and a scan is going on or ended with a panic.
    fn stuck(&self, fault: &str) -> bool {
        self.is(fault) && self.shared.open.load(SeqCst) > 0
    }

    /// Makes the first two writers wait for each other. So both have the same LSN.
    fn meet(&self) {
        if self.shared.writers.fetch_add(1, SeqCst) < 2 {
            self.shared.both.wait();
        }
    }

    /// Puts the first transaction in, and the others only after somebody could have seen that.
    fn one_by_one(&self, group: &[Transaction]) -> Result<(), StoreError> {
        for (index, transaction) in group.iter().enumerate() {
            self.apply(&mut self.lock(), transaction)?;
            if index + 1 < group.len() {
                let views = self.shared.views.load(SeqCst);
                for _ in 0..40 {
                    if self.shared.views.load(SeqCst) != views {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        Ok(())
    }

    /// Whether the log still has something about this tenant.
    fn names(&self, tenant: u64, after: Lsn) -> bool {
        let state = self.lock();
        let mut later = state.log.iter().filter(|one| one.lsn > after);
        later.any(|one| one.tenants.contains(&tenant))
    }

    /// Does one transaction to `state`, or says what's wrong with it.
    fn apply(&self, state: &mut State, transaction: &Transaction) -> Result<(), StoreError> {
        let Transaction {
            lsn,
            tenants,
            records,
            changes,
        } = transaction;
        if self.is("a low number is only out of order") && *lsn != state.next {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if lsn.0 >= Lsn::LIMIT || state.next.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        if self.is("a skipped number can be used") && *lsn > state.newest {
            state.next = state.next.min(*lsn);
        }
        if self.is("the number after a skip is refused") && state.next.0 > state.newest.0 + 1 {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if self.is("a late writer hears nonsense") && *lsn != state.next {
            return Err(StoreError::OutOfOrder { next: *lsn });
        }
        if *lsn != state.next {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if !Self::tenants_fit(tenants) {
            return Err(StoreError::BadTenants);
        }
        if records.is_empty() || records[0] == 27 {
            return Err(StoreError::BadRecords);
        }
        let mut named = Named::default();
        for change in changes {
            self.change(state, &mut named, *lsn, change)?;
        }
        state.log.push(Logged {
            lsn: *lsn,
            tenants: tenants.clone(),
            records: records.clone(),
        });
        let last = state.log.last_mut().unwrap();
        if self.is("the log has other tenants") {
            last.tenants.push(8);
        }
        if self.is("the log has other records") {
            last.records.push(0);
        }
        if self.is("the log has other numbers") {
            last.lsn = Lsn(state.newest.0 + 1);
        }
        state.newest = *lsn;
        state.next = Lsn(lsn.0 + 1);
        Ok(())
    }

    fn tenants_fit(tenants: &[u64]) -> bool {
        let up = tenants.windows(2).all(|two| two[0] < two[1]);
        up && !tenants.is_empty() && !tenants.contains(&u64::MAX)
    }

    fn change(
        &self,
        state: &mut State,
        named: &mut Named,
        lsn: Lsn,
        change: &Change,
    ) -> Result<(), StoreError> {
        match change {
            Change::Put {
                table,
                key,
                expect,
                value,
            } => {
                Self::key_fits(*table, key)?;
                Self::name_key(named, *table, key)?;
                if !Self::value_fits(*table, key, lsn, value) {
                    return Err(StoreError::BadValue {
                        table: *table,
                        key: key.clone(),
                    });
                }
                Self::expected(state, *table, key, *expect)?;
                state.rows.insert((*table, key.clone()), value.clone());
            }
            Change::Delete { table, key, expect } => {
                Self::key_fits(*table, key)?;
                Self::name_key(named, *table, key)?;
                Self::expected(state, *table, key, *expect)?;
                state.rows.remove(&(*table, key.clone()));
            }
            Change::DropRange { table, from, to } => {
                Self::key_fits(*table, from)?;
                Self::end_fits(*table, to)?;
                Self::name_range(named, *table, from, to)?;
                if self.is("a range drops nothing") {
                    return Ok(());
                }
                state
                    .rows
                    .retain(|(at, key), _| at != table || key < from || key >= to);
            }
        }
        Ok(())
    }

    fn key_fits(table: Table, key: &[u8]) -> Result<(), StoreError> {
        Self::length_fits(table, key)?;
        if key >= RESERVED.as_slice() {
            return Err(StoreError::Reserved { table });
        }
        Ok(())
    }

    /// The end of a range can also be the first reserved key.
    fn end_fits(table: Table, to: &[u8]) -> Result<(), StoreError> {
        Self::length_fits(table, to)?;
        if to > RESERVED.as_slice() {
            return Err(StoreError::Reserved { table });
        }
        Ok(())
    }

    fn length_fits(table: Table, key: &[u8]) -> Result<(), StoreError> {
        if key.is_empty() {
            return Err(StoreError::EmptyKey { table });
        }
        if key.len() > 4096 {
            return Err(StoreError::KeyTooLong { table });
        }
        Ok(())
    }

    fn name_key(named: &mut Named, table: Table, key: &[u8]) -> Result<(), StoreError> {
        let dropped = named
            .ranges
            .iter()
            .any(|(at, from, to)| *at == table && key >= from.as_slice() && key < to.as_slice());
        if !named.keys.insert((table, key.to_vec())) || dropped {
            return Err(StoreError::TwiceInOne {
                table,
                key: key.to_vec(),
            });
        }
        Ok(())
    }

    fn name_range(
        named: &mut Named,
        table: Table,
        from: &[u8],
        to: &[u8],
    ) -> Result<(), StoreError> {
        let first = named
            .keys
            .iter()
            .find(|(at, key)| *at == table && key.as_slice() >= from && key.as_slice() < to);
        if let Some((_, key)) = first {
            return Err(StoreError::TwiceInOne {
                table,
                key: key.clone(),
            });
        }
        named.ranges.push((table, from.to_vec(), to.to_vec()));
        Ok(())
    }

    fn value_fits(table: Table, key: &[u8], lsn: Lsn, value: &Value) -> bool {
        let fits = |one: Lsn| one >= Lsn(1) && one <= lsn;
        let names_a_row = match table {
            Table::Unique => true,
            Table::Past => key.get(8) == Some(&3),
            _ => false,
        };
        let contents_fit = match value.kind {
            Kind::Ordinary => true,
            Kind::Absent => value.contents.is_empty() != names_a_row,
            Kind::Inherited | Kind::Added => value.contents.is_empty(),
        };
        fits(value.lsn) && value.older.is_none_or(fits) && contents_fit
    }

    fn expected(state: &State, table: Table, key: &[u8], expect: Expect) -> Result<(), StoreError> {
        let there = state
            .rows
            .get(&(table, key.to_vec()))
            .map(|value| value.lsn);
        let fits = match expect {
            Expect::Any => true,
            Expect::Absent => there.is_none(),
            Expect::At(lsn) => there == Some(lsn),
        };
        if fits {
            Ok(())
        } else {
            Err(StoreError::Replaced {
                table,
                key: key.to_vec(),
                there,
            })
        }
    }

    /// A log that still depends on the store.
    fn loose(&self, found: Vec<Result<Logged, StoreError>>) -> Log {
        let (fault, shared) = (self.fault, Arc::clone(&self.shared));
        let mut found = found.into_iter();
        let mut end = shared.now.lock().unwrap().flushed;
        Box::new(std::iter::from_fn(move || {
            let now = shared.now.lock().unwrap();
            let next = found.next();
            if fault == "a log ends with its store" && shared.gone.load(SeqCst) {
                return None;
            }
            if fault == "trim cuts a log short" {
                return next.filter(|one| one.as_ref().unwrap().lsn >= now.oldest);
            }
            if fault == "a log reads on" && next.is_none() {
                let more = now.log.iter().find(|one| one.lsn > end)?;
                end = more.lsn;
                return Some(Ok(more.clone()));
            }
            next
        }))
    }

    /// The flushed transactions after `after` that `wanted` takes.
    fn read(&self, after: Lsn, wanted: impl Fn(&Logged) -> bool) -> Result<Log, StoreError> {
        let state = self.lock();
        let mut state = state.clone();
        if self.stuck("a scan breaks the log") {
            state.log.pop();
        }
        if self.is("the log has what isn't flushed") {
            state.flushed = state.newest;
        }
        if self.is("the log has the one it's asked for too") {
            state
                .log
                .iter_mut()
                .for_each(|one| one.lsn.0 += u64::from(one.lsn == after));
        }
        if self.is("the log can't be asked beyond the end") && after > state.flushed {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if self.is("the log can't be asked at the last number") && after.0 == Lsn::LIMIT - 1 {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if self.is("the log is empty after a trim") && state.forgotten > after {
            return Ok(Box::new(std::iter::empty()));
        }
        if self.is("Trimmed names another number") {
            state.oldest = Lsn(state.oldest.0 + 1);
        }
        if self.is("Trimmed comes in the log") && state.forgotten > after {
            let oldest = state.oldest;
            return Ok(Box::new([Err(StoreError::Trimmed { oldest })].into_iter()));
        }
        if self.is("Trimmed also after the last one that's gone")
            && state.forgotten >= after
            && state.forgotten > Lsn(0)
        {
            state.forgotten = Lsn(after.0 + 1);
        }
        if self.is("allowed: Trimmed between skipped numbers")
            && after.0.saturating_add(1) < state.oldest.0
        {
            state.forgotten = Lsn(after.0.saturating_add(1));
        }
        if state.forgotten > after {
            return Err(StoreError::Trimmed {
                oldest: state.oldest,
            });
        }
        let found: Vec<_> = state
            .log
            .iter()
            .filter(|one| one.lsn > after && one.lsn <= state.flushed && wanted(one))
            .cloned()
            .map(Ok)
            .collect();
        let mut found = found;
        if self.is("the log is backwards") {
            found.reverse();
        }
        if self.is("a log keeps the lock") {
            self.shared.open.fetch_add(1, SeqCst);
        }
        if [
            "a log reads on",
            "a log ends with its store",
            "trim cuts a log short",
        ]
        .contains(&self.fault)
        {
            return Ok(self.loose(found));
        }
        Ok(Box::new(found.into_iter()))
    }
}

/// What one transaction named so far.
#[derive(Default)]
struct Named {
    keys: BTreeSet<(Table, Vec<u8>)>,
    ranges: Vec<(Table, Vec<u8>, Vec<u8>)>,
}

impl Store for Right {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        while self.stuck("a scan keeps the lock") || self.stuck("a log keeps the lock") {
            thread::sleep(Duration::from_millis(50));
        }
        if self.is("a group goes in one by one") {
            return self.one_by_one(group);
        }
        if self.is("two writers meet") {
            if self.shared.writers.fetch_add(1, SeqCst) < 2 {
                let mut before = self.lock().clone();
                self.shared.both.wait();
                for transaction in group {
                    self.apply(&mut before, transaction)?;
                }
                *self.lock() = before;
                self.shared.met_done.fetch_add(1, SeqCst);
                return Ok(());
            }
            while self.shared.met_done.load(SeqCst) < 2 {
                thread::yield_now();
            }
        }
        for fault in [
            "a late writer takes a row away",
            "a late writer takes from the log",
            "a late writer hears nonsense",
        ] {
            if self.is(fault) {
                self.meet();
            }
        }
        let mut state = self.lock();
        let mut after = state.clone();
        if self.is("an empty group is too high at the end") && state.next.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        let late = group.first().is_some_and(|first| first.lsn < state.next);
        if self.is("a late writer takes a row away") && late {
            state.rows.pop_last();
        }
        if self.is("a late writer takes from the log") && late {
            state.log.pop();
        }
        for transaction in group {
            self.apply(&mut after, transaction)?;
        }
        let drops = group
            .iter()
            .flat_map(|one| &one.changes)
            .any(|change| matches!(change, Change::DropRange { .. }));
        let mut drops = drops;
        if self.is("a range isn't flushed") {
            drops = false;
        }
        if self.is("only a range at the end is flushed") {
            let last = group.last().and_then(|one| one.changes.last());
            drops = matches!(last, Some(Change::DropRange { .. }));
        }
        if self.is("only a range that drops something is flushed") {
            let mut all = group.iter().flat_map(|one| &one.changes);
            drops = all.any(|one| matches!(one, Change::DropRange { from, to, .. } if from < to));
        }
        if self.is("allowed: Soon flushes too") {
            drops = true;
        }
        if self.is("Soon lowers flushed") {
            after.flushed = Lsn(0);
        }
        if self.is("Disk isn't flushed") {
            *state = after;
            return Ok(());
        }
        if !group.is_empty() && (save == Save::Disk || drops) {
            after.flushed = after.newest;
        }
        *state = after;
        *self.shared.now.lock().unwrap() = state.clone();
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let state = self.lock();
        let mut state = state.clone();
        self.shared.views.fetch_add(1, SeqCst);
        if self.is("a view has the LSN that's flushed") {
            state.newest = state.flushed;
        }
        if self.is("a view hides what isn't flushed") {
            let flushed = state.flushed;
            state.rows.retain(|_, value| value.lsn <= flushed);
        }
        if self.is("an empty store has a row") && state.rows.is_empty() {
            let value = Value {
                kind: Kind::Added,
                lsn: Lsn(1),
                older: None,
                contents: Vec::new(),
            };
            state.rows.insert((Table::Row, b"a".to_vec()), value);
        }
        if self.stuck("a scan breaks new views") {
            state.rows.clear();
        }
        if self.is("a view goes along") && state.newest > Lsn(0)
            || self.is("an empty view goes along") && state.newest == Lsn(0)
            || self.is("a view ends with its store")
        {
            return Ok(Arc::new(Loose(Held {
                fault: self.fault,
                lsn: state.newest,
                rows: state.rows,
                shared: Arc::clone(&self.shared),
            })));
        }
        Ok(Arc::new(Held {
            fault: self.fault,
            lsn: state.newest,
            rows: state.rows.clone(),
            shared: Arc::clone(&self.shared),
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.read(after, |_| true)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        if self.is("log_of gives every transaction") {
            return self.read(after, |_| true);
        }
        if self.is("log_of looks at the first tenant only") {
            return self.read(after, |one| one.tenants[0] == tenant);
        }
        if self.is("log_of doesn't say Trimmed for others") && !self.names(tenant, after) {
            return Ok(Box::new(std::iter::empty()));
        }
        self.read(after, |one| one.tenants.contains(&tenant))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        if self.is("flush does nothing") {
            return Ok(state.newest);
        }
        if self.is("flush gives what was flushed before") {
            let before = state.flushed;
            state.flushed = state.newest;
            return Ok(before);
        }
        if self.stuck("a scan breaks flush") {
            return Ok(state.flushed);
        }
        state.flushed = state.newest;
        Ok(state.flushed)
    }

    fn newest(&self) -> Lsn {
        if self.is("newest counts skipped numbers") {
            return Lsn(self.lock().next.0 - 1);
        }
        if self.stuck("a scan breaks the numbers") {
            return Lsn(0);
        }
        self.lock().newest
    }

    fn flushed(&self) -> Lsn {
        let state = self.lock().clone();
        if self.is("flushed counts skipped numbers") && state.flushed == state.newest {
            return Lsn(state.next.0 - 1);
        }
        self.lock().flushed
    }

    fn next(&self) -> Lsn {
        if self.is("next forgets a skip") {
            return Lsn(self.lock().newest.0 + 1);
        }
        if self.is("next stays below the limit") {
            return self.lock().next.min(Lsn(Lsn::LIMIT - 1));
        }
        self.lock().next
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut state = self.lock();
        if self.is("skip_to takes the limit") && next.0 == Lsn::LIMIT {
            return Ok(());
        }
        if self.is("skip_to takes above the limit") && next.0 == Lsn::LIMIT + 1 {
            return Ok(());
        }
        if self.is("skip_to looks at next before the limit") && next == state.next {
            return Ok(());
        }
        if self.is("skip_to refuses the number it's at") && next == state.next {
            return Err(StoreError::Backwards { next });
        }
        if self.is("skip_to goes back") && next.0 < Lsn::LIMIT {
            state.next = next;
            return Ok(());
        }
        if self.is("a refused skip counts") && next < state.next {
            let was = state.next;
            state.next = next;
            return Err(StoreError::Backwards { next: was });
        }
        if self.is("skip_to does nothing") && next > state.next && next.0 < Lsn::LIMIT {
            return Ok(());
        }
        if self.is("skip_to raises newest") && next > state.next && next.0 < Lsn::LIMIT {
            state.newest = Lsn(next.0 - 1);
        }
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
        let mut state = self.lock();
        let oldest = before.min(Lsn(state.flushed.0 + 1)).max(state.oldest);
        let mut oldest = oldest;
        if self.is("allowed: trim keeps more") {
            oldest = Lsn(if oldest.0 < 8 { 1 } else { 8 });
        }
        if self.is("allowed: trim keeps the newest") && state.newest.0 > 0 {
            oldest = oldest.min(state.newest);
        }
        if self.is("trim gives what it's asked for") {
            return Ok(before);
        }
        if self.is("what trim gives goes down") && before < state.oldest {
            return Ok(before.max(Lsn(1)));
        }
        if self.is("trim forgets all that's flushed") {
            oldest = Lsn(state.flushed.0 + 1);
        }
        if self.is("trim forgets what isn't flushed") {
            oldest = before.min(Lsn(state.newest.0 + 1)).max(state.oldest);
        }
        if self.is("trim forgets nothing") {
            state.oldest = oldest;
            return Ok(oldest);
        }
        if self.is("trim takes rows away") {
            state.rows.retain(|_, value| value.lsn >= oldest);
        }
        if self.is("trim forgets one more") {
            state.log.retain(|one| one.lsn > oldest);
        }
        let gone = state
            .log
            .iter()
            .map(|one| one.lsn)
            .filter(|lsn| *lsn < oldest)
            .max();
        state.forgotten = gone.unwrap_or(state.forgotten);
        state.log.retain(|one| one.lsn >= oldest);
        state.oldest = oldest;
        *self.shared.now.lock().unwrap() = state.clone();
        Ok(oldest)
    }
}

impl Drop for Right {
    fn drop(&mut self) {
        self.shared.gone.store(true, SeqCst);
    }
}

impl Loose {
    /// What it shows at this moment.
    fn now(&self) -> Held {
        let now = self.0.shared.now.lock().unwrap();
        let goes_along = !self.0.is("a view ends with its store");
        let mut held = Held {
            fault: self.0.fault,
            lsn: self.0.lsn,
            rows: self.0.rows.clone(),
            shared: Arc::clone(&self.0.shared),
        };
        if goes_along || self.0.shared.gone.load(SeqCst) {
            held.lsn = now.newest;
            held.rows = now.rows.clone();
        }
        held
    }
}

impl View for Loose {
    fn lsn(&self) -> Lsn {
        self.now().lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        self.now().get(table, key)
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        self.now().scan(table, from, to, backwards, each)
    }
}

impl Held {
    fn is(&self, fault: &str) -> bool {
        self.fault == fault
    }
}

impl View for Held {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
        if self.is("get cuts long keys") && key.len() > 4096 {
            return self.get(table, &key[..4096]);
        }
        if self.is("get loses older") {
            let found = self.rows.get(&(table, key.to_vec())).cloned();
            return Ok(found.map(|value| Value {
                older: None,
                ..value
            }));
        }
        if self.is("get loses kind") {
            let found = self.rows.get(&(table, key.to_vec())).cloned();
            return Ok(found.map(|value| Value {
                kind: Kind::Ordinary,
                ..value
            }));
        }
        if self.is("get leaks reserved outside row")
            && table == Table::Meta
            && key.starts_with(&[0xFF; 8])
        {
            return Ok(Some(Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: Vec::new(),
            }));
        }
        Ok(self.rows.get(&(table, key.to_vec())).cloned())
    }

    fn scan(
        &self,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        each: &mut dyn FnMut(&[u8], &Value) -> ControlFlow<()>,
    ) -> Result<(), StoreError> {
        struct Depth<'a>(&'a AtomicUsize);
        impl Drop for Depth<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, SeqCst);
            }
        }
        let open = self.shared.open.fetch_add(1, SeqCst);
        let depth = self.shared.depth.fetch_add(1, SeqCst) + 1;
        let _depth = Depth(&self.shared.depth);
        if self.is("scan leaks reserved outside row") && table == Table::Meta {
            let marker = Value {
                kind: Kind::Ordinary,
                lsn: Lsn(1),
                older: None,
                contents: Vec::new(),
            };
            let _ = each(&[0xFF; 8], &marker);
        }
        if self.is("a scan breaks the view") && open > 0 {
            return Ok(());
        }
        if self.is("a scan turns its ends round") && to.is_some_and(|to| from > to) {
            let to = to.unwrap();
            return self.scan(table, to, Some(from), backwards, each);
        }
        let mut found: Vec<_> = self
            .rows
            .iter()
            .filter(|((at, key), _)| {
                *at == table && key.as_slice() >= from && to.is_none_or(|to| key.as_slice() < to)
            })
            .collect();
        if self.is("a scan has its end too") {
            let end = to.and_then(|to| self.rows.get_key_value(&(table, to.to_vec())));
            found.extend(end.filter(|_| to.is_some_and(|to| from <= to)));
        }
        if self.is("a scan leaves out where it begins") {
            found.retain(|((_, key), _)| key != from);
        }
        let backwards = backwards && !self.is("a scan only goes forwards");
        if backwards {
            found.reverse();
        }
        for ((_, key), value) in found {
            if self.is("a scan ends at a write")
                && depth == 1
                && self.shared.now.lock().unwrap().newest > Lsn(self.lsn.0 + 3)
            {
                break;
            }
            if self.is("a scan doesn't end") {
                let _ = each(key, value);
                continue;
            }
            if each(key, value).is_break() {
                break;
            }
        }
        self.shared.open.fetch_sub(1, SeqCst);
        Ok(())
    }
}
