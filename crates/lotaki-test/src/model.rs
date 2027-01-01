//! Full-history reference model of one `Store` and a deterministic seeded random driver.

use crate::store::records;
use lotaki_store::Change::{Delete, DropRange, Put};
use lotaki_store::Expect::{Absent as ExpAbsent, Any, At};
use lotaki_store::Kind::{Absent, Added, Inherited, Ordinary};
use lotaki_store::StoreError::{
    Backwards, BadRecords, BadTenants, BadValue, EmptyKey, KeyTooLong, OutOfOrder, Replaced,
    Reserved, TooHigh, Trimmed, TwiceInOne,
};
use lotaki_store::Table::{
    Block, Brought, Index, Link, Meta, Once, Past, PastOrder, Plugin, Row, Unique,
};
use lotaki_store::{
    Change, Expect, Kind, Logged, Lsn, Save, Store, StoreError, Table, Transaction, Value, View,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Included, Unbounded};
use std::ops::ControlFlow;
use std::sync::Arc;

const MAX_KEY: usize = 4_096;
const RES: &[u8] = &[0xFF; 8];
const TENANTS: [u64; 5] = [0, 1, 2, 3, 4];
const TABLES: [Table; 11] = [
    Meta, Row, Unique, Index, Link, Plugin, Block, Past, PastOrder, Brought, Once,
];
type Trees = BTreeMap<Table, Arc<BTreeMap<Vec<u8>, Value>>>;
type Seen<'a> = (
    BTreeMap<Table, BTreeSet<&'a [u8]>>,
    Vec<(Table, &'a [u8], &'a [u8])>,
);

/// Deterministic 64-bit `SplitMix64` generator (`0x9E37_79B9_7F4A_7C15` Weyl step and Stafford Mix13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Creates a generator seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }
    /// Returns the next pseudorandom 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Returns a value in `0..upper`. Panics if `upper == 0`.
    pub fn below(&mut self, upper: usize) -> usize {
        let span = u64::try_from(upper).expect("upper fits in u64");
        usize::try_from(self.next_u64() % span).expect("remainder fits in usize")
    }
    /// Returns `true` with probability `num / den`. Panics if `den == 0`.
    pub fn chance(&mut self, num: u32, den: u32) -> bool {
        self.next_u64() % u64::from(den) < u64::from(num)
    }
}

/// Knobs for [`drive_store`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreDriveConfig {
    /// Number of random steps to execute.
    pub steps: usize,
    /// Maximum transactions in a generated group.
    pub max_group_len: usize,
    /// Maximum changes in a generated transaction.
    pub max_changes_per_tx: usize,
    /// Number of keys in the generated pool.
    pub key_pool: usize,
    /// Maximum older `View` instances kept pinned concurrently.
    pub pinned_views: usize,
    /// Whether to inject invalid groups and verify exact error precedence.
    pub inject_bad_groups: bool,
    /// Whether to call clean and crash reopen hooks.
    pub reopen: bool,
    /// Forces the first crash cut to keep this exact `newest` LSN for replay.
    pub replay_crash_at: Option<Lsn>,
}

impl StoreDriveConfig {
    /// Default unit-test budget: 200 seeds finish well under 3 seconds in debug and coverage builds.
    pub const QUICK: Self = Self {
        steps: 80,
        max_group_len: 3,
        max_changes_per_tx: 5,
        key_pool: 32,
        pinned_views: 4,
        inject_bad_groups: true,
        reopen: true,
        replay_crash_at: None,
    };
    /// Deeper budget for file-store testing and phase attacks.
    pub const DEEP: Self = Self {
        steps: 400,
        max_group_len: 6,
        max_changes_per_tx: 12,
        key_pool: 128,
        pinned_views: 8,
        inject_bad_groups: true,
        reopen: true,
        replay_crash_at: None,
    };
}

/// Wraps a `Store` under test so [`drive_store`] can also test clean closes and power cuts.
pub trait StoreHarness {
    /// Returns the active store instance.
    fn current(&self) -> Arc<dyn Store>;
    /// Clean close (flushing everything, `Soon` writes included) and reopen.
    fn reopen_clean(&mut self) -> Result<bool, StoreError>;
    /// Simulated power cut; `forced_newest` carries `cfg.replay_crash_at` until the first crash reopen returns `Ok(true)`.
    fn reopen_crash(
        &mut self,
        cut_ticket: u64,
        forced_newest: Option<Lsn>,
    ) -> Result<bool, StoreError>;
}

/// Full-history reference model of one `Store`: keeps every table at every committed `Lsn`.
#[derive(Clone, Debug)]
pub struct VersionedStore {
    snaps: BTreeMap<Lsn, Trees>,
    newest: Lsn,
    min_flushed: Lsn,
    next: Lsn,
}

impl Default for VersionedStore {
    fn default() -> Self {
        Self {
            snaps: BTreeMap::new(),
            newest: Lsn(0),
            min_flushed: Lsn(0),
            next: Lsn(1),
        }
    }
}

impl VersionedStore {
    /// Creates an empty reference store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the newest committed LSN, or `0`.
    #[must_use]
    pub fn newest(&self) -> Lsn {
        self.newest
    }
    /// Returns the minimum flushed LSN implied by `Disk` and range-drop writes.
    #[must_use]
    pub fn min_flushed(&self) -> Lsn {
        self.min_flushed
    }
    /// Returns the LSN required for the next transaction.
    #[must_use]
    pub fn next(&self) -> Lsn {
        self.next
    }
    /// Validates and commits `group` atomically, preserving every older snapshot.
    pub fn write(&mut self, group: &[Transaction], save: Save) -> Result<(), StoreError> {
        let Some(last) = group.last() else {
            return Ok(());
        };
        let mut trees = self.snaps.get(&self.newest).cloned().unwrap_or_default();
        let (mut next, mut pend) = (self.next, Vec::with_capacity(group.len()));
        for tx in group {
            apply_tx(tx, next, &mut trees)?;
            next = Lsn(tx.lsn.0.saturating_add(1));
            pend.push((tx.lsn, trees.clone()));
        }
        self.snaps.extend(pend);
        (self.newest, self.next) = (last.lsn, next);
        let drops = group
            .iter()
            .flat_map(|t| &t.changes)
            .any(|c| matches!(c, DropRange { .. }));
        if save == Save::Disk || drops {
            self.min_flushed = self.newest;
        }
        Ok(())
    }
    /// Raises `next` without changing any table or log entry.
    pub fn skip_to(&mut self, next: Lsn) -> Result<(), StoreError> {
        if next.0 >= Lsn::LIMIT {
            return Err(TooHigh);
        }
        if next < self.next {
            return Err(Backwards { next: self.next });
        }
        self.next = next;
        Ok(())
    }
    /// Returns the value under `key` in `table` as of `at`.
    #[must_use]
    pub fn get_at(&self, at: Lsn, table: Table, key: &[u8]) -> Option<&Value> {
        self.snaps.range(..=at).next_back()?.1.get(&table)?.get(key)
    }
    /// Returns all entries in `table` in `[from, to)` as of `at`, forward or backward.
    #[must_use]
    pub fn scan_at(
        &self,
        at: Lsn,
        table: Table,
        from: &[u8],
        to: Option<&[u8]>,
        rev: bool,
    ) -> Vec<(Vec<u8>, Value)> {
        if to.is_some_and(|e| from >= e) {
            return vec![];
        }
        let Some(tree) = self
            .snaps
            .range(..=at)
            .next_back()
            .and_then(|(_, ts)| ts.get(&table))
        else {
            return vec![];
        };
        let it = tree.range::<[u8], _>((Included(from), to.map_or(Unbounded, Excluded)));
        let cp = |(k, v): (&Vec<u8>, &Value)| (k.clone(), v.clone());
        if rev {
            it.rev().map(cp).collect()
        } else {
            it.map(cp).collect()
        }
    }
}

fn bound(table: Table, key: &[u8], is_to: bool) -> Result<(), StoreError> {
    if key.is_empty() {
        return Err(EmptyKey { table });
    }
    if key.len() > MAX_KEY {
        return Err(KeyTooLong { table });
    }
    if if is_to { key > RES } else { key >= RES } {
        return Err(Reserved { table });
    }
    Ok(())
}

fn check_change<'a>(
    ch: &'a Change,
    lsn: Lsn,
    (keys, rngs): &mut Seen<'a>,
) -> Result<(), StoreError> {
    let known = |c: Lsn| Lsn(1) <= c && c <= lsn;
    let (table, key, val) = match ch {
        Put {
            table, key, value, ..
        } => (*table, key, Some(value)),
        Delete { table, key, .. } => (*table, key, None),
        DropRange { table, from, to } => {
            bound(*table, from, false)?;
            bound(*table, to, true)?;
            if from < to {
                let sp = (Included(from.as_slice()), Excluded(to.as_slice()));
                if let Some(hit) = keys.entry(*table).or_default().range::<[u8], _>(sp).next() {
                    return Err(TwiceInOne {
                        table: *table,
                        key: (*hit).to_vec(),
                    });
                }
                rngs.push((*table, from, to));
            }
            return Ok(());
        }
    };
    bound(table, key, false)?;
    let hit = rngs
        .iter()
        .any(|(rt, f, e)| *rt == table && (*f..*e).contains(&key.as_slice()));
    if hit || !keys.entry(table).or_default().insert(key) {
        return Err(TwiceInOne {
            table,
            key: key.clone(),
        });
    }
    if let Some(v) = val {
        let hides = table == Unique || (table == Past && key.get(8) == Some(&3));
        let ok = match v.kind {
            Ordinary => true,
            Absent => hides != v.contents.is_empty(),
            Inherited | Added => v.contents.is_empty(),
        };
        if !(ok && known(v.lsn) && v.older.is_none_or(known)) {
            return Err(BadValue {
                table,
                key: key.clone(),
            });
        }
    }
    Ok(())
}

fn apply_tx(tx: &Transaction, next: Lsn, trees: &mut Trees) -> Result<(), StoreError> {
    if tx.lsn.max(next).0 >= Lsn::LIMIT {
        return Err(TooHigh);
    }
    if tx.lsn != next {
        return Err(OutOfOrder { next });
    }
    let bad_t =
        tx.tenants.last().is_none_or(|x| *x == u64::MAX) || !tx.tenants.is_sorted_by(|a, b| a < b);
    if bad_t {
        return Err(BadTenants);
    }
    if tx.records.first().is_none_or(|b| *b == 27) {
        return Err(BadRecords);
    }
    let mut seen = Seen::default();
    for ch in &tx.changes {
        check_change(ch, tx.lsn, &mut seen)?;
        let (table, key, exp, val) = match ch {
            DropRange { table, from, to } => {
                if from < to
                    && let Some(tr) = trees.get_mut(table)
                {
                    Arc::make_mut(tr).retain(|k, _| k < from || k >= to);
                }
                continue;
            }
            Put {
                table,
                key,
                expect,
                value,
            } => (*table, key, *expect, Some(value)),
            Delete { table, key, expect } => (*table, key, *expect, None),
        };
        let tr = Arc::make_mut(trees.entry(table).or_default());
        let there = tr.get(key).map(|v| v.lsn);
        let fits = match exp {
            Any => true,
            ExpAbsent => there.is_none(),
            At(l) => there == Some(l),
        };
        if !fits {
            return Err(Replaced {
                table,
                key: key.clone(),
                there,
            });
        }
        if let Some(v) = val {
            tr.insert(key.clone(), v.clone());
        } else {
            tr.remove(key);
        }
    }
    Ok(())
}

fn mk_tx(lsn: Lsn, ts: &[u64], ch: Vec<Change>) -> Transaction {
    Transaction {
        lsn,
        tenants: ts.into(),
        records: records(ts, &ch),
        changes: ch,
    }
}
fn put(table: Table, key: &[u8], expect: Expect, value: Value) -> Change {
    Put {
        table,
        key: key.into(),
        expect,
        value,
    }
}
fn drp(table: Table, from: &[u8], to: &[u8]) -> Change {
    DropRange {
        table,
        from: from.into(),
        to: to.into(),
    }
}
fn val(kind: Kind, lsn: u64, older: Option<u64>, contents: &[u8]) -> Value {
    Value {
        kind,
        lsn: Lsn(lsn),
        older: older.map(Lsn),
        contents: contents.into(),
    }
}

/// Drives `harness` through `cfg.steps` seeded random operations, checking every promise against
/// [`VersionedStore`]. Panics with `seed`, `step`, and surviving crash trace on any mismatch.
pub fn drive_store(seed: u64, cfg: StoreDriveConfig, harness: &mut dyn StoreHarness) {
    let mut rng = SplitMix64::new(seed);
    let keys = (0..cfg.key_pool.max(1))
        .map(|i| match i {
            0 => vec![0, 0, 0, 0, 0, 0, 0, 0, 3],
            1 => vec![0, 0, 0, 0, 0, 0, 0, 0, 2],
            2 => vec![0xFF; 7],
            3 => vec![0x42; MAX_KEY],
            4 => vec![0; 8],
            _ => (0..=rng.below(6))
                .map(|_| u8::try_from(rng.below(16)).expect("b"))
                .collect(),
        })
        .collect();
    Drv {
        seed,
        step: 0,
        cfg,
        rng,
        keys,
        model: VersionedStore::new(),
        groups: vec![],
        logged: BTreeMap::new(),
        skips: BTreeMap::new(),
        pinned: vec![],
        min_f: Lsn(0),
        oldest: Lsn(1),
        gone: Lsn(0),
        replay: cfg.replay_crash_at,
        trace: vec![],
        bad_i: 0,
    }
    .run(harness);
}

struct Drv {
    seed: u64,
    step: usize,
    cfg: StoreDriveConfig,
    rng: SplitMix64,
    keys: Vec<Vec<u8>>,
    model: VersionedStore,
    groups: Vec<Vec<Transaction>>,
    logged: BTreeMap<Lsn, Logged>,
    skips: BTreeMap<Lsn, Vec<Lsn>>,
    pinned: Vec<(Lsn, Arc<dyn View>)>,
    min_f: Lsn,
    oldest: Lsn,
    gone: Lsn,
    replay: Option<Lsn>,
    trace: Vec<(Lsn, Lsn)>,
    bad_i: usize,
}

impl Drv {
    fn fail(&self, msg: &str) -> ! {
        panic!(
            "drive_store failed (seed={}, step={}, replay_crash_at={:?}, trace={:?}): {msg}",
            self.seed,
            self.step,
            self.trace.first().map(|pair| pair.0),
            self.trace
        )
    }
    fn eq<T: PartialEq + std::fmt::Debug>(&self, what: &str, got: &T, want: &T) {
        if got != want {
            self.fail(&format!("{what}: got {got:?}, want {want:?}"));
        }
    }
    fn ok(&self, cond: bool, msg: &str) {
        if !cond {
            self.fail(msg);
        }
    }
    fn must<T>(&self, what: &str, res: Result<T, StoreError>) -> T {
        res.unwrap_or_else(|err| self.fail(&format!("{what}: {err}")))
    }
    fn pick(&mut self, upper: u64) -> u64 {
        self.rng.next_u64() % upper
    }
    fn key(&mut self) -> Vec<u8> {
        self.keys[self.rng.below(self.keys.len())].clone()
    }
    fn run(&mut self, harness: &mut dyn StoreHarness) {
        for step in 0..self.cfg.steps {
            self.step = step;
            let roll = self.rng.below(100);
            if roll >= 88 && self.cfg.reopen {
                self.reopen(harness, roll >= 94);
            } else {
                let st = harness.current();
                match roll {
                    0..42 => self.write(st.as_ref(), false),
                    42..56 if self.cfg.inject_bad_groups => self.write(st.as_ref(), true),
                    56..64 => self.skip(st.as_ref()),
                    64..70 => {
                        let fl = self.must("flush", st.flush());
                        self.eq("flush", &fl, &self.model.newest());
                        self.ok(fl >= self.min_f, "flush");
                        self.min_f = fl;
                        self.eq("flushed", &st.flushed(), &fl);
                    }
                    70..78 => self.trim(st.as_ref()),
                    78..88 => self.logs(st.as_ref()),
                    _ => self.views(st.as_ref()),
                }
            }
            if step % 2 == 0 {
                self.views(harness.current().as_ref());
            }
        }
        let st = harness.current();
        self.views(st.as_ref());
        self.logs(st.as_ref());
    }
    fn nums(&self, st: &dyn Store) -> Lsn {
        let (nw, fl, nx) = (st.newest(), st.flushed(), st.next());
        self.eq("newest", &nw, &self.model.newest());
        self.eq("next", &nx, &self.model.next());
        self.ok(
            fl >= self.min_f.max(self.model.min_flushed()) && fl <= nw,
            "flushed",
        );
        fl
    }
    fn write(&mut self, st: &dyn Store, bad: bool) {
        let bef = self.nums(st);
        let grp = if bad {
            self.gen_bad()
        } else if self.rng.chance(1, 20) {
            vec![]
        } else {
            self.gen_valid()
        };
        let save = if self.rng.chance(3, 5) {
            Save::Soon
        } else {
            Save::Disk
        };
        let (got, want) = (st.write(&grp, save), self.model.write(&grp, save));
        self.eq("write", &got, &want);
        let fl = self.nums(st);
        if got.is_err() {
            self.eq("flushed err", &fl, &bef);
            let fresh = self.must("view", st.view());
            return self.check_view(fresh.as_ref(), self.model.newest());
        }
        if !grp.is_empty() {
            let entries = grp.iter().map(|t| {
                (
                    t.lsn,
                    Logged {
                        lsn: t.lsn,
                        tenants: t.tenants.clone(),
                        records: t.records.clone(),
                    },
                )
            });
            self.logged.extend(entries);
            self.groups.push(grp);
        }
        self.min_f = self.min_f.max(fl);
        let pin = self.cfg.pinned_views;
        if pin > 0 && (self.pinned.len() < pin || self.rng.chance(1, 2)) {
            if self.pinned.len() == pin {
                self.pinned.remove(self.rng.below(pin));
            }
            let view = self.must("pin", st.view());
            let at = self.model.newest();
            self.eq("view lsn", &view.lsn(), &at);
            self.pinned.push((at, view));
        }
    }
    fn skip(&mut self, st: &dyn Store) {
        let cur = self.model.next();
        let tgt = match self.rng.below(6) {
            0 => Lsn(Lsn::LIMIT),
            1 => Lsn(cur.0 - 1),
            2 => cur,
            _ => Lsn(cur.0.saturating_add(1 + self.pick(5)).min(Lsn::LIMIT - 1)),
        };
        let (got, want) = (st.skip_to(tgt), self.model.skip_to(tgt));
        self.eq("skip", &got, &want);
        if got.is_ok() {
            self.skips.entry(self.model.newest()).or_default().push(tgt);
        }
        self.min_f = self.min_f.max(self.nums(st));
    }
    fn trim(&mut self, st: &dyn Store) {
        let fl = self.nums(st);
        self.min_f = self.min_f.max(fl);
        let prev = self.oldest;
        let bef = match self.rng.below(5) {
            0 => Lsn(0),
            1 => prev,
            2 => Lsn(fl.0.saturating_add(4)),
            _ => Lsn(self.pick(fl.0.saturating_add(2))),
        };
        let got = self.must("trim", st.trim(bef));
        let fl_after = st.flushed();
        self.ok(fl_after >= fl && fl_after <= self.model.newest(), "flushed");
        self.min_f = self.min_f.max(fl_after);
        self.ok(
            got >= prev && got <= bef.max(prev) && got <= Lsn(fl_after.0.saturating_add(1)),
            "trim",
        );
        self.oldest = got;
        let kept = self.logged.split_off(&got);
        self.gone = std::mem::replace(&mut self.logged, kept)
            .into_keys()
            .next_back()
            .unwrap_or(self.gone);
        self.logs(st);
    }
    fn logs(&mut self, st: &dyn Store) {
        let mut hi_before = self.nums(st);
        self.min_f = self.min_f.max(hi_before);
        let oldest = self.oldest;
        let mut afters = vec![
            Lsn(0),
            Lsn(self.gone.0.saturating_sub(1)),
            Lsn(oldest.0.saturating_sub(1)),
            hi_before,
            Lsn(hi_before.0.saturating_add(3)),
        ];
        if oldest.0 > 1 {
            afters.push(Lsn(self.pick(oldest.0)));
        }
        let want_err = Trimmed { oldest };
        for after in afters {
            let ten = TENANTS[self.rng.below(TENANTS.len())];
            for tid in [None, Some(ten)] {
                let res = tid.map_or_else(|| st.log(after), |id| st.log_of(id, after));
                if after < self.gone {
                    self.eq("Trimmed", &res.err(), &Some(want_err.clone()));
                    continue;
                }
                let log = match res {
                    Ok(it) => it,
                    Err(err) => {
                        self.ok(after < Lsn(oldest.0.saturating_sub(1)), "bad err");
                        self.eq("gap", &err, &want_err);
                        continue;
                    }
                };
                let got: Vec<_> = log.map(|i| self.must("entry", i)).collect();
                let hi_after = st.flushed();
                self.ok(
                    hi_after >= hi_before && hi_after <= self.model.newest(),
                    "flushed",
                );
                self.min_f = self.min_f.max(hi_after);
                let hi = got.last().map_or(hi_before, |e| e.lsn.max(hi_before));
                self.ok(hi <= hi_after, "log above flushed");
                let want: Vec<_> = if after >= hi {
                    vec![]
                } else {
                    self.logged
                        .range((Excluded(after), Included(hi)))
                        .map(|(_, e)| e.clone())
                        .filter(|e| tid.is_none_or(|id| e.tenants.contains(&id)))
                        .collect()
                };
                self.eq("log", &got, &want);
                hi_before = hi_after;
            }
        }
    }
    fn reopen(&mut self, harness: &mut dyn StoreHarness, crash: bool) {
        let (old_f, old_n, old_o) = (self.min_f, self.model.newest(), self.oldest);
        self.pinned.clear();
        let res = if crash {
            harness.reopen_crash(self.rng.next_u64(), self.replay)
        } else {
            harness.reopen_clean()
        };
        if !self.must("reopen", res) {
            return;
        }
        if crash {
            self.replay = None;
        }
        let st = harness.current();
        let (newest, flushed, next) = (st.newest(), st.flushed(), st.next());
        let end = |grp: &Vec<Transaction>| grp[grp.len() - 1].lsn;
        if crash {
            self.trace.push((newest, next));
            let whole = newest == Lsn(0) || self.groups.iter().any(|grp| end(grp) == newest);
            self.ok(old_f <= newest && newest <= old_n && whole, "crash newest");
            self.groups.retain(|grp| end(grp) <= newest);
            self.logged.retain(|&lsn, _| lsn <= newest);
            self.skips.retain(|&lsn, _| lsn <= newest);
        } else {
            self.eq("clean newest", &newest, &old_n);
        }
        let base = Lsn(newest.0.saturating_add(1));
        self.eq("flushed", &flushed, &newest);
        let skip_ok = self
            .skips
            .get(&newest)
            .is_some_and(|list| list.contains(&next));
        self.ok(next == base || skip_ok, "reopen next");
        let mut fresh = VersionedStore::new();
        for grp in &self.groups {
            if grp[0].lsn > fresh.next() {
                self.must("rskip", fresh.skip_to(grp[0].lsn));
            }
            self.must("rwrite", fresh.write(grp, Save::Disk));
        }
        if next > fresh.next() {
            self.must("adopt", fresh.skip_to(next));
        }
        self.eq("rebuilt", &fresh.newest(), &newest);
        (self.model, self.min_f) = (fresh, newest);
        self.skips
            .insert(newest, if next > base { vec![next] } else { vec![] });
        let oldest = self.must("trim(0)", st.trim(Lsn(0)));
        self.ok(oldest > self.gone && oldest <= old_o, "reopen oldest");
        self.oldest = oldest;
        self.views(st.as_ref());
        self.logs(st.as_ref());
    }
    fn views(&mut self, st: &dyn Store) {
        let newest = self.model.newest();
        let fresh = self.must("view", st.view());
        self.check_view(fresh.as_ref(), newest);
        let pinned = std::mem::take(&mut self.pinned);
        for (at, view) in &pinned {
            self.check_view(view.as_ref(), *at);
        }
        self.pinned = pinned;
    }
    fn check_view(&mut self, view: &dyn View, at: Lsn) {
        self.eq("view lsn", &view.lsn(), &at);
        let table = TABLES[self.rng.below(TABLES.len())];
        for _ in 0..4 {
            let key = self.key();
            self.eq(
                "get",
                &self.must("get", view.get(table, &key)),
                &self.model.get_at(at, table, &key).cloned(),
            );
        }
        self.eq("res", &self.must("res", view.get(table, RES)), &None);
        for tbl in [table, Row] {
            let full = self.model.scan_at(at, tbl, &[], None, false);
            let (from, to) = match self.rng.below(6) {
                0 if full.len() >= 2 => {
                    let hi = 1 + self.rng.below(full.len() - 1);
                    (full[self.rng.below(hi)].0.clone(), Some(full[hi].0.clone()))
                }
                1 if !full.is_empty() => {
                    let key = full[self.rng.below(full.len())].0.clone();
                    (key.clone(), Some(key))
                }
                2 if full.len() >= 2 => {
                    let idx = self.rng.below(full.len() - 1);
                    let mut mid = full[idx].0.clone();
                    mid.push(0);
                    (full[idx].0.clone(), Some(mid))
                }
                3 if !full.is_empty() => (vec![], Some(RES.into())),
                4 => (self.key(), Some(vec![])),
                _ => (vec![], None),
            };
            for rev in [false, true] {
                let want = self.model.scan_at(at, tbl, &from, to.as_deref(), rev);
                let run = |lim| {
                    let mut out = vec![];
                    let cb = &mut |k: &[u8], v: &Value| {
                        out.push((k.into(), v.clone()));
                        if out.len() >= lim {
                            ControlFlow::Break(())
                        } else {
                            ControlFlow::Continue(())
                        }
                    };
                    self.must("scan", view.scan(tbl, &from, to.as_deref(), rev, cb));
                    out
                };
                self.eq("scan", &run(usize::MAX), &want);
                if want.len() >= 2 {
                    self.eq("break", &run(1), &want[..1].to_vec());
                }
            }
        }
    }
    fn gen_valid(&mut self) -> Vec<Transaction> {
        let (next, len) = (
            self.model.next(),
            1 + self.rng.below(self.cfg.max_group_len.max(1)),
        );
        let mut grp = Vec::with_capacity(len);
        for off in 0..len {
            let lsn = Lsn(next.0 + off as u64);
            let (tc, mut ts) = (1 + self.rng.below(3), BTreeSet::new());
            for _ in 0..tc {
                ts.insert(TENANTS[self.rng.below(TENANTS.len())]);
            }
            let mut ch = vec![];
            for _ in 0..self.rng.below(self.cfg.max_changes_per_tx + 1) {
                let (tbl, key) = (TABLES[self.rng.below(TABLES.len())], self.key());
                let exp = if off > 0 || self.rng.chance(1, 3) {
                    Any
                } else {
                    self.model
                        .get_at(self.model.newest(), tbl, &key)
                        .map_or(ExpAbsent, |v| At(v.lsn))
                };
                let cand = if self.rng.chance(1, 5) {
                    let to = if self.rng.chance(1, 5) {
                        RES.into()
                    } else {
                        self.key()
                    };
                    drp(tbl, &key, &to)
                } else if self.rng.chance(1, 3) {
                    Delete {
                        table: tbl,
                        key,
                        expect: exp,
                    }
                } else {
                    let hides = tbl == Unique || (tbl == Past && key.get(8) == Some(&3));
                    let kind = match self.rng.below(10) {
                        0..=6 => Ordinary,
                        7 => Absent,
                        8 => Inherited,
                        _ => Added,
                    };
                    let bytes = match kind {
                        Ordinary => {
                            vec![u8::try_from(self.rng.below(256)).expect("b"); self.rng.below(6)]
                        }
                        Absent if hides => vec![1],
                        _ => vec![],
                    };
                    let older = self.rng.chance(2, 5).then(|| 1 + self.pick(lsn.0));
                    put(
                        tbl,
                        &key,
                        exp,
                        val(kind, 1 + self.pick(lsn.0), older, &bytes),
                    )
                };
                ch.push(cand);
                let mut seen = Seen::default();
                if ch.iter().any(|c| check_change(c, lsn, &mut seen).is_err()) {
                    ch.pop();
                }
            }
            grp.push(mk_tx(lsn, &ts.into_iter().collect::<Vec<_>>(), ch));
        }
        grp
    }
    fn gen_bad(&mut self) -> Vec<Transaction> {
        let (next, kind) = (self.model.next(), self.bad_i % 21);
        self.bad_i += 1;
        let zero = val(Ordinary, 1, None, &[]);
        let long = vec![1; MAX_KEY + 1];
        let past_key = [0, 0, 0, 0, 0, 0, 0, 0, 3];
        let over = [0xFF; 9];
        let bad_put = put(Row, b"", At(Lsn(9)), val(Ordinary, 0, None, &[]));
        let mut tx = mk_tx(next, &[1], vec![bad_put]);
        match kind {
            0 => (tx.lsn, tx.tenants, tx.records) = (Lsn(Lsn::LIMIT), vec![], vec![]),
            1 => (tx.lsn, tx.tenants, tx.records) = (Lsn(next.0 + 1), vec![], vec![]),
            2 => (tx.tenants, tx.records) = (vec![], vec![]),
            3 => (tx.tenants, tx.records) = (vec![2, 1], vec![]),
            4 => (tx.tenants, tx.records) = (vec![1, 1], vec![]),
            5 => (tx.tenants, tx.records) = (vec![0, u64::MAX], vec![]),
            6 => tx.records = vec![27],
            7 => tx.records = vec![],
            8 => {}
            9 => {
                tx = mk_tx(
                    next,
                    &[1],
                    vec![Delete {
                        table: Row,
                        key: vec![],
                        expect: At(Lsn(9)),
                    }],
                );
            }
            10 => tx = mk_tx(next, &[1], vec![drp(Row, b"", &over)]),
            11 => tx = mk_tx(next, &[1], vec![drp(Row, b"a", b"")]),
            12 => tx = mk_tx(next, &[1], vec![drp(Row, &long, b"")]),
            13 => tx = mk_tx(next, &[1], vec![drp(Row, b"a", &long)]),
            14 => tx = mk_tx(next, &[1], vec![drp(Row, RES, &long)]),
            15 => tx = mk_tx(next, &[1], vec![drp(Row, b"a", &over)]),
            16 => {
                tx = mk_tx(
                    next,
                    &[1],
                    vec![
                        put(Row, b"d", Any, zero.clone()),
                        put(Row, b"c", Any, zero),
                        drp(Row, b"b", b"e"),
                    ],
                );
            }
            17 => {
                tx = mk_tx(
                    next,
                    &[1],
                    vec![
                        drp(Row, b"b", b"e"),
                        Delete {
                            table: Row,
                            key: b"b".into(),
                            expect: Any,
                        },
                    ],
                );
            }
            18 => {
                tx = mk_tx(
                    next,
                    &[1],
                    vec![put(Unique, b"u", At(Lsn(9)), val(Absent, 1, None, &[]))],
                );
            }
            19 => {
                tx = mk_tx(
                    next,
                    &[1],
                    vec![put(Past, &past_key, At(Lsn(9)), val(Absent, 1, None, &[]))],
                );
            }
            _ => {
                return vec![
                    mk_tx(
                        next,
                        &[1],
                        vec![
                            drp(Row, b"a", b"m"),
                            put(Row, b"tmp", Any, val(Ordinary, next.0, None, &[7])),
                        ],
                    ),
                    mk_tx(
                        Lsn(next.0 + 1),
                        &[2],
                        vec![Delete {
                            table: Row,
                            key: b"x".into(),
                            expect: At(Lsn(Lsn::LIMIT)),
                        }],
                    ),
                ];
            }
        }
        vec![tx]
    }
}
