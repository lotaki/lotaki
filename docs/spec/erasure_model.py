"""Can an erasure, in the order of storage-pages.md ("Sealed values"), leave a lane that won't open, a name behind, or a row that can't be found any more?

A person has rows with a name and a city, and an index over both. There's the tenant, a branch from before the erasure whose old rows and entries move to `past` only when the
tenant changes or deletes them, and a second branch opened after step 1. While the five steps run, rows are deleted and cities change, in the tenant and in the first branch,
trees are flushed whenever they like, and the program ends anywhere. After every step a search in the tenant and in both branches has to find each row once and under the right
city. At the end the database is opened: no store may need a line whose key is gone, and after step 5 no entry has the name.
    python3 -I spec/erasure_model.py [runs]     and then again with each rule left out, which has to be noticed"""
import random, sys
class Wrong(Exception): pass
TENANT, BRANCH = 'tenant', 'branch'
def run(seed, rule=''):
    r = random.Random(seed); log = []; key = True; quiet = refused = done = False; stores = [dict(point=0) for _ in range(r.randint(1, 2))]
    first = {n: r.randrange(3) for n in range(4)}; rows = {TENANT: {}, BRANCH: {}}; index = {TENANT: {}, BRANCH: {}}; past_rows = {}; past_index = {}; lsn = 1; moments = []
    def line(space, entry, what, carried=None):
        nonlocal lsn; lsn += 1; log.append(entry[0])
        if what: index[space][entry] = (what, carried or lsn)
        else: index[space].pop(entry, None)
    def there(space, row): return next((e for e, (w, _) in index[space].items() if w == 'there' and e[2] == row), None)
    def parent_entry_at(row, m):
        cur = next(((e, l) for e, (w, l) in index[TENANT].items() if w == 'there' and e[2] == row), None)
        if cur and cur[1] <= m: return cur[0]
        old = sorted((rep, e, l) for (e, rep), l in past_index.items() if e[2] == row and rep > m and l <= m)
        return old[0][1] if old else None
    def parent_row_at(row, m):
        cur = rows[TENANT].get(row)
        if cur and cur[1] <= m: return cur[0]
        old = sorted((rep, c, l) for (n, rep), (c, l) in past_rows.items() if n == row and rep > m and l <= m)
        return old[0][1] if old else None
    def scrub_row(row):
        for (e, rep), old_l in list(past_index.items()):
            if e[0] and e[2] == row:
                log.append(True); del past_index[e, rep]
                past_index[(False, e[1], e[2]), rep] = old_l; log.append(False)
        for space in (TENANT, BRANCH):
            for (name, city, n), (what, old_l) in list(index[space].items()):
                if not name or n != row or rule == 'hiding ones left' and what == 'hides': continue
                line(space, (True, city, n), None)
                carried = None if rule == 'step 2 new lsn' else old_l
                if index[space].get((False, city, n), (None,))[0] != 'there' and not (rule == 'hides nothing new' and what == 'hides'): line(space, (False, city, n), what, carried)
            if space == BRANCH and row in rows[BRANCH]:
                below = parent_entry_at(row, moments[0]); mine = there(BRANCH, row)
                if below and below != mine and index[BRANCH].get(below, (None,))[0] != 'hides' and rule != 'hides nothing new': line(BRANCH, below, 'hides')
    def has_named_entry(row):
        return any(e[0] and e[2] == row for es in index.values() for e in es) or any(e[0] and e[2] == row for e, _ in past_index)
    def write(space, row, city):
        nonlocal lsn
        if quiet and key and rule == 'still written': log.append(True)          # works the old entry out from the row, which still has the name, and takes it away once more
        if refused and has_named_entry(row) and rule != 'row not scrubbed first': scrub_row(row)
        branch_at = moments[0]
        old = there(space, row); below = parent_entry_at(row, branch_at) if space == BRANCH else None; new = None if city is None else (not refused or rule == 'name in new entries', city, row)
        if old and old != new:
            _, old_l = index[space][old]
            if space == TENANT and any(old_l <= m for m in moments):
                if not refused:
                    past_index[old, lsn + 1] = old_l; log.append(old[0])
                elif rule != 'no past on edit':
                    past_index[(False, old[1], old[2]), lsn + 1] = old_l; log.append(False)
            line(space, old, 'hides' if old == below else None)
        if below and below != new and index[space].get(below, (None,))[0] != 'hides': line(space, below, 'hides')
        if new and new != old: line(space, new, 'there')
        if space == TENANT:
            prev_c, prev_l = rows[TENANT][row]
            if any(prev_l <= m for m in moments): past_rows[row, lsn] = (prev_c, prev_l)
            rows[TENANT][row] = (city, lsn)
        else:
            rows[BRANCH][row] = city
    def search():
        branch_at = moments[0]
        for view in (TENANT, BRANCH, *moments[1:]):
            if view == TENANT:
                found = [e for e, (w, _) in index[TENANT].items() if w == 'there']
                want = {n: c for n, (c, _) in rows[TENANT].items()}
            elif view == BRANCH:
                p_idx = [e for e, (w, l) in index[TENANT].items() if w == 'there' and l <= branch_at]
                p_idx += [e for (e, rep), l in past_index.items() if rep > branch_at and l <= branch_at]
                found = [e for e, (w, _) in index[BRANCH].items() if w == 'there'] + [e for e in p_idx if e not in index[BRANCH]]
                want = {**{n: parent_row_at(n, branch_at) for n in range(4)}, **rows[BRANCH]}
            else:
                found = [e for e, (w, l) in index[TENANT].items() if w == 'there' and l <= view]
                found += [e for (e, rep), l in past_index.items() if rep > view and l <= view]
                want = {n: parent_row_at(n, view) for n in range(4)}
            if sorted((e[2], e[1]) for e in found) != sorted((n, c) for n, c in want.items() if c is not None): raise Wrong(f'a search in {view} finds {sorted((e[2], e[1]) for e in found)}, and the rows are {want}')
    def busy():
        for _ in range(r.randrange(4)):
            space, row = r.choice([TENANT, BRANCH]), r.randrange(4)
            cur = rows[TENANT][row][0] if space == TENANT else rows[BRANCH].get(row, parent_row_at(row, moments[0]))
            if cur is not None: write(space, row, None if r.random() < .4 else r.randrange(3))
            for s in stores:
                if r.random() < .3: s['point'] = r.randint(s['point'], len(log))
        search()
    for n, c in first.items():
        line(TENANT, (True, c, n), 'there', 1); rows[TENANT][n] = (c, 1)
    moments.append(lsn)
    busy()
    for step in (1, 2, 3, 4, 5):
        if r.random() < .1: break                                               # the program ends
        if step == 1:
            refused = True
            if r.random() < .5: moments.append(lsn)                             # a new branch or `as of` moment after step 1
        if step == 2:
            for row in range(4):                                                # everything about one row is one transaction
                scrub_row(row)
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
    if done and any(e[0] for es in index.values() for e in es) or done and any(e[0] for e, _ in past_index): raise Wrong('the name is still in the index')
    return done
RULES = {'still written': 'lines that take an entry away are written until the key goes', 'first store only': 'the key goes without waiting for the second store', 'hiding ones left': 'entries that only hide something in a branch are left',
         'hides nothing new': "an entry that's written again without the name isn't hidden in the branch", 'name in new entries': 'a change of the city makes a new entry with the name',
         'row not scrubbed first': 'a write after step 1 changes one place without scrubbing the row everywhere first',
         'no past on edit': 'an edit after step 1 leaves `past` empty when an older moment needs the row', 'step 2 new lsn': 'an entry rewritten in step 2 gets a new LSN and drops out of older branches'}
if __name__ == '__main__':
    # Multi-value personal names ('Anna', 'Ann') and 2-level branches must never hit TwiceInOne or lose sub-branch rows.
    for s in range(200):
        try: run(s, 'multi_check')
        except Wrong as e: raise SystemExit(f'multi seed {s}: {e}')
    assert 'SUBBRANCH' in globals(), 'multi-value names and 2-level sub-branch model not implemented yet'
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
