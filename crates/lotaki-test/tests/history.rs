//! Tests for `lotaki_test::history`: `HistoryError`, `HistoryDriveConfig`, `HistoryOracle`,
//! `HistoryTarget`, and `drive_history` verified against an independent `FlatCopyTarget`,
//! hand-written S5 histories, edge cases, and deliberately broken wrappers.

use lotaki_store::Lsn;
use lotaki_test::history::{
    HistoryDriveConfig, HistoryError, HistoryOracle, HistoryTarget, KeyValues, LayerId, SpaceId,
    drive_history,
};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ops::Bound::{Excluded, Included, Unbounded};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

const MAX_DEPTH: usize = 16;
const MAX_ACTIVE_LAYERS: usize = 4;

type VisibleMap = Arc<BTreeMap<Vec<u8>, Vec<u8>>>;
type VersionHistory = BTreeMap<(SpaceId, Vec<u8>), Vec<(Lsn, Option<Vec<u8>>)>>;

#[derive(Clone, Debug)]
struct FlatSpace {
    parent: Option<(SpaceId, Lsn)>,
    depth: usize,
    oldest_kept: Option<Lsn>,
    floor: Lsn,
    current: VisibleMap,
    snaps: BTreeMap<Lsn, VisibleMap>,
    last_change: BTreeMap<Vec<u8>, Lsn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlatLayerState {
    Waiting,
    Revealed { reveal_lsn: Lsn },
    Cancelled,
    Folded,
}

#[derive(Clone, Debug)]
struct FlatLayer {
    target: SpaceId,
    start_lsn: Lsn,
    state: FlatLayerState,
    staged: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    open_clashes: BTreeSet<Vec<u8>>,
    settled_at: BTreeMap<Vec<u8>, Lsn>,
}

/// Independent reference target that eagerly copies the visible map of every live space at every
/// LSN without sharing any version-walking or layer-resolution logic with `HistoryOracle`.
#[derive(Clone, Debug)]
struct FlatCopyTarget {
    lsn: Lsn,
    used_ids: BTreeSet<u64>,
    spaces: BTreeMap<SpaceId, FlatSpace>,
    layers: BTreeMap<LayerId, FlatLayer>,
}

impl FlatCopyTarget {
    fn new() -> Self {
        Self {
            lsn: Lsn(0),
            used_ids: BTreeSet::new(),
            spaces: BTreeMap::new(),
            layers: BTreeMap::new(),
        }
    }

    const fn is_reserved(id: u64) -> bool {
        id == 0 || id == u64::MAX
    }

    fn bump_lsn(&mut self) -> Lsn {
        let next = self.lsn.next().expect("test LSN stays below Lsn::LIMIT");
        self.lsn = next;
        for space in self.spaces.values_mut() {
            space.snaps.insert(next, Arc::clone(&space.current));
        }
        next
    }

    fn kept_moments(&self, space: SpaceId) -> Result<Vec<Lsn>, HistoryError> {
        let info = self.spaces.get(&space).ok_or(HistoryError::UnknownSpace)?;
        let mut moments = BTreeSet::new();
        moments.insert(self.lsn);
        for other in self.spaces.values() {
            if let Some((parent, start)) = other.parent
                && parent == space
            {
                moments.insert(start);
            }
        }
        if info.parent.is_none()
            && let Some(reach) = info.oldest_kept
        {
            for raw in reach.0..=self.lsn.0 {
                moments.insert(Lsn(raw));
            }
        }
        Ok(moments.into_iter().collect())
    }

    fn check_readable(&self, space: SpaceId, at: Lsn) -> Result<Option<VisibleMap>, HistoryError> {
        let info = self.spaces.get(&space).ok_or(HistoryError::UnknownSpace)?;
        let kept = self.kept_moments(space)?;
        if kept.binary_search(&at).is_err() {
            return Err(HistoryError::MomentNotKept);
        }
        Ok(info.snaps.get(&at).map(Arc::clone))
    }

    fn record_target_change(&mut self, target: SpaceId, change_lsn: Lsn, keys: &[Vec<u8>]) {
        if let Some(space) = self.spaces.get_mut(&target) {
            for key in keys {
                space.last_change.insert(key.clone(), change_lsn);
            }
        }
        for layer in self.layers.values_mut() {
            if layer.target != target || layer.state != FlatLayerState::Waiting {
                continue;
            }
            if change_lsn <= layer.start_lsn {
                continue;
            }
            for key in keys {
                if layer.staged.contains_key(key) {
                    let covered = layer.settled_at.get(key).is_some_and(|s| *s >= change_lsn);
                    if !covered {
                        layer.open_clashes.insert(key.clone());
                    }
                }
            }
        }
    }

    fn maybe_mark_clash_on_stage(&mut self, layer_id: LayerId, key: &[u8]) {
        let (target, start_lsn, settled) = {
            let layer = self.layers.get(&layer_id).expect("layer exists");
            (
                layer.target,
                layer.start_lsn,
                layer.settled_at.get(key).copied(),
            )
        };
        let last_change = self
            .spaces
            .get(&target)
            .and_then(|s| s.last_change.get(key).copied());
        if let Some(change_lsn) = last_change
            && change_lsn > start_lsn
        {
            let covered = settled.is_some_and(|s| s >= change_lsn);
            if !covered {
                self.layers
                    .get_mut(&layer_id)
                    .expect("layer exists")
                    .open_clashes
                    .insert(key.to_vec());
            }
        }
    }

    fn active_layer_count(&self, target: SpaceId) -> usize {
        self.layers
            .values()
            .filter(|layer| {
                layer.target == target
                    && matches!(
                        layer.state,
                        FlatLayerState::Waiting | FlatLayerState::Revealed { .. }
                    )
            })
            .count()
    }

    fn has_children(&self, branch: SpaceId) -> bool {
        let child_branch = self
            .spaces
            .values()
            .any(|space| space.parent.is_some_and(|(parent, _)| parent == branch));
        let active_layer = self.active_layer_count(branch) > 0;
        child_branch || active_layer
    }

    fn apply_stage(
        &mut self,
        layer: LayerId,
        key: &[u8],
        value: Option<Vec<u8>>,
    ) -> Result<Lsn, HistoryError> {
        let entry = self
            .layers
            .get_mut(&layer)
            .ok_or(HistoryError::UnknownLayer)?;
        if entry.state != FlatLayerState::Waiting {
            return Err(HistoryError::LayerNotWaiting);
        }
        entry.staged.insert(key.to_vec(), value);
        self.maybe_mark_clash_on_stage(layer, key);
        Ok(self.bump_lsn())
    }

    fn bump_root_floor_if_off(&mut self, space: SpaceId, lsn: Lsn) {
        if let Some(entry) = self.spaces.get_mut(&space)
            && entry.parent.is_none()
            && entry.oldest_kept.is_none()
        {
            entry.floor = lsn;
        }
    }
}

impl HistoryTarget for FlatCopyTarget {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        if Self::is_reserved(tenant.0) {
            return Err(HistoryError::ReservedId);
        }
        if self.used_ids.contains(&tenant.0) {
            return Err(HistoryError::DuplicateId);
        }
        let next = self.bump_lsn();
        let empty = Arc::new(BTreeMap::new());
        let mut snaps = BTreeMap::new();
        snaps.insert(next, Arc::clone(&empty));
        self.used_ids.insert(tenant.0);
        self.spaces.insert(
            tenant,
            FlatSpace {
                parent: None,
                depth: 0,
                oldest_kept: None,
                floor: Lsn(0),
                current: empty,
                snaps,
                last_change: BTreeMap::new(),
            },
        );
        Ok(next)
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        let space = self
            .spaces
            .get_mut(&tenant)
            .ok_or(HistoryError::UnknownSpace)?;
        if space.parent.is_some() {
            return Err(HistoryError::UnknownSpace);
        }
        if let Some(reach) = oldest_kept {
            if reach > self.lsn {
                return Err(HistoryError::MomentNotKept);
            }
            if reach < space.floor {
                return Err(HistoryError::BackwardsReach);
            }
            space.oldest_kept = Some(reach);
            space.floor = reach;
        } else {
            space.oldest_kept = None;
            space.floor = self.lsn;
        }
        Ok(())
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        if !self.spaces.contains_key(&space) {
            return Err(HistoryError::UnknownSpace);
        }
        let next = self.bump_lsn();
        let entry = self.spaces.get_mut(&space).expect("space exists");
        let mut copied = (*entry.current).clone();
        copied.insert(key.to_vec(), value.to_vec());
        let wrapped = Arc::new(copied);
        entry.current = Arc::clone(&wrapped);
        entry.snaps.insert(next, wrapped);
        self.bump_root_floor_if_off(space, next);
        self.record_target_change(space, next, &[key.to_vec()]);
        Ok(next)
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        if !self.spaces.contains_key(&space) {
            return Err(HistoryError::UnknownSpace);
        }
        let next = self.bump_lsn();
        let entry = self.spaces.get_mut(&space).expect("space exists");
        let mut copied = (*entry.current).clone();
        copied.remove(key);
        let wrapped = Arc::new(copied);
        entry.current = Arc::clone(&wrapped);
        entry.snaps.insert(next, wrapped);
        self.bump_root_floor_if_off(space, next);
        self.record_target_change(space, next, &[key.to_vec()]);
        Ok(next)
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        if Self::is_reserved(branch.0) {
            return Err(HistoryError::ReservedId);
        }
        if self.used_ids.contains(&branch.0) {
            return Err(HistoryError::DuplicateId);
        }
        let parent_depth = self
            .spaces
            .get(&parent)
            .ok_or(HistoryError::UnknownSpace)?
            .depth;
        if parent_depth >= MAX_DEPTH {
            return Err(HistoryError::BranchTooDeep);
        }
        let base = self
            .check_readable(parent, start)?
            .unwrap_or_else(|| Arc::new(BTreeMap::new()));
        let next = self.bump_lsn();
        let mut snaps = BTreeMap::new();
        snaps.insert(next, Arc::clone(&base));
        self.used_ids.insert(branch.0);
        self.spaces.insert(
            branch,
            FlatSpace {
                parent: Some((parent, start)),
                depth: parent_depth + 1,
                oldest_kept: None,
                floor: Lsn(0),
                current: base,
                snaps,
                last_change: BTreeMap::new(),
            },
        );
        Ok(next)
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let info = self.spaces.get(&branch).ok_or(HistoryError::UnknownSpace)?;
        if info.parent.is_none() {
            return Err(HistoryError::UnknownSpace);
        }
        if self.has_children(branch) {
            return Err(HistoryError::HasChildren);
        }
        let next = self.bump_lsn();
        self.spaces.remove(&branch);
        Ok(next)
    }

    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        if Self::is_reserved(layer.0) {
            return Err(HistoryError::ReservedId);
        }
        if self.used_ids.contains(&layer.0) {
            return Err(HistoryError::DuplicateId);
        }
        if !self.spaces.contains_key(&target) {
            return Err(HistoryError::UnknownSpace);
        }
        if self.active_layer_count(target) >= MAX_ACTIVE_LAYERS {
            return Err(HistoryError::TooManyWaitingLayers);
        }
        let next = self.bump_lsn();
        self.used_ids.insert(layer.0);
        self.layers.insert(
            layer,
            FlatLayer {
                target,
                start_lsn: next,
                state: FlatLayerState::Waiting,
                staged: BTreeMap::new(),
                open_clashes: BTreeSet::new(),
                settled_at: BTreeMap::new(),
            },
        );
        Ok(next)
    }

    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        self.apply_stage(layer, key, Some(value.to_vec()))
    }

    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.apply_stage(layer, key, None)
    }

    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        let state = self
            .layers
            .get(&layer)
            .ok_or(HistoryError::UnknownLayer)?
            .state;
        if state != FlatLayerState::Waiting {
            return Err(HistoryError::LayerNotWaiting);
        }
        let next = self.bump_lsn();
        let entry = self.layers.get_mut(&layer).expect("layer exists");
        if entry.open_clashes.remove(key) {
            if keep_layer {
                entry.settled_at.insert(key.to_vec(), next);
            } else {
                entry.staged.remove(key);
                entry.settled_at.remove(key);
            }
        }
        Ok(next)
    }

    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let (state, target, has_clash, empty, staged_clone) = {
            let entry = self.layers.get(&layer).ok_or(HistoryError::UnknownLayer)?;
            (
                entry.state,
                entry.target,
                !entry.open_clashes.is_empty(),
                entry.staged.is_empty(),
                entry.staged.clone(),
            )
        };
        if state != FlatLayerState::Waiting {
            return Err(HistoryError::LayerNotWaiting);
        }
        if has_clash {
            return Err(HistoryError::OpenClash);
        }
        let next = self.bump_lsn();
        if empty {
            self.layers.get_mut(&layer).expect("layer exists").state = FlatLayerState::Folded;
            return Ok(next);
        }
        let space = self.spaces.get_mut(&target).expect("target space exists");
        let mut copied = (*space.current).clone();
        let mut changed_keys = Vec::with_capacity(staged_clone.len());
        for (key, value) in staged_clone {
            changed_keys.push(key.clone());
            match value {
                Some(bytes) => {
                    copied.insert(key, bytes);
                }
                None => {
                    copied.remove(&key);
                }
            }
        }
        let wrapped = Arc::new(copied);
        space.current = Arc::clone(&wrapped);
        space.snaps.insert(next, wrapped);
        self.layers.get_mut(&layer).expect("layer exists").state =
            FlatLayerState::Revealed { reveal_lsn: next };
        self.bump_root_floor_if_off(target, next);
        self.record_target_change(target, next, &changed_keys);
        Ok(next)
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let state = self
            .layers
            .get(&layer)
            .ok_or(HistoryError::UnknownLayer)?
            .state;
        if state != FlatLayerState::Waiting {
            return Err(HistoryError::LayerNotWaiting);
        }
        let next = self.bump_lsn();
        let entry = self.layers.get_mut(&layer).expect("layer exists");
        entry.state = FlatLayerState::Cancelled;
        entry.open_clashes.clear();
        Ok(next)
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        let (target, reveal_lsn) = {
            let entry = self.layers.get(&layer).ok_or(HistoryError::UnknownLayer)?;
            match entry.state {
                FlatLayerState::Revealed { reveal_lsn } => (entry.target, reveal_lsn),
                FlatLayerState::Waiting | FlatLayerState::Cancelled | FlatLayerState::Folded => {
                    return Err(HistoryError::LayerNotRevealed);
                }
            }
        };
        let next = self.bump_lsn();
        for key in keys {
            let mut older: Vec<(Lsn, LayerId)> = self
                .layers
                .iter()
                .filter_map(|(&id, other)| match other.state {
                    FlatLayerState::Revealed {
                        reveal_lsn: other_lsn,
                    } if other.target == target
                        && other_lsn < reveal_lsn
                        && other.staged.contains_key(key) =>
                    {
                        Some((other_lsn, id))
                    }
                    _ => None,
                })
                .collect();
            older.sort_by_key(|(lsn, _)| *lsn);
            for (_, old_id) in older {
                let old_layer = self.layers.get_mut(&old_id).expect("older layer exists");
                old_layer.staged.remove(key);
                if old_layer.staged.is_empty() {
                    old_layer.state = FlatLayerState::Folded;
                }
            }
            let current = self.layers.get_mut(&layer).expect("layer exists");
            current.staged.remove(key);
        }
        let current = self.layers.get_mut(&layer).expect("layer exists");
        if current.staged.is_empty() {
            current.state = FlatLayerState::Folded;
        }
        Ok(next)
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        let snap = self.check_readable(space, at)?;
        Ok(snap.and_then(|map| map.get(key).cloned()))
    }

    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        let snap = self.check_readable(space, at)?;
        if let Some(end) = to
            && from >= end
        {
            return Ok(Vec::new());
        }
        let Some(map) = snap else {
            return Ok(Vec::new());
        };
        let end_bound = match to {
            Some(end) => Excluded(end),
            None => Unbounded,
        };
        let mut out: KeyValues = map
            .range::<[u8], _>((Included(from), end_bound))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if backwards {
            out.reverse();
        }
        Ok(out)
    }
}

/// Calls each method on both `HistoryOracle` and `FlatCopyTarget`, asserting identical results.
struct Pair<'a> {
    oracle: &'a mut HistoryOracle,
    flat: &'a mut FlatCopyTarget,
}

impl Pair<'_> {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        let a = self.oracle.create_tenant(tenant);
        let b = self.flat.create_tenant(tenant);
        assert_eq!(a, b, "create_tenant({tenant:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after create_tenant");
        a
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        let a = self.oracle.set_history_reach(tenant, oldest_kept);
        let b = self.flat.set_history_reach(tenant, oldest_kept);
        assert_eq!(a, b, "set_history_reach({tenant:?}, {oldest_kept:?})");
        assert_eq!(
            self.oracle.lsn(),
            self.flat.lsn,
            "lsn after set_history_reach"
        );
        a
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        let a = self.oracle.put(space, key, value);
        let b = self.flat.put(space, key, value);
        assert_eq!(a, b, "put({space:?}, {key:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after put");
        a
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let a = self.oracle.delete(space, key);
        let b = self.flat.delete(space, key);
        assert_eq!(a, b, "delete({space:?}, {key:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after delete");
        a
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        let a = self.oracle.branch(branch, parent, start);
        let b = self.flat.branch(branch, parent, start);
        assert_eq!(a, b, "branch({branch:?}, {parent:?}, {start:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after branch");
        a
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let a = self.oracle.drop_branch(branch);
        let b = self.flat.drop_branch(branch);
        assert_eq!(a, b, "drop_branch({branch:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after drop_branch");
        a
    }

    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        let a = self.oracle.start_layer(layer, target);
        let b = self.flat.start_layer(layer, target);
        assert_eq!(a, b, "start_layer({layer:?}, {target:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after start_layer");
        a
    }

    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        let a = self.oracle.stage_put(layer, key, value);
        let b = self.flat.stage_put(layer, key, value);
        assert_eq!(a, b, "stage_put({layer:?}, {key:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after stage_put");
        a
    }

    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let a = self.oracle.stage_delete(layer, key);
        let b = self.flat.stage_delete(layer, key);
        assert_eq!(a, b, "stage_delete({layer:?}, {key:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after stage_delete");
        a
    }

    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        let a = self.oracle.settle_clash(layer, key, keep_layer);
        let b = self.flat.settle_clash(layer, key, keep_layer);
        assert_eq!(a, b, "settle_clash({layer:?}, {key:?}, {keep_layer})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after settle_clash");
        a
    }

    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let a = self.oracle.reveal_layer(layer);
        let b = self.flat.reveal_layer(layer);
        assert_eq!(a, b, "reveal_layer({layer:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after reveal_layer");
        a
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let a = self.oracle.cancel_layer(layer);
        let b = self.flat.cancel_layer(layer);
        assert_eq!(a, b, "cancel_layer({layer:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after cancel_layer");
        a
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        let a = self.oracle.fold_keys(layer, keys);
        let b = self.flat.fold_keys(layer, keys);
        assert_eq!(a, b, "fold_keys({layer:?}, {keys:?})");
        assert_eq!(self.oracle.lsn(), self.flat.lsn, "lsn after fold_keys");
        a
    }

    fn kept_moments(&self, space: SpaceId) -> Result<Vec<Lsn>, HistoryError> {
        let a = self.oracle.kept_moments(space);
        let b = self.flat.kept_moments(space);
        assert_eq!(a, b, "kept_moments({space:?})");
        a
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        let a = self.oracle.get_at(space, at, key);
        let b = self.flat.get_at(space, at, key);
        assert_eq!(a, b, "get_at({space:?}, {at:?}, {key:?})");
        a
    }

    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        let a = self.oracle.scan_at(space, at, from, to, backwards);
        let b = self.flat.scan_at(space, at, from, to, backwards);
        assert_eq!(
            a, b,
            "scan_at({space:?}, {at:?}, {from:?}, {to:?}, {backwards})"
        );
        a
    }
}

fn with_pair(f: impl FnOnce(&mut Pair<'_>)) {
    let mut oracle = HistoryOracle::new();
    let mut flat = FlatCopyTarget::new();
    let mut pair = Pair {
        oracle: &mut oracle,
        flat: &mut flat,
    };
    f(&mut pair);
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    OwnRowsAlwaysBeatLayers,
    LayersAlwaysBeatOwnRows,
    BranchLeaksParentWrites,
    MissingDeleteTombstoneOverParent,
    MissingLayerDeleteTombstoneOverParent,
    FoldOlderOverwritesNewerLayer,
    FoldOlderOverwritesNewerEdit,
    RevealWithOpenClash,
    DropBranchWithLiveChild,
    ScanIgnoresBackwards,
    ScanInclusiveTo,
    TargetReturnsError,
}

struct FaultyTarget {
    inner: FlatCopyTarget,
    fault: Fault,
    own_history: VersionHistory,
    revealed_history: VersionHistory,
    parent_base: BTreeMap<SpaceId, BTreeMap<Vec<u8>, Vec<u8>>>,
    last_direct_edit: BTreeMap<(SpaceId, Vec<u8>), Lsn>,
    last_layer_reveal: BTreeMap<(SpaceId, Vec<u8>), Lsn>,
    fired_target_error: bool,
}

impl FaultyTarget {
    fn new(fault: Fault) -> Self {
        Self {
            inner: FlatCopyTarget::new(),
            fault,
            own_history: BTreeMap::new(),
            revealed_history: BTreeMap::new(),
            parent_base: BTreeMap::new(),
            last_direct_edit: BTreeMap::new(),
            last_layer_reveal: BTreeMap::new(),
            fired_target_error: false,
        }
    }

    fn apply_history_override(
        source: &VersionHistory,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
        base: KeyValues,
    ) -> KeyValues {
        let mut map: BTreeMap<Vec<u8>, Vec<u8>> = base.into_iter().collect();
        for ((s, key), versions) in source {
            if *s != space {
                continue;
            }
            if key.as_slice() < from {
                continue;
            }
            if let Some(end) = to
                && key.as_slice() >= end
            {
                continue;
            }
            if let Some((_, val)) = versions.iter().rev().find(|(lsn, _)| *lsn <= at) {
                match val {
                    Some(bytes) => {
                        map.insert(key.clone(), bytes.clone());
                    }
                    None => {
                        map.remove(key);
                    }
                }
            }
        }
        let mut out: KeyValues = map.into_iter().collect();
        if backwards {
            out.reverse();
        }
        out
    }

    fn force_space_key(&mut self, space: SpaceId, key: &[u8], value: Option<Vec<u8>>, at: Lsn) {
        let entry = self.inner.spaces.get_mut(&space).expect("space exists");
        let mut copied = (*entry.current).clone();
        match value {
            Some(bytes) => {
                copied.insert(key.to_vec(), bytes);
            }
            None => {
                copied.remove(key);
            }
        }
        let wrapped = Arc::new(copied);
        entry.current = Arc::clone(&wrapped);
        entry.snaps.insert(at, wrapped);
    }

    fn leak_to_children(&mut self, parent: SpaceId, key: &[u8], value: Option<&[u8]>, at: Lsn) {
        let children: Vec<SpaceId> = self
            .inner
            .spaces
            .iter()
            .filter_map(|(&id, info)| info.parent.is_some_and(|(p, _)| p == parent).then_some(id))
            .collect();
        for child in children {
            self.force_space_key(child, key, value.map(<[u8]>::to_vec), at);
        }
    }

    fn restore_parent_key_if_present(&mut self, space: SpaceId, key: &[u8], at: Lsn) {
        if let Some(val) = self
            .parent_base
            .get(&space)
            .and_then(|m| m.get(key))
            .cloned()
        {
            self.force_space_key(space, key, Some(val), at);
        }
    }
}

impl HistoryTarget for FaultyTarget {
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        self.inner.create_tenant(tenant)
    }

    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        self.inner.set_history_reach(tenant, oldest_kept)
    }

    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        if matches!(self.fault, Fault::TargetReturnsError) && !self.fired_target_error {
            self.fired_target_error = true;
            return Err(HistoryError::Target("injected fault".to_owned()));
        }
        let lsn = self.inner.put(space, key, value)?;
        self.own_history
            .entry((space, key.to_vec()))
            .or_default()
            .push((lsn, Some(value.to_vec())));
        self.last_direct_edit.insert((space, key.to_vec()), lsn);
        if matches!(self.fault, Fault::BranchLeaksParentWrites) {
            self.leak_to_children(space, key, Some(value), lsn);
        }
        Ok(lsn)
    }

    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.delete(space, key)?;
        self.own_history
            .entry((space, key.to_vec()))
            .or_default()
            .push((lsn, None));
        self.last_direct_edit.insert((space, key.to_vec()), lsn);
        if matches!(self.fault, Fault::BranchLeaksParentWrites) {
            self.leak_to_children(space, key, None, lsn);
        }
        if matches!(self.fault, Fault::MissingDeleteTombstoneOverParent) {
            self.restore_parent_key_if_present(space, key, lsn);
        }
        Ok(lsn)
    }

    fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        let lsn = self.inner.branch(branch, parent, start)?;
        let base = self
            .inner
            .spaces
            .get(&branch)
            .expect("branch exists")
            .current
            .as_ref()
            .clone();
        self.parent_base.insert(branch, base);
        Ok(lsn)
    }

    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let res = self.inner.drop_branch(branch);
        if matches!(self.fault, Fault::DropBranchWithLiveChild)
            && res == Err(HistoryError::HasChildren)
        {
            return Ok(self.inner.bump_lsn());
        }
        res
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
        let snapshot = self
            .inner
            .layers
            .get(&layer)
            .map(|entry| (entry.target, entry.staged.clone()));
        let res = self.inner.reveal_layer(layer);
        if matches!(self.fault, Fault::RevealWithOpenClash) && res == Err(HistoryError::OpenClash) {
            return Ok(self.inner.bump_lsn());
        }
        let lsn = res?;
        if let Some((target, staged)) = snapshot {
            for (key, value) in staged {
                self.revealed_history
                    .entry((target, key.clone()))
                    .or_default()
                    .push((lsn, value.clone()));
                self.last_layer_reveal.insert((target, key.clone()), lsn);
                if matches!(
                    self.fault,
                    Fault::MissingDeleteTombstoneOverParent
                        | Fault::MissingLayerDeleteTombstoneOverParent
                ) && value.is_none()
                {
                    self.restore_parent_key_if_present(target, &key, lsn);
                }
            }
        }
        Ok(lsn)
    }

    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        self.inner.cancel_layer(layer)
    }

    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        let pending = self
            .inner
            .layers
            .get(&layer)
            .and_then(|entry| match entry.state {
                FlatLayerState::Revealed { reveal_lsn } => {
                    let mut items: Vec<(Lsn, Vec<u8>, Option<Vec<u8>>)> = Vec::new();
                    for key in keys {
                        for other in self.inner.layers.values() {
                            if let FlatLayerState::Revealed {
                                reveal_lsn: other_lsn,
                            } = other.state
                                && other.target == entry.target
                                && other_lsn < reveal_lsn
                                && let Some(val) = other.staged.get(key)
                            {
                                items.push((other_lsn, key.clone(), val.clone()));
                            }
                        }
                        if let Some(val) = entry.staged.get(key) {
                            items.push((reveal_lsn, key.clone(), val.clone()));
                        }
                    }
                    Some((entry.target, items))
                }
                _ => None,
            });
        let lsn = self.inner.fold_keys(layer, keys)?;
        if let Some((target, items)) = pending {
            for (item_lsn, key, val) in items {
                let overwrite_for_layer =
                    matches!(self.fault, Fault::FoldOlderOverwritesNewerLayer)
                        && self
                            .last_layer_reveal
                            .get(&(target, key.clone()))
                            .is_some_and(|newest| *newest > item_lsn);
                let overwrite_for_edit = matches!(self.fault, Fault::FoldOlderOverwritesNewerEdit)
                    && self
                        .last_direct_edit
                        .get(&(target, key.clone()))
                        .is_some_and(|newest| *newest > item_lsn);
                if overwrite_for_layer || overwrite_for_edit {
                    self.force_space_key(target, &key, val, lsn);
                }
            }
        }
        Ok(lsn)
    }

    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError> {
        let base = self.inner.get_at(space, at, key)?;
        match self.fault {
            Fault::OwnRowsAlwaysBeatLayers => {
                if let Some(versions) = self.own_history.get(&(space, key.to_vec()))
                    && let Some((_, val)) = versions.iter().rev().find(|(lsn, _)| *lsn <= at)
                {
                    return Ok(val.clone());
                }
                Ok(base)
            }
            Fault::LayersAlwaysBeatOwnRows => {
                if let Some(versions) = self.revealed_history.get(&(space, key.to_vec()))
                    && let Some((_, val)) = versions.iter().rev().find(|(lsn, _)| *lsn <= at)
                {
                    return Ok(val.clone());
                }
                Ok(base)
            }
            _ => Ok(base),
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
        let effective_backwards = if matches!(self.fault, Fault::ScanIgnoresBackwards) {
            false
        } else {
            backwards
        };
        let mut base = self
            .inner
            .scan_at(space, at, from, to, effective_backwards)?;
        match self.fault {
            Fault::OwnRowsAlwaysBeatLayers => Ok(Self::apply_history_override(
                &self.own_history,
                space,
                at,
                from,
                to,
                effective_backwards,
                base,
            )),
            Fault::LayersAlwaysBeatOwnRows => Ok(Self::apply_history_override(
                &self.revealed_history,
                space,
                at,
                from,
                to,
                effective_backwards,
                base,
            )),
            Fault::ScanInclusiveTo => {
                if let Some(end) = to
                    && from <= end
                    && let Some(val) = self.inner.get_at(space, at, end)?
                {
                    let mut map: BTreeMap<Vec<u8>, Vec<u8>> = base.into_iter().collect();
                    map.insert(end.to_vec(), val);
                    base = map.into_iter().collect();
                    if effective_backwards {
                        base.reverse();
                    }
                }
                Ok(base)
            }
            _ => Ok(base),
        }
    }
}

fn drive_until_caught(label: &str, cfg: HistoryDriveConfig, fault: Fault) {
    for seed in 0..200_u64 {
        let mut target = FaultyTarget::new(fault);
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
fn config_constants_and_error_traits() {
    assert_eq!(
        HistoryDriveConfig::PHASE_1,
        HistoryDriveConfig {
            steps: 120,
            tenants: 3,
            key_pool: 24,
            branches: true,
            history_window: true,
            layers: false,
        }
    );
    assert_eq!(
        HistoryDriveConfig::WITH_LAYERS,
        HistoryDriveConfig {
            steps: 160,
            tenants: 2,
            key_pool: 24,
            branches: true,
            history_window: true,
            layers: true,
        }
    );

    let variants = [
        HistoryError::ReservedId,
        HistoryError::DuplicateId,
        HistoryError::UnknownSpace,
        HistoryError::UnknownLayer,
        HistoryError::BranchTooDeep,
        HistoryError::HasChildren,
        HistoryError::TooManyWaitingLayers,
        HistoryError::LayerNotWaiting,
        HistoryError::LayerNotRevealed,
        HistoryError::OpenClash,
        HistoryError::MomentNotKept,
        HistoryError::BackwardsReach,
        HistoryError::Target("custom failure".to_owned()),
    ];
    let mut texts = BTreeSet::new();
    for err in &variants {
        let display = err.to_string();
        let debug = format!("{err:?}");
        assert!(!display.is_empty(), "empty Display for {debug}");
        assert_eq!(display, debug, "Debug must match Display");
        let as_error: &dyn Error = err;
        assert_eq!(as_error.to_string(), display);
        let cloned = err.clone();
        assert_eq!(cloned, *err);
        assert!(texts.insert(display), "duplicate Display text");
    }

    let oracle = HistoryOracle::default();
    assert_eq!(oracle.lsn(), Lsn(0));
    assert_eq!(HistoryOracle::new().lsn(), Lsn(0));
}

#[test]
fn hand_written_s5_histories() {
    // History 1 & 2: tenant writes k = "v1", layer stages k = "v2" and reveals at L5
    // (L1 creates the tenant, L2 writes v1, L3 starts the layer, L4 stages v2, L5 reveals v2).
    with_pair(|p| {
        let tenant = SpaceId(1);
        let layer = LayerId(2);
        assert_eq!(p.create_tenant(tenant).unwrap(), Lsn(1));
        p.set_history_reach(tenant, Some(Lsn(1))).unwrap();

        assert_eq!(p.put(tenant, b"k", b"v1").unwrap(), Lsn(2));
        assert_eq!(p.start_layer(layer, tenant).unwrap(), Lsn(3));
        let l_stage = p.stage_put(layer, b"k", b"v2").unwrap();
        assert_eq!(l_stage, Lsn(4));
        let l_reveal = p.reveal_layer(layer).unwrap();
        assert_eq!(l_reveal, Lsn(5));

        // Before reveal returns v1; at reveal returns v2.
        assert_eq!(
            p.get_at(tenant, l_stage, b"k").unwrap(),
            Some(b"v1".to_vec())
        );
        assert_eq!(
            p.get_at(tenant, l_reveal, b"k").unwrap(),
            Some(b"v2".to_vec())
        );
        assert_eq!(
            p.scan_at(tenant, l_stage, b"", None, false).unwrap(),
            vec![(b"k".to_vec(), b"v1".to_vec())]
        );
        assert_eq!(
            p.scan_at(tenant, l_reveal, b"", None, false).unwrap(),
            vec![(b"k".to_vec(), b"v2".to_vec())]
        );

        // History 2: tenant writes k = "v3" on top of the unfolded revealed layer, then folds.
        let l_edit = p.put(tenant, b"k", b"v3").unwrap();
        assert_eq!(l_edit, Lsn(6));
        assert_eq!(
            p.get_at(tenant, l_edit, b"k").unwrap(),
            Some(b"v3".to_vec())
        );
        assert_eq!(
            p.get_at(tenant, l_reveal, b"k").unwrap(),
            Some(b"v2".to_vec())
        );

        let l_fold = p.fold_keys(layer, &[b"k".to_vec()]).unwrap();
        assert_eq!(l_fold, Lsn(7));
        assert_eq!(
            p.get_at(tenant, l_fold, b"k").unwrap(),
            Some(b"v3".to_vec())
        );
        assert_eq!(
            p.get_at(tenant, l_edit, b"k").unwrap(),
            Some(b"v3".to_vec())
        );
        assert_eq!(
            p.get_at(tenant, l_reveal, b"k").unwrap(),
            Some(b"v2".to_vec())
        );
        assert_eq!(
            p.get_at(tenant, l_stage, b"k").unwrap(),
            Some(b"v1".to_vec())
        );
    });

    with_pair(|p| {
        let parent = SpaceId(1);
        let branch = SpaceId(2);
        let layer = LayerId(3);
        p.create_tenant(parent).unwrap();
        p.set_history_reach(parent, Some(Lsn(1))).unwrap();
        // History 3: parent writes k = "p1", keep = "keep", gone = "g1"; branch starts,
        // layer in branch stages delete(k) and reveals, hiding "p1" in the branch;
        // branch directly deletes "keep"; later parent write k = "p2" and parent delete(gone)
        // stay invisible in the branch.
        p.put(parent, b"keep", b"v_keep").unwrap();
        p.put(parent, b"gone", b"g1").unwrap();
        let l_parent_p1 = p.put(parent, b"k", b"p1").unwrap();
        let l_branch = p.branch(branch, parent, l_parent_p1).unwrap();
        p.start_layer(layer, branch).unwrap();
        p.stage_delete(layer, b"k").unwrap();
        let l_reveal = p.reveal_layer(layer).unwrap();
        assert_eq!(p.get_at(branch, l_reveal, b"k").unwrap(), None);
        let l_del_keep = p.delete(branch, b"keep").unwrap();
        assert_eq!(
            p.scan_at(branch, l_del_keep, b"", None, false).unwrap(),
            vec![(b"gone".to_vec(), b"g1".to_vec())]
        );
        assert_eq!(
            p.scan_at(branch, l_del_keep, b"", None, true).unwrap(),
            vec![(b"gone".to_vec(), b"g1".to_vec())]
        );

        let l_parent_p2 = p.put(parent, b"k", b"p2").unwrap();
        assert_eq!(p.get_at(branch, l_parent_p2, b"k").unwrap(), None);
        let l_parent_del_gone = p.delete(parent, b"gone").unwrap();
        assert_eq!(p.get_at(branch, l_parent_del_gone, b"k").unwrap(), None);
        assert_eq!(
            p.get_at(branch, l_parent_del_gone, b"gone").unwrap(),
            Some(b"g1".to_vec())
        );
        assert_eq!(
            p.get_at(parent, l_parent_p2, b"k").unwrap(),
            Some(b"p2".to_vec())
        );
        assert_eq!(
            p.get_at(parent, l_parent_p1, b"k").unwrap(),
            Some(b"p1".to_vec())
        );
        assert_eq!(p.get_at(parent, l_parent_del_gone, b"gone").unwrap(), None);
        assert_eq!(l_branch, Lsn(5));
    });
}

#[test]
fn ids_and_tenant_history_window_rules() {
    with_pair(|p| {
        assert_eq!(p.create_tenant(SpaceId(0)), Err(HistoryError::ReservedId));
        assert_eq!(
            p.create_tenant(SpaceId(u64::MAX)),
            Err(HistoryError::ReservedId)
        );
        assert_eq!(
            p.branch(SpaceId(0), SpaceId(99), Lsn(0)),
            Err(HistoryError::ReservedId)
        );
        assert_eq!(
            p.branch(SpaceId(u64::MAX), SpaceId(99), Lsn(0)),
            Err(HistoryError::ReservedId)
        );
        assert_eq!(
            p.start_layer(LayerId(0), SpaceId(99)),
            Err(HistoryError::ReservedId)
        );
        assert_eq!(
            p.start_layer(LayerId(u64::MAX), SpaceId(99)),
            Err(HistoryError::ReservedId)
        );

        let t1 = SpaceId(10);
        let l1 = p.create_tenant(t1).unwrap();
        assert_eq!(l1, Lsn(1));
        assert_eq!(p.create_tenant(t1), Err(HistoryError::DuplicateId));
        assert_eq!(
            p.branch(t1, SpaceId(99), Lsn(0)),
            Err(HistoryError::DuplicateId)
        );
        assert_eq!(
            p.start_layer(LayerId(10), SpaceId(99)),
            Err(HistoryError::DuplicateId)
        );

        assert_eq!(
            p.set_history_reach(SpaceId(99), None),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(
            p.set_history_reach(t1, Some(Lsn(2))),
            Err(HistoryError::MomentNotKept)
        );
        assert_eq!(p.oracle.lsn(), Lsn(1));

        // Reading at Lsn(0) before creation works once reach includes Lsn(0).
        p.set_history_reach(t1, Some(Lsn(0))).unwrap();
        assert_eq!(p.oracle.lsn(), Lsn(1));
        assert_eq!(p.kept_moments(t1).unwrap(), vec![Lsn(0), Lsn(1)]);
        assert_eq!(p.get_at(t1, Lsn(0), b"k").unwrap(), None);
        assert_eq!(p.scan_at(t1, Lsn(0), b"", None, false).unwrap(), vec![]);

        let l2 = p.put(t1, b"k", b"v").unwrap();
        assert_eq!(l2, Lsn(2));
        p.set_history_reach(t1, Some(Lsn(1))).unwrap();
        assert_eq!(
            p.set_history_reach(t1, Some(Lsn(0))),
            Err(HistoryError::BackwardsReach)
        );
        // Equal reach is allowed and does not advance LSN.
        p.set_history_reach(t1, Some(Lsn(1))).unwrap();
        assert_eq!(p.oracle.lsn(), Lsn(2));
        assert_eq!(p.get_at(t1, Lsn(0), b"k"), Err(HistoryError::MomentNotKept));

        // Some -> None turns history off and raises the retention floor to current_lsn.
        p.set_history_reach(t1, None).unwrap();
        assert_eq!(p.kept_moments(t1).unwrap(), vec![Lsn(2)]);
        assert_eq!(p.get_at(t1, Lsn(1), b"k"), Err(HistoryError::MomentNotKept));
        assert_eq!(
            p.set_history_reach(t1, Some(Lsn(1))),
            Err(HistoryError::BackwardsReach)
        );
        p.set_history_reach(t1, Some(Lsn(2))).unwrap();
        assert_eq!(p.kept_moments(t1).unwrap(), vec![Lsn(2)]);
        assert_eq!(p.get_at(t1, Lsn(2), b"k").unwrap(), Some(b"v".to_vec()));

        // Unknown space checks on put/delete/kept_moments/get_at/scan_at/drop_branch.
        assert_eq!(
            p.put(SpaceId(99), b"a", b"b"),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(p.delete(SpaceId(99), b"a"), Err(HistoryError::UnknownSpace));
        assert_eq!(p.kept_moments(SpaceId(99)), Err(HistoryError::UnknownSpace));
        assert_eq!(
            p.get_at(SpaceId(99), Lsn(2), b"a"),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(
            p.scan_at(SpaceId(99), Lsn(2), b"", None, false),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(p.drop_branch(t1), Err(HistoryError::UnknownSpace));
        assert_eq!(p.drop_branch(SpaceId(99)), Err(HistoryError::UnknownSpace));
    });
}

#[test]
fn branches_depth_kept_moments_and_drop_rules() {
    with_pair(|p| {
        let root = SpaceId(1);
        let l1 = p.create_tenant(root).unwrap();
        let l2 = p.put(root, b"k", b"v1").unwrap();

        // Unknown parent and unkept start errors do not reserve the ID.
        assert_eq!(
            p.branch(SpaceId(50), SpaceId(99), l2),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(
            p.branch(SpaceId(50), root, l1),
            Err(HistoryError::MomentNotKept)
        );

        // Reuse SpaceId(50) successfully to build a 16-deep chain.
        let mut parent = root;
        let mut start = l2;
        let mut chain = Vec::new();
        for depth in 1..=MAX_DEPTH {
            let id = SpaceId(u64::try_from(49 + depth).expect("fits"));
            let created = p.branch(id, parent, start).unwrap();
            chain.push(id);
            parent = id;
            start = created;
        }
        // Depth 17 fails with BranchTooDeep (taking precedence over MomentNotKept).
        assert_eq!(
            p.branch(SpaceId(200), parent, Lsn(999)),
            Err(HistoryError::BranchTooDeep)
        );
        // Failed branch did not consume SpaceId(200).
        p.create_tenant(SpaceId(200)).unwrap();

        // Setting reach on a branch fails with UnknownSpace.
        assert_eq!(
            p.set_history_reach(chain[0], None),
            Err(HistoryError::UnknownSpace)
        );
        assert_eq!(
            p.set_history_reach(chain[0], Some(start)),
            Err(HistoryError::UnknownSpace)
        );

        // Cannot drop a branch with a live child.
        assert_eq!(p.drop_branch(chain[0]), Err(HistoryError::HasChildren));
        // Leaf branch can read inherited value from root at l2.
        assert_eq!(
            p.get_at(chain[MAX_DEPTH - 1], p.oracle.lsn(), b"k")
                .unwrap(),
            Some(b"v1".to_vec())
        );

        // Drop leaf to root-child; each ID remains reserved in used_ids.
        while let Some(leaf) = chain.pop() {
            p.drop_branch(leaf).unwrap();
            assert_eq!(p.drop_branch(leaf), Err(HistoryError::UnknownSpace));
            assert_eq!(p.create_tenant(leaf), Err(HistoryError::DuplicateId));
        }

        // Two branches sharing the same start LSN keep it alive until both are dropped.
        let l_put = p.put(root, b"m", b"x").unwrap();
        let b1 = SpaceId(300);
        let b2 = SpaceId(301);
        p.branch(b1, root, l_put).unwrap();
        let l_b2 = p.branch(b2, root, l_put).unwrap();
        assert_eq!(p.kept_moments(root).unwrap(), vec![l_put, l_b2]);
        let l_drop1 = p.drop_branch(b1).unwrap();
        assert_eq!(p.kept_moments(root).unwrap(), vec![l_put, l_drop1]);
        let l_drop2 = p.drop_branch(b2).unwrap();
        assert_eq!(p.kept_moments(root).unwrap(), vec![l_drop2]);

        // Root history reach can advance past a child's start_lsn while the child still keeps it.
        p.set_history_reach(root, Some(l_drop2)).unwrap();
        let b3 = SpaceId(302);
        let l_b3 = p.branch(b3, root, l_drop2).unwrap();
        let l_put2 = p.put(root, b"n", b"y").unwrap();
        p.set_history_reach(root, Some(l_put2)).unwrap();
        assert_eq!(p.kept_moments(root).unwrap(), vec![l_drop2, l_put2]);
        assert_eq!(p.get_at(root, l_b3, b"n"), Err(HistoryError::MomentNotKept));
        assert_eq!(p.get_at(root, l_drop2, b"n").unwrap(), None);

        // Layer targeting a branch blocks drop_branch until cancelled or folded.
        let lyr = LayerId(400);
        p.start_layer(lyr, b3).unwrap();
        assert_eq!(p.drop_branch(b3), Err(HistoryError::HasChildren));
        p.stage_put(lyr, b"z", b"1").unwrap();
        p.reveal_layer(lyr).unwrap();
        assert_eq!(p.drop_branch(b3), Err(HistoryError::HasChildren));
        p.fold_keys(lyr, &[b"z".to_vec()]).unwrap();
        p.drop_branch(b3).unwrap();
        assert_eq!(
            p.start_layer(LayerId(400), root),
            Err(HistoryError::DuplicateId)
        );
    });
}

#[test]
fn layer_cap_cancel_empty_reveal_and_unknown_layer() {
    with_pair(|p| {
        let t1 = SpaceId(1);
        let t2 = SpaceId(2);
        p.create_tenant(t1).unwrap();
        p.create_tenant(t2).unwrap();

        assert_eq!(
            p.start_layer(LayerId(10), SpaceId(99)),
            Err(HistoryError::UnknownSpace)
        );
        // 4 active layers max per space; another space has its own cap.
        for i in 10..14_u64 {
            p.start_layer(LayerId(i), t1).unwrap();
        }
        assert_eq!(
            p.start_layer(LayerId(14), t1),
            Err(HistoryError::TooManyWaitingLayers)
        );
        // Failed start_layer did not reserve LayerId(14).
        p.start_layer(LayerId(14), t2).unwrap();

        // Cancel frees slot and is allowed even with an open clash.
        p.stage_put(LayerId(10), b"k", b"a").unwrap();
        p.put(t1, b"k", b"target").unwrap();
        assert_eq!(p.reveal_layer(LayerId(10)), Err(HistoryError::OpenClash));
        p.cancel_layer(LayerId(10)).unwrap();
        assert_eq!(
            p.cancel_layer(LayerId(10)),
            Err(HistoryError::LayerNotWaiting)
        );
        assert_eq!(
            p.stage_put(LayerId(10), b"k", b"x"),
            Err(HistoryError::LayerNotWaiting)
        );
        assert_eq!(
            p.stage_delete(LayerId(10), b"k"),
            Err(HistoryError::LayerNotWaiting)
        );
        assert_eq!(
            p.settle_clash(LayerId(10), b"k", true),
            Err(HistoryError::LayerNotWaiting)
        );
        assert_eq!(
            p.reveal_layer(LayerId(10)),
            Err(HistoryError::LayerNotWaiting)
        );
        assert_eq!(
            p.fold_keys(LayerId(10), &[b"k".to_vec()]),
            Err(HistoryError::LayerNotRevealed)
        );

        // Revealing an empty waiting layer transitions directly to folded and frees its slot.
        let empty = LayerId(15);
        p.start_layer(empty, t1).unwrap();
        p.reveal_layer(empty).unwrap();
        assert_eq!(p.reveal_layer(empty), Err(HistoryError::LayerNotWaiting));
        assert_eq!(p.fold_keys(empty, &[]), Err(HistoryError::LayerNotRevealed));

        // Unknown layer errors across layer methods.
        let missing = LayerId(999);
        assert_eq!(
            p.stage_put(missing, b"a", b"b"),
            Err(HistoryError::UnknownLayer)
        );
        assert_eq!(
            p.stage_delete(missing, b"a"),
            Err(HistoryError::UnknownLayer)
        );
        assert_eq!(
            p.settle_clash(missing, b"a", false),
            Err(HistoryError::UnknownLayer)
        );
        assert_eq!(p.reveal_layer(missing), Err(HistoryError::UnknownLayer));
        assert_eq!(p.cancel_layer(missing), Err(HistoryError::UnknownLayer));
        assert_eq!(p.fold_keys(missing, &[]), Err(HistoryError::UnknownLayer));

        // Layer IDs remain reserved after cancel and fold across spaces and layers.
        assert_eq!(p.create_tenant(SpaceId(10)), Err(HistoryError::DuplicateId));
        assert_eq!(p.create_tenant(SpaceId(15)), Err(HistoryError::DuplicateId));
    });
}

#[test]
fn layer_clashes_settle_and_parent_isolation() {
    with_pair(|p| {
        let t1 = SpaceId(1);
        let t2 = SpaceId(2);
        p.create_tenant(t1).unwrap();
        p.create_tenant(t2).unwrap();

        let l11 = LayerId(11);
        let l12 = LayerId(12);
        let l13 = LayerId(13);
        p.start_layer(l11, t1).unwrap();
        p.start_layer(l12, t1).unwrap();
        p.start_layer(l13, t1).unwrap();
        p.put(t1, b"k", b"target").unwrap();

        // settle_clash(keep_layer = true): re-staging without a newer edit does not re-open clash,
        // while a newer target edit after settle_clash does re-open it.
        p.stage_put(l11, b"k", b"l11_v1").unwrap();
        // Deleting an absent key in target also opens a clash when staged later.
        p.delete(t1, b"absent").unwrap();
        p.stage_put(l11, b"absent", b"new").unwrap();
        // settle_clash on non-clashing staged key with keep_layer = false is a no-op.
        p.stage_put(l11, b"safe", b"keepme").unwrap();
        p.settle_clash(l11, b"safe", false).unwrap();

        p.settle_clash(l11, b"k", true).unwrap();
        p.stage_put(l11, b"k", b"l11_v2").unwrap();
        p.settle_clash(l11, b"absent", false).unwrap();
        // Re-staging "absent" after keep_layer=false re-opens clash against the prior delete.
        p.stage_delete(l11, b"absent").unwrap();
        assert_eq!(p.reveal_layer(l11), Err(HistoryError::OpenClash));
        p.settle_clash(l11, b"absent", false).unwrap();

        // Settling a key that was never staged is also a no-op returning Ok(new_lsn).
        let before_noop = p.oracle.lsn();
        assert_eq!(
            p.settle_clash(l11, b"never_staged", false).unwrap(),
            Lsn(before_noop.0 + 1)
        );

        // New edit on "k" after settle_clash re-opens clash.
        p.put(t1, b"k", b"target2").unwrap();
        assert_eq!(p.reveal_layer(l11), Err(HistoryError::OpenClash));
        p.settle_clash(l11, b"k", true).unwrap();
        let l_rev11 = p.reveal_layer(l11).unwrap();
        assert_eq!(
            p.get_at(t1, l_rev11, b"k").unwrap(),
            Some(b"l11_v2".to_vec())
        );
        assert_eq!(
            p.get_at(t1, l_rev11, b"safe").unwrap(),
            Some(b"keepme".to_vec())
        );
        assert_eq!(p.get_at(t1, l_rev11, b"absent").unwrap(), None);
        assert_eq!(
            p.fold_keys(l12, &[b"k".to_vec()]),
            Err(HistoryError::LayerNotRevealed)
        );
        // Settling on a revealed layer fails with LayerNotWaiting.
        assert_eq!(
            p.settle_clash(l11, b"k", true),
            Err(HistoryError::LayerNotWaiting)
        );

        // Revealing l11 clashed with waiting l12 on "k" (staged after l11 revealed at > l12.start_lsn).
        p.stage_put(l12, b"k", b"from_l12").unwrap();
        assert_eq!(p.reveal_layer(l12), Err(HistoryError::OpenClash));
        p.settle_clash(l12, b"k", true).unwrap();
        let l_rev12 = p.reveal_layer(l12).unwrap();

        // Layer started after l12 revealed does not clash with l12's prior reveal.
        // Also, cancelling a layer with a staged key does not clash with a sibling layer.
        let l17 = LayerId(17);
        p.stage_put(l13, b"k", b"from_l13_cancelled").unwrap();
        p.cancel_layer(l13).unwrap();
        p.start_layer(l17, t1).unwrap();
        p.stage_put(l17, b"k", b"from_l17").unwrap();
        let l_rev17 = p.reveal_layer(l17).unwrap();
        assert!(l_rev17 > l_rev12);
        assert_eq!(
            p.get_at(t1, l_rev17, b"k").unwrap(),
            Some(b"from_l17".to_vec())
        );

        // Layer that empties via settle_clash(keep_layer = false) folds on reveal_layer.
        let l16 = LayerId(16);
        p.start_layer(l16, t1).unwrap();
        p.stage_put(l16, b"drop_me", b"tmp").unwrap();
        p.put(t1, b"drop_me", b"win").unwrap();
        p.settle_clash(l16, b"drop_me", false).unwrap();
        p.reveal_layer(l16).unwrap();
        assert_eq!(p.fold_keys(l16, &[]), Err(HistoryError::LayerNotRevealed));

        // Writing to a parent does NOT clash with a layer targeting its child branch.
        let br = SpaceId(50);
        let l_cur = p.oracle.lsn();
        let l_br = p.branch(br, t1, l_cur).unwrap();
        assert!(l_br > Lsn(0));
        let l_child = LayerId(51);
        p.start_layer(l_child, br).unwrap();
        p.stage_put(l_child, b"k", b"child_val").unwrap();
        p.put(t1, b"k", b"parent_later").unwrap();
        let l_child_rev = p.reveal_layer(l_child).unwrap();
        assert_eq!(
            p.get_at(br, l_child_rev, b"k").unwrap(),
            Some(b"child_val".to_vec())
        );

        // Earlier reveal triggers open clash on an already-staged waiting layer.
        let l_wait_early = LayerId(52);
        let l_rev_fast = LayerId(53);
        p.start_layer(l_wait_early, t2).unwrap();
        p.stage_put(l_wait_early, b"race", b"early").unwrap();
        p.start_layer(l_rev_fast, t2).unwrap();
        p.stage_put(l_rev_fast, b"race", b"fast").unwrap();
        p.reveal_layer(l_rev_fast).unwrap();
        assert_eq!(p.reveal_layer(l_wait_early), Err(HistoryError::OpenClash));
        p.cancel_layer(l_wait_early).unwrap();
    });
}

#[test]
fn fold_keys_ordering_partial_fold_and_superseded_history() {
    with_pair(|p| {
        let t = SpaceId(1);
        p.create_tenant(t).unwrap();
        p.set_history_reach(t, Some(Lsn(1))).unwrap();
        let l_init = p.put(t, b"k", b"v0").unwrap();

        let l_a = LayerId(10);
        let l_b = LayerId(11);
        let l_c = LayerId(12);
        p.start_layer(l_a, t).unwrap();
        p.start_layer(l_b, t).unwrap();
        p.start_layer(l_c, t).unwrap();
        p.stage_put(l_a, b"k", b"a_val").unwrap();
        p.stage_put(l_a, b"only_a", b"oa").unwrap();
        p.stage_put(l_b, b"k", b"b_val").unwrap();
        p.stage_put(l_b, b"only_b", b"ob").unwrap();
        p.stage_put(l_c, b"k", b"c_val").unwrap();
        p.stage_put(l_c, b"only_c", b"oc").unwrap();

        let rev_a = p.reveal_layer(l_a).unwrap();
        p.settle_clash(l_b, b"k", true).unwrap();
        let rev_b = p.reveal_layer(l_b).unwrap();
        let edit_mid = p.put(t, b"k", b"mid").unwrap();
        p.settle_clash(l_c, b"k", true).unwrap();
        let rev_c = p.reveal_layer(l_c).unwrap();

        // Empty fold_keys leaves revealed layer active and advances LSN.
        let before = p.oracle.lsn();
        let after = p.fold_keys(l_c, &[]).unwrap();
        assert_eq!(after, Lsn(before.0 + 1));

        // Folding "only_a" through l_c also folds the older layer l_a even though l_c doesn't hold "only_a".
        // Folding duplicate key "k" handles duplicates cleanly without error.
        let l_fold_1 = p
            .fold_keys(l_c, &[b"only_a".to_vec(), b"k".to_vec(), b"k".to_vec()])
            .unwrap();
        // l_a is now completely empty -> folded.
        assert_eq!(p.fold_keys(l_a, &[]), Err(HistoryError::LayerNotRevealed));
        // l_b still holds "only_b"; l_c still holds "only_c".
        assert_eq!(p.get_at(t, l_init, b"k").unwrap(), Some(b"v0".to_vec()));
        assert_eq!(p.get_at(t, rev_a, b"k").unwrap(), Some(b"a_val".to_vec()));
        assert_eq!(p.get_at(t, rev_b, b"k").unwrap(), Some(b"b_val".to_vec()));
        assert_eq!(p.get_at(t, edit_mid, b"k").unwrap(), Some(b"mid".to_vec()));
        assert_eq!(p.get_at(t, rev_c, b"k").unwrap(), Some(b"c_val".to_vec()));
        assert_eq!(
            p.get_at(t, l_fold_1, b"k").unwrap(),
            Some(b"c_val".to_vec())
        );
        assert_eq!(
            p.get_at(t, l_fold_1, b"only_a").unwrap(),
            Some(b"oa".to_vec())
        );

        // Partial fold did not free l_b or l_c yet; verify l_c cannot fold after final key.
        p.fold_keys(l_b, &[b"only_b".to_vec()]).unwrap();
        assert_eq!(p.fold_keys(l_b, &[]), Err(HistoryError::LayerNotRevealed));
        p.fold_keys(l_c, &[b"only_c".to_vec()]).unwrap();
        assert_eq!(p.fold_keys(l_c, &[]), Err(HistoryError::LayerNotRevealed));

        // Folding middle layer leaves a newer revealed layer untouched and winning at >= rev_3.
        let l1 = LayerId(20);
        let l2 = LayerId(21);
        let l3 = LayerId(22);
        p.start_layer(l1, t).unwrap();
        p.start_layer(l2, t).unwrap();
        p.start_layer(l3, t).unwrap();
        p.stage_put(l1, b"m", b"m1").unwrap();
        p.stage_put(l2, b"m", b"m2").unwrap();
        p.stage_put(l3, b"m", b"m3").unwrap();
        let rev_1 = p.reveal_layer(l1).unwrap();
        p.settle_clash(l2, b"m", true).unwrap();
        let rev_2 = p.reveal_layer(l2).unwrap();
        p.settle_clash(l3, b"m", true).unwrap();
        let rev_3 = p.reveal_layer(l3).unwrap();
        let fold_mid = p.fold_keys(l2, &[b"m".to_vec()]).unwrap();
        assert_eq!(p.get_at(t, rev_1, b"m").unwrap(), Some(b"m1".to_vec()));
        assert_eq!(p.get_at(t, rev_2, b"m").unwrap(), Some(b"m2".to_vec()));
        assert_eq!(p.get_at(t, rev_3, b"m").unwrap(), Some(b"m3".to_vec()));
        assert_eq!(p.get_at(t, fold_mid, b"m").unwrap(), Some(b"m3".to_vec()));
        p.fold_keys(l3, &[b"m".to_vec()]).unwrap();

        // Direct delete superseding a revealed layer before folding preserves reveal moment and deletion.
        let l_d = LayerId(13);
        p.start_layer(l_d, t).unwrap();
        p.stage_put(l_d, b"x", b"xd").unwrap();
        let rev_d = p.reveal_layer(l_d).unwrap();
        let del_x = p.delete(t, b"x").unwrap();
        let fold_d = p.fold_keys(l_d, &[b"x".to_vec()]).unwrap();
        assert_eq!(p.get_at(t, rev_d, b"x").unwrap(), Some(b"xd".to_vec()));
        assert_eq!(p.get_at(t, del_x, b"x").unwrap(), None);
        assert_eq!(p.get_at(t, fold_d, b"x").unwrap(), None);
    });
}

#[test]
fn scan_at_bounds_direction_and_errors() {
    with_pair(|p| {
        let t = SpaceId(1);
        p.create_tenant(t).unwrap();
        p.put(t, b"a", b"1").unwrap();
        p.put(t, b"b", b"2").unwrap();
        p.put(t, b"c", b"3").unwrap();
        let at = p.put(t, b"d", b"4").unwrap();

        assert_eq!(
            p.scan_at(t, at, b"b", Some(b"d"), false).unwrap(),
            vec![
                (b"b".to_vec(), b"2".to_vec()),
                (b"c".to_vec(), b"3".to_vec())
            ]
        );
        assert_eq!(
            p.scan_at(t, at, b"b", Some(b"d"), true).unwrap(),
            vec![
                (b"c".to_vec(), b"3".to_vec()),
                (b"b".to_vec(), b"2".to_vec())
            ]
        );
        assert_eq!(
            p.scan_at(t, at, b"c", None, true).unwrap(),
            vec![
                (b"d".to_vec(), b"4".to_vec()),
                (b"c".to_vec(), b"3".to_vec())
            ]
        );
        assert_eq!(p.scan_at(t, at, b"b", Some(b"b"), false).unwrap(), vec![]);
        assert_eq!(p.scan_at(t, at, b"d", Some(b"b"), false).unwrap(), vec![]);
        assert_eq!(p.scan_at(t, at, b"", Some(b""), false).unwrap(), vec![]);
        assert_eq!(
            p.scan_at(t, Lsn(0), b"d", Some(b"b"), false),
            Err(HistoryError::MomentNotKept)
        );
        assert_eq!(p.get_at(t, Lsn(0), b"a"), Err(HistoryError::MomentNotKept));
    });
}

#[test]
fn drive_history_200_seeds_phase_1_and_with_layers() {
    for seed in 0..200_u64 {
        let mut target = FlatCopyTarget::new();
        drive_history(seed, HistoryDriveConfig::PHASE_1, &mut target);
    }
    for seed in 0..200_u64 {
        let mut target = FlatCopyTarget::new();
        drive_history(seed, HistoryDriveConfig::WITH_LAYERS, &mut target);
    }
}

#[test]
fn drive_history_config_edges() {
    let configs = [
        HistoryDriveConfig {
            steps: 60,
            tenants: 2,
            key_pool: 10,
            branches: false,
            history_window: true,
            layers: false,
        },
        HistoryDriveConfig {
            steps: 60,
            tenants: 2,
            key_pool: 10,
            branches: true,
            history_window: false,
            layers: false,
        },
        HistoryDriveConfig {
            steps: 60,
            tenants: 2,
            key_pool: 10,
            branches: false,
            history_window: false,
            layers: true,
        },
        HistoryDriveConfig {
            steps: 40,
            tenants: 0,
            key_pool: 8,
            branches: true,
            history_window: true,
            layers: true,
        },
        HistoryDriveConfig {
            steps: 40,
            tenants: 2,
            key_pool: 0,
            branches: true,
            history_window: true,
            layers: true,
        },
        HistoryDriveConfig {
            steps: 40,
            tenants: 2,
            key_pool: 1,
            branches: true,
            history_window: true,
            layers: true,
        },
        HistoryDriveConfig {
            steps: 0,
            tenants: 2,
            key_pool: 8,
            branches: true,
            history_window: true,
            layers: true,
        },
    ];
    for (idx, cfg) in configs.into_iter().enumerate() {
        let offset = u64::try_from(idx).expect("fits in u64") * 100;
        for seed in 0..8_u64 {
            let mut target = FlatCopyTarget::new();
            drive_history(seed + offset, cfg, &mut target);
        }
    }
}

#[test]
fn drive_history_catches_all_broken_wrappers() {
    drive_until_caught(
        "own rows always beat layers",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::OwnRowsAlwaysBeatLayers,
    );
    drive_until_caught(
        "layers always beat own rows",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::LayersAlwaysBeatOwnRows,
    );
    drive_until_caught(
        "branch leaks post-start parent writes",
        HistoryDriveConfig::PHASE_1,
        Fault::BranchLeaksParentWrites,
    );
    drive_until_caught(
        "missing delete tombstone over parent (phase 1)",
        HistoryDriveConfig::PHASE_1,
        Fault::MissingDeleteTombstoneOverParent,
    );
    drive_until_caught(
        "missing layer delete tombstone over parent (with layers)",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::MissingLayerDeleteTombstoneOverParent,
    );
    drive_until_caught(
        "folding older layer overwrites newer layer",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::FoldOlderOverwritesNewerLayer,
    );
    drive_until_caught(
        "folding older layer overwrites newer edit",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::FoldOlderOverwritesNewerEdit,
    );
    drive_until_caught(
        "revealing with an open clash",
        HistoryDriveConfig::WITH_LAYERS,
        Fault::RevealWithOpenClash,
    );
    drive_until_caught(
        "dropping a branch with a live child",
        HistoryDriveConfig::PHASE_1,
        Fault::DropBranchWithLiveChild,
    );
    drive_until_caught(
        "scan_at ignores backwards",
        HistoryDriveConfig::PHASE_1,
        Fault::ScanIgnoresBackwards,
    );
    drive_until_caught(
        "scan_at treats to as inclusive",
        HistoryDriveConfig::PHASE_1,
        Fault::ScanInclusiveTo,
    );
    drive_until_caught(
        "target returns HistoryError::Target",
        HistoryDriveConfig::PHASE_1,
        Fault::TargetReturnsError,
    );
}
