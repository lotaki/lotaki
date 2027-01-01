//! Round-1 review regressions for `lotaki_test::history` covering S1 monotonic retention floor
//! when history is turned off, M2 driver bug coverage, L4 empty keys, and M3 edge contracts.

use lotaki_store::Lsn;
use lotaki_test::history::{
    HistoryDriveConfig, HistoryError, HistoryOracle, HistoryTarget, KeyValues, LayerId, SpaceId,
    drive_history,
};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Wraps `HistoryOracle` and strictly enforces the S1 monotonic retention floor on root tenants
/// (discarding pre-off history once `set_history_reach(t, None)` runs unless kept by a live child).
#[derive(Clone, Debug, Default)]
struct FloorEnforcingTarget {
    inner: HistoryOracle,
    roots: BTreeSet<SpaceId>,
    reach_on: BTreeSet<SpaceId>,
    floors: BTreeMap<SpaceId, Lsn>,
    children_starts: BTreeMap<SpaceId, Vec<(SpaceId, Lsn)>>,
    parents: BTreeMap<SpaceId, SpaceId>,
    layer_targets: BTreeMap<LayerId, SpaceId>,
}

impl FloorEnforcingTarget {
    fn new() -> Self {
        Self::default()
    }

    fn bump_root_floor_if_off(&mut self, space: SpaceId, lsn: Lsn) {
        if self.roots.contains(&space) && !self.reach_on.contains(&space) {
            self.floors.insert(space, lsn);
        }
    }

    fn is_pinned_by_child(&self, root: SpaceId, at: Lsn) -> bool {
        self.children_starts
            .get(&root)
            .is_some_and(|list| list.iter().any(|(_, start)| *start == at))
    }

    fn check_not_discarded(&self, space: SpaceId, at: Lsn) {
        if self.roots.contains(&space)
            && let Some(&floor) = self.floors.get(&space)
            && at < floor
            && !self.is_pinned_by_child(space, at)
        {
            panic!("drive_history read discarded root moment {at:?} below floor {floor:?}");
        }
    }
}

impl HistoryTarget for FloorEnforcingTarget {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.create_tenant(tenant)?;
        self.roots.insert(tenant);
        self.floors.insert(tenant, Lsn(0));
        Ok(lsn)
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        if !self.roots.contains(&tenant) {
            return Err(HistoryError::UnknownSpace);
        }
        let now = self.inner.lsn();
        let floor = self.floors.get(&tenant).copied().unwrap_or(Lsn(0));
        if let Some(reach) = oldest_kept {
            if reach > now {
                return Err(HistoryError::MomentNotKept);
            }
            if reach < floor {
                return Err(HistoryError::BackwardsReach);
            }
            let res = self.inner.set_history_reach(tenant, Some(reach));
            assert_eq!(res, Ok(()), "inner rejected valid reach {reach:?}");
            self.reach_on.insert(tenant);
            self.floors.insert(tenant, reach);
            Ok(())
        } else {
            let res = self.inner.set_history_reach(tenant, None);
            assert_eq!(res, Ok(()), "inner rejected turning history off");
            self.reach_on.remove(&tenant);
            self.floors.insert(tenant, now);
            Ok(())
        }
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.put(space, key, value)?;
        self.bump_root_floor_if_off(space, lsn);
        Ok(lsn)
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.delete(space, key)?;
        self.bump_root_floor_if_off(space, lsn);
        Ok(lsn)
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.branch(branch, parent, start)?;
        self.parents.insert(branch, parent);
        self.children_starts
            .entry(parent)
            .or_default()
            .push((branch, start));
        Ok(lsn)
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.drop_branch(branch)?;
        if let Some(parent) = self.parents.remove(&branch)
            && let Some(list) = self.children_starts.get_mut(&parent)
        {
            list.retain(|(id, _)| *id != branch);
        }
        Ok(lsn)
    }

    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.start_layer(layer, target)?;
        self.layer_targets.insert(layer, target);
        Ok(lsn)
    }

    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.stage_put(layer, key, value)
    }

    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.stage_delete(layer, key)
    }

    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        self.inner.settle_clash(layer, key, keep_layer)
    }

    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.reveal_layer(layer)?;
        if let Some(&target) = self.layer_targets.get(&layer)
            && self.inner.clone().fold_keys(layer, &[]).is_ok()
        {
            self.bump_root_floor_if_off(target, lsn);
        }
        Ok(lsn)
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        self.inner.cancel_layer(layer)
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        self.inner.fold_keys(layer, keys)
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        let res = self.inner.get_at(space, at, key);
        if res.is_ok() {
            self.check_not_discarded(space, at);
        }
        res
    }

    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        let res = self.inner.scan_at(space, at, from, to, backwards);
        if res.is_ok() {
            self.check_not_discarded(space, at);
        }
        res
    }
}

#[derive(Clone, Copy, Debug)]
enum ReviewFault {
    GetAtServesUnkeptMoment,
    ScanAtServesUnkeptMoment,
    BoundedScanBrokenBeforeNow,
    ScanFromNonEmptyOpenToBroken,
    SetReachAllowsFuture,
    DropBranchRootWrongErr,
    CancelRevealedSucceeds,
    FoldWaitingSucceeds,
    BranchAllowsUnkeptStart,
    FoldSkipsOlderKeyNotInSelf,
    FoldEmptyReturnsWrongLsn,
    EmptyKeyReadCorrupted,
    SwapDistinctValues,
}

#[derive(Clone, Debug)]
struct ShadowLayer {
    target: SpaceId,
    start_lsn: Lsn,
    waiting: bool,
    reveal_lsn: Option<Lsn>,
    staged: BTreeSet<Vec<u8>>,
    clashes: BTreeSet<Vec<u8>>,
    settled_at: BTreeMap<Vec<u8>, Lsn>,
}

struct ReviewFaultTarget {
    inner: HistoryOracle,
    fault: ReviewFault,
    roots: BTreeSet<SpaceId>,
    layers: BTreeMap<LayerId, ShadowLayer>,
    last_change: BTreeMap<(SpaceId, Vec<u8>), Lsn>,
}

impl ReviewFaultTarget {
    fn new(fault: ReviewFault) -> Self {
        Self {
            inner: HistoryOracle::new(),
            fault,
            roots: BTreeSet::new(),
            layers: BTreeMap::new(),
            last_change: BTreeMap::new(),
        }
    }

    fn next_fake_lsn(&self) -> Lsn {
        Lsn(self.inner.lsn().0 + 1)
    }

    fn is_non_trivial(bytes: &[u8]) -> bool {
        !bytes.is_empty() && bytes != [0] && bytes != [1]
    }

    fn record_target_change(&mut self, target: SpaceId, change_lsn: Lsn, keys: &[Vec<u8>]) {
        for key in keys {
            self.last_change.insert((target, key.clone()), change_lsn);
        }
        for layer in self.layers.values_mut() {
            if !layer.waiting || layer.target != target || change_lsn <= layer.start_lsn {
                continue;
            }
            for key in keys {
                if layer.staged.contains(key) {
                    let covered = layer.settled_at.get(key).is_some_and(|s| *s >= change_lsn);
                    if !covered {
                        layer.clashes.insert(key.clone());
                    }
                }
            }
        }
    }

    fn record_stage(&mut self, layer: LayerId, key: &[u8]) {
        let Some((target, start_lsn, settled)) = self
            .layers
            .get(&layer)
            .map(|l| (l.target, l.start_lsn, l.settled_at.get(key).copied()))
        else {
            return;
        };
        let last = self.last_change.get(&(target, key.to_vec())).copied();
        if let Some(entry) = self.layers.get_mut(&layer) {
            entry.staged.insert(key.to_vec());
            if let Some(change_lsn) = last
                && change_lsn > start_lsn
                && settled.is_none_or(|s| s < change_lsn)
            {
                entry.clashes.insert(key.to_vec());
            }
        }
    }

    fn mark_folded_shadow(&mut self, layer: LayerId, keys: &[Vec<u8>]) {
        let Some((target, Some(layer_rev))) =
            self.layers.get(&layer).map(|l| (l.target, l.reveal_lsn))
        else {
            return;
        };
        for key in keys {
            for other in self.layers.values_mut() {
                if other.target == target
                    && let Some(other_rev) = other.reveal_lsn
                    && other_rev <= layer_rev
                {
                    other.staged.remove(key);
                    if other.staged.is_empty() {
                        other.reveal_lsn = None;
                    }
                }
            }
        }
    }
}

impl HistoryTarget for ReviewFaultTarget {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.create_tenant(tenant)?;
        self.roots.insert(tenant);
        Ok(lsn)
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        let mut probe = self.inner.clone();
        let res = probe.set_history_reach(tenant, oldest_kept);
        if matches!(self.fault, ReviewFault::SetReachAllowsFuture)
            && res == Err(HistoryError::MomentNotKept)
            && oldest_kept.is_some_and(|r| r > self.inner.lsn())
        {
            return Ok(());
        }
        self.inner.set_history_reach(tenant, oldest_kept)
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        let replacement = if matches!(self.fault, ReviewFault::SwapDistinctValues)
            && Self::is_non_trivial(value)
            && let Ok(Some(prev)) = self.inner.get_at(space, self.inner.lsn(), key)
            && Self::is_non_trivial(&prev)
            && prev.as_slice() != value
        {
            Some(prev)
        } else {
            None
        };
        let to_write = replacement.as_deref().unwrap_or(value);
        let lsn = self.inner.put(space, key, to_write)?;
        self.record_target_change(space, lsn, &[key.to_vec()]);
        Ok(lsn)
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.delete(space, key)?;
        self.record_target_change(space, lsn, &[key.to_vec()]);
        Ok(lsn)
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        let mut probe = self.inner.clone();
        let res = probe.branch(branch, parent, start);
        if matches!(self.fault, ReviewFault::BranchAllowsUnkeptStart)
            && res == Err(HistoryError::MomentNotKept)
        {
            return Ok(self.next_fake_lsn());
        }
        self.inner.branch(branch, parent, start)
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let mut probe = self.inner.clone();
        let res = probe.drop_branch(branch);
        if matches!(self.fault, ReviewFault::DropBranchRootWrongErr)
            && res == Err(HistoryError::UnknownSpace)
            && self.roots.contains(&branch)
        {
            return Err(HistoryError::HasChildren);
        }
        self.inner.drop_branch(branch)
    }

    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.start_layer(layer, target)?;
        self.layers.insert(
            layer,
            ShadowLayer {
                target,
                start_lsn: lsn,
                waiting: true,
                reveal_lsn: None,
                staged: BTreeSet::new(),
                clashes: BTreeSet::new(),
                settled_at: BTreeMap::new(),
            },
        );
        Ok(lsn)
    }

    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.stage_put(layer, key, value)?;
        self.record_stage(layer, key);
        Ok(lsn)
    }

    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.stage_delete(layer, key)?;
        self.record_stage(layer, key);
        Ok(lsn)
    }

    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.settle_clash(layer, key, keep_layer)?;
        if let Some(entry) = self.layers.get_mut(&layer)
            && entry.clashes.remove(key)
        {
            if keep_layer {
                entry.settled_at.insert(key.to_vec(), lsn);
            } else {
                entry.staged.remove(key);
                entry.settled_at.remove(key);
            }
        }
        Ok(lsn)
    }

    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.reveal_layer(layer)?;
        let (target, keys) = {
            let entry = self.layers.get_mut(&layer).expect("shadow layer exists");
            entry.waiting = false;
            entry.clashes.clear();
            if entry.staged.is_empty() {
                entry.reveal_lsn = None;
                return Ok(lsn);
            }
            entry.reveal_lsn = Some(lsn);
            let keys: Vec<Vec<u8>> = entry.staged.iter().cloned().collect();
            (entry.target, keys)
        };
        self.record_target_change(target, lsn, &keys);
        Ok(lsn)
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let mut probe = self.inner.clone();
        let res = probe.cancel_layer(layer);
        if matches!(self.fault, ReviewFault::CancelRevealedSucceeds)
            && res == Err(HistoryError::LayerNotWaiting)
            && self
                .layers
                .get(&layer)
                .is_some_and(|l| l.reveal_lsn.is_some())
        {
            return Ok(self.next_fake_lsn());
        }
        let lsn = self.inner.cancel_layer(layer)?;
        if let Some(entry) = self.layers.get_mut(&layer) {
            entry.waiting = false;
            entry.clashes.clear();
        }
        Ok(lsn)
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        let mut probe = self.inner.clone();
        let res = probe.fold_keys(layer, keys);
        if matches!(self.fault, ReviewFault::FoldWaitingSucceeds)
            && res == Err(HistoryError::LayerNotRevealed)
            && self.layers.get(&layer).is_some_and(|l| l.waiting)
        {
            return Ok(self.next_fake_lsn());
        }
        if matches!(self.fault, ReviewFault::FoldEmptyReturnsWrongLsn)
            && res.is_ok()
            && keys.is_empty()
        {
            return Err(HistoryError::LayerNotRevealed);
        }
        let applied_keys: Vec<Vec<u8>>;
        let lsn = if matches!(self.fault, ReviewFault::FoldSkipsOlderKeyNotInSelf) && res.is_ok() {
            let self_keys = self.layers.get(&layer).map_or_default(|l| l.staged.clone());
            applied_keys = keys
                .iter()
                .filter(|k| self_keys.contains(*k))
                .cloned()
                .collect();
            self.inner.fold_keys(layer, &applied_keys)?
        } else {
            applied_keys = keys.to_vec();
            self.inner.fold_keys(layer, keys)?
        };
        self.mark_folded_shadow(layer, &applied_keys);
        Ok(lsn)
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        let res = self.inner.get_at(space, at, key);
        match self.fault {
            ReviewFault::GetAtServesUnkeptMoment if res == Err(HistoryError::MomentNotKept) => {
                Ok(None)
            }
            ReviewFault::EmptyKeyReadCorrupted if key.is_empty() && res.is_ok() => {
                let val = res?;
                Ok(if val.is_some() { None } else { Some(vec![0]) })
            }
            _ => res,
        }
    }

    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        let res = self.inner.scan_at(space, at, from, to, backwards);
        match self.fault {
            ReviewFault::ScanAtServesUnkeptMoment if res == Err(HistoryError::MomentNotKept) => {
                Ok(Vec::new())
            }
            ReviewFault::BoundedScanBrokenBeforeNow
                if at < self.inner.lsn() && to.is_some_and(|end| from < end) && res.is_ok() =>
            {
                let mut rows = res?;
                if rows.is_empty() {
                    rows.push((from.to_vec(), b"bad".to_vec()));
                } else {
                    rows.pop();
                }
                Ok(rows)
            }
            ReviewFault::ScanFromNonEmptyOpenToBroken
                if !from.is_empty() && to.is_none() && res.is_ok() =>
            {
                let mut rows = res?;
                if rows.is_empty() {
                    rows.push((from.to_vec(), b"bad".to_vec()));
                } else {
                    rows.pop();
                }
                Ok(rows)
            }
            _ => res,
        }
    }
}

fn drive_until_caught(label: &str, cfg: HistoryDriveConfig, fault: ReviewFault) {
    for seed in 0..200_u64 {
        let mut target = ReviewFaultTarget::new(fault);
        if let Err(payload) =
            catch_unwind(AssertUnwindSafe(|| drive_history(seed, cfg, &mut target)))
        {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("");
            assert!(
                !msg.contains("not implemented"),
                "{label}: panicked with unimplemented instead of catching {fault:?}: {msg}"
            );
            return;
        }
    }
    panic!("{label}: none of seeds 0..200 caught {fault:?}");
}

#[test]
fn set_history_reach_off_discards_history_passes_drive_history() {
    // Direct S1 checks on HistoryOracle.
    let mut oracle = HistoryOracle::new();
    let t = SpaceId(1);
    oracle.create_tenant(t).unwrap();
    let l2 = oracle.put(t, b"k", b"v1").unwrap();
    assert_eq!(l2, Lsn(2));
    // Calling Some(Lsn(2)) when history started None and was never turned off succeeds.
    oracle.set_history_reach(t, Some(Lsn(2))).unwrap();
    let l3 = oracle.put(t, b"k", b"v2").unwrap();
    assert_eq!(l3, Lsn(3));
    // Failed future reach does not raise the retention floor.
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(99))),
        Err(HistoryError::MomentNotKept)
    );
    oracle.set_history_reach(t, Some(Lsn(2))).unwrap();
    // Turning history off raises the floor to current_lsn (3).
    oracle.set_history_reach(t, None).unwrap();
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(2))),
        Err(HistoryError::BackwardsReach)
    );
    assert_eq!(oracle.set_history_reach(t, Some(Lsn(3))), Ok(()));
    // Turning history off again raises the floor to the newer current_lsn (4).
    let l4 = oracle.put(t, b"k", b"v3").unwrap();
    assert_eq!(l4, Lsn(4));
    oracle.set_history_reach(t, None).unwrap();
    // Calling None again when already None raises the floor further to l5 (5).
    let l5 = oracle.put(t, b"k", b"v4").unwrap();
    assert_eq!(l5, Lsn(5));
    oracle.set_history_reach(t, None).unwrap();
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(4))),
        Err(HistoryError::BackwardsReach)
    );
    assert_eq!(oracle.set_history_reach(t, Some(Lsn(5))), Ok(()));
    assert_eq!(oracle.kept_moments(t).unwrap(), vec![Lsn(5)]);

    // While history is off, put, delete, and non-empty reveal_layer each raise the floor.
    oracle.set_history_reach(t, None).unwrap();
    let l_put = oracle.put(t, b"k", b"v5").unwrap();
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(5))),
        Err(HistoryError::BackwardsReach)
    );
    assert_eq!(oracle.set_history_reach(t, Some(l_put)), Ok(()));

    oracle.set_history_reach(t, None).unwrap();
    let l_del = oracle.delete(t, b"k").unwrap();
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(l_del.0 - 1))),
        Err(HistoryError::BackwardsReach)
    );
    assert_eq!(oracle.set_history_reach(t, Some(l_del)), Ok(()));

    oracle.set_history_reach(t, None).unwrap();
    let lyr = LayerId(2);
    oracle.start_layer(lyr, t).unwrap();
    oracle.stage_put(lyr, b"k", b"v6").unwrap();
    let l_rev = oracle.reveal_layer(lyr).unwrap();
    assert_eq!(
        oracle.set_history_reach(t, Some(Lsn(l_rev.0 - 1))),
        Err(HistoryError::BackwardsReach)
    );
    assert_eq!(oracle.set_history_reach(t, Some(l_rev)), Ok(()));
    assert_eq!(oracle.get_at(t, l_rev, b"k").unwrap(), Some(b"v6".to_vec()));

    // 200 seeds each of PHASE_1 and WITH_LAYERS against a floor-enforcing target.
    for seed in 0..200_u64 {
        let mut target = FloorEnforcingTarget::new();
        drive_history(seed, HistoryDriveConfig::PHASE_1, &mut target);
    }
    for seed in 0..200_u64 {
        let mut target = FloorEnforcingTarget::new();
        drive_history(seed, HistoryDriveConfig::WITH_LAYERS, &mut target);
    }
}

/// Discards any version written before the latest `Some(reach)` whenever `oldest_kept` was `None`,
/// confirming `drive_history` re-enables at `Some(now)` even when `t` had no write while off.
#[derive(Clone, Debug, Default)]
struct StartOffStrictTarget {
    inner: FloorEnforcingTarget,
}

impl HistoryTarget for StartOffStrictTarget {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        self.inner.create_tenant(tenant)
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        if let Some(reach) = oldest_kept
            && self.inner.roots.contains(&tenant)
            && !self.inner.reach_on.contains(&tenant)
        {
            let now = self.inner.inner.lsn();
            if reach < now {
                return Err(HistoryError::BackwardsReach);
            }
        }
        self.inner.set_history_reach(tenant, oldest_kept)
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.put(space, key, value)
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.delete(space, key)
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        self.inner.branch(branch, parent, start)
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        self.inner.drop_branch(branch)
    }

    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        self.inner.start_layer(layer, target)
    }

    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.stage_put(layer, key, value)
    }

    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.inner.stage_delete(layer, key)
    }

    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        self.inner.settle_clash(layer, key, keep_layer)
    }

    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        self.inner.reveal_layer(layer)
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        self.inner.cancel_layer(layer)
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        self.inner.fold_keys(layer, keys)
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        self.inner.get_at(space, at, key)
    }

    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        self.inner.scan_at(space, at, from, to, backwards)
    }
}

#[test]
fn start_off_strict_target_passes_drive_history() {
    for seed in 0..200_u64 {
        let mut target = StartOffStrictTarget::default();
        drive_history(seed, HistoryDriveConfig::PHASE_1, &mut target);
    }
    for seed in 0..200_u64 {
        let mut target = StartOffStrictTarget::default();
        drive_history(seed, HistoryDriveConfig::WITH_LAYERS, &mut target);
    }
}

#[test]
fn drive_history_catches_round1_m2_wrappers() {
    let phase1_faults = [
        ("get_at serves unkept", ReviewFault::GetAtServesUnkeptMoment),
        (
            "scan_at serves unkept",
            ReviewFault::ScanAtServesUnkeptMoment,
        ),
        (
            "bounded scan broken before now",
            ReviewFault::BoundedScanBrokenBeforeNow,
        ),
        (
            "scan from non-empty open to broken",
            ReviewFault::ScanFromNonEmptyOpenToBroken,
        ),
        (
            "set_history_reach allows future",
            ReviewFault::SetReachAllowsFuture,
        ),
        (
            "drop_branch root wrong error",
            ReviewFault::DropBranchRootWrongErr,
        ),
        (
            "branch allows unkept start",
            ReviewFault::BranchAllowsUnkeptStart,
        ),
        (
            "empty key read corrupted",
            ReviewFault::EmptyKeyReadCorrupted,
        ),
        ("swap distinct values", ReviewFault::SwapDistinctValues),
    ];
    for (label, fault) in phase1_faults {
        drive_until_caught(label, HistoryDriveConfig::PHASE_1, fault);
    }

    let layer_faults = [
        (
            "cancel revealed succeeds",
            ReviewFault::CancelRevealedSucceeds,
        ),
        ("fold waiting succeeds", ReviewFault::FoldWaitingSucceeds),
        (
            "fold skips older key not in self",
            ReviewFault::FoldSkipsOlderKeyNotInSelf,
        ),
        (
            "fold empty returns wrong error",
            ReviewFault::FoldEmptyReturnsWrongLsn,
        ),
    ];
    for (label, fault) in layer_faults {
        drive_until_caught(label, HistoryDriveConfig::WITH_LAYERS, fault);
    }
}

#[test]
fn disabled_optional_flags_and_settle_false_noop() {
    let cfg = HistoryDriveConfig {
        steps: 80,
        tenants: 2,
        key_pool: 12,
        branches: false,
        history_window: false,
        layers: false,
    };
    for seed in 0..20_u64 {
        let mut target = FloorEnforcingTarget::new();
        drive_history(seed, cfg, &mut target);
    }

    // M3 item 1: settle_clash(keep_layer = false) on a non-clashing staged key is a no-op.
    let mut oracle = HistoryOracle::new();
    let t = SpaceId(1);
    let layer = LayerId(2);
    oracle.create_tenant(t).unwrap();
    oracle.start_layer(layer, t).unwrap();
    oracle.stage_put(layer, b"k", b"staged").unwrap();
    let before = oracle.lsn();
    assert_eq!(
        oracle.settle_clash(layer, b"k", false),
        Ok(Lsn(before.0 + 1))
    );
    let rev = oracle.reveal_layer(layer).unwrap();
    assert_eq!(
        oracle.get_at(t, rev, b"k").unwrap(),
        Some(b"staged".to_vec())
    );
}
