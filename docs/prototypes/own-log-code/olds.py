# olds.py : V6 with an old moment held (seconds 25 to 49), results/v6olds. Also where the time of a commit goes in L
import json, glob, re
from statistics import mean, median
rows = {}
for f in sorted(glob.glob('results/v6olds/*.jsonl')):
    n, r = re.match(r'.*/(\w+)-r(\d+)\.jsonl', f).groups(); L = []; end = None; code = None; oom = None
    for l in open(f):
        try: j = json.loads(l)
        except ValueError: continue
        if j['cmd'] == 'stress-s': L.append(j)
        elif j['cmd'] == 'stress': end = j
        elif j['cmd'] == 'exit': code = j['code']; oom = re.search(r'oom_kill (\d+)', j['events']).group(1)
    if not L: print(n, r, 'no data', open(f).read()[:150]); continue
    p = [L[5:25], L[25:50], L[50:75]]; mv = [mean(x['moves'] for x in q) if q else 0 for q in p]; w = max(L, key=lambda x: x['worst_ms'])
    T = [sum(x['times'][i] for x in p[1]) for i in range(6)]; g = max(T[4], 1)
    d = dict(before=mv[0], held=mv[1], after=mv[2], worst=w['worst_ms'], disk=max(x['disk_worst_ms'] for x in L[max(0, L.index(w) - 1):L.index(w) + 2]), own=max(x['anon_mb'] for x in L), old=median(x['old_board_ms'] for x in p[1]) if p[1] else 0, secs=len(L), done=end is not None, code=code, oom=oom, load=mean(x['load'] for x in L))
    rows.setdefault(n, []).append(d)
    print(f"{n:6} r{r} {len(L)} s, exit {code}, killed {oom} | moves/s {mv[0]:6.0f} {mv[1]:6.0f} {mv[2]:6.0f} | worst {d['worst']:6.0f} ms (disk {d['disk']:5.0f}) | own {d['own']:4} MB | old board {d['old']:5.1f} ms | load {d['load']:4.1f}" + (f" | group us: old values {T[0]//g}, log {T[1]//g}, tables {T[2]//g}, upkeep {T[3]//g}, keys {T[5]//g}" if n[0] == 'L' else ''))
print()
for n, d in rows.items():
    m = lambda k: f"{median(x[k] for x in d):.0f} ({min(x[k] for x in d):.0f} to {max(x[k] for x in d):.0f})"
    print(f"{n:6} {len(d)} runs: before {m('before')}, held {m('held')}, after {m('after')}, held/before {median(x['held']/x['before'] for x in d):.2f}, own MB {m('own')}, worst ms {m('worst')}, over 1 s {sum(x['worst'] > 1000 for x in d)}, killed {sum(x['oom'] not in (None, '0') for x in d)}, no end {sum(x['code'] is None for x in d)}, old board {median(x['old'] for x in d):.1f}")
