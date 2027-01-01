"""Can searches go wrong, or a name stay behind, while the search entries of erased people are replaced a few rows at a time? See "How a key goes" in storage-pages.md.

A row has a name and nicknames sealed with Ann's key, a mate sealed with Bob's, and a city. Row 4's name is nobody's: it can be the same as Ann's, and stays. There are indexes over
name, mate and city and over the nicknames, and unique rules over the name and over name and city. There's a tenant with branches, also from each other, waiting imports that are revealed
and then folded in row by row, and history that's on or off and reaches back less and less. Old versions that no moment needs are freed some time later. Both people are erased, the second
one while the pass for the first is under way. The pass goes round and round over the rows, can stop in the middle, and everything can be restored from a backup in between.
Nobody here may look at everything that's stored. A writer knows the row, its version before, and what stands under the keys it touches. The pass knows the versions of a row that are
still kept, and what stands under the keys that they make. After every transaction, every search in every space and at every moment that can be read is compared with the rows.
Simpler than the real thing: a live write that would clash with a waiting import isn't made (overlapping imports do clash and get settled), hook re-runs do not rewrite indexed/unique columns directly, and key files / second stores live in key_model.py.
    python3 -I spec/scrub_model.py [runs] [first seed]     and then again with each rule left out, which has to be noticed"""
import multiprocessing, random, sys
class Wrong(Exception): pass
ROWS, T, END, CITIES, ANN = range(5), 0, 1 << 60, ('Berlin', 'Rome'), ('Ann', 'Anna'); NOW = END - 1            # an import has no moment of its own: below it is what's there now
def strip(row, v, gone):
    a, b, nicks, city = v
    return (None if 'ann' in gone and row != 4 else a, None if 'bob' in gone else b, () if 'ann' in gone and row != 4 else nicks, city)
def sealed(k, row):
    """whose keys an entry's line is sealed with"""
    kind, x = k
    return ({'ann'} if row != 4 and x[0] is not None else set()) | ({'bob'} if kind == 'pair' and x[1] is not None else set())
def emptied(k, row, gone):
    """is a column empty here that's being erased? Then versions with a name and without one can meet in this key, and each version has an entry of its own"""
    kind, x = k
    return kind == 'pair' and ('ann' in gone and row != 4 and x[0] is None or 'bob' in gone and x[1] is None)
class Lane:
    def __init__(s, r, rule):
        s.r, s.rule, s.lsn, s.history, s.hot, s.reach = r, rule, 1, r.random() < .4, r.random() < .5, 1; s.narrow = r.choice(['ann', 'ann', 'bob', 'both']) if r.random() < .35 else None; s.loads = r.random() < .25      # loads: import after import. narrow: few rows and values, so entries meet all the time
        s.rows = {}; s.starts = {}; s.now = {}; s.past = {}; s.spaces = 0       # rows: (space, row) to its versions [from, until, value, moment it's filed under]. now: (space, key) to (what, row, LSN, note). past: (space, key, replaced at)
        s.order = set(); s.dying = set(); s.shown = {}                          # order: (space, moment, key, replaced at). dying: moments nobody reads any more, with things still filed under them. shown: revealed imports, to (space below, LSN of the reveal)
        s.wants = None; s.owed = False                                          # wants: an import whose reveal waits only for rows on the list. owed: one was revealed, and the pass hasn't taken a row since
        s.settled = {}; s.hook_keys = {}; s.hook_home_keys = {}; s.hook_deps = {}; s.hook_total_gen = {}; s.copied = {}     # settled: (layer, row) LSN settled at. hook_*/copied: opened keys, deps, total gens and unsealed hook copies per staged row
        s.erased = set(); s.home_erased = set(); s.tenant_gen = 0; s.home_gen = 0; s.quiet = set(); s.passed = {row: frozenset() for row in ROWS}; s.listed = {}        # listed: a row that's being worked on, with the people that count as erased in it
    # rows
    def entries(s, row, v, gone):
        if v is None: return set()
        a, b, nicks, city = strip(row, v, gone)
        return {('pair', (a, b, city, row))} | {('nick', (n, row)) for n in nicks} | ({('a!', (a,)), ('ac!', (a, city))} if a is not None or s.rule == 'empty in unique' else set())
    def over(s, space, m, under=END): return [l for l, (p, at) in sorted(s.shown.items(), key=lambda x: -x[1][1]) if p == space and at <= m and at < under]       # revealed imports, the newest first
    def version(s, space, row, m, under=END):
        for l in s.over(space, m, under):
            if (l, row) in s.rows: return [s.shown[l][1], None, s.rows[l, row][-1][2], None]
        return s.own(space, row, m)
    def own(s, space, row, m): return next((v for v in s.rows.get((space, row), ()) if v[0] <= m < (v[1] or END)), None)
    def at(s, space, row, m):
        v = s.version(space, row, m)
        return v[2] if v else None if space == T else s.below(space, row)
    def below(s, space, row):
        if space in s.shown: p, at = s.shown[space]; v = s.version(p, row, NOW, at); return v[2] if v else None if p == T else s.below(p, row)
        return s.at(s.starts[space][0], row, s.starts[space][1])
    def moments(s, space): return {m for p, m in s.starts.values() if p == space and m != NOW} | ({*range(s.reach, s.lsn)} if s.history and space == T else set())
    def newest(s, space, a, b): return max((m for m in s.moments(space) if a <= m < b), default=None)
    def waiting(s, space): return [l for l, (p, m) in sorted(s.starts.items()) if p == space and m == NOW]
    def clashed(s, l):
        p = s.starts[l][0]; idx = 0 if s.rule == 'clashed uses oldest version LSN' else -1
        return [row for row in ROWS if (l, row) in s.rows and any((x, row) in s.rows and max(s.rows[l, row][idx][0], s.settled.get((l, row), 0)) < at for x, (p2, at) in s.shown.items() if p2 == p)]
    def stale(s, l): return bool(s.clashed(l))                                  # it changed a row before another import that has it too was revealed, and hasn't settled that clash yet
    def settle(s, l, keep=True, rows=None):
        """settles open row clashes on waiting import `l`. `keep=True` refuses any row colliding on a unique key; `keep=False` drops the row, sweeps all entries/marks referencing it, and rebuilds remaining rows"""
        if l not in s.starts or s.starts[l][1] != NOW: return
        targets = [row for row in s.clashed(l) if rows is None or row in rows]
        if not keep:
            for row in targets:
                s.lsn += 1
                s.rows.pop((l, row), None)
                for d in (s.settled, s.hook_keys, s.hook_home_keys, s.hook_deps, s.hook_total_gen, s.copied): d.pop((l, row), None)
                drop_keys = [k for (sp, k), e in list(s.now.items()) if sp == l and s.mine(k, e, row) and (e[0] != 'hides' or s.rule != 'clash settled drop leaves transferred marks')]
                s.put([(0, (l, k), None) for k in drop_keys])
            for r2 in ROWS:
                if (l, r2) not in s.rows: continue
                rv = s.rows[l, r2][-1][2]; desired = s.stands(l, r2, rv, s.gone(r2))
                old_keys = [k for (sp, k), e in list(s.now.items()) if sp == l and s.mine(k, e, r2)]
                s.put([(0, (l, k), None) for k in old_keys if k not in desired])
                for k, w in desired.items():
                    cur = s.now.get((l, k))
                    if cur and not s.mine(k, cur, r2) and w != 'there': continue
                    if not (cur and cur[0] == w and s.mine(k, cur, r2)):
                        s.put([(0, (l, k), (w, r2, s.lsn, None))])
            return
        for row in targets:
            v = s.rows[l, row][-1][2]; gone = s.gone(row)
            if s.rule != 'clash settled without unique check':
                own_u = {k for k in s.entries(row, v, gone) if k[0][-1] == '!'}
                other_u = {k for x in ROWS if x != row for k in s.entries(x, s.at(l, x, NOW), s.gone(x)) if k[0][-1] == '!'}
                if own_u & other_u: continue
            s.lsn += 1; s.settled[l, row] = s.lsn
            if s.rule == 'clash settled without rebuilding marks': continue
            old_keys = [k for (sp, k), e in list(s.now.items()) if sp == l and s.mine(k, e, row)]
            s.put([(0, (l, k), s.instead(l, k, s.lsn)) for k in old_keys])
            for k, w in s.stands(l, row, v, gone).items():
                cur = s.now.get((l, k))
                if cur and not s.mine(k, cur, row) and w != 'there': continue
                s.put([(0, (l, k), (w, row, s.lsn, None))])
    def run_hook(s, l, row, opened, deps=(), home_opened=(), read_home_total=False, copied_extra=()):
        """a hook in waiting import `l` scans a range or total, opening tenant/`home` keys and upstream staged rows, and copies readable names into an unsealed note"""
        readable_t = set(opened) - s.erased
        readable_h = set(home_opened) - s.home_erased
        upstream = set()
        for up in deps: upstream |= s.copied.get((l, up), set())
        extra = set(copied_extra) - s.erased - {('home', p) for p in s.home_erased}
        s.hook_keys[l, row] = set(readable_t)
        s.hook_home_keys[l, row] = set(readable_h)
        s.hook_deps[l, row] = set(deps)
        s.hook_total_gen[l, row] = (s.tenant_gen, s.home_gen) if read_home_total else None
        s.copied[l, row] = set(readable_t) | {('home', p) for p in readable_h} | upstream | extra
    def gone(s, row): return s.listed.get(row, s.passed[row])
    def state(s, space, row):
        if space not in s.starts: return (v := s.version(T, row, NOW)) and (v[0], v[2]) or 'nothing' if space == T else None
        out, m = [], NOW
        while True:
            v = s.version(space, row, m); out.append(v and (v[0], v[2]))
            if space == T: return out
            space, m = s.starts[space]
    def stands(s, space, row, v, gone, below=0):
        """what one version makes in its space: its own entries, and marks against the ones it hides in the space below"""
        own = s.entries(row, v, gone); hidden = s.entries(row, s.below(space, row) if below == 0 else below, gone) - own if space != T else set()
        return {k: 'hides' for k in sorted(hidden, key=repr)} | {k: 'there' for k in sorted(own, key=repr)}         # sorted, so a run can be repeated
    # entries
    def line(s, space, k, end, e):
        """under which moment an old entry is filed. Only moments that somebody still knows can be looked at"""
        known = {m for p, m in s.dying if p == space and s.rule != 'moments forgotten early'} | s.moments(space) | ({end - 1} if space == T else set())
        return next((x for m in sorted(known, reverse=True) if (x := (space, m, k, end)) in s.order), None)
    def put(s, ops):
        for i, k, v in ops:
            store = (s.now, s.past)[i]; old = store.get(k)
            if i and v and (m := s.newest(k[0], v[2], k[2])) is None:                                      # no moment needs it any more, so nothing takes its place
                if s.rule == 'left when nobody needs it': continue
                v = v if s.rule == 'filed for nobody' else None
            for row, there in ((old and old[1], old), (v and v[1], v)):
                if there and sealed(k[1], row) & s.quiet: raise Wrong(f'a line is written with a key that may be gone: {k}')
            if i and old: s.order.discard(s.line(*k, old))
            if i and v: s.order.add((k[0], m, *k[1:]))
            if v is None: store.pop(k, None)
            else: store[k] = v
    def lookup(s, space, k, m):
        """what stood here at a moment. A note says under which LSN the next older one is filed, and without a note a reader looks through `past`"""
        e, end = s.now.get((space, k)), END
        while e:
            if e[2] <= m: return e if m < end else None
            if e[3] is None: break
            end = e[3]; e = s.past.get((space, k, end))
        return next((s.past[p] for p in sorted((p for p in s.past if p[:2] == (space, k)), key=lambda p: p[2]) if p[2] > m and s.past[p][2] <= m), None)
    def seen(s, space, k, m, all=False):
        """what a search finds under a key. An entry of a row that's being worked on doesn't count, but it still covers what's below it"""
        while True:
            e = next((s.now[l, k] for l in s.over(space, m) if (l, k) in s.now), None) or s.lookup(space, k, m); skip = e and not all and e[1] in s.listed and s.rule != 'entries of listed rows'
            if skip and s.rule != 'covers nothing': return None
            if e and not skip or space == T: return None if skip else e
            space, m = s.starts[space]
    def mine(s, k, e, row): return e and e[1] == row and not (s.rule == 'marks without a row' and k[0][-1] == '!' and e[0] == 'hides')
    def instead(s, space, k, lsn, note=None):
        """what an entry that goes leaves behind: "absent here" if a unique value from the space below would show again, although this space has that row itself, or a revealed import does for it"""
        b = s.seen(s.starts[space][0], k, s.starts[space][1], all=s.rule != 'below without listed rows') if space in s.starts and k[0][-1] == '!' and s.rule != 'nothing below' else None
        return ('hides', b[1], lsn, note) if b and b[0] == 'there' and ((space, b[1]) in s.rows or s.version(space, b[1], NOW) or s.rule == 'marks for any row') and (not sealed(k, b[1]) & s.gone(b[1]) or s.rule == 'marks with the name') else None
    def search(s, space, m, only=None):
        found = {}
        for k in [only] if only else {k[1] for k in [*s.now, *s.past]}:
            e = s.seen(space, k, m)
            if e and e[0] == 'there': found[k] = e[1]
        if s.rule not in ('entries of listed rows', 'listed rows left out'):
            for row in s.listed: found.update((k, row) for k in s.entries(row, s.at(space, row, m), s.listed[row]) if not only or k == only)
        return found
    def check(s):
        for space in [T, *s.starts]:
            if space in s.starts and s.starts[space][1] == NOW and s.stale(space): continue                # it clashes with an import that was revealed, so nobody reads it before that's settled
            for m in {s.lsn} | s.moments(space):
                want = {k: row for row in ROWS for k in s.entries(row, s.at(space, row, m), s.gone(row))}; got = s.search(space, m)
                if got != want: raise Wrong(f'space {space} at {m} of {s.lsn}: {sorted(map(str, set(got.items()) ^ set(want.items())))[:2]}')
    def clash(s, space, row=None, value=None):
        """does a unique value belong to two rows here?"""
        ks = [k for x in ROWS for k in s.entries(x, value if x == row else s.at(space, x, NOW), s.gone(x)) if k[0][-1] == '!']; return len(ks) != len(set(ks))
    # ordinary transactions
    def value(s, row, old, fresh):
        r = s.r; a, b, nicks, city = old or (None, None, (), 'Berlin')
        if not old or r.random() < .5: a = r.choice([*ANN, *ANN, None, 'Zoe']) if row == 4 else r.choice([*ANN, *ANN, None]); fresh |= {'ann'} if row != 4 and a else set()
        if not old or r.random() < .3: b = r.choice(['Bob', 'Bo', None]); fresh |= {'bob'} if b else set()
        if not old or r.random() < .3: nicks = tuple(r.sample(['Nan', 'Annie'], r.randrange(3))); fresh |= {'ann'} if row != 4 and nicks else set()
        if s.narrow == 'ann': b = None; fresh.discard('bob')
        if s.narrow == 'bob': a, nicks = None, (); fresh.discard('ann')
        return (a and 'Ann', b and 'Bob', nicks[:1], 'Berlin') if s.narrow else (a, b, nicks, r.choice(CITIES))
    def prepare(s):
        """worked out somewhere else against what's there now: an insert, a change, a delete, an undo, or a merge of a branch's row into the space below"""
        r = s.r; space = r.choice([T, T, *s.starts]); row = r.choice([*s.listed, *s.listed, 1]) if s.hot and r.random() < .7 else r.choice([1, 2, 4] if s.narrow else ROWS); x = r.random(); fresh = set()
        if space != T and x < .2 and s.rows.get((space, row)) and s.starts[space][1] != NOW: value = s.at(space, row, NOW); space = s.starts[space][0]
        elif x < .3 and s.rows.get((space, row)): value = r.choice(s.rows[space, row])[2]
        else: old = s.at(space, row, NOW); value = None if old and r.random() < (.2 if space == T else .4) else s.value(row, old, fresh)
        return space, row, value, fresh, s.state(space, row), s.gone(row), row in s.listed
    def write(s, space, row, old, new, L, gone, listed, also=()):
        """the entries of a row whose version changes at L. `also`: keys that have to go as well"""
        after = s.stands(space, row, new, gone); before = s.stands(space, row, old[2], gone) if old else {}; ops = []
        for k in {**before, **after}:
            cur, w = s.now.get((space, k)), after.get(k); mine = s.mine(k, cur, row)
            free = cur and not mine and cur[1] in s.listed                       # maybe left over from a row that's being worked on. An entry may take its place, a mark never
            if cur and not mine and w != 'there' and not (free and s.rule == 'marks over others'): continue
            if free and s.rule != 'the name goes to `past`': cur = cur if not sealed(k, cur[1]) & s.gone(cur[1]) else s.instead(space, k, cur[2])      # an older moment may need what stood here
            if free and s.rule == 'dropped when taken': cur = None
            if listed and k in before: cur = (before[k], row, cur[2] if mine and cur[0] == before[k] and (not emptied(k, row, gone) or s.rule == 'one age for all') else old[0], None)
            if cur and cur[0] == w and mine and not listed and not (emptied(k, row, gone) and s.rule != 'one age for all'): continue
            kept = cur and s.newest(space, cur[2], L) is not None
            if kept: ops.append((1, (space, k, L), cur))
            ops.append((0, (space, k), (w, row, L, L if kept else None) if w else s.instead(space, k, L, L if kept else None)))
        if listed and old and s.rule != 'left by a writer':                                                # what the old version had with the name goes as well
            for k in sorted(s.stands(space, row, old[2], s.passed[row]).keys() - before.keys() - after.keys(), key=repr):
                if s.mine(k, s.now.get((space, k)), row): ops.append((0, (space, k), s.instead(space, k, old[0])))
        vs = s.rows.setdefault((space, row), []); was = old[2] if old else None if space == T else s.below(space, row)
        if old: old[1] = L; old[3] = s.newest(space, old[0], L)
        if old and old[3] is None and s.rule != 'old versions first':                                      # nobody needs the old version. Another row of the same import may have filed one of its entries already
            ops += [(1, (space, k, L), None) for k in before if s.mine(k, e := s.past.get((space, k, L)), row) and s.newest(space, e[2], L) is None]
        vs.append([L, None, new, None]); s.rows[space, row] = [v for v in vs if v[1] is None or v[3] is not None]; s.put(ops)
        for l in s.waiting(space):
            for k in [k for k in after if k[0][-1] == '!' and s.rule != 'left in an import']:                # a unique value that's free by now, but still stands in an import under a row that's being worked on
                e = s.now.get((l, k))
                if e and e[1] != row and e[1] in s.listed and k not in s.stands(l, e[1], s.at(l, e[1], NOW), s.gone(e[1])): s.put([(0, (l, k), None)])
            if s.rule != 'marks of imports stay':                                                          # another revealed import may have this row as well, and then its version is the one that counts
                c = s.version(space, row, NOW) if s.rule != 'marks against what is folded' else None; s.mark(l, row, was, c[2] if c else new, gone, listed)
    def mark(s, l, row, was, new, gone, listed):
        """the row below changed, and a waiting import has this row as well: what the import hides is written anew"""
        if (l, row) not in s.rows: return
        v = s.rows[l, row][-1][2]; after = s.stands(l, row, v, gone, new); keys = {**s.stands(l, row, v, gone, was), **after, **(s.stands(l, row, v, s.passed[row], was) if listed else {})}
        for k in keys:
            cur, w = s.now.get((l, k)), after.get(k)
            if cur and not s.mine(k, cur, row) or (cur and cur[0]) == w: continue
            s.put([(0, (l, k), (w, row, s.lsn, None) if w else s.instead(l, k, s.lsn))])
    def fold(s, l, rows):
        """rows of a revealed import go into the space below, with the LSN of the reveal"""
        if l not in s.shown: return
        space, at = s.shown[l]
        for row in rows:
            if (l, row) not in s.rows: continue
            for x in reversed(s.over(space, NOW, at)) if s.rule != 'folded out of order' else ():            # what an older one has under the same keys goes first
                s.fold(x, sorted({row} | {e[1] for (sp, k), e in s.now.items() if sp == x and (f := s.now.get((l, k))) and f[1] == row}))
            old = s.own(space, row, NOW); new = s.rows[l, row][-1][2]; mine = [k for k, e in s.now.items() if k[0] == l and e[1] == row]
            s.write(space, row, old, new, at, s.gone(row), False); del s.rows[l, row]; s.put([(0, k, None) for k in mine])
        if not any(sp == l for sp, _ in s.rows): s.shown.pop(l, None)
    def commit(s, t):
        space, row, new, fresh, state, gone, listed = t
        if state is None or s.state(space, row) != state: return                                           # the row has changed, so it's prepared again
        if s.rule != 'other people counted': gone, listed = s.gone(row), row in s.listed                   # the pass has reached or left the row: only its entries are worked out again
        if fresh & s.erased and s.rule != 'new values': return
        if fresh & s.quiet: raise Wrong('a row is written with a key that may be gone')
        if space in s.starts and s.starts[space][1] == NOW and s.stale(space): return
        old = s.version(space, row, NOW)
        if (old and old[2] == new) or (not old and new is None and s.at(space, row, NOW) is None): return
        if s.clash(space, row, new) or any((l, row) not in s.rows and s.clash(l, row, new) for l in s.waiting(space)): return            # taken
        if ls := s.over(space, NOW):                                                                       # a write on top of imports that aren't folded yet takes along what it touches, the oldest first
            ks = s.stands(space, row, new, gone); rows = sorted({row} | {e[1] for k in ks for sp in (*ls, space) if (e := s.now.get((sp, k)))})
            for l in reversed(ls): s.fold(l, rows)
        s.lsn += 1; s.write(space, row, s.own(space, row, NOW), new, s.lsn, gone, listed)
        if space in s.starts and s.starts[space][1] == NOW and (new is not None or s.rule != 'import hooks skip deletes'):
            parent = s.starts[space][0]
            scanned = {p for p in ('ann', 'bob') if p not in s.erased and any(p in sealed(k, r2) for r2 in ROWS for k in s.entries(r2, s.at(parent, r2, NOW), s.erased))}
            s.run_hook(space, row, scanned)
    def branch(s, of=None, waits=False):
        if len(s.starts) > 2: return
        s.lsn += 1; s.spaces += 1; s.starts[s.spaces] = (s.r.choice([T, *(b for b in s.starts if s.starts[b][1] != NOW)]) if of is None else of, NOW if waits else s.lsn - 1)
    def reveal(s):
        if s.owed and s.erased - s.quiet and s.rule != 'no row between two reveals': return                 # the pass has a turn first
        for l, (space, m) in sorted(s.starts.items()):
            if m != NOW or len(s.shown) > 2 or not any(sp == l for sp, _ in s.rows) or s.stale(l) or s.clash(l): continue
            if any((x, row) in s.rows for x in s.waiting(space) for row in s.listed if x == l and s.rule != 'revealed while worked on' or x != l and s.rule != 'revealed beside a row worked on'): s.wants = l; continue
            skip_all = s.rule == 'import hooks miss range reads in step 1' and not s.listed and not s.quiet
            checked_erased = set() if skip_all else (s.erased - s.quiet) if s.rule == 'import hooks only check active steps' else s.erased
            checked_home_erased = set() if skip_all or s.rule == 'import hooks miss home keys or totals' else s.home_erased
            check_totals = not skip_all and s.rule != 'import hooks miss home keys or totals'
            rerun = set()
            while True:
                changed = False
                for row in ROWS:
                    if (l, row) not in s.rows or row in rerun: continue
                    gen = s.hook_total_gen.get((l, row))
                    hit_t = bool(s.hook_keys.get((l, row), set()) & checked_erased)
                    hit_h = bool(s.hook_home_keys.get((l, row), set()) & checked_home_erased)
                    hit_gen = check_totals and gen is not None and gen != (s.tenant_gen, s.home_gen)
                    hit_dep = s.rule != 'import hooks skip transitive chains' and bool(s.hook_deps.get((l, row), set()) & rerun)
                    if hit_t or hit_h or hit_gen or hit_dep:
                        s.run_hook(l, row, s.hook_keys.get((l, row), set()), s.hook_deps.get((l, row), ()), s.hook_home_keys.get((l, row), set()), gen is not None)
                        rerun.add(row); changed = True
                if not changed: break
            all_erased = s.erased | {('home', p) for p in s.home_erased}
            if any((l, row) in s.rows and s.copied.get((l, row), set()) & all_erased for row in ROWS):
                raise Wrong('a waiting import revealed a name copied by a hook')
            s.lsn += 1; s.wants = None; s.owed = True; del s.starts[l]; s.shown[l] = (space, s.lsn)
            if any(s.clash(x) for x in s.waiting(space)): del s.shown[l]; s.starts[l] = (space, NOW)       # it clashes with another one that waits
            return
    def end(s):
        """a branch or a waiting import goes. What only it needed is freed later"""
        leaves = [b for b in s.starts if not any(p == b for p, _ in s.starts.values())]
        if not leaves: return
        b = s.r.choice(leaves); out = {b} | {l for l, (p, _) in s.shown.items() if p == b}; p, m = s.starts.pop(b); s.shown = {l: x for l, x in s.shown.items() if l not in out}
        if m != NOW: s.dying.add((p, m))
        s.rows, s.now, s.past = ({k: v for k, v in d.items() if k[0] not in out} for d in (s.rows, s.now, s.past)); s.order = {x for x in s.order if x[0] not in out}; s.dying = {x for x in s.dying if x[0] not in out}
        for d in (s.settled, s.hook_keys, s.hook_home_keys, s.hook_deps, s.hook_total_gen, s.copied):
            for k in [k for k in d if k[0] in out]: del d[k]
    def tidy(s):
        """what's filed under a moment that nobody reads any more is freed, or filed under an older one. A row's old version comes after the old entries"""
        dead = [x for x in sorted(s.order, key=repr) if x[1] not in s.moments(x[0])]; free = [(k, v) for k, vs in s.rows.items() for v in vs if v[1] and v[3] not in s.moments(k[0])]
        for space, m, k, end in s.r.sample(dead, min(2, len(dead))) if s.rule != 'old versions first' or not free else ():
            e = s.past.get((space, k, end))
            if e is None: raise Wrong(f'something is filed that is gone: {k}')
            s.put([(1, (space, k, end), None)]); s.put([(1, (space, k, end), e)])
        for k, v in free:
            if s.rule == 'old versions first' or not any(x[:2] == (k[0], v[3]) for x in dead):
                v[3] = s.newest(k[0], v[0], v[1])
                if v[3] is None: s.rows[k] = [x for x in s.rows[k] if x is not v]
        s.dying = {x for x in s.dying if any(y[:2] == x for y in s.order) or any(k[0] == x[0] and v[3] == x[1] for k, vs in s.rows.items() for v in vs)}
    def set(s, space, row, a, b=None): s.commit((space, row, None if a == 'gone' else (a, b, (), 'Berlin'), set(), s.state(space, row), s.gone(row), row in s.listed))
    def poke(s):
        """the same rows go on changing in a branch or below an import while they're being worked on"""
        for b in [T, *sorted(s.starts)]:
            for row in s.r.sample([1, 2, 4], 2): s.set(b, row, *(('gone',) if s.r.random() < .3 else (None, s.r.choice(['Bob', None])) if s.narrow == 'bob' else (s.r.choice([None, 'Ann']),))); s.check()
    def meet(s):
        """what seldom happens by chance: in a branch one row gives up a name and another takes it, or a row gets a name and loses it again, and older moments still need all of it"""
        write = s.set; one, two = s.r.choice([(1, 2), (4, 2), (1, 4), (2, 1)]); swap = s.r.random() < .6; write(T, two, 'gone'); write(T, one, 'Ann' if swap else None); s.branch(T, s.r.random() < .3); b = s.spaces
        if b not in s.starts: return
        write(b, one, s.r.choice(['gone', None]) if swap else 'Ann')
        if s.r.random() < .7 and len(s.starts) < 3 and s.starts[b][1] != NOW: s.branch(b)
        write(b, two, 'Ann') if swap else write(b, one, None)
    def busy(s, waiting):
        for _ in range(s.r.randrange(3)):
            x = s.r.random()
            if s.loads and s.r.random() < .5:                                                              # one more import with a row or two, and a reveal
                if x < .5:
                    n = s.spaces; s.branch(T, True)
                    if s.spaces > n:
                        for row in s.r.sample(ROWS, 2):
                            fresh = set(); v = None if s.r.random() < .3 else s.value(row, s.at(s.spaces, row, NOW), fresh); s.commit((s.spaces, row, v, fresh, s.state(s.spaces, row), s.gone(row), row in s.listed)); s.check()
                elif x < .9: s.reveal()
                else: s.branch(T)
            elif x < .1: s.branch(waits=s.r.random() < .4)
            elif x < .13: s.end()
            elif x < .18:
                for l in s.waiting(T):
                    if s.stale(l) and s.r.random() < .5: s.settle(l, keep=s.r.random() < .5); s.check()
                s.reveal()
            elif x < .22:
                for l in s.over(T, NOW)[-1:] or list(s.shown)[:1]: s.fold(l, [s.r.choice(ROWS)])
            elif x < .25: s.reach = s.r.randint(s.reach, s.lsn)
            elif x < .32: s.tidy()
            elif x < .55: waiting.append(s.prepare())
            elif waiting and x < .75: s.commit(waiting.pop(s.r.randrange(len(waiting))))
            else: s.commit(s.prepare())
            s.check()
    def restored(s):
        """all entries are made again from the rows, with everybody on the list as empty. Every row counts as done for them, although the pass still has to go round for everything else"""
        g = frozenset(s.erased); s.now, s.past, s.order, s.listed = {}, {}, set(), {}
        if s.rule == 'restore wipes hook_keys without rerun':
            for k in list(s.hook_keys): s.hook_keys[k] -= g
            for k in list(s.hook_home_keys): s.hook_home_keys[k] -= s.home_erased
        if s.rule != 'as usual after a restore': s.passed = {row: g for row in ROWS}
        if s.rule != 'restored before it is folded':                                                       # revealed imports are folded first, with the rows alone
            for l, (space, at) in sorted(s.shown.items(), key=lambda x: x[1][1], reverse=s.rule == 'newest first after a restore'):
                for row in ROWS:
                    if (l, row) not in s.rows: continue
                    old = s.own(space, row, NOW); vs = s.rows.setdefault((space, row), []); new = s.rows.pop((l, row))[-1][2]
                    if old: old[1] = at; old[3] = s.newest(space, old[0], at)
                    vs.append([at, None, new, None]); s.rows[space, row] = [v for v in vs if v[1] is None or v[3] is not None]
            s.shown = {}
        for space in [T, *s.starts, *s.shown]:
            parts = {}
            for (sp, row), vs in s.rows.items():
                if sp == space:
                    for v in vs:
                        for k, w in s.stands(space, row, v[2], g).items(): parts.setdefault(k, []).append((v[0], v[1] or END, row, w))
            for k, all in parts.items():
                own = sorted(x for x in all if x[3] == 'there'); marks = [x for x in all if x[3] == 'hides']
                if s.rule != 'marks are not cut':                                                          # a mark counts only while no entry stands there
                    for a, b, *_ in own: marks = [y for c, d, *z in marks for y in ((c, min(d, a), *z), (max(c, b), d, *z)) if y[0] < y[1]]
                joined = []
                for x in sorted(own + marks):
                    if joined and joined[-1][1] == x[0] and joined[-1][2:] == x[2:]: joined[-1] = (joined[-1][0], *x[1:])
                    else: joined.append(x)
                for a, b, row, w in joined: s.put([(0, (space, k), (w, row, a, None)) if b == END else (1, (space, k, b), (w, row, a, None))])
        s.check()
    # the pass
    def take(s, row, people):
        """puts a row on the list, unless a reveal is waiting for its turn"""
        if s.wants not in s.starts: s.wants = None
        if s.wants and s.rule != 'no turn for a reveal': return False
        if s.rule != 'listed before it is folded':
            for l in sorted(s.shown, key=lambda l: s.shown[l][1]): s.fold(l, [row])
        s.listed[row] = s.passed[row] | people; s.owed = False; return True
    def plan(s):
        """for the rows on the list: everything that has to stand under each key that has to do with a value that goes, and everything there that has to go"""
        ops = []
        for row, gone in s.listed.items():
            for (space, x), vs in s.rows.items():
                if x != row or space != T and s.rule == 'branches': continue
                old = [s.stands(space, row, v[2], s.passed[row]) for v in vs]; new = [s.stands(space, row, v[2], gone) for v in vs]
                for k in sorted({k for o, n in zip(old, new) for k, _ in o.items() ^ n.items()} | {k for n in new for k in n if emptied(k, row, gone) and s.rule != 'one age for all'}, key=repr):
                    want = {(0, (space, k)) if v[1] is None else (1, (space, k, v[1])): (n[k], row, v[0], None) for v, n in zip(vs, new) if k in n and (v[1] is None or s.newest(space, v[0], v[1]) is not None)}
                    there = {(0, (space, k))} & {(0, q) for q in s.now} | {(1, q) for q in s.past if q[:2] == (space, k)}
                    if s.rule == 'notes': want = {q: (*v[:3], (s.now, s.past)[q[0]].get(q[1], v)[3]) for q, v in want.items()}; there = set()
                    if s.rule == 'past': want = {q: v for q, v in want.items() if not q[0]}; there = {q for q in there if not q[0]}
                    for q in sorted(want.keys() | there, key=repr):
                        have = (s.now, s.past)[q[0]].get(q[1])
                        if have and not s.mine(k, have, row) and s.rule != "somebody else's": continue
                        if have != want.get(q): ops.append((row, s.state(space, row) if s.rule != "the import's row alone" else vs[-1][0], (*q, want.get(q))))
        s.r.shuffle(ops); return ops
    def step(s, some):
        """these were worked out earlier. An entry of the version that counts is left alone if the row has changed since, because that writer has done it. One in `past` needs its version"""
        ops = []
        for row, newest, (i, q, v) in some:
            vs = s.rows.get((q[0], row), ()); have = (s.now, s.past)[i].get(q)
            if s.rule != 'without comparing':
                if not vs or i == 0 and (s.state(q[0], row) if s.rule != "the import's row alone" else vs[-1][0]) != newest: continue
                if have and not s.mine(q[1], have, row) and s.rule != "somebody else's": continue
            ops.append((i, q, v or have and s.instead(q[0], q[1], have[2])))
        s.put(ops)
def run(seed, rule=''):
    r = random.Random(seed); s = Lane(r, rule); waiting = []; order = list(ROWS); place = steps = turns = 0; due = {}        # due: rows that still have to be passed for somebody
    for _ in range(r.randrange(6, 22)): s.busy(waiting)
    if s.narrow and r.random() < .7: s.meet(); s.check()
    people = r.sample(['ann', 'bob'], 2); restores = r.random() < .3
    def restore(): waiting.clear(); s.restored(); due.update({p: set(ROWS) for p in s.erased - s.quiet})
    while people or due:
        if people and (not due or r.random() < .3): p = people.pop(); s.erased.add(p); s.tenant_gen += 1; due[p] = set(ROWS)
        if restores and r.random() < .15: restore()
        turns += 1
        if turns > 90: raise Wrong('the pass never ends')
        batch = [order[(place + n) % 5] for n in range(r.randint(1, 2))]; place += len(batch); now = frozenset(due); s.wants = None
        for row in batch: s.take(row, now)
        s.check(); ops = s.plan(); lost = False
        if rule == 'taken off too early': ops = ops[:-1]
        while ops and not lost:
            n = r.randint(1, 3); some, ops = ops[:n], ops[n:]; s.busy(waiting)
            if s.hot: s.commit(s.prepare()); s.check()
            if s.narrow and r.random() < .3: s.poke()
            if people and rule == 'joins at once': p = people.pop(); s.erased.add(p); due[p] = set(ROWS) - set(batch); s.listed = {row: g | {p} for row, g in s.listed.items()}
            s.step(some); steps += 1; s.check()
            if r.random() < .05 and rule != 'taken off too early': ops = s.plan()                          # it stopped, and an opening works out again what's left to do
            if restores and r.random() < .02: restore(); lost = True
        if lost: continue
        for row in batch:
            s.passed[row] = s.listed.pop(row)
            for p in now | s.passed[row]:
                if p in due: due[p].discard(row)
        for p in [p for p in due if not due[p]]:                                                           # round once: from now on no line is written with this key
            del due[p]
            left = [k for i in (s.now, s.past) for k, e in i.items() if p in sealed(k[1], e[1])]
            if left: raise Wrong(f'an entry still shows a value of {p}: {left[0]}')
            s.quiet.add(p)
        if {(x[0], *x[2:]) for x in s.order} != s.past.keys() or len(s.order) != len(s.past): raise Wrong(f'`past_order` and `past` differ: {sorted(map(str, {(x[0], *x[2:]) for x in s.order} ^ s.past.keys()))[:2]}')
        s.check(); s.busy(waiting)
    for _ in range(5): s.busy(waiting)
    return steps
def by_hand(rule=''):
    """cases that chance hardly ever finds, step by step"""
    def lane(*names):
        s = Lane(random.Random(1), rule); s.history = False
        for row, name in names: s.set(T, row, name)
        s.branch(T); return s
    def done(s, row): s.check(); s.passed[row] = s.listed.pop(row); s.check()
    s = lane((1, 'Ann')); s.set(1, 1, 'gone'); s.set(1, 2, 'Ann'); s.listed = {2: frozenset({'bob'})}; s.set(1, 1, None); done(s, 2)      # row 2 took the name in the branch and is being worked on, and row 1 changes again
    s = lane((1, None)); s.set(1, 1, 'Ann'); s.branch(1); s.set(1, 1, 'gone'); s.branch(1)                   # no name below, a name in the branch, and then the row is gone there. Two branches still need both versions
    s.listed = {1: frozenset({'ann'})}; ops = s.plan(); s.set(1, 1, None); s.check(); s.step(ops); done(s, 1)
    s = lane((4, 'Ann')); s.set(1, 4, 'gone'); s.set(1, 1, 'Ann'); s.listed = {1: frozenset({'ann'}), 4: frozenset({'ann'})}; s.step(s.plan()); done(s, 1); done(s, 4)       # the name goes in the branch while the row below, which keeps it, is being worked on too
    s = lane((4, 'Ann')); s.set(1, 4, 'gone'); s.set(1, 1, 'Ann'); s.branch(1); s.listed = {1: frozenset({'ann'})}; ops = s.plan(); s.set(1, 4, 'Ann'); s.check(); s.step(ops); done(s, 1)       # row 4 takes its name back in the branch while row 1, which had it there, is being worked on, and a second branch still sees the time before
    s = Lane(random.Random(1), rule); s.history = False; s.branch(T, True); s.branch(T, True); s.set(1, 1, 'Ann'); s.set(2, 4, 'Ann')
    s.listed = {1: frozenset({'ann'})}; ops = s.plan(); s.reveal(); s.check(); s.step(ops); done(s, 1)       # two imports wait. One of them brings the name that a row in the other one is just losing
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 1, 'gone'); s.set(1, 2, 'Ann'); s.reveal()
    s.set(T, 2, 'gone'); s.set(T, 4, 'Ann'); s.check(); s.restored()                                       # a revealed import still has row 1, and its name went on to row 2 and then to row 4. Then a restore
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.branch(T, True); s.set(1, 1, 'gone'); s.set(1, 4, 'Ann'); s.set(2, 1, 'gone')
    s.reveal(); s.fold(1, ROWS); s.check()                                                                 # an import brings a row that has the name now, and another one that waits doesn't have that row
    s = lane((4, 'Ann')); s.set(1, 4, 'gone'); s.set(1, 2, 'Ann'); s.branch(1); s.set(1, 2, None); s.end(); s.listed = {2: frozenset({'ann'})}; s.step(s.plan()); done(s, 2)
    if any(e[1] == 2 and sealed(k[1], 2) for k, e in s.past.items()): raise Wrong('an old entry that nobody needs still shows the name')       # the branch that needed it is gone, and nothing was freed yet
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.branch(T, True); s.set(1, 1, None); s.reveal(); s.branch(T); s.set(2, 2, 'Ann'); s.check(); s.reveal()
    if len(s.shown) != 2: raise SystemExit('two imports should be revealed here')
    s.check(); s.take(2, frozenset({'ann'})); s.fold(1, ROWS); s.check(); s.step(s.plan()); done(s, 2)                       # one import takes the name from row 1, a later one gives it to row 2, and a branch starts in between. Row 2 is worked on before anything was folded
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 4, 'Zoe'); s.branch(T, True)
    for row in ROWS: s.set(T, row, None, 'Bob'); s.set(1, row, None)
    g = frozenset({'bob'}); n = 0                                                                          # an import that has every row is to be revealed, while a row goes on the list for each one that comes off
    for tries in range(20):
        while len(s.listed) < 2 and s.take(n % 5, g): n += 1
        s.reveal(); s.check()
        if not s.starts: break
        s.step([x for x in s.plan() if x[0] == next(iter(s.listed))]); done(s, next(iter(s.listed)))
    else: raise Wrong('a reveal never gets its turn')
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 1, None); s.reveal(); s.branch(T, True); s.set(2, 1, 'Anna'); s.branch(T); s.reveal()
    if len(s.shown) != 2: raise SystemExit('two imports should be revealed here')
    s.check(); s.restored()                                                                                # both have row 1, a branch starts in between, and then there's a restore
    s = Lane(random.Random(1), rule); s.history = False; s.erased = {'bob'}; s.set(T, 1, None); g = frozenset({'bob'}); taken = 0
    for tries in range(30):                                                                                # one import after another, each ready as soon as the last one is in
        if not s.waiting(T): s.branch(T, True); s.set(s.spaces, 1, None if s.at(T, 1, NOW) is None else 'gone')
        s.reveal(); s.check()
        if not s.waiting(T): [s.fold(l, ROWS) for l in list(s.shown)]; continue                            # the next one is there before the pass gets to do anything
        if s.take(taken % 5, g): s.step(s.plan()); done(s, taken % 5); taken += 1
    if not taken: raise Wrong('the pass never gets its turn')
    s = Lane(random.Random(1), rule); s.history = False; s.branch(T, True); s.set(1, 1, 'Ann'); s.reveal(); s.branch(T, True); s.set(2, 1, 'gone'); s.set(2, 2, 'Ann'); s.reveal(); s.branch(T, True); s.set(3, 1, None); s.check()
    s.fold(1, [1]); s.check(); s.reveal(); s.check()                                                       # one import gives row 1 a name, the next deletes that row and gives the name to row 2, and a third one makes row 1 again. Then the first is folded in
    for fold_first in (False, True):                                                                       # import C stages a delete on row 1 before B moves Ann from row 1 to row 2 and reveals; then C's clash is settled
        s = Lane(random.Random(1), rule); s.history = False
        s.branch(T, True); s.set(1, 1, 'Ann'); s.reveal()
        s.branch(T, True); s.set(2, 1, 'gone')
        s.branch(T, True); s.set(3, 1, 'gone'); s.set(3, 2, 'Ann')
        s.lsn += 1; del s.starts[3]; s.shown[3] = (T, s.lsn); s.check()
        if fold_first: s.fold(1, [1]); s.check()
        s.settle(2); s.check(); s.reveal(); s.check()
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 3, None); s.run_hook(1, 3, {'ann'})
    s.erased.add('ann'); s.reveal(); s.check()                                                             # hook scanned a range with Ann, and Ann enters step 1 before any row is listed
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 3, None); s.run_hook(1, 3, {'ann'})
    s.erased.add('ann'); s.tenant_gen += 1; s.take(1, frozenset({'ann'})); s.step(s.plan()); done(s, 1); s.quiet.add('ann'); s.reveal(); s.check()     # Ann finished step 2 (row keys gone from `relied`, now in steps 3..5) before reveal
    # Finding 1a: keeping a staged row that collides on a unique key against a revealed import below is refused
    s = Lane(random.Random(1), rule); s.history = False
    s.branch(T, True); s.set(1, 1, 'Ann'); s.reveal()
    s.branch(T, True); s.set(2, 1, 'Ann', 'Bob')
    s.branch(T, True); s.set(3, 1, 'gone'); s.set(3, 2, 'Ann')
    s.lsn += 1; del s.starts[3]; s.shown[3] = (T, s.lsn); s.check()
    s.settle(2, keep=True)
    if 1 not in s.clashed(2): raise Wrong('unique-key collision was settled in the waiting import favour')
    s.check()
    # Finding 1b: two-row drop sweeps transferred "hides" marks cleanly
    s = Lane(random.Random(1), rule); s.history = False
    s.branch(T, True); s.set(1, 1, 'Ann'); s.reveal()
    s.branch(T, True); s.set(2, 1, 'gone'); s.set(2, 2, 'Bob')
    s.branch(T, True); s.set(3, 1, 'gone'); s.set(3, 2, 'Ann')
    s.lsn += 1; del s.starts[3]; s.shown[3] = (T, s.lsn); s.check()
    s.settle(2, keep=False, rows=[1]); s.settle(2, keep=False, rows=[2]); s.check()
    if any(sp == 2 for sp, _ in s.now): raise Wrong('dropped rows left orphan entries or marks behind')
    # Finding 1c: clashed() reads the newest version LSN, not the oldest
    s = Lane(random.Random(1), rule); s.history = False
    s.branch(T, True); s.set(1, 1, 'Ann')
    v0 = s.rows[1, 1][0][0]
    s.branch(T, True); s.set(2, 1, 'Anna')
    s.lsn += 1; reveal_at = s.lsn; del s.starts[2]; s.shown[2] = (T, reveal_at)
    s.lsn += 1; s.rows[1, 1][0][1] = s.lsn; s.rows[1, 1].append([s.lsn, None, ('Zoe', None, (), 'Berlin'), None])
    assert v0 < reveal_at < s.rows[1, 1][-1][0]
    if s.clashed(1): raise Wrong('clashed() reported a stale clash using the oldest version LSN')
    # Finding 4a: staged delete runs hook and re-runs before reveal
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 1, 'gone')
    if 'ann' not in s.hook_keys.get((1, 1), set()): raise Wrong('a staged delete skipped recording its hook')
    s.erased.add('ann'); s.tenant_gen += 1; s.reveal(); s.check()
    # Finding 4b: two-hop transitive hook chain clears downstream copied output
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 2, None); s.set(1, 3, None)
    s.run_hook(1, 2, {'ann'}); s.run_hook(1, 3, set(), deps=(2,))
    s.erased.add('ann'); s.tenant_gen += 1; s.reveal(); s.check()
    # Finding 4c: shared home key and shared fast-total generation invalidation
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Zoe'); s.branch(T, True); s.set(1, 2, None)
    s.run_hook(1, 2, set(), home_opened={'shared_ann'})
    s.home_erased.add('shared_ann'); s.home_gen += 1; s.reveal(); s.check()
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Zoe'); s.branch(T, True); s.set(1, 2, None)
    s.run_hook(1, 2, set(), read_home_total=True, copied_extra={('home', 'shared_ann')})
    s.home_erased.add('shared_ann'); s.home_gen += 1; s.reveal(); s.check()
    # Finding 4d: restore preserves hook_keys so hooks re-run before reveal
    s = Lane(random.Random(1), rule); s.history = False; s.set(T, 1, 'Ann'); s.branch(T, True); s.set(1, 3, None); s.run_hook(1, 3, {'ann'})
    s.erased.add('ann'); s.tenant_gen += 1; s.restored(); s.reveal(); s.check()
RULES = {'entries of listed rows': 'a search believes the entries of a row on the list', 'listed rows left out': "a search leaves the rows on the list out and doesn't read them",
         'left by a writer': 'a writer leaves the entry that the old version of a listed row had with the name', 'other people counted': "a transaction's entries stay as they were worked out, although other people count as erased in its row by now",
         'new values': 'new values with the key are taken', 'joins at once': 'somebody who is erased later counts at once in the rows on the list', 'without comparing': 'a cleaning step goes in without comparing',
         "somebody else's": "a cleaning step takes away what's somebody else's by now", 'taken off too early': 'rows are taken off the list before their entries are done', 'past': '`past` is left out', 'branches': 'the entries of branches are left out',
         'marks over others': 'a mark takes the place of an entry of a listed row', 'marks without a row': "a mark on a unique value doesn't say whose it is",
         'one age for all': 'versions with a name and without one share an entry, and a writer takes over its age',
         'dropped when taken': "what stood under a listed row's key isn't kept for older moments when another row takes it", 'the name goes to `past`': "what stood under a listed row's key goes to `past` with the name in it when another row takes it",
         'marks with the name': "an entry that goes leaves a mark, though the name in it is going as well", 'marks for any row': "an entry that goes leaves a mark against a row that this space doesn't have itself", 'below without listed rows': 'the look at what would show from below leaves out rows on the list',
         'covers nothing': "an entry of a listed row that doesn't count shows the one from below again", 'notes': 'entries keep their notes', 'empty in unique': 'an empty value gets an entry in a unique rule', 'nothing below': 'a unique value given up in a branch shows the one from below again',
         'left when nobody needs it': "an old entry with a name stays where it is if no moment needs it any more",
         'moments forgotten early': "a moment is forgotten before everything filed under it is freed", 'old versions first': "a row's old version is freed before its old entries",
         'left in an import': 'a writer leaves the entry that a waiting import has for a listed row under the unique value it takes',
         'marks of imports stay': 'the marks of a waiting import stay as they are when the row below changes', "the import's row alone": "a cleaning step compares the import's own row and not the one below it",
         'listed before it is folded': "a row goes on the list while a revealed import still has it", 'revealed while worked on': 'an import is revealed while one of its rows is being worked on',
         'revealed beside a row worked on': 'an import is revealed while a row of another waiting import is being worked on',
         'no turn for a reveal': 'the pass goes on putting rows on the list while a reveal waits', 'no row between two reveals': "imports are revealed one after the other, and the pass doesn't get a row in between", 'newest first after a restore': 'after a restore the newest import is folded first', 'marks against what is folded': "when a row is folded in, a waiting import's marks go by that version, although a newer import has the row too", 'folded out of order': 'a row is folded in while an older import still has something under the same keys',
         'filed for nobody': 'an old entry is filed although no moment needs it',
         'as usual after a restore': "after a restore the rows don't count as done for whoever is on the list",
         'restored before it is folded': 'after a restore the entries are made while a revealed import still has rows of its own',
         'marks are not cut': 'after a restore a mark counts for as long as its row version, although an entry stood there in between',
         'clash settled without rebuilding marks': "settling a clash on a waiting import keeps its old 'absent here' marks",
         'clash settled without unique check': "settling a clash in a waiting import's favour ignores unique-key collisions",
         'clash settled drop leaves transferred marks': "dropping a clashed row from a waiting import leaves transferred 'absent here' marks behind",
         'clashed uses oldest version LSN': "clashed() checks the oldest version LSN instead of the newest",
         'import hooks miss range reads in step 1': 'a waiting import reveals during step 1 without re-running hooks that read a range or total',
         'import hooks only check active steps': 'a waiting import only checks hooks against erasures in steps 1 and 2, missing steps 3 to 5',
         'import hooks skip deletes': 'a staged delete skips recording and re-running its hook',
         'import hooks skip transitive chains': 'hook re-runs do not cascade to downstream staged rows reading modified outputs',
         'import hooks miss home keys or totals': 'waiting-import hooks miss shared home key erasures or shared fast-total generation bumps',
         'restore wipes hook_keys without rerun': 'restore clears hook_keys without re-running hooks whose copied outputs remain'}
def noticed(rule, first, n):
    try: by_hand(rule)
    except Wrong as e: return 'by hand', str(e)
    for x in range(first, first + n):
        try: run(x, rule)
        except Wrong as e: return x, str(e)
def right(first, n):
    steps = 0
    for x in range(first, first + n):
        try: steps += run(x)
        except Wrong as e: return x, str(e)
    return steps
if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 1500; first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    by_hand()
    with multiprocessing.get_context('fork').Pool(4) as pool:
        parts = pool.starmap(right, [(x, min(50, first + n - x)) for x in range(first, first + n, 50)], chunksize=1)
        for x in parts:
            if isinstance(x, tuple): raise SystemExit(f'seed {x[0]}: {x[1]}')
        print(f'{n} lanes, each with two people erased in {sum(parts)} small transactions. Every search was right after each of them, and nothing of theirs was left', flush=True)
        found = pool.starmap(noticed, [(rule, first, 20 * n) for rule in RULES], chunksize=1)
    for why, x in zip(RULES.values(), found): print(f'{why}: ' + ('NOT NOTICED' if not x else f'noticed by hand: {x[1][:120]}' if x[0] == 'by hand' else f'noticed in run {x[0]}: {x[1][:120]}'))
    if None in found: raise SystemExit(1)
