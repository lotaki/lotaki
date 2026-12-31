# pair.py <file> [engines] : each round compares a format with the same engine without it; median ratio and the middle half of the rounds
import json, sys, statistics as S, collections
R = collections.defaultdict(dict); L = []
for l in open(sys.argv[1]):
    try: j = json.loads(l)
    except ValueError: continue
    if j['cmd'] not in ('v1read', 'v1write'): continue
    n = R[(j.get('what', 'write'), len(L))] if False else R[(j.get('what', 'write'), j['round'], j.get('run', 0))]; n.setdefault(j['v'], []).append((j['cpu'], j['us'])); L.append(j['load'])
print('load', min(L), S.median(L), max(L))
for w in sorted({k[0] for k in R}):
    for e in (sys.argv[2:] or ['L', 'R', 'fjall', 'redb2']):
        for i, nm in [(0, 'cpu'), (1, 'wall')]:
            q = []; a = []
            for k, v in R.items():
                if k[0] != w: continue
                for x, y in zip(v.get(e, []), v.get(e + '-bare', [])): q.append(x[i] / y[i]); a.append(x[i])
            if q: q.sort(); print(f'{w:9} {e:6} {nm:4} {S.median(a):9.2f} us  {100*(S.median(q)-1):+6.1f}%  middle half {100*(q[len(q)//4]-1):+.1f} to {100*(q[3*len(q)//4]-1):+.1f}%  {len(q)} rounds')
