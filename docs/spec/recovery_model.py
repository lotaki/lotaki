"""Can every tree be made again from the bytes in the log alone, whatever point it's at? See "Nothing has to be looked up" in format.md.

A small writer keeps `row`, `index`, `past` and `past_order` for a tenant with branches, branches of branches and up to four imports that wait to be
folded. It makes random changes, also twice to one key, and the tenant moves away and comes back. Now and then all index entries are thrown away and
made again from the rows, as after a restore. Everything is written as real records with
format_reference.py, and the strict reader there has to accept them. After each step, every row and index entry of every branch is read from the trees and
compared with a plain list of what's true, and notes, clean-up and "inherited" are checked. At the end each tree is taken back to every earlier point by
itself and gets only the bytes. The way it reads and folds follows the model of the third storage review, `rebuild3.py`.
    python3 -I spec/recovery_model.py [runs] [first seed]          python3 -I spec/recovery_model.py broken     every rule left out once has to be noticed"""
import copy, importlib.util, os, random, sys
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('ref', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'format_reference.py')); F = importlib.util.module_from_spec(spec); spec.loader.exec_module(F)
ORD, ABSENT, INH, ADDED = 1, 2, 3, 4; TABLE, INDEX, T, ROWS = 1024, 5, 20, 4; BRANCH, LAYER = 1000, 2000; END = 1 << 47
class Wrong(Exception): pass
rk = lambda k: F.values([(('int',), k, False)])
def raw(tree, ns, k): return F.row_key(ns, TABLE, [(('int',), k, False)], 0) if tree == 'row' else F.index_key(ns, INDEX, [(('int',), k[0], False)], rk(k[1]))
def raw_past(x): return F.past_key(x[0], raw(*x[:3]), x[3])
def raw_order(x): return F.order_key(x[1], x[2], raw(x[2], x[0], x[3]), x[4])
part = lambda d, v=1: F.uv(v) + F.row({c: (0, F.zz(x)) for c, x in d.items()})
class Lane:
    def __init__(s, broken=''):
        s.t = dict(row={}, index={}, past={}, past_order={}); s.log = []; s.states = [s.bytes()]; s.parent = {}; s.layers = {}; s.truth = {T: {}}; s.broken = broken; s.home = True; s.cleaned = set(); s.inherited = set(); s.whole = [0, 0]; s.two = s.made = 0
    lsn = property(lambda s: len(s.log) + 1)
    def bytes(s): return dict(row={raw('row', *k): v for k, v in s.t['row'].items()}, index={raw('index', *k): v for k, v in s.t['index'].items()}, past={raw_past(k): v for k, v in s.t['past'].items()}, past_order={raw_order(k): v for k, v in s.t['past_order'].items()})
    def moments(s, ns): return [m for of, m in s.parent.values() if of == ns]
    # --- reading
    def own(s, tree, ns, k, m):
        v = s.t[tree].get((ns, k))
        if v and v[1] <= m: return v
        if m >= s.lsn: return None
        later = sorted((a, x) for (tr, n, key, a), x in s.t['past'].items() if (tr, n, key) == (tree, ns, k) and a > m); return later[0][1] if later and later[0][1][1] <= m and later[0][1][0] != INH else None
    def top(s, tree, ns, k, m):
        """what counts at a moment among its own value and the layers': (LSN, value, under which number)"""
        c = [(v[1], v, ns) for v in [s.own(tree, ns, k, m)] if v] + [(reveal, s.t[tree][(y, k)], y) for y, (of, reveal) in s.layers.items() if of == ns and reveal and reveal <= m and (y, k) in s.t[tree]]
        return max(c, key=lambda x: x[0]) if c else None
    def see(s, tree, ns, k, m=END):
        while True:
            v = s.top(tree, ns, k, m)
            if v: return None if v[1][0] == ABSENT else v[1][3]
            if ns not in s.parent: return None
            of, start = s.parent[ns]; ns, m = of, min(m, start)
    def under(s, tree, ns, k): return ns in s.parent and s.see(tree, s.parent[ns][0], k, s.parent[ns][1]) is not None
    # --- writing
    def line(s, tx, tree, key, kind, lsn=None, note=None, body=b'', keep=()):
        l = s.lsn; name = {'row': lambda: raw('row', *key), 'index': lambda: raw('index', *key), 'past': lambda: raw_past(key), 'past_order': lambda: raw_order(key)}[tree]()
        tx['lines'].append((tree, name, F.now(kind, lsn if lsn not in (None, l) else None, note) if kind else F.now(0), body if kind == ORD else None, s.kept(keep)))
    def kept(s, keep): return F.kept(*[(v[0], v[1], v[2], v[3], u if u != s.lsn and s.broken != 'filed' else None) for u, v in keep])
    def order(s, tx, m, tree, ns, k, at, kind):
        if s.broken == 'moment': m = 0
        s.t['past_order'][(ns, m, tree, k, at)] = (kind, s.lsn, None, b''); s.line(tx, 'past_order', (ns, m, tree, k, at), kind)
    def change(s, tx, tree, ns, k, kind, body=b'', at=None):
        """one key of one tree: what a moment still needs is kept, the layers' values too, and the key leaves the layers. Gives (LSN, note, kept)"""
        l = s.lsn; fold = at is not None; at = at or l; store = s.t[tree]; old = store.get((ns, k)); keep = []; versions = [(old[1], old, None)] if old else []
        if (tree, ns, k) not in tx['named']:
            if not fold: versions += [(reveal, (store[(y, k)][0], reveal, None, store[(y, k)][3]), y) for y, (of, reveal) in s.layers.items() if of == ns and reveal and (y, k) in store]
            versions.sort(key=lambda x: x[0])
            for i, (c, v, y) in enumerate(versions):
                if s.broken == 'newest' and i + 1 < len(versions): continue
                until = versions[i + 1][0] if i + 1 < len(versions) else at; need = [m for m in s.moments(ns) if c <= m < until]
                if need: keep.append((until, v)); s.order(tx, max(need), tree, ns, k, until, ORD)
            if not versions and tree == 'row' and s.under('row', ns, k) and s.broken != 'inherited': keep.append((at, (INH, at if s.broken != 'carried' else l, None, b'')))
        tx['named'].add((tree, ns, k)); s.two += len(keep) > 1
        for u, v in keep: s.t['past'][(tree, ns, k, u)] = v; s.cleaned.discard((tree, ns, k, u))
        for _, _, y in versions:
            if y: del store[(y, k)]; s.line(tx, tree, (y, k), 0)
        note = keep[-1][0] - (s.broken == 'note') if keep else old[2] if old else None
        if kind: store[(ns, k)] = (kind, at, note, body)
        else: store.pop((ns, k), None)
        return at, note, keep
    def commit(s, tx):
        recs = tx['recs'] + ([F.others(tx['lines'])] if tx['lines'] else []); l = s.lsn
        dropped, touched = [], set()
        for rec in recs:
            if rec[0] in (2, 3, 4, 5, 15, 22, 26):
                for t, key, how, kind, lsn2, note, body, keep in F.changes(rec[0], rec[F.rv(rec, 1)[1]:], l, [T]):
                    if how == 'range':
                        if any(t2 == t and key <= k2 < body for t2, k2 in touched): raise Wrong('TwiceInOne: range after key in one transaction')
                        dropped.append((t, key, body))
                    else:
                        if any(t2 == t and a <= key < b for t2, a, b in dropped): raise Wrong('TwiceInOne: key inside dropped range in one transaction')
                        touched.add((t, key))
        c = F.commit(0, [T], [b'\1'], (1, 1), 1, recs); F.ungroup(F.group(c, l, l, l - 1, 0, 3, 9), 9, 3); s.log.append(recs); s.states.append(s.bytes())
    # --- making the index entries again
    def versions(s, ns, k):
        """the row's versions under its own number: (from, until, value). `until` is None for the one that's there now"""
        old = [(v[1], u, v) for (tr, n, q, u), v in s.t['past'].items() if (tr, n, q) == ('row', ns, k) and v[0] != INH]; now = s.t['row'].get((ns, k))
        return sorted(old + ([(now[1], None, now)] if now else []), key=lambda x: x[0])
    def remake(s, tx):
        ranges = {('index', n, b'') for n, _ in s.t['index']} | {('past', n, b'') for tr, n, _, _ in s.t['past'] if tr == 'index'} | {('past_order', n, F.be(m, 8)) for n, m, tr, _, _ in s.t['past_order'] if tr == 'index'}
        for tree, n, m in sorted(ranges):
            a, b = (F.be(n, 8) + m + x for x in ((b'', b'') if tree == 'index' else (b'\4', b'\5'))); tx['recs'].append(F.record(22, F.uv(n) + bytes([F.TREE[tree]]) + F.bb(a) + F.bb(b if tree != 'index' else F.be(n + 1, 8))))
        s.t['index'].clear(); s.cleaned = {x for x in s.cleaned if x[0] != 'index'}
        for tree, at in (('past', 0), ('past_order', 2)):
            for x in [x for x in s.t[tree] if x[at] == 'index']: del s.t[tree][x]
        if tx['recs']: s.commit(tx); tx.clear(); tx.update(begin())
        x_of = lambda body: None if body is None else F.unrow(body[1 if body[0] < 128 else 2:])[3][1][0] >> 1
        for ns in sorted({n for n, _ in s.t['row']} | {n for tr, n, _, _ in s.t['past'] if tr == 'row'}):
            for k in range(ROWS):
                by = {}
                for a, u, v in s.versions(ns, k):
                    mine = x_of(v[3]) if v[0] == ORD else None; below = None
                    if mine is not None: by.setdefault(mine, []).append((a, u, ORD))
                    if ns in s.layers: below = s.see('row', s.layers[ns][0], k, s.layers[ns][1] - 1)
                    elif ns in s.parent: below = s.see('row', s.parent[ns][0], k, s.parent[ns][1])
                    if below is not None and x_of(below) != mine and s.broken != 'absent': by.setdefault(x_of(below), []).append((a, u, ABSENT))
                for x, vs in by.items():
                    note = None
                    for a, u, kind in sorted(vs, key=lambda v: v[0]):
                        if u is None: s.t['index'][(ns, (x, k))] = (kind, a, note, b''); s.line(tx, 'index', (ns, (x, k)), kind, a, note); continue
                        need = [m for m in s.moments(ns) if a <= m < u]
                        if need: s.t['past'][('index', ns, (x, k), u)] = (kind, a, note, b''); s.line(tx, 'past', ('index', ns, (x, k), u), kind, a, note); s.order(tx, max(need), 'index', ns, (x, k), u, ORD); note = u
def begin(): return dict(recs=[], lines=[], named=set())
def step(d, r):
    tx = begin(); l = d.lsn
    def every(tree, key, v): d.line(tx, tree, key, v[0], v[1], v[2], v[3])
    if not d.home:                                                              # comes back: every value with its LSN and its note
        for tree, vs in d.away.items():
            for k, v in vs.items(): d.t[tree][k] = v; every(tree, k, v)
        d.home = True; d.commit(tx); return
    what = r.choices(['set', 'add', 'part', 'twice', 'delete', 'redo', 'branch', 'end', 'import', 'fold', 'clean', 'move', 'remake'], [5, 5, 5, 2, 3, 2, 3, 1, 3.5, 1.5, 1, .4, .6])[0]
    ns = r.choice([T, T, *d.parent]); k = r.randrange(ROWS); rows = d.truth[ns]; seen = rows.get(k); P = F.origin() + F.place(ns, TABLE, rk(k), 0)
    def index(was, new):
        if was and (not new or was[3] != new[3]): i = (was[3], k); hide = ABSENT if d.under('index', ns, i) and d.broken != 'hide' else 0; at, note, keep = d.change(tx, 'index', ns, i, hide); d.line(tx, 'index', (ns, i), hide, None, note if hide else None, b'', keep)
        if new and (not was or was[3] != new[3]): i = (new[3], k); at, note, keep = d.change(tx, 'index', ns, i, ORD); d.line(tx, 'index', (ns, i), ORD, None, note, b'', keep)
    def drop():
        hide = ABSENT if d.under('row', ns, k) else 0; at, note, keep = d.change(tx, 'row', ns, k, hide); tx['recs'].append(F.record(4, P + F.now(hide, None, note if hide else None) + d.kept(keep) + F.bb(b'' if any(v[0] == ORD for _, v in keep) else part(seen))))
        index(seen, None); del rows[k]
    if ns != T and what in ('set', 'add', 'part', 'twice', 'redo', 'delete') and seen and d.top('row', ns, k, END) is None: d.inherited.add(('row', ns, k, l))
    if what in ('set', 'add', 'part', 'twice', 'redo') and (seen or what == 'set'):
        if what == 'redo': drop(); seen = None
        for _ in range(2 if what == 'twice' else 1):
            old = seen or {1: 0, 2: 0, 3: 0}; ch = {1: old[1] + 1} if what in ('add', 'twice') else {2: l, 3: r.randrange(2)} if what == 'part' else {1: r.randrange(9), 2: l, 3: r.randrange(2)}; new = {**old, **ch}
            held = d.t['row'].get((ns, k)); best = d.top('row', ns, k, END); few = what in ('add', 'part', 'twice') and bool(held) and held[0] == ORD and (best[2] == ns or d.broken == 'partial'); d.whole[few] += 1
            at, note, keep = d.change(tx, 'row', ns, k, ORD, part(new)); N = F.now(1, None, note); one = lambda x: F.bb(F.row({1: (0, F.zz(x))}))
            if not seen: tx['recs'].append(F.record(2, P + N + F.bb(part(new)) + d.kept(keep)))
            elif 1 in ch and len(ch) == 1: tx['recs'].append(F.record(5, P + N + b'\1' + one(1) + one(new[1]) + (b'\0' if few else b'\1' + F.bb(part(new))) + d.kept(keep)))
            else: tx['recs'].append(F.record(3, P + N + bytes([few]) + F.bb(part({c: old[c] for c in ch})) + F.bb(part(ch if few else new)) + d.kept(keep)))
            index(seen, new); rows[k] = seen = new
    elif what == 'delete' and seen: drop()
    elif what == 'branch' and len(d.parent) < 4 and l > 1: d.parent[BRANCH + l] = (ns, l - 1); d.truth[BRANCH + l] = dict(rows)
    elif what == 'end':
        b = next((b for b in d.parent if b not in [of for of, _ in d.parent.values()] and b not in [of for of, _ in d.layers.values()]), None)
        if b:
            del d.parent[b], d.truth[b]; d.inherited = {x for x in d.inherited if x[1] != b}
            for tree, whose in (('row', 0), ('index', 0), ('past', 1), ('past_order', 0)):
                for x in [x for x in d.t[tree] if x[whose] == b]: del d.t[tree][x]; d.line(tx, tree, x, 0)
    elif what == 'import' and sum(of == ns for of, _ in d.layers.values()) < 4:
        y = LAYER + l; d.layers[y] = (ns, None); news = {q: {1: r.randrange(9), 2: l, 3: r.randrange(2)} if q not in rows or r.random() < .7 else None for q in r.sample(range(ROWS), 2)}
        for q, new in news.items():
            was = rows.get(q); where = F.origin(layer=y) + F.place(y, TABLE, rk(q), 0); d.t['row'][(y, q)] = (ORD, l, None, part(new)) if new else (ABSENT, l, None, b'')
            tx['recs'].append(F.record(2, where + F.now() + F.bb(part(new)) + F.kept()) if new else F.record(4, where + F.now(ABSENT) + F.kept() + F.bb(part(was))))
            for i, kind in ([((was[3], q), ABSENT)] if was and (not new or was[3] != new[3]) else []) + ([((new[3], q), ORD)] if new else []):
                if d.broken != 'layer': d.t['index'][(y, i)] = (kind, l, None, b''); d.line(tx, 'index', (y, i), kind)
        d.commit(tx); tx = begin(); d.layers[y] = (ns, d.lsn); tx['recs'].append(F.record(14, F.uv(y)))
        for q, new in news.items(): (rows.__setitem__(q, new) if new else rows.pop(q, None))
    elif what == 'fold' and d.layers:
        y = min(d.layers, key=lambda x: d.layers[x][1]); of, reveal = d.layers[y]
        for tree in ('row', 'index'):
            for (_, q), v in [x for x in d.t[tree].items() if x[0][0] == y]:
                kind = ORD if v[0] == ORD else ABSENT if of in d.parent else 0; at, note, keep = d.change(tx, tree, of, q, kind, v[3], at=reveal); d.line(tx, tree, (of, q), kind, at, note if kind else None, v[3], keep); del d.t[tree][(y, q)]; d.line(tx, tree, (y, q), 0)
        del d.layers[y]; tx['recs'].append(F.record(15, F.uv(y) + b'\0'))
    elif what == 'clean' and d.broken != 'clean':
        for x in list(d.t['past_order']):                                       # what nobody needs goes, what an older moment needs gets a new line
            o, m, tree, q, at = x; p = (tree, o, q, at); v = d.t['past'].get(p); need = [w for w in d.moments(o) if (v[1] if v else 0) <= w < at]
            if m in need: continue
            del d.t['past_order'][x]; d.line(tx, 'past_order', x, 0)
            if need: d.order(tx, max(need), tree, o, q, at, ORD)
            elif v: del d.t['past'][p]; d.cleaned.add(p); d.line(tx, 'past', p, 0)
    elif what == 'remake': d.remake(tx); d.made += 1
    elif what == 'move' and not d.layers:                                       # leaves: dropped ranges empty the lane, and later it comes back
        d.away = copy.deepcopy(d.t); d.home = False
        for tree in d.t:
            for o in sorted({raw_past(x)[:8] if tree == 'past' else F.be(x[0], 8) for x in d.t[tree]}): tx['recs'].append(F.record(22, F.uv(F.le(o[::-1], 0)) + bytes([F.TREE[tree]]) + F.bb(o) + F.bb(F.be(F.le(o[::-1], 0) + 1, 8))))
            d.t[tree].clear()
    d.commit(tx)
    if what == 'clean' and d.home:
        for (tree, o, q, at), v in d.t['past'].items():
            if v[0] != INH and not any(v[1] <= m < at for m in d.moments(o)): raise Wrong(f'an old value that nobody needs was left: {tree} {o} {q}')
def look(d):
    for ns, rows in d.truth.items() if d.home else ():
        for k in range(ROWS):
            got = d.see('row', ns, k); want = part(rows[k]) if k in rows else None
            if got != want: raise Wrong(f'{ns} reads row {k} as {got}, and it is {want}')
            for x in (0, 1):
                if (d.see('index', ns, (x, k)) is not None) != (k in rows and rows[k][3] == x): raise Wrong(f'{ns} finds row {k} under {x}, or misses it')
    for tree in ('row', 'index') if d.home else ():
        for (ns, k), v in d.t[tree].items():
            if v[2] is not None and (tree, ns, k, v[2]) not in d.t['past'] and (tree, ns, k, v[2]) not in d.cleaned: raise Wrong(f'the note of {tree} {ns} {k} leads nowhere')
    for (ns, m, tree, k, at) in d.t['past_order'] if d.home else ():
        if not 0 < m < at: raise Wrong('a moment that never was')
    if d.home and not all(d.t['past'].get(x, (0,))[0] == INH for x in d.inherited): raise Wrong('nothing says that a row was only inherited until then')
def again(d, tree, start):
    state = dict(d.states[start][tree])
    for l, recs in enumerate(d.log[start:], start + 1):
        for rec in recs:
            if rec[0] not in (2, 3, 4, 5, 15, 22, 26): continue
            for t, key, how, kind, lsn, note, body, keep in F.changes(rec[0], rec[F.rv(rec, 1)[1]:], l, [T]):
                if t == F.TREE[tree]:
                    if how == 'range':
                        for x in [x for x in state if key <= x < body]: del state[x]
                    elif not kind: state.pop(key, None)
                    else:
                        if how == 'columns':
                            if key not in state or state[key][0] != ORD: raise Wrong(f'the record at {l} needs a part that is not there')
                            body = F.combined(rec[0], key[-1], state[key][3], body)
                        state[key] = (kind, lsn, note, body)
                if tree == 'past':
                    for at, kd, carried, nt, b in keep: state[key[:8] + bytes([t]) + key[8:] + F.be(at, 8)] = (kd, carried, nt, b)
    return state
def run(seed, steps=40, broken=''):
    r = random.Random(seed); d = Lane(broken); n = 0
    for _ in range(steps): step(d, r); look(d)
    end = d.bytes()
    for tree in end:
        for start in range(len(d.log) + 1):
            got = again(d, tree, start); n += 1
            if got != end[tree]: x = next(x for x in set(got) | set(end[tree]) if got.get(x) != end[tree].get(x)); raise Wrong(f'{tree} from {start}: {x.hex()} comes back as {got.get(x)}, and it was {end[tree].get(x)}')
    return n, d.whole[0], d.whole[1], d.two, d.made
BROKEN = dict(partial='only the changed columns, though a waiting import counts', filed='an old value without the LSN it is filed under', note='a note that is one too low', moment='`past_order` with a wrong moment', clean='nothing is cleaned', inherited='nothing kept for "inherited until now"', carried='"inherited" that carries the fold\'s LSN', hide='an index entry deleted in a branch and not hidden', layer='an import without index entries', newest='only the newest old value kept, on top of an import', absent='entries made again without the ones that hide something')
if __name__ == '__main__':
    if sys.argv[1:2] == ['broken']:
        for b, why in BROKEN.items():
            if sys.argv[2:] and b not in sys.argv[2:]: continue
            for s in range(400):                                                # stops at the first run that notices
                try: run(s, broken=b)
                except (Wrong, ValueError) as e: print(f'{why}: noticed in run {s}: {str(e)[:90]}'); break
            else: raise SystemExit(f'{why}: NOT NOTICED')
    else:
        a = int(sys.argv[1]) if len(sys.argv) > 1 else 200; first = int(sys.argv[2]) if len(sys.argv) > 2 else 0; total = [0] * 5
        for s in range(first, first + a):
            try: total = [x + y for x, y in zip(total, run(s))]
            except (Wrong, ValueError) as e: raise SystemExit(f'seed {s}: {type(e).__name__} {e}')
        print(f'{a} runs, {total[0]} trees made again from a point of their own, all the same. {total[1]} whole records, {total[2]} with only the changed columns, {total[3]} keys with two or more old values at once, all entries made again {total[4]} times')
