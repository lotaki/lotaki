"""Is every change to a list noticed if only the rows beside it are kept, and never the bounds? See "Where a list began and ended" in storage-pages.md.

A list is read over an index, between two values. The row before it and the row after it are kept as row key, LSN of the version, and which item of the array it was. Then rows
come, change and go, with old versions kept or not. The two are looked up again at their versions, and the list between them is read again. If the list that was asked for
has changed, this has to say so. It may say so without need.
    python3 -I spec/neighbours_model.py [runs]     and then without the number of the item, which has to be noticed"""
import random, sys
def entries(rows): return sorted((x, k) for k, (_, items) in rows.items() for x in set(items))
def run(seed, item_number=True):
    r = random.Random(seed); lsn = 0; rows = {}; versions = {}
    def put(k):
        nonlocal lsn; lsn += 1
        if r.random() < .25: rows.pop(k, None)
        else: rows[k] = versions[k, lsn] = (lsn, [r.randrange(12) for _ in range(r.choice([1, 1, 2, 3]))])
    for _ in range(r.randrange(8)): put(r.randrange(6))
    a = r.randrange(12); b = r.randint(a, 12); lo, hi = (a, -1), (b, -1); read = lambda lo, hi: [(e, rows[e[1]][0]) for e in entries(rows) if (lo is None or e > lo) and (hi is None or e < hi)]
    found = read(lo, hi); es = entries(rows); keep = lambda e: e and (e[1], rows[e[1]][0], rows[e[1]][1].index(e[0]) if item_number else 0)
    before, after = keep(max((e for e in es if e < lo), default=None)), keep(min((e for e in es if e > hi), default=None))
    for _ in range(r.randrange(4)): put(r.randrange(6))
    history = r.random() < .5; gone = [n for n in (before, after) if n and not history and rows.get(n[0], (0,))[0] != n[1]]
    place = lambda n: n and (versions[n[0], n[1]][1][n[2]], n[0])
    says = bool(gone) or read(place(before), place(after)) != found; changed = read(lo, hi) != found
    if changed and not says: return 'missed'
    return 'without need' if says and not changed else 'right'
if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 60_000; res = [run(s) for s in range(n)]
    if 'missed' in res: raise SystemExit(f'seed {res.index("missed")}: a change that nobody notices')
    print(f'{n} lists, no change missed, {res.count("without need")} counted as changed without need')
    miss = next((s for s in range(n) if run(s, False) == 'missed'), None)
    print(f'without the number of the item: noticed in list {miss}') if miss is not None else sys.exit('without the number of the item: NOT NOTICED')
