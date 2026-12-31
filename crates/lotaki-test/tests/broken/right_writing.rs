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
}

/// The tables at one moment.
struct Held {
    lsn: Lsn,
    rows: Rows,
}

impl Right {
    /// One that keeps every promise.
    pub fn new() -> Right {
        Right::with("")
    }

    /// One with this fault.
    pub fn with(fault: &'static str) -> Right {
        let mut state = State {
            rows: Rows::new(),
            log: Vec::new(),
            newest: Lsn(0),
            flushed: Lsn(0),
            next: Lsn(1),
            oldest: Lsn(1),
            forgotten: Lsn(0),
        };
        if fault == "2: starts at 2" {
            state.next = Lsn(2);
        }
        Right {
            fault,
            state: Mutex::new(state),
        }
    }

    fn is(&self, fault: &str) -> bool {
        self.fault == fault
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does one transaction to `state`, or says what's wrong with it.
    fn apply(
        &self,
        state: &mut State,
        transaction: &Transaction,
        group_last: Lsn,
    ) -> Result<(), StoreError> {
        let Transaction {
            lsn,
            tenants,
            records,
            changes,
        } = transaction;
        let (own, wanted) = (lsn.0 >= Lsn::LIMIT, state.next.0 >= Lsn::LIMIT);
        let out_of_order = Err(StoreError::OutOfOrder { next: state.next });
        if self.is("2: its own LSN can be too high") && own && !wanted {
            return out_of_order;
        }
        if self.is("2: the wanted LSN can be too high") && wanted && !own {
            return out_of_order;
        }
        if self.is("2: the limit is an LSN") && lsn.0 == Lsn::LIMIT && wanted {
            return Ok(());
        }
        if self.is("2: a gap is fine") && *lsn > state.next && !own {
            state.next = *lsn;
        }
        if self.is("2: a lower one is fine") && *lsn < state.next && !wanted {
            state.next = *lsn;
        }
        if self.is("3: refuses a transaction without changes") && changes.is_empty() {
            return Err(StoreError::BadRecords);
        }
        if self.is("3: passes over a transaction without changes") && changes.is_empty() {
            return Ok(());
        }
        if self.is("10: order before too high") && *lsn != state.next {
            return out_of_order;
        }
        if self.is("10: tenants before order") && !own && !self.tenants_fit(tenants) {
            return Err(StoreError::BadTenants);
        }
        if self.is("10: records before tenants") && *lsn == state.next && records.is_empty() {
            return Err(StoreError::BadRecords);
        }
        if self.is("10: changes before records") && *lsn == state.next && !tenants.is_empty() {
            let (mut state, mut named) = (state.clone(), Named::default());
            for change in changes {
                self.change(&mut state, &mut named, *lsn, group_last, change)?;
            }
        }
        if self.is("10: empty records are fine") && records.is_empty() && !tenants.is_empty() {
            return Ok(());
        }
        if self.is("10: records can be 27") && *records == [27] {
            return Ok(());
        }
        if self.is("10: records can begin with 27") && records.len() > 1 && records[0] == 27 {
            return Ok(());
        }
        if lsn.0 >= Lsn::LIMIT || state.next.0 >= Lsn::LIMIT {
            return Err(StoreError::TooHigh);
        }
        if *lsn != state.next {
            return Err(StoreError::OutOfOrder { next: state.next });
        }
        if !self.tenants_fit(tenants) {
            return Err(StoreError::BadTenants);
        }
        if records.is_empty() || records[0] == 27 {
            return Err(StoreError::BadRecords);
        }
        let mut named = Named {
            skip_twice: self.skips_twice(changes),
            ..Named::default()
        };
        if self.is("10: all keys first") {
            for change in changes {
                if let Change::Put { table, key, .. } = change {
                    self.key_fits(*table, key)?;
                }
            }
        }
        if self.is("10: the last change first") && changes.len() == 2 {
            self.change(
                &mut state.clone(),
                &mut Named::default(),
                *lsn,
                group_last,
                &changes[1],
            )?;
        }
        for change in changes {
            self.change(state, &mut named, *lsn, group_last, change)?;
        }
        state.log.push(Logged {
            lsn: *lsn,
            tenants: tenants.clone(),
            records: records.clone(),
        });
        state.newest = *lsn;
        state.next = Lsn(lsn.0 + 1);
        Ok(())
    }

    fn skips_twice(&self, changes: &[Change]) -> bool {
        let shape = match changes {
            [Change::Put { .. }, Change::Put { .. }] => "6: put, put is fine",
            [Change::Put { .. }, Change::Delete { .. }] => "6: put, delete is fine",
            [Change::Delete { .. }, Change::Put { .. }] => "6: delete, put is fine",
            [Change::Delete { .. }, Change::Delete { .. }] => "6: delete, delete is fine",
            [Change::Put { .. }, Change::Put { .. }, Change::Put { .. }] => {
                "6: put, put, put is fine"
            }
            [Change::DropRange { .. }, Change::Put { .. }] => "6: range, put is fine",
            [Change::DropRange { .. }, Change::Delete { .. }] => "6: range, delete is fine",
            [
                Change::DropRange { .. },
                Change::DropRange { .. },
                Change::Put { .. },
            ] => "6: range, range, put is fine",
            [Change::Put { .. }, Change::DropRange { .. }] => "6: put, range is fine",
            [Change::Delete { .. }, Change::DropRange { .. }] => "6: delete, range is fine",
            _ => return false,
        };
        self.is(shape)
    }

    fn tenants_fit(&self, tenants: &[u64]) -> bool {
        if self.is("9: nobody is fine") && tenants.is_empty()
            || self.is("9: the highest is a tenant") && tenants == [u64::MAX]
            || self.is("9: the highest can be last") && tenants == [0, u64::MAX]
        {
            return true;
        }
        if self.is("9: tenants go down") && tenants == [7, 1]
            || self.is("9: only the first two go up") && tenants == [1, 3, 2]
            || self.is("9: twice is fine") && tenants == [7, 7]
            || self.is("9: twice is fine later") && tenants == [1, 2, 2]
        {
            return true;
        }
        if self.is("9: 0 is no tenant") && tenants == [0]
            || self.is("9: only one tenant") && tenants.len() == 2
            || self.is("9: only two tenants") && tenants.len() == 3
            || self.is("9: the last but one is no tenant") && tenants == [u64::MAX - 1]
        {
            return false;
        }
        let up = tenants.windows(2).all(|two| two[0] < two[1]);
        up && !tenants.is_empty() && !tenants.contains(&u64::MAX)
    }

    fn change(
        &self,
        state: &mut State,
        named: &mut Named,
        lsn: Lsn,
        group_last: Lsn,
        change: &Change,
    ) -> Result<(), StoreError> {
        match change {
            Change::Put {
                table,
                key,
                expect,
                value,
            } => {
                self.key_fits(*table, key)?;
                if self.is("10: the value before the name")
                    && !self.value_fits(*table, key, lsn, group_last, value)
                {
                    return Err(StoreError::BadValue {
                        table: *table,
                        key: key.clone(),
                    });
                }
                self.name_key(named, *table, key)?;
                if self.is("10: what's there before the value") {
                    self.expected(state, *table, key, *expect)?;
                }
                if !self.value_fits(*table, key, lsn, group_last, value) {
                    return Err(StoreError::BadValue {
                        table: *table,
                        key: key.clone(),
                    });
                }
                self.expected(state, *table, key, *expect)?;
                state.rows.insert((*table, key.clone()), value.clone());
            }
            Change::Delete { table, key, expect } => {
                if self.is("7: any key can be deleted") && key.first() != Some(&b'a') {
                    return Ok(());
                }
                if self.is("6: a delete names nothing") {
                    state.rows.remove(&(*table, key.clone()));
                    return Ok(());
                }
                if self.is("5: a delete relies on nothing") {
                    state.rows.remove(&(*table, key.clone()));
                    return Ok(());
                }
                self.key_fits(*table, key)?;
                self.name_key(named, *table, key)?;
                self.expected(state, *table, key, *expect)?;
                state.rows.remove(&(*table, key.clone()));
            }
            Change::DropRange { table, from, to } => {
                self.drop_range(state, named, *table, from, to)?;
            }
        }
        Ok(())
    }

    fn drop_range(
        &self,
        state: &mut State,
        named: &mut Named,
        table: Table,
        from: &[u8],
        to: &[u8],
    ) -> Result<(), StoreError> {
        if self.is("7: any from is fine") && self.key_fits(table, from).is_err() {
            return Ok(());
        }
        if self.is("10: to before from") {
            self.end_fits(table, to)?;
        }
        if self.is("10: the names before the ends") {
            self.name_range(named, table, from, to)?;
        }
        if self.is("10: the names before to") {
            self.key_fits(table, from)?;
            self.name_range(named, table, from, to)?;
        }
        if self.is("7: a range can't end at the reserved keys") {
            self.key_fits(table, to)?;
        }
        self.key_fits(table, from)?;
        self.end_fits(table, to)?;
        if self.is("7: a range backwards drops") && from > to {
            state.rows.retain(|(at, key), _| {
                *at != table || key.as_slice() < to || key.as_slice() >= from
            });
        }
        if self.is("7: a range drops its end") {
            state.rows.remove(&(table, to.to_vec()));
        }
        if self.is("7: a range from a key to itself drops it") && from == to {
            state.rows.remove(&(table, to.to_vec()));
        }
        if self.is("7: a range keeps its start") {
            let first = state.rows.remove(&(table, from.to_vec()));
            state.rows.retain(|(at, key), _| {
                *at != table || key.as_slice() < from || key.as_slice() >= to
            });
            state
                .rows
                .extend(first.map(|value| ((table, from.to_vec()), value)));
            return Ok(());
        }
        if self.is("7: a range drops only what's before eight FF") {
            let high = |key: &Vec<u8>| key.starts_with(&RESERVED[..7]);
            state.rows.retain(|(at, key), _| {
                *at != table || key.as_slice() < from || key.as_slice() >= to || high(key)
            });
            return Ok(());
        }
        if self.is("7: a range drops from every table") {
            state
                .rows
                .retain(|(_, key), _| key.as_slice() < from || key.as_slice() >= to);
        }
        self.name_range(named, table, from, to)?;
        state
            .rows
            .retain(|(at, key), _| *at != table || key.as_slice() < from || key.as_slice() >= to);
        Ok(())
    }

    fn key_fits(&self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        if self.is("10: reserved before too long") && key >= RESERVED.as_slice() {
            return Err(StoreError::Reserved { table });
        }
        if self.is("7: eight FF is a key") && key == RESERVED {
            return Ok(());
        }
        if self.is("7: only eight FF is reserved") && key > RESERVED.as_slice() {
            return self.length_fits(table, key);
        }
        if self.is("7: seven FF is reserved") && key.starts_with(&RESERVED[..7]) {
            return Err(StoreError::Reserved { table });
        }
        if self.is("7: every FF is reserved") && key.starts_with(&[0xFF]) {
            return Err(StoreError::Reserved { table });
        }
        self.length_fits(table, key)?;
        if key >= RESERVED.as_slice() {
            return Err(StoreError::Reserved { table });
        }
        Ok(())
    }

    /// The end of a range can also be the first reserved key.
    fn end_fits(&self, table: Table, to: &[u8]) -> Result<(), StoreError> {
        if self.is("7: any to is fine") {
            return Ok(());
        }
        if self.is("7: to can be above eight FF") && to.len() <= 4096 && !to.is_empty() {
            return Ok(());
        }
        self.length_fits(table, to)?;
        if to > RESERVED.as_slice() {
            return Err(StoreError::Reserved { table });
        }
        Ok(())
    }

    fn length_fits(&self, table: Table, key: &[u8]) -> Result<(), StoreError> {
        if self.is("7: an empty key is fine") && key.is_empty() {
            return Ok(());
        }
        if self.is("7: 4,096 bytes are too long") && key.len() == 4096 {
            return Err(StoreError::KeyTooLong { table });
        }
        if self.is("7: 4,097 bytes are fine") && key.len() == 4097 && key[0] == 0 {
            return Ok(());
        }
        if self.is("7: names another table") && key.is_empty() {
            return Err(StoreError::EmptyKey { table: Table::Meta });
        }
        if key.is_empty() {
            return Err(StoreError::EmptyKey { table });
        }
        if key.len() > 4096 {
            return Err(StoreError::KeyTooLong { table });
        }
        Ok(())
    }

    fn name_key(&self, named: &mut Named, table: Table, key: &[u8]) -> Result<(), StoreError> {
        if named.skip_twice || self.is("6: a key can come twice") {
            return Ok(());
        }
        if self.is("6: only the last key counts") {
            named.keys.retain(|_| false);
        }
        if self.is("6: only the last range counts") && named.ranges.len() > 1 {
            named.ranges.remove(0);
        }
        if self.is("6: a range before a key is fine") {
            named.ranges.clear();
        }
        let same = |(at, one): &(Table, Vec<u8>)| *at != table && one == key;
        if self.is("6: a key counts in every table") && named.keys.iter().any(same) {
            return Err(StoreError::TwiceInOne {
                table,
                key: key.to_vec(),
            });
        }
        for (at, from, to) in &named.ranges {
            let other = self.is("6: a range counts in every table") && *at != table;
            let end = self.is("6: the end of a range before counts") && *at == table && key == to;
            let start =
                self.is("6: a range before counts below its start") && key < from.as_slice();
            let nothing = self.is("6: an empty range before counts") && from >= to && key == from;
            let reversed = self.is("6: a reversed range before counts")
                && from > to
                && key >= to.as_slice()
                && key <= from.as_slice();
            if (other && key >= from.as_slice() && key < to.as_slice())
                || end
                || start
                || nothing
                || reversed
            {
                return Err(StoreError::TwiceInOne {
                    table,
                    key: key.to_vec(),
                });
            }
            if self.is("6: a range before begins after its start") && key == from {
                return Ok(());
            }
        }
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
        &self,
        named: &mut Named,
        table: Table,
        from: &[u8],
        to: &[u8],
    ) -> Result<(), StoreError> {
        if named.skip_twice || self.is("6: a range after a key is fine") {
            return Ok(());
        }
        if self.is("6: ranges can't overlap") {
            for (at, start, end) in &named.ranges {
                if *at == table && from < end.as_slice() && start.as_slice() < to {
                    return Err(StoreError::TwiceInOne {
                        table,
                        key: from.to_vec(),
                    });
                }
            }
        }
        for (at, key) in &named.keys {
            let inside = key.as_slice() >= from && key.as_slice() < to;
            let other = self.is("6: a range after counts in every table") && *at != table;
            let end = self.is("6: the end of a range after counts") && *at == table && key == to;
            let start = self.is("6: a range after counts below its start") && key.as_slice() < from;
            let nothing = self.is("6: an empty range after counts") && from == to && key == from;
            if (other && inside) || end || start || nothing {
                return Err(StoreError::TwiceInOne {
                    table,
                    key: key.clone(),
                });
            }
            if self.is("6: a range after begins after its start") && key == from {
                return Ok(());
            }
        }
        if self.is("6: a range names its last key") {
            let last = named
                .keys
                .iter()
                .rfind(|(at, key)| *at == table && key.as_slice() >= from && key.as_slice() < to);
            if let Some((_, key)) = last {
                return Err(StoreError::TwiceInOne {
                    table,
                    key: key.clone(),
                });
            }
        }
        if self.is("6: a range names its start") {
            let inside = |(at, key): &(Table, Vec<u8>)| {
                *at == table && key.as_slice() >= from && key.as_slice() < to
            };
            if named.keys.iter().any(inside) {
                return Err(StoreError::TwiceInOne {
                    table,
                    key: from.to_vec(),
                });
            }
        }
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

    fn value_fits(
        &self,
        table: Table,
        key: &[u8],
        lsn: Lsn,
        group_last: Lsn,
        value: &Value,
    ) -> bool {
        let Value {
            kind,
            lsn: own,
            older,
            contents,
        } = value;
        let (empty, above) = (contents.is_empty(), Lsn(lsn.0 + 1));
        if self.is("8: a value can carry 0") && *own == Lsn(0)
            || self.is("8: a value can carry the LSN above") && *own == above
            || self.is("8: older can be 0") && *older == Some(Lsn(0))
            || self.is("8: older can be the LSN above") && *older == Some(above)
            || self.is("8: inherited can have contents") && *kind == Kind::Inherited
            || self.is("8: added can have contents") && *kind == Kind::Added
            || self.is("8: absent can have contents") && *kind == Kind::Absent && !empty
            || self.is("8: absent can be empty") && *kind == Kind::Absent && empty
        {
            return true;
        }
        if self.is("8: a value has to carry its own LSN") && *own != lsn
            || self.is("8: a value can't carry its own LSN") && *own == lsn
            || self.is("8: older has to be below") && *older == Some(lsn)
            || self.is("8: older has to be above 1") && *older == Some(Lsn(1))
            || self.is("8: ordinary can't be empty") && *kind == Kind::Ordinary && empty
            || self.is("8: ordinary has to be empty") && *kind == Kind::Ordinary && !empty
        {
            return false;
        }
        if *kind == Kind::Absent && *own <= lsn {
            let past = table == Table::Past;
            if self.is("8: only unique names a row") && past
                || self.is("8: past reads the last byte") && past && key.last() == Some(&3)
                || self.is("8: past reads the eighth byte") && past && key[7] == 3
            {
                return empty == self.is("8: only unique names a row");
            }
            if self.is("8: every table is like past") && key.get(8) == Some(&3)
                || self.is("8: past always names a row") && past
            {
                return !empty;
            }
            if self.is("8: only past names a row") && table == Table::Unique {
                return empty;
            }
        }
        let upper = if self.is("8: a value can carry the group's last LSN") {
            group_last
        } else {
            lsn
        };
        let fits = |one: Lsn| one >= Lsn(1) && one <= upper;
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

    fn expected(
        &self,
        state: &State,
        table: Table,
        key: &[u8],
        expect: Expect,
    ) -> Result<(), StoreError> {
        let there = state
            .rows
            .get(&(table, key.to_vec()))
            .map(|value| value.lsn);
        let kind = state.rows.get(&(table, key.to_vec())).map(|one| one.kind);
        let older = state.rows.get(&(table, key.to_vec())).map(|one| one.older);
        let absent = kind == Some(Kind::Absent);
        if self.is("5: nothing is checked")
            || self.is("5: absent accepts a value") && expect == Expect::Absent
            || self.is("5: absent accepts the kind absent") && expect == Expect::Absent && absent
            || self.is("5: at accepts nothing")
                && matches!(expect, Expect::At(_))
                && there.is_none()
            || self.is("5: at accepts any value")
                && matches!(expect, Expect::At(_))
                && there.is_some()
        {
            return Ok(());
        }
        let refused = |there| {
            Err(StoreError::Replaced {
                table,
                key: key.to_vec(),
                there,
            })
        };
        if self.is("5: any needs a value") && expect == Expect::Any && there.is_none()
            || self.is("5: any needs nothing") && expect == Expect::Any && there.is_some()
            || self.is("5: absent never fits") && expect == Expect::Absent
            || self.is("5: at never fits") && matches!(expect, Expect::At(_))
            || self.is("5: at refuses the kind absent") && expect == Expect::At(Lsn(2)) && absent
        {
            return refused(there);
        }
        if self.is("5: at looks at older")
            && let Expect::At(lsn) = expect
        {
            return if older == Some(Some(lsn)) {
                Ok(())
            } else {
                refused(there)
            };
        }
        if self.is("5: at also accepts older")
            && let Expect::At(lsn) = expect
        {
            return if there == Some(lsn) || older == Some(Some(lsn)) {
                Ok(())
            } else {
                refused(there)
            };
        }
        if self.is("5: never says what's there") && there.is_some() && expect == Expect::Absent {
            return refused(None);
        }
        if self.is("5: says what was expected") && expect == Expect::At(Lsn(1)) {
            return refused(Some(Lsn(1)));
        }
        if self.is("5: looks in every table") && expect == Expect::Absent {
            let mut rows = state.rows.iter();
            let found = rows.find(|((_, one), _)| one == key).map(|one| one.1.lsn);
            return if found.is_none() {
                Ok(())
            } else {
                refused(found)
            };
        }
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

    /// The flushed transactions after `after` that `wanted` takes.
    fn read(&self, after: Lsn, wanted: impl Fn(&Logged) -> bool) -> Result<Log, StoreError> {
        let state = self.lock();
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
        Ok(Box::new(found.into_iter()))
    }
}

/// What one transaction named so far.
#[derive(Default)]
struct Named {
    skip_twice: bool,
    keys: BTreeSet<(Table, Vec<u8>)>,
    ranges: Vec<(Table, Vec<u8>, Vec<u8>)>,
}

impl Right {
    fn keep_wrong_group(&self, state: &mut State, half: State, save: Save) {
        if self.is("1: a wrong group changes the tables") {
            state.rows = half.rows;
        } else if self.is("1: a wrong group stays in the log") {
            state.log = half.log;
        } else if self.is("1: a wrong group raises newest") {
            state.newest = half.newest;
        } else if self.is("1: a wrong group raises next") {
            state.next = half.next;
        } else if self.is("1: a wrong group is flushed") && save == Save::Disk {
            state.flushed = state.newest;
        } else if self.is("1: refuses everything after a mistake") {
            state.oldest = Lsn(0);
        }
    }

    fn break_order(&self, state: &State, after: &mut State, group: &[Transaction]) {
        let changes = group.iter().flat_map(|one| &one.changes);
        if self.is("4: ranges come last") {
            for change in changes.clone() {
                if let Change::DropRange { table, from, to } = change {
                    after
                        .rows
                        .retain(|(at, key), _| at != table || key < from || key >= to);
                }
            }
        }
        if self.is("4: puts come last") {
            for change in changes.clone() {
                if let Change::Put {
                    table, key, value, ..
                } = change
                {
                    after.rows.insert((*table, key.clone()), value.clone());
                }
            }
        }
        if self.is("4: the last change is lost")
            && let Some(Change::Delete { table, key, .. }) = changes.last()
        {
            let old = state.rows.get(&(*table, key.clone())).cloned();
            let old = old.unwrap_or_else(|| after.rows.values().next().unwrap().clone());
            after.rows.insert((*table, key.clone()), old);
        }
    }
}

impl Store for Right {
    fn write(&self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let mut state = self.lock();
        let mut after = state.clone();
        if self.is("3: refuses an empty group") && group.is_empty() {
            return Err(StoreError::BadRecords);
        }
        if self.is("6: a group names a key once") {
            let mut named = Named::default();
            for change in group.iter().flat_map(|one| &one.changes) {
                match change {
                    Change::Put { table, key, .. } | Change::Delete { table, key, .. } => {
                        self.name_key(&mut named, *table, key)?;
                    }
                    Change::DropRange { table, from, to } => {
                        self.name_range(&mut named, *table, from, to)?;
                    }
                }
            }
        }
        if self.is("4: each sees what was there before the group") {
            for transaction in group {
                let mut alone = state.clone();
                alone.next = transaction.lsn;
                self.apply(&mut alone, transaction, transaction.lsn)?;
            }
        }
        if self.is("10: the last transaction first") && group.len() > 1 {
            let last = &group[group.len() - 1];
            if last.lsn.0 >= Lsn::LIMIT {
                return Err(StoreError::TooHigh);
            }
        }
        if self.is("2: names what the group should begin with") {
            for (lsn, transaction) in (state.next.0..).zip(group) {
                if lsn != transaction.lsn.0 && transaction.lsn.0 < Lsn::LIMIT {
                    return Err(StoreError::OutOfOrder { next: state.next });
                }
            }
        }
        if self.is("1: refuses everything after a mistake") && state.oldest == Lsn(0) {
            return Err(StoreError::Stopped(String::new()));
        }
        let group_last = group.last().map_or(Lsn(0), |one| one.lsn);
        let mut half = state.clone();
        if group
            .iter()
            .try_for_each(|one| self.apply(&mut half, one, group_last))
            .is_err()
        {
            self.keep_wrong_group(&mut state, half, save);
        }
        if self.is("3: an empty group is flushed") && group.is_empty() && save == Save::Disk {
            after.flushed = after.newest;
        }
        if self.is("3: an empty group takes a number") && group.is_empty() {
            after.next = Lsn(after.next.0 + 1);
        }
        for transaction in group {
            self.apply(&mut after, transaction, group_last)?;
        }
        self.break_order(&state, &mut after, group);
        let drops = group
            .iter()
            .flat_map(|one| &one.changes)
            .any(|change| matches!(change, Change::DropRange { .. }));
        if !group.is_empty() && (save == Save::Disk || drops) {
            after.flushed = after.newest;
        }
        *state = after;
        Ok(())
    }

    fn view(&self) -> Result<Arc<dyn View>, StoreError> {
        let state = self.lock();
        Ok(Arc::new(Held {
            lsn: state.newest,
            rows: state.rows.clone(),
        }))
    }

    fn log(&self, after: Lsn) -> Result<Log, StoreError> {
        self.read(after, |_| true)
    }

    fn log_of(&self, tenant: u64, after: Lsn) -> Result<Log, StoreError> {
        self.read(after, |one| one.tenants.contains(&tenant))
    }

    fn flush(&self) -> Result<Lsn, StoreError> {
        let mut state = self.lock();
        state.flushed = state.newest;
        Ok(state.flushed)
    }

    fn newest(&self) -> Lsn {
        self.lock().newest
    }

    fn flushed(&self) -> Lsn {
        self.lock().flushed
    }

    fn next(&self) -> Lsn {
        self.lock().next
    }

    fn skip_to(&self, next: Lsn) -> Result<(), StoreError> {
        let mut state = self.lock();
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
        let gone = state
            .log
            .iter()
            .map(|one| one.lsn)
            .filter(|lsn| *lsn < oldest)
            .max();
        state.forgotten = gone.unwrap_or(state.forgotten);
        state.log.retain(|one| one.lsn >= oldest);
        state.oldest = oldest;
        Ok(oldest)
    }
}

impl View for Held {
    fn lsn(&self) -> Lsn {
        self.lsn
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Value>, StoreError> {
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
        let mut found: Vec<_> = self
            .rows
            .iter()
            .filter(|((at, key), _)| {
                *at == table && key.as_slice() >= from && to.is_none_or(|to| key.as_slice() < to)
            })
            .collect();
        if backwards {
            found.reverse();
        }
        for ((_, key), value) in found {
            if each(key, value).is_break() {
                break;
            }
        }
        Ok(())
    }
}
