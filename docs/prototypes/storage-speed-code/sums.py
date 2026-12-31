import json,statistics as s
from collections import defaultdict
d=defaultdict(list)
for l in open('results/sums.jsonl'): j=json.loads(l); d[j['len'],j['v']].append(j['ns'])
for k,v in d.items(): v.sort(); print(f"{k[0]:5} bytes  {k[1]:14} median {s.median(v):7.1f} ns  middle half {v[len(v)//4]:.1f}..{v[3*len(v)//4]:.1f}")
