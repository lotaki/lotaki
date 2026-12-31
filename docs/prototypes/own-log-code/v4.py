# v4.py : median and spread of the board loads in results/v4.jsonl or the file given
import json, sys
from collections import defaultdict
from statistics import median as m
d=defaultdict(list)
for l in open(sys.argv[1] if len(sys.argv)>1 else 'results/v4.jsonl'): j=json.loads(l); d[(j['kind'],j['v'])].append(j)
for k,v in sorted(d.items()):
    p=[x['p99'] for x in v]; print(f"{k[0]:5}{k[1]:6} {len(v)} rounds  p50 {m(x['p50'] for x in v):6.2f}  p99 {m(p):6.2f} ({min(p):.2f} to {max(p):.2f})  under 5 ms in {sum(x<5 for x in p)}  load {min(x['load'] for x in v):.0f} to {max(x['load'] for x in v):.0f}")
