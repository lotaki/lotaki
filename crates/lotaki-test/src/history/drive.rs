//! Seeded random driver comparing a [`HistoryTarget`] against [`HistoryOracle`].

use super::{HistoryDriveConfig, HistoryOracle, HistoryTarget, LayerId, LayerState, SpaceId};
use crate::model::SplitMix64;
use lotaki_store::Lsn;
use std::collections::BTreeSet;
use std::fmt::Debug;

#[derive(Clone, Copy)]
enum Action {
    Put,
    Delete,
    Branch,
    HistoryWindow,
    Layer,
}

fn check_eq<T: PartialEq + Debug>(seed: u64, step: usize, op: &str, got: &T, want: &T) {
    assert!(
        got == want,
        "drive_history mismatch (seed={seed}, step={step}, op={op}): got {got:?}, want {want:?}"
    );
}

/// Drives `target` and [`HistoryOracle`] side by side through `cfg.steps` seeded operations.
pub fn drive_history(seed: u64, cfg: HistoryDriveConfig, target: &mut dyn HistoryTarget) {
    let keys = (0..cfg.key_pool)
        .map(|i| {
            if i == 0 {
                Vec::new()
            } else {
                format!("k{i:02}").into_bytes()
            }
        })
        .collect();
    let actions = build_actions(cfg);
    let mut driver = Driver {
        seed,
        step: 0,
        rng: SplitMix64::new(seed),
        oracle: HistoryOracle::new(),
        next_id: 1,
        keys,
        roots: Vec::new(),
        branches: Vec::new(),
        layers: Vec::new(),
    };
    for _ in 0..cfg.tenants {
        let id = SpaceId(driver.fresh_id());
        let want = driver.oracle.create_tenant(id);
        let got = target.create_tenant(id);
        check_eq(seed, 0, "create_tenant", &got, &want);
        driver.roots.push(id);
    }
    for step in 0..cfg.steps {
        driver.step = step;
        driver.run_step(&actions, target);
        if step % 20 == 0 {
            driver.verify(target, None);
        }
    }
    driver.verify(target, None);
}

fn build_actions(cfg: HistoryDriveConfig) -> Vec<Action> {
    let mut actions = vec![
        Action::Put,
        Action::Put,
        Action::Put,
        Action::Put,
        Action::Put,
        Action::Delete,
        Action::Delete,
    ];
    if cfg.branches {
        actions.extend([Action::Branch, Action::Branch, Action::Branch]);
    }
    if cfg.history_window {
        actions.extend([Action::HistoryWindow, Action::HistoryWindow]);
    }
    if cfg.layers {
        actions.extend([
            Action::Layer,
            Action::Layer,
            Action::Layer,
            Action::Layer,
            Action::Layer,
            Action::Layer,
        ]);
    }
    actions
}

struct Driver {
    seed: u64,
    step: usize,
    rng: SplitMix64,
    oracle: HistoryOracle,
    next_id: u64,
    keys: Vec<Vec<u8>>,
    roots: Vec<SpaceId>,
    branches: Vec<SpaceId>,
    layers: Vec<LayerId>,
}

impl Driver {
    fn fresh_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn pick_space(&mut self) -> SpaceId {
        let idx = self.rng.below(self.roots.len() + self.branches.len());
        *self
            .roots
            .get(idx)
            .unwrap_or_else(|| &self.branches[idx - self.roots.len()])
    }

    fn pick_key(&mut self, hot: usize) -> Vec<u8> {
        let span = if self.rng.chance(3, 4) {
            self.keys.len().min(hot)
        } else {
            self.keys.len()
        };
        self.keys[self.rng.below(span)].clone()
    }

    fn pick_value(&mut self) -> Vec<u8> {
        format!("v{}_{}", self.step, self.rng.below(100)).into_bytes()
    }

    fn run_step(&mut self, actions: &[Action], target: &mut dyn HistoryTarget) {
        if self.roots.is_empty() || self.keys.is_empty() {
            return;
        }
        let action = actions[self.rng.below(actions.len())];
        match action {
            Action::Put => {
                let (space, key, value) = (self.pick_space(), self.pick_key(6), self.pick_value());
                let want = self.oracle.put(space, &key, &value);
                let got = target.put(space, &key, &value);
                check_eq(self.seed, self.step, "put", &got, &want);
            }
            Action::Delete => {
                let (space, key) = (self.pick_space(), self.pick_key(6));
                let want = self.oracle.delete(space, &key);
                let got = target.delete(space, &key);
                check_eq(self.seed, self.step, "delete", &got, &want);
            }
            Action::Branch => self.run_branch_step(target),
            Action::HistoryWindow => self.run_history_step(target),
            Action::Layer => self.run_layer_step(target),
        }
    }

    fn run_branch_step(&mut self, target: &mut dyn HistoryTarget) {
        if self.branches.is_empty() || self.rng.chance(2, 3) {
            let parent = if !self.branches.is_empty() && self.rng.chance(3, 4) {
                self.branches[self.branches.len() - 1]
            } else {
                self.pick_space()
            };
            let start = if self.rng.chance(1, 8) {
                Lsn(self.oracle.lsn().0 + 1)
            } else {
                let kept = self.oracle.kept_moments(parent).expect("live parent");
                kept[self.rng.below(kept.len())]
            };
            let id = SpaceId(self.fresh_id());
            let want = self.oracle.branch(id, parent, start);
            let got = target.branch(id, parent, start);
            check_eq(self.seed, self.step, "branch", &got, &want);
            if want.is_ok() {
                self.branches.push(id);
            }
            return;
        }
        if self.rng.chance(1, 6) {
            let root = self.roots[self.rng.below(self.roots.len())];
            let want = self.oracle.drop_branch(root);
            let got = target.drop_branch(root);
            check_eq(self.seed, self.step, "drop_branch", &got, &want);
            return;
        }
        let with_layers: Vec<usize> = self
            .branches
            .iter()
            .enumerate()
            .filter_map(|(idx, id)| {
                (!self.oracle.spaces[id].active_layers.is_empty()).then_some(idx)
            })
            .collect();
        let idx = if !with_layers.is_empty() && self.rng.chance(1, 2) {
            with_layers[self.rng.below(with_layers.len())]
        } else {
            self.rng.below(self.branches.len())
        };
        let id = self.branches[idx];
        let want = self.oracle.drop_branch(id);
        let got = target.drop_branch(id);
        check_eq(self.seed, self.step, "drop_branch", &got, &want);
        if want.is_ok() {
            self.branches.swap_remove(idx);
        }
    }

    fn run_history_step(&mut self, target: &mut dyn HistoryTarget) {
        let root = self.roots[self.rng.below(self.roots.len())];
        let now = self.oracle.lsn().0;
        let (oldest_kept, floor) = {
            let space = &self.oracle.spaces[&root];
            (space.oldest_kept, space.floor.0)
        };
        let reach = if self.rng.chance(1, 8) {
            Some(Lsn(now + 1))
        } else {
            match self.rng.below(6) {
                0 => None,
                1 if floor > 0 => Some(Lsn(self.rng.next_u64() % floor)),
                _ if oldest_kept.is_none() => Some(Lsn(now)),
                _ => Some(Lsn(floor + self.rng.next_u64() % (now - floor + 1))),
            }
        };
        let want = self.oracle.set_history_reach(root, reach);
        let got = target.set_history_reach(root, reach);
        check_eq(self.seed, self.step, "set_history_reach", &got, &want);
    }

    fn run_layer_step(&mut self, target: &mut dyn HistoryTarget) {
        if self.layers.is_empty() || self.rng.chance(1, 5) {
            let target_space = if !self.layers.is_empty() && self.rng.chance(2, 3) {
                let idx = self.rng.below(self.layers.len());
                self.oracle.layers[&self.layers[idx]].target
            } else {
                self.pick_space()
            };
            let id = LayerId(self.fresh_id());
            let want = self.oracle.start_layer(id, target_space);
            let got = target.start_layer(id, target_space);
            check_eq(self.seed, self.step, "start_layer", &got, &want);
            if want.is_ok() {
                self.layers.push(id);
            }
            return;
        }
        let idx = self.rng.below(self.layers.len());
        let id = self.layers[idx];
        let state = self.oracle.layers[&id].state;
        if let LayerState::Revealed(self_rev) = state {
            if self.rng.chance(1, 6) {
                let want = self.oracle.cancel_layer(id);
                let got = target.cancel_layer(id);
                check_eq(self.seed, self.step, "cancel_layer", &got, &want);
            } else {
                self.run_fold_step(id, self_rev, target);
            }
            return;
        }
        match self.rng.below(6) {
            0 | 1 => {
                let (key, value) = (self.pick_key(4), self.pick_value());
                let want = self.oracle.stage_put(id, &key, &value);
                let got = target.stage_put(id, &key, &value);
                check_eq(self.seed, self.step, "stage_put", &got, &want);
            }
            2 => {
                let key = self.pick_key(4);
                let want = self.oracle.stage_delete(id, &key);
                let got = target.stage_delete(id, &key);
                check_eq(self.seed, self.step, "stage_delete", &got, &want);
            }
            3 => {
                let clashes: Vec<Vec<u8>> =
                    self.oracle.layers[&id].clashes.iter().cloned().collect();
                let key = if !clashes.is_empty() && self.rng.chance(4, 5) {
                    clashes[self.rng.below(clashes.len())].clone()
                } else {
                    self.pick_key(4)
                };
                let keep = self.rng.chance(1, 2);
                let want = self.oracle.settle_clash(id, &key, keep);
                let got = target.settle_clash(id, &key, keep);
                check_eq(self.seed, self.step, "settle_clash", &got, &want);
            }
            4 => {
                let want = self.oracle.reveal_layer(id);
                let got = target.reveal_layer(id);
                check_eq(self.seed, self.step, "reveal_layer", &got, &want);
                if want.is_ok() && self.oracle.layers[&id].state == LayerState::Folded {
                    self.layers.swap_remove(idx);
                }
            }
            _ if self.rng.chance(1, 6) => {
                let want = self.oracle.fold_keys(id, &[]);
                let got = target.fold_keys(id, &[]);
                check_eq(self.seed, self.step, "fold_keys", &got, &want);
            }
            _ => {
                let want = self.oracle.cancel_layer(id);
                let got = target.cancel_layer(id);
                check_eq(self.seed, self.step, "cancel_layer", &got, &want);
                self.layers.swap_remove(idx);
            }
        }
    }

    fn run_fold_step(&mut self, id: LayerId, self_rev: Lsn, target: &mut dyn HistoryTarget) {
        let space = self.oracle.layers[&id].target;
        let held: Vec<Vec<u8>> = self.oracle.layers[&id].entries.keys().cloned().collect();
        let older_only: Vec<Vec<u8>> = self
            .oracle
            .revealed_layers(space, self_rev)
            .filter(|&(_, rev, _)| rev < self_rev)
            .flat_map(|(_, _, other)| other.entries.keys())
            .filter(|key| !self.oracle.layers[&id].entries.contains_key(*key))
            .cloned()
            .collect();
        let keys_to_fold = if !older_only.is_empty() && self.rng.chance(1, 3) {
            vec![older_only[self.rng.below(older_only.len())].clone()]
        } else if self.rng.chance(1, 4) {
            Vec::new()
        } else if self.rng.chance(1, 2) {
            vec![held[self.rng.below(held.len())].clone()]
        } else {
            held
        };
        let older_ids: Vec<LayerId> = self
            .oracle
            .revealed_layers(space, self_rev)
            .filter(|&(_, rev, _)| rev < self_rev)
            .map(|(other_id, _, _)| other_id)
            .collect();
        let want = self.oracle.fold_keys(id, &keys_to_fold);
        let got = target.fold_keys(id, &keys_to_fold);
        check_eq(self.seed, self.step, "fold_keys", &got, &want);
        for old_id in older_ids {
            if self.oracle.layers[&old_id].state == LayerState::Folded {
                let want_done = self.oracle.fold_keys(old_id, &[]);
                let got_done = target.fold_keys(old_id, &[]);
                check_eq(self.seed, self.step, "fold_keys", &got_done, &want_done);
            }
        }
        self.layers.retain(|lid| {
            matches!(
                self.oracle.layers[lid].state,
                LayerState::Waiting | LayerState::Revealed(_)
            )
        });
        self.verify(target, Some(space));
    }

    fn verify(&mut self, target: &dyn HistoryTarget, only: Option<SpaceId>) {
        if self.roots.is_empty() || self.keys.is_empty() {
            return;
        }
        let now = self.oracle.lsn();
        let spaces: Vec<SpaceId> = only.map_or_else(
            || self.roots.iter().chain(&self.branches).copied().collect(),
            |space| vec![space],
        );
        if only.is_none() {
            let probe_space = spaces[self.rng.below(spaces.len())];
            let future = Lsn(now.0 + 1);
            let key = &self.keys[self.rng.below(self.keys.len())];
            let want_get = self.oracle.get_at(probe_space, future, key);
            let got_get = target.get_at(probe_space, future, key);
            check_eq(self.seed, self.step, "get_at", &got_get, &want_get);
            let want_scan = self.oracle.scan_at(probe_space, future, &[], None, false);
            let got_scan = target.scan_at(probe_space, future, &[], None, false);
            check_eq(self.seed, self.step, "scan_at", &got_scan, &want_scan);
        }
        for space in spaces {
            let moments =
                if only.is_some() {
                    BTreeSet::from([now])
                } else {
                    let kept = self.oracle.kept_moments(space).expect("live space");
                    let mut set = BTreeSet::from([kept[0], now]);
                    set.extend(self.oracle.spaces.values().filter_map(|child| {
                        child.parent.filter(|&(p, _)| p == space).map(|(_, s)| s)
                    }));
                    set.insert(kept[self.rng.below(kept.len())]);
                    set
                };
            for moment in moments {
                let key = &self.keys[self.rng.below(self.keys.len())];
                let want_get = self.oracle.get_at(space, moment, key);
                let got_get = target.get_at(space, moment, key);
                check_eq(self.seed, self.step, "get_at", &got_get, &want_get);
                let rev = self.rng.chance(1, 2);
                let from_open = if only.is_some() || self.rng.chance(1, 2) {
                    &[][..]
                } else {
                    self.keys[self.rng.below(self.keys.len())].as_slice()
                };
                let want_open = self.oracle.scan_at(space, moment, from_open, None, rev);
                let got_open = target.scan_at(space, moment, from_open, None, rev);
                check_eq(self.seed, self.step, "scan_at", &got_open, &want_open);
                if only.is_none() {
                    let lo = self.rng.below(self.keys.len());
                    let hi = self.rng.below(self.keys.len());
                    let from = self.keys[lo].as_slice();
                    let to = Some(self.keys[hi].as_slice());
                    let want_bnd = self.oracle.scan_at(space, moment, from, to, !rev);
                    let got_bnd = target.scan_at(space, moment, from, to, !rev);
                    check_eq(self.seed, self.step, "scan_at", &got_bnd, &want_bnd);
                }
            }
        }
    }
}
