//! Simple reference model of tenants, branches, history windows and staged layers.

use lotaki_store::Lsn;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Debug, Display, Formatter};
use std::ops::Bound::{Excluded, Included, Unbounded};

mod drive;
pub use drive::drive_history;

const MAX_BRANCH_DEPTH: usize = 16;
const MAX_ACTIVE_LAYERS: usize = 4;

type VersionMap = BTreeMap<Vec<u8>, BTreeMap<Lsn, Option<Vec<u8>>>>;

/// Ordered `(key, value)` pairs returned by a range scan.
pub type KeyValues = Vec<(Vec<u8>, Vec<u8>)>;

/// Number of a tenant or a branch (`1..u64::MAX`; `0` is the lane and `u64::MAX` is `[0xFF; 8]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpaceId(pub u64);

/// Number of a staged/revealed layer (`1..u64::MAX`, disjoint from active `SpaceId`s).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId(pub u64);

/// Knobs for [`drive_history`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryDriveConfig {
    /// Number of random steps to execute.
    pub steps: usize,
    /// Number of initial root tenants to create.
    pub tenants: usize,
    /// Number of keys in the generated key pool.
    pub key_pool: usize,
    /// Whether to create and drop nested branches.
    pub branches: bool,
    /// Whether to turn on and advance tenant history windows.
    pub history_window: bool,
    /// Off in piece 1.18; turned on in piece 2.28 once staged imports exist.
    pub layers: bool,
}

impl HistoryDriveConfig {
    /// Phase-1 setting for piece 1.18: tenants, nested branches and sliding history reach.
    pub const PHASE_1: Self = Self {
        steps: 120,
        tenants: 3,
        key_pool: 24,
        branches: true,
        history_window: true,
        layers: false,
    };

    /// Phase-2 setting for piece 2.28: adds waiting layers, clashes, cancellations and folding.
    pub const WITH_LAYERS: Self = Self {
        steps: 160,
        tenants: 2,
        key_pool: 24,
        branches: true,
        history_window: true,
        layers: true,
    };
}

/// Error returned by [`HistoryOracle`] and [`HistoryTarget`] methods.
#[derive(Clone, PartialEq, Eq)]
pub enum HistoryError {
    /// An ID was `0` or `u64::MAX`.
    ReservedId,
    /// An ID was already used by a tenant, branch or layer.
    DuplicateId,
    /// The space ID is unknown, dropped, or not a branch/tenant as required.
    UnknownSpace,
    /// The layer ID is unknown.
    UnknownLayer,
    /// Creating a branch would exceed nesting depth 16.
    BranchTooDeep,
    /// Dropping a branch failed because it has a live child branch or unfolded layer.
    HasChildren,
    /// Starting a layer would exceed 4 waiting or unfolded revealed layers on one space.
    TooManyWaitingLayers,
    /// The layer is not in the waiting state.
    LayerNotWaiting,
    /// The layer is not in the revealed state.
    LayerNotRevealed,
    /// Revealing a layer failed because it has at least one open clash.
    OpenClash,
    /// The requested moment is not currently kept in the space.
    MomentNotKept,
    /// Updating history reach would move backwards below the retention floor.
    BackwardsReach,
    /// Error message returned by a [`HistoryTarget`] implementation.
    Target(String),
}

impl Display for HistoryError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ReservedId => "reserved id",
            Self::DuplicateId => "duplicate id",
            Self::UnknownSpace => "unknown space",
            Self::UnknownLayer => "unknown layer",
            Self::BranchTooDeep => "branch too deep",
            Self::HasChildren => "branch has live children or layers",
            Self::TooManyWaitingLayers => "too many waiting or unfolded layers",
            Self::LayerNotWaiting => "layer is not waiting",
            Self::LayerNotRevealed => "layer is not revealed",
            Self::OpenClash => "layer has open clash",
            Self::MomentNotKept => "moment is not kept",
            Self::BackwardsReach => "history reach moved backwards",
            Self::Target(text) => text,
        })
    }
}

impl Debug for HistoryError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self, f)
    }
}

impl Error for HistoryError {}

#[derive(Clone, Debug)]
struct Space {
    parent: Option<(SpaceId, Lsn)>,
    depth: usize,
    oldest_kept: Option<Lsn>,
    floor: Lsn,
    versions: VersionMap,
    active_layers: Vec<LayerId>,
}

impl Space {
    fn new(parent: Option<(SpaceId, Lsn)>, depth: usize) -> Self {
        Self {
            parent,
            depth,
            oldest_kept: None,
            floor: Lsn(0),
            versions: BTreeMap::new(),
            active_layers: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerState {
    Waiting,
    Revealed(Lsn),
    Folded,
    Cancelled,
}

#[derive(Clone, Debug)]
struct Layer {
    target: SpaceId,
    start_lsn: Lsn,
    state: LayerState,
    entries: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    clashes: BTreeSet<Vec<u8>>,
    settled_at: BTreeMap<Vec<u8>, Lsn>,
}

/// Multi-version reference oracle for tenants, branches, history windows and layers.
#[derive(Clone, Debug, Default)]
pub struct HistoryOracle {
    lsn: u64,
    used_ids: BTreeSet<u64>,
    spaces: BTreeMap<SpaceId, Space>,
    layers: BTreeMap<LayerId, Layer>,
}

impl HistoryOracle {
    /// Creates an empty oracle at `Lsn(0)`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current LSN.
    #[must_use]
    pub const fn lsn(&self) -> Lsn {
        Lsn(self.lsn)
    }

    fn tick(&mut self) -> Lsn {
        self.lsn += 1;
        Lsn(self.lsn)
    }

    fn insert_space(&mut self, id: SpaceId, parent: Option<(SpaceId, Lsn)>, depth: usize) -> Lsn {
        let lsn = self.tick();
        self.used_ids.insert(id.0);
        self.spaces.insert(id, Space::new(parent, depth));
        lsn
    }

    fn remove_active_layer(&mut self, target: SpaceId, layer_id: LayerId) {
        self.spaces
            .get_mut(&target)
            .expect("target exists")
            .active_layers
            .retain(|&id| id != layer_id);
    }

    fn check_new_id(&self, id: u64) -> Result<(), HistoryError> {
        if id == 0 || id == u64::MAX {
            return Err(HistoryError::ReservedId);
        }
        if self.used_ids.contains(&id) {
            return Err(HistoryError::DuplicateId);
        }
        Ok(())
    }

    fn waiting_layer(&self, id: LayerId) -> Result<&Layer, HistoryError> {
        let layer = self.layers.get(&id).ok_or(HistoryError::UnknownLayer)?;
        if layer.state != LayerState::Waiting {
            return Err(HistoryError::LayerNotWaiting);
        }
        Ok(layer)
    }

    fn is_kept(&self, space: &Space, id: SpaceId, at: Lsn) -> bool {
        let in_window = space.parent.is_none()
            && space
                .oldest_kept
                .is_some_and(|reach| reach <= at && at <= self.lsn());
        at == self.lsn()
            || in_window
            || self
                .spaces
                .values()
                .any(|child| child.parent == Some((id, at)))
    }

    fn check_kept(&self, space_id: SpaceId, at: Lsn) -> Result<(), HistoryError> {
        let space = self
            .spaces
            .get(&space_id)
            .ok_or(HistoryError::UnknownSpace)?;
        if !self.is_kept(space, space_id, at) {
            return Err(HistoryError::MomentNotKept);
        }
        Ok(())
    }

    fn mark_clash(layer: &mut Layer, key: &[u8], change_lsn: Lsn) {
        if change_lsn > layer.start_lsn
            && layer.entries.contains_key(key)
            && layer
                .settled_at
                .get(key)
                .is_none_or(|&settled| settled < change_lsn)
        {
            layer.clashes.insert(key.to_vec());
        }
    }

    fn revealed_layers(
        &self,
        space_id: SpaceId,
        at: Lsn,
    ) -> impl Iterator<Item = (LayerId, Lsn, &Layer)> {
        self.spaces[&space_id]
            .active_layers
            .iter()
            .filter_map(move |&id| match self.layers[&id].state {
                LayerState::Revealed(rev) if rev <= at => Some((id, rev, &self.layers[&id])),
                _ => None,
            })
    }

    fn notify_clashes(&mut self, target: SpaceId, key: &[u8], change_lsn: Lsn) {
        for id in self.spaces[&target].active_layers.clone() {
            let layer = self.layers.get_mut(&id).expect("active layer exists");
            if layer.state == LayerState::Waiting {
                Self::mark_clash(layer, key, change_lsn);
            }
        }
    }

    fn bump_floor_if_off(&mut self, space_id: SpaceId, lsn: Lsn) {
        let space = self.spaces.get_mut(&space_id).expect("space exists");
        if space.parent.is_none() && space.oldest_kept.is_none() {
            space.floor = lsn;
        }
    }

    fn write_entry(
        &mut self,
        space: SpaceId,
        key: &[u8],
        value: Option<Vec<u8>>,
    ) -> Result<Lsn, HistoryError> {
        if !self.spaces.contains_key(&space) {
            return Err(HistoryError::UnknownSpace);
        }
        let lsn = self.tick();
        self.spaces
            .get_mut(&space)
            .expect("space exists")
            .versions
            .entry(key.to_vec())
            .or_default()
            .insert(lsn, value);
        self.bump_floor_if_off(space, lsn);
        self.notify_clashes(space, key, lsn);
        Ok(lsn)
    }

    fn stage_entry(
        &mut self,
        layer_id: LayerId,
        key: &[u8],
        value: Option<Vec<u8>>,
    ) -> Result<Lsn, HistoryError> {
        let target = self.waiting_layer(layer_id)?.target;
        let lsn = self.tick();
        let own_last = self.spaces[&target]
            .versions
            .get(key)
            .and_then(|hist| hist.keys().next_back().copied());
        let last_change = self
            .revealed_layers(target, lsn)
            .filter(|(_, _, layer)| layer.entries.contains_key(key))
            .map(|(_, rev, _)| rev)
            .chain(own_last)
            .max();
        let layer = self.layers.get_mut(&layer_id).expect("layer exists");
        layer.entries.insert(key.to_vec(), value);
        if let Some(change_lsn) = last_change {
            Self::mark_clash(layer, key, change_lsn);
        }
        Ok(lsn)
    }

    fn raw_get(&self, mut space_id: SpaceId, mut at: Lsn, key: &[u8]) -> Option<Vec<u8>> {
        loop {
            let space = &self.spaces[&space_id];
            let own = space
                .versions
                .get(key)
                .and_then(|hist| hist.range(..=at).next_back())
                .map(|(&lsn, value)| (lsn, value));
            let layered = self
                .revealed_layers(space_id, at)
                .filter_map(|(_, rev, layer)| layer.entries.get(key).map(|value| (rev, value)));
            if let Some((_, value)) = layered.chain(own).max_by_key(|&(lsn, _)| lsn) {
                return value.clone();
            }
            (space_id, at) = space
                .parent
                .map(|(parent, start)| (parent, at.min(start)))?;
        }
    }

    /// Creates a root tenant space.
    pub fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError> {
        self.check_new_id(tenant.0)?;
        Ok(self.insert_space(tenant, None, 0))
    }

    /// Sets or advances the oldest LSN kept by `tenant`.
    ///
    /// `None` turns history off and raises the retention floor to `current_lsn`, so later
    /// `Some(reach)` calls must be `>=` that floor. While history is off, `put`, `delete`, and
    /// non-empty `reveal_layer` also advance the retention floor to their LSN. `Lsn(0)` is
    /// accepted before any of those or `None` raises the floor.
    pub fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError> {
        let now = self.lsn();
        let space = self
            .spaces
            .get_mut(&tenant)
            .filter(|s| s.parent.is_none())
            .ok_or(HistoryError::UnknownSpace)?;
        if let Some(reach) = oldest_kept {
            if reach > now {
                return Err(HistoryError::MomentNotKept);
            }
            if reach < space.floor {
                return Err(HistoryError::BackwardsReach);
            }
            space.oldest_kept = Some(reach);
            space.floor = reach;
        } else {
            space.oldest_kept = None;
            space.floor = now;
        }
        Ok(())
    }

    /// Writes `key = value` into `space`.
    pub fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError> {
        self.write_entry(space, key, Some(value.to_vec()))
    }

    /// Writes a delete tombstone for `key` into `space`.
    pub fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.write_entry(space, key, None)
    }

    /// Creates a branch starting from `parent` at `start`.
    pub fn branch(
        &mut self,
        branch: SpaceId,
        parent: SpaceId,
        start: Lsn,
    ) -> Result<Lsn, HistoryError> {
        self.check_new_id(branch.0)?;
        let space = self.spaces.get(&parent).ok_or(HistoryError::UnknownSpace)?;
        let depth = space.depth;
        if depth >= MAX_BRANCH_DEPTH {
            return Err(HistoryError::BranchTooDeep);
        }
        if !self.is_kept(space, parent, start) {
            return Err(HistoryError::MomentNotKept);
        }
        Ok(self.insert_space(branch, Some((parent, start)), depth + 1))
    }

    /// Drops a branch that has no live child branches and no waiting or unfolded layers.
    pub fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError> {
        let space = self
            .spaces
            .get(&branch)
            .filter(|s| s.parent.is_some())
            .ok_or(HistoryError::UnknownSpace)?;
        let has_child = self
            .spaces
            .values()
            .any(|s| s.parent.is_some_and(|(parent, _)| parent == branch));
        if has_child || !space.active_layers.is_empty() {
            return Err(HistoryError::HasChildren);
        }
        let lsn = self.tick();
        self.spaces.remove(&branch);
        Ok(lsn)
    }

    /// Starts a waiting layer targeting `target`. Waiting layers do not clash until one reveals.
    pub fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError> {
        self.check_new_id(layer.0)?;
        let count = self
            .spaces
            .get(&target)
            .ok_or(HistoryError::UnknownSpace)?
            .active_layers
            .len();
        if count >= MAX_ACTIVE_LAYERS {
            return Err(HistoryError::TooManyWaitingLayers);
        }
        let start_lsn = self.tick();
        self.used_ids.insert(layer.0);
        self.spaces
            .get_mut(&target)
            .expect("target exists")
            .active_layers
            .push(layer);
        self.layers.insert(
            layer,
            Layer {
                target,
                start_lsn,
                state: LayerState::Waiting,
                entries: BTreeMap::new(),
                clashes: BTreeSet::new(),
                settled_at: BTreeMap::new(),
            },
        );
        Ok(start_lsn)
    }

    /// Stages a put for `key` in a waiting layer. Waiting layers do not clash until one reveals.
    pub fn stage_put(
        &mut self,
        layer: LayerId,
        key: &[u8],
        value: &[u8],
    ) -> Result<Lsn, HistoryError> {
        self.stage_entry(layer, key, Some(value.to_vec()))
    }

    /// Stages a delete tombstone for `key` in a waiting layer.
    pub fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError> {
        self.stage_entry(layer, key, None)
    }

    /// Settles an open clash for `key` in a waiting layer.
    ///
    /// On a non-clashing key this is a no-op that still returns `Ok(new_lsn)`.
    pub fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError> {
        self.waiting_layer(layer)?;
        let lsn = self.tick();
        let entry = self.layers.get_mut(&layer).expect("layer exists");
        if entry.clashes.remove(key) {
            if keep_layer {
                entry.settled_at.insert(key.to_vec(), lsn);
            } else {
                entry.entries.remove(key);
                entry.settled_at.remove(key);
            }
        }
        Ok(lsn)
    }

    /// Reveals a waiting layer with no open clashes.
    pub fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let info = self.waiting_layer(layer)?;
        if !info.clashes.is_empty() {
            return Err(HistoryError::OpenClash);
        }
        let target = info.target;
        let keys: Vec<Vec<u8>> = info.entries.keys().cloned().collect();
        let lsn = self.tick();
        let next_state = if keys.is_empty() {
            LayerState::Folded
        } else {
            LayerState::Revealed(lsn)
        };
        self.layers.get_mut(&layer).expect("layer exists").state = next_state;
        if keys.is_empty() {
            self.remove_active_layer(target, layer);
        } else {
            self.bump_floor_if_off(target, lsn);
            for key in &keys {
                self.notify_clashes(target, key, lsn);
            }
        }
        Ok(lsn)
    }

    /// Cancels a waiting layer.
    pub fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError> {
        let target = self.waiting_layer(layer)?.target;
        let lsn = self.tick();
        self.layers.get_mut(&layer).expect("layer exists").state = LayerState::Cancelled;
        self.remove_active_layer(target, layer);
        Ok(lsn)
    }

    /// Folds `keys` from any older revealed layers and from `layer` into its target space.
    ///
    /// Ticks the LSN even on empty or unmatched key lists.
    pub fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError> {
        let info = self.layers.get(&layer).ok_or(HistoryError::UnknownLayer)?;
        let LayerState::Revealed(self_rev) = info.state else {
            return Err(HistoryError::LayerNotRevealed);
        };
        let target = info.target;
        let lsn = self.tick();
        for key in keys {
            let mut to_fold: Vec<(Lsn, LayerId)> = self
                .revealed_layers(target, self_rev)
                .filter(|(_, _, candidate)| candidate.entries.contains_key(key))
                .map(|(id, rev, _)| (rev, id))
                .collect();
            to_fold.sort_by_key(|&(rev, _)| rev);
            for (rev, id) in to_fold {
                let src = self.layers.get_mut(&id).expect("layer exists");
                let value = src.entries.remove(key).expect("entry exists");
                let empty = src.entries.is_empty();
                if empty {
                    src.state = LayerState::Folded;
                }
                self.spaces
                    .get_mut(&target)
                    .expect("target exists")
                    .versions
                    .entry(key.clone())
                    .or_default()
                    .insert(rev, value);
                if empty {
                    self.remove_active_layer(target, id);
                }
            }
        }
        Ok(lsn)
    }

    /// Every moment `at` that callers may currently read in `space`.
    pub fn kept_moments(&self, space: SpaceId) -> Result<Vec<Lsn>, HistoryError> {
        let info = self.spaces.get(&space).ok_or(HistoryError::UnknownSpace)?;
        let mut moments = BTreeSet::from([self.lsn()]);
        if info.parent.is_none()
            && let Some(reach) = info.oldest_kept
        {
            moments.extend((reach.0..=self.lsn).map(Lsn));
        }
        moments.extend(
            self.spaces
                .values()
                .filter_map(|child| child.parent.filter(|&(p, _)| p == space).map(|(_, s)| s)),
        );
        Ok(moments.into_iter().collect())
    }

    /// Reads `key` in `space` at moment `at`.
    pub fn get_at(
        &self,
        space: SpaceId,
        at: Lsn,
        key: &[u8],
    ) -> Result<Option<Vec<u8>>, HistoryError> {
        self.check_kept(space, at)?;
        Ok(self.raw_get(space, at, key))
    }

    /// Scans `[from, to)` in `space` at moment `at`, forward or backward.
    pub fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError> {
        self.check_kept(space, at)?;
        if to.is_some_and(|end| from >= end) {
            return Ok(Vec::new());
        }
        let bounds = (Included(from), to.map_or(Unbounded, Excluded));
        let mut keys = BTreeSet::new();
        let (mut cur, mut cur_at) = (space, at);
        loop {
            let info = &self.spaces[&cur];
            keys.extend(
                info.versions
                    .range::<[u8], _>(bounds)
                    .map(|(k, _)| k.clone()),
            );
            for (_, _, layer) in self.revealed_layers(cur, cur_at) {
                keys.extend(
                    layer
                        .entries
                        .range::<[u8], _>(bounds)
                        .map(|(k, _)| k.clone()),
                );
            }
            let Some((parent, start)) = info.parent else {
                break;
            };
            (cur, cur_at) = (parent, cur_at.min(start));
        }
        let mut out: KeyValues = keys
            .into_iter()
            .filter_map(|key| self.raw_get(space, at, &key).map(|value| (key, value)))
            .collect();
        if backwards {
            out.reverse();
        }
        Ok(out)
    }
}

/// Interface implemented by `FlatCopyTarget` in tests, by piece 1.18, and by piece 2.28.
pub trait HistoryTarget {
    /// Creates a root tenant space.
    fn create_tenant(&mut self, tenant: SpaceId) -> Result<Lsn, HistoryError>;
    /// Sets or advances the oldest LSN kept by `tenant`.
    ///
    /// `None` turns history off and raises the retention floor to `current_lsn`, so later
    /// `Some(reach)` calls must be `>=` that floor. While history is off, `put`, `delete`, and
    /// non-empty `reveal_layer` also advance the retention floor to their LSN. `Lsn(0)` is
    /// accepted before any of those or `None` raises the floor.
    fn set_history_reach(
        &mut self,
        tenant: SpaceId,
        oldest_kept: Option<Lsn>,
    ) -> Result<(), HistoryError>;
    /// Writes `key = value` into `space`.
    fn put(&mut self, space: SpaceId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError>;
    /// Writes a delete tombstone for `key` into `space`.
    fn delete(&mut self, space: SpaceId, key: &[u8]) -> Result<Lsn, HistoryError>;
    /// Creates a branch starting from `parent` at `start`.
    fn branch(&mut self, branch: SpaceId, parent: SpaceId, start: Lsn)
    -> Result<Lsn, HistoryError>;
    /// Drops a branch that has no live child branches and no waiting or unfolded layers.
    fn drop_branch(&mut self, branch: SpaceId) -> Result<Lsn, HistoryError>;
    /// Starts a waiting layer targeting `target`. Waiting layers do not clash until one reveals.
    fn start_layer(&mut self, layer: LayerId, target: SpaceId) -> Result<Lsn, HistoryError>;
    /// Stages a put for `key` in a waiting layer. Waiting layers do not clash until one reveals.
    fn stage_put(&mut self, layer: LayerId, key: &[u8], value: &[u8]) -> Result<Lsn, HistoryError>;
    /// Stages a delete tombstone for `key` in a waiting layer.
    fn stage_delete(&mut self, layer: LayerId, key: &[u8]) -> Result<Lsn, HistoryError>;
    /// Settles an open clash for `key` in a waiting layer.
    ///
    /// On a non-clashing key this is a no-op that still returns `Ok(new_lsn)`.
    fn settle_clash(
        &mut self,
        layer: LayerId,
        key: &[u8],
        keep_layer: bool,
    ) -> Result<Lsn, HistoryError>;
    /// Reveals a waiting layer with no open clashes.
    fn reveal_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError>;
    /// Cancels a waiting layer.
    fn cancel_layer(&mut self, layer: LayerId) -> Result<Lsn, HistoryError>;
    /// Folds `keys` from any older revealed layers and from `layer` into its target space.
    ///
    /// Ticks the LSN even on empty or unmatched key lists.
    fn fold_keys(&mut self, layer: LayerId, keys: &[Vec<u8>]) -> Result<Lsn, HistoryError>;
    /// Reads `key` in `space` at moment `at`.
    fn get_at(&self, space: SpaceId, at: Lsn, key: &[u8]) -> Result<Option<Vec<u8>>, HistoryError>;
    /// Scans `[from, to)` in `space` at moment `at`, forward or backward.
    fn scan_at(
        &self,
        space: SpaceId,
        at: Lsn,
        from: &[u8],
        to: Option<&[u8]>,
        backwards: bool,
    ) -> Result<KeyValues, HistoryError>;
}
