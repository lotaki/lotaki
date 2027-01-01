"""Can an erasure, in the order of storage-pages.md ("Sealed values"), leave a lane that won't open, a name behind, a `TwiceInOne` clash, or a row that can't be found any more?

A person has rows with up to two distinct personal names ("Anna" and "Ann") and a city, and an index over both. There's the tenant, a branch from before the erasure whose old rows and
entries move to `past` only when the tenant changes or deletes them, a sub-branch opened from that branch, and another `as of` moment opened after step 1. While the five steps run, rows
are edited (changing names, clearing a name, changing cities) and deleted in the tenant, the branch and the sub-branch, trees flush whenever they like, and the program ends anywhere.
Every transaction is checked for `TwiceInOne` (touching no key twice) and `current.lsn >= past.replaced_at`, and after every step a search in the tenant, both branches and every moment
has to find each row once and under the right city. At the end the database is opened: no store may need a line whose key is gone, and after step 5 no entry has either name.
    python3 -I spec/erasure_model.py [runs]     and then again with each rule left out, which has to be noticed"""
import random, sys
class Wrong(Exception): pass
TENANT, BRANCH, SUBBRANCH = 'tenant', 'branch', 'subbranch'
NAMES = ('Anna', 'Ann')
END = 1 << 47

def run(seed, rule=''):
    r = random.Random(seed); log = []; key = True; quiet = refused = done = False; stores = [dict(point=0) for _ in range(r.randint(1, 2))]
    rows = {TENANT: {}, BRANCH: {}, SUBBRANCH: {}}; index = {TENANT: {}, BRANCH: {}, SUBBRANCH: {}}
    past_rows = {}; past_index = {}; lsn = 1; parent = {}; extra_moments = []; tx_keys = None

    def begin_tx():
        nonlocal lsn, tx_keys; lsn += 1; tx_keys = set()
    def touch(kind, k, sealed):
        if tx_keys is not None:
            if (kind, k) in tx_keys: raise Wrong(f'TwiceInOne on {kind} {k}')
            tx_keys.add((kind, k))
        log.append(bool(sealed))
    def put_idx(space, entry, what, at_lsn):
        old = index[space].get(entry)
        touch('idx', (space, entry), entry[0] in NAMES or (old and entry[0] in NAMES))
        if what: index[space][entry] = (what, at_lsn)
        else: index[space].pop(entry, None)
    def put_past_idx(space, entry, rep, what, at_lsn):
        touch('past', (space, entry, rep), entry[0] in NAMES)
        if what: past_index[space, entry, rep] = (what, at_lsn)
        else: past_index.pop((space, entry, rep), None)

    def moments_of(space):
        ms = [m for p, m in parent.values() if p == space]
        return ms + extra_moments if space == TENANT else ms

    def own_row(space, row, m):
        cur = rows[space].get(row)
        if cur and cur[1] <= m: return cur
        if m >= lsn: return None
        later = sorted((rep, v, fl) for (sp, n, rep), (v, fl) in past_rows.items() if sp == space and n == row and rep > m)
        return (later[0][1], later[0][2]) if later and later[0][2] <= m and later[0][1] != 'inh' else None

    def see_row(space, row, m=END):
        while True:
            v = own_row(space, row, m)
            if v is not None: return v[0]
            if space not in parent: return None
            space, start = parent[space]; m = min(m, start)

    def under_row(space, row):
        return space in parent and see_row(parent[space][0], row, parent[space][1]) is not None

    def own_idx(space, entry, m):
        cur = index[space].get(entry)
        if cur and cur[1] <= m: return cur[0]
        if m >= lsn: return None
        later = sorted((rep, w, fl) for (sp, e, rep), (w, fl) in past_index.items() if sp == space and e == entry and rep > m)
        return later[0][1] if later and later[0][2] <= m else None

    def see_idx(space, entry, m=END):
        while True:
            w = own_idx(space, entry, m)
            if w is not None: return w == 'there'
            if space not in parent: return False
            space, start = parent[space]; m = min(m, start)

    def there(space, row):
        return next((e for e, (w, _) in index[space].items() if w == 'there' and e[2] == row), None)

    def under_idx(space, entry):
        return space in parent and see_idx(parent[space][0], entry, parent[space][1])

    def row_versions(space, row):
        old = [(fl, rep, v) for (sp, n, rep), (v, fl) in past_rows.items() if sp == space and n == row and v != 'inh']
        cur = rows[space].get(row)
        return sorted(old + ([(cur[1], None, cur[0])] if cur else []), key=lambda x: x[0])

    def has_named_entry(row):
        return any(e[0] in NAMES and e[2] == row for es in index.values() for e in es) or any(e[0] in NAMES and e[2] == row for _, e, _ in past_index)

    def scrub_row(row):
        if rule == 'in place collapse':
            for (sp, e, rep), (w, old_l) in list(past_index.items()):
                if e[0] in NAMES and e[2] == row:
                    put_past_idx(sp, e, rep, None, 0)
                    put_past_idx(sp, ('', e[1], e[2]), rep, w, old_l)
            for space in (TENANT, BRANCH, SUBBRANCH):
                for e, (w, old_l) in list(index[space].items()):
                    if e[0] in NAMES and e[2] == row:
                        if rule == 'hiding ones left' and w == 'hides': continue
                        put_idx(space, e, None, 0)
                        put_idx(space, ('', e[1], e[2]), w, old_l)
            return
        clean_name = lambda nm: '' if nm in NAMES else nm
        for space in (TENANT, BRANCH, SUBBRANCH):
            if space not in parent and space != TENANT: continue
            below = None
            if space in parent:
                bv = see_row(parent[space][0], row, parent[space][1])
                if bv is not None: below = (clean_name(bv[0]), bv[1], row)
            by = {}
            for a, u, val in row_versions(space, row):
                mine = None if val is None else (clean_name(val[0]), val[1], row)
                if mine is not None: by.setdefault(mine, []).append((a, u, 'there'))
                if below is not None and below != mine and rule != 'hides nothing new':
                    by.setdefault(below, []).append((a, u, 'hides'))
            want_cur, want_past = {}, {}
            ms = moments_of(space)
            for entry, raw_vs in by.items():
                merged = []
                for a, u, kind in sorted(raw_vs, key=lambda x: x[0]):
                    if merged and merged[-1][1] == a and merged[-1][2] == kind:
                        merged[-1] = (merged[-1][0], u, kind)
                    else:
                        merged.append((a, u, kind))
                for a, u, kind in merged:
                    if u is None:
                        want_cur[entry] = (kind, lsn if rule == 'step 2 new lsn' else a)
                    elif any(a <= m < u for m in ms):
                        want_past[entry, u] = (kind, a)
            for (sp, e, rep), (w, old_l) in list(past_index.items()):
                if sp != space or e[2] != row: continue
                if rule == 'hiding ones left' and e[0] in NAMES and w == 'hides': continue
                if (e, rep) not in want_past: put_past_idx(space, e, rep, None, 0)
            for (e, rep), (w, a) in want_past.items():
                if past_index.get((space, e, rep)) != (w, a): put_past_idx(space, e, rep, w, a)
            for e, (w, old_l) in list(index[space].items()):
                if e[2] != row: continue
                if rule == 'hiding ones left' and e[0] in NAMES and w == 'hides': continue
                if e not in want_cur: put_idx(space, e, None, 0)
            for e, (w, a) in want_cur.items():
                if index[space].get(e) != (w, a): put_idx(space, e, w, a)

    def write(space, row, new_val):
        if refused and has_named_entry(row) and rule != 'row not scrubbed first':
            begin_tx()
            scrub_row(row)
            if rule != 'same tx scrub': begin_tx()
        else:
            begin_tx()
        if quiet and key and rule == 'still written':
            cur_v = see_row(space, row)
            if cur_v and cur_v[0] in NAMES: log.append(True)
        idx_val = None if new_val is None else ('' if (refused and rule != 'name in new entries' and new_val[0] in NAMES) else new_val[0], new_val[1], row)
        old_e = there(space, row)
        below_e = None
        if space in parent:
            p_sp, p_m = parent[space]
            all_e = {e for es in index.values() for e in es if e[2] == row} | {e for _, e, _ in past_index if e[2] == row}
            below_e = next((e for e in all_e if see_idx(p_sp, e, p_m)), None)
        ms = moments_of(space)
        changes = {}
        if old_e and old_e != idx_val:
            changes[old_e] = 'hides' if old_e == below_e else None
        if below_e and below_e != idx_val and index[space].get(below_e, (None,))[0] != 'hides':
            changes[below_e] = 'hides'
        if idx_val and idx_val != old_e:
            changes[idx_val] = 'there'
        for e, target_kind in changes.items():
            prev = index[space].get(e)
            if prev and any(prev[1] <= m < lsn for m in ms):
                saved_e = ('', e[1], e[2]) if (refused and e[0] in NAMES) else e
                if not (refused and rule == 'no past on edit'):
                    if past_index.get((space, saved_e, lsn)) != prev:
                        put_past_idx(space, saved_e, lsn, prev[0], prev[1])
            if prev != (target_kind, lsn):
                put_idx(space, e, target_kind, lsn)
        prev_r = rows[space].get(row)
        if prev_r and any(prev_r[1] <= m < lsn for m in ms):
            past_rows[space, row, lsn] = (prev_r[0], prev_r[1])
        elif not prev_r and space != TENANT and under_row(space, row) and ms:
            past_rows[space, row, lsn] = ('inh', lsn)
        if new_val is None and space == TENANT:
            rows[TENANT][row] = (None, lsn)
        else:
            rows[space][row] = (new_val, lsn)

    def check():
        for sp, es in index.items():
            for e, (_, cur_l) in es.items():
                bad = [rep for (sp2, e2, rep) in past_index if sp2 == sp and e2 == e and cur_l < rep]
                if bad: raise Wrong(f'{sp} {e} carries LSN {cur_l} below past {bad}')
        all_e = sorted({e for es in index.values() for e in es} | {e for _, e, _ in past_index})
        views = [(TENANT, END), (BRANCH, END)] + ([(SUBBRANCH, END)] if SUBBRANCH in parent else []) + [(TENANT, m) for m in extra_moments]
        for sp, m in views:
            found = [e for e in all_e if see_idx(sp, e, m)]
            want = {n: see_row(sp, n, m) for n in range(4)}
            got_pairs = sorted((e[2], e[1]) for e in found)
            want_pairs = sorted((n, v[1]) for n, v in want.items() if v is not None)
            if got_pairs != want_pairs:
                raise Wrong(f'a search in {sp}@{m} finds {got_pairs}, and the rows are {want}')

    def pick_val(cur):
        if r.random() < .35: return None
        if refused: nm = cur[0] if r.random() < .7 else ''
        else: nm = r.choice(['Anna', 'Ann', ''])
        return (nm, r.randrange(3))

    def busy():
        spaces = [TENANT, BRANCH] + ([SUBBRANCH] if SUBBRANCH in parent else [])
        for _ in range(r.randrange(4)):
            space, row = r.choice(spaces), r.randrange(4)
            cur = see_row(space, row)
            if cur is not None:
                write(space, row, pick_val(cur))
            if SUBBRANCH not in parent and space == BRANCH and r.random() < .35:
                parent[SUBBRANCH] = (BRANCH, lsn)
            for s in stores:
                if r.random() < .3: s['point'] = r.randint(s['point'], len(log))
        check()

    begin_tx()
    for n in range(4):
        nm = r.choice(NAMES); c = r.randrange(3)
        put_idx(TENANT, (nm, c, n), 'there', lsn); rows[TENANT][n] = ((nm, c), lsn)
    parent[BRANCH] = (TENANT, lsn)
    busy()
    if SUBBRANCH not in parent and r.random() < .5:
        parent[SUBBRANCH] = (BRANCH, lsn)
        busy()
    for step in (1, 2, 3, 4, 5):
        if r.random() < .1: break
        if step == 1:
            refused = True
            if r.random() < .5: extra_moments.append(lsn)
        if step == 2:
            for row in range(4):
                begin_tx()
                scrub_row(row)
                check()
                busy()
            quiet = True
        if step == 3:
            last = max([i for i, sealed in enumerate(log, 1) if sealed], default=0)
            for s in stores[:1] if rule == 'first store only' else stores: s['point'] = max(s['point'], last)
        if step == 4: key = False
        if step == 5: done = True
        busy()
    for n, s in enumerate(stores, 1):
        if not key and any(log[s['point']:]): raise Wrong(f'store {n} needs line {s["point"] + log[s["point"]:].index(True) + 1}, and its key is gone')
    if done and (any(e[0] in NAMES for es in index.values() for e in es) or any(e[0] in NAMES for _, e, _ in past_index)):
        raise Wrong('the name is still in the index')
    return done

RULES = {
    'still written': 'lines that take an entry away are written until the key goes',
    'first store only': 'the key goes without waiting for the second store',
    'hiding ones left': 'entries that only hide something in a branch are left',
    'hides nothing new': "an entry that's written again without the name isn't hidden in the branch",
    'name in new entries': 'a change of the city makes a new entry with the name',
    'row not scrubbed first': 'a write after step 1 changes one place without scrubbing the row everywhere first',
    'no past on edit': 'an edit after step 1 leaves `past` empty when an older moment needs the row',
    'step 2 new lsn': 'an entry rewritten in step 2 gets a new LSN and drops out of older branches',
    'in place collapse': 'rewriting two distinct personal values in place collides or drops sub-branch rows',
    'same tx scrub': 'scrubbing and editing a row in one transaction and not in two transactions of one group hits TwiceInOne',
}
if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 20_000; done = 0
    for s in range(n):
        try: done += run(s)
        except Wrong as e: raise SystemExit(f'seed {s}: {e}')
    print(f'{n} erasures, {done} of them to the end. Every store opened, every row was found once and under the right city, and no entry with the name was left')
    for rule, why in RULES.items():
        for s in range(n):
            try: run(s, rule)
            except Wrong as e: print(f'{why}: noticed in run {s}: {str(e)[:130]}'); break
        else: raise SystemExit(f'{why}: NOT NOTICED')
