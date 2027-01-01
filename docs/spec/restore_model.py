"""Does a restored tenant ever open with entries missing, or with entries that were taken away? See "A restore" in format.md.

A lane with two tenants is restored, again and again, each time from a backup taken at some point and with the log up to some later one. So the log can hold the
whole of an earlier restore, or a part of it. Each restore gives its marks a number nobody has used. Then the chain makes the entries again (record 22, record 26
twice, record 29 with that number), with changes of the other tenant and lines that take an entry away in between. The program ends anywhere, with every tree at any
point the rules allow. After each opening a tenant is closed, or every tree holds exactly what it should. Refusing to open is a mistake too, and so is a line
that needs a key that's gone. Three trees are enough: `index` and `unique` stand for the four that get a mark, and `past` for the two that don't.
    python3 -I spec/restore_model.py [runs]     random lanes, and then again with each rule left out, which has to be noticed"""
import random, sys
MARKED = ('index', 'unique'); TREES = (*MARKED, 'past'); BOTH = ('A', 'B')
class Wrong(Exception): pass
def apply(held, what, number):
    """what a tree holds of one tenant: entries, and marks as ('mark', number)"""
    if what == 'clear': return frozenset(x for x in held if isinstance(x, tuple))
    if what == 'done': return held - {('mark', number)}
    if what == 'gone': return held - {'first'}
    return held | {what}
def marks(held): return {x[1] for x in held if isinstance(x, tuple)}
def opening(log, trees, rule):
    """log: (tenant, what, number, whether its key is gone). trees: for each its point and what it held there of both tenants. Gives what each holds once the log was repeated"""
    out = []; found = {t: set().union(*(marks(held[t]) for _, held in trees[:2])) for t in BOTH}
    for point, held in trees:
        held = dict(held); alone = {t: marks(held[t]) if rule == 'own mark' else set(found[t]) for t in BOTH}
        for lsn, (t, what, number, dead) in enumerate(log, 1):
            if what == 'done':
                if rule == 'any 29': held[t] = frozenset(x for x in held[t] if not isinstance(x, tuple)) if lsn > point else held[t]; alone[t] = set()
                alone[t].discard(number)
            if lsn <= point or (any(alone.values()) if rule == 'whole lane' else alone[t]): continue
            if dead: raise Wrong('a sealed line whose key is gone is needed')
            held[t] = apply(held[t], what, number)
        out.append(held)
    return out
def should(log, t, number):
    """what the entries are once the chain with this number is done: everything since its last `clear`"""
    held = None
    for who, what, n, _ in log:
        if who != t: continue
        if what == 'clear' and n == number: held = frozenset()
        elif held is not None and what != 'done': held = apply(held, what, n)
    return held
def run(seed, rule='', lanes=4):
    r = random.Random(seed); log = [(r.choice(BOTH), 'old', 0, True) for _ in range(r.randrange(4))]; seen = opened = 0; used = 0
    for _ in range(r.randint(1, lanes)):                                        # each time a new lane from a backup and a part of the log
        cut = r.randint(0, len(log)); log = [(*x[:3], x[3] or r.random() < .5 and x[1] not in ('clear', 'done')) for x in log[:cut]]; backup = r.randint(0, cut); used += 1; number = used
        empty = {t: frozenset() for t in BOTH}; marked = {t: frozenset({('mark', number)}) for t in BOTH}; trees = [(backup, dict(marked)), (backup, dict(marked)), (backup, empty)]
        for _ in range(r.randint(1, 4)):                                        # and in it the program ends a few times
            held = opening(log, trees, rule); seen += 1; at = {}
            for t in BOTH:
                closed = any(marks(h[t]) for h in held); at[t] = 0 if closed else 4
                if closed: continue
                opened += 1; want = should(log, t, number)
                if want is None or any(h[t] != want for h in held): raise Wrong(f'{t} is open with {[sorted(map(str, h[t])) for h in held]}, and it should be {want and sorted(want)}')
            history = [[(p, h0), (len(log), h1)] for (p, h0), h1 in zip(trees, held)]; now = [dict(h) for h in held]; low = 0; last = {t: 0 for t in BOTH}; ended = {t: 0 for t in BOTH}
            for _ in range(r.randrange(14)):
                t = r.choice(BOTH); step = at[t]
                if step == 4 and rule != 'after' or 0 < step < 4 and r.random() < .2: what = r.choice(['gone', 'later'])
                else: what = ('clear', 'first', 'second', 'done', 'later')[step]; at[t] = min(step + 1, 4)
                if what == 'done' and rule != 'no flush': low = max(low, ended[t] if rule == 'last entry' else last[t])
                if what == 'second': ended[t] = len(log) + 1
                log.append((t, what, number, False)); last[t] = len(log)
                for h, hs in zip(now, history): h[t] = apply(h[t], what, number); hs.append((len(log), dict(h)))
            trees = [r.choice([x for x in hs if x[0] >= low] or hs[-1:]) for hs in history]
    return seen, opened
RULES = {'no flush': 'record 29 without waiting for the trees', 'last entry': 'waiting only for the last entry, and not for what came after it', 'own mark': 'each tree looks only for its own mark', 'any 29': 'record 29 of an earlier restore takes the new mark away', 'whole lane': "one tenant's mark holds back the lines of the other"}
if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 20_000; total = [0, 0]
    for s in range(n):
        try: total = [a + b for a, b in zip(total, run(s))]
        except Wrong as e: raise SystemExit(f'seed {s}: {e}')
    print(f'{n} lanes, {total[0]} openings. A tenant was open {total[1]} times, each time with exactly its entries, and nothing needed a key that is gone')
    for rule, why in RULES.items():
        for s in range(n):
            try: run(s, rule)
            except Wrong as e: print(f'{why}: noticed in lane {s}: {str(e)[:110]}'); break
        else: raise SystemExit(f'{why}: NOT NOTICED')
