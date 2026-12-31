# v6.py : results/v6/*.jsonl, data of 6 million cards in 1 GB of memory
import json, glob, re
from collections import defaultdict
from statistics import median as m
d=defaultdict(list)
for f in sorted(glob.glob('results/v6/*.jsonl')):
    v,s,r,t=re.match(r'.*/(\w+)-s(\d)-r(\d+)(-16)?',f).groups(); v+=t or ''; L=[json.loads(l) for l in open(f) if l.startswith('{')]
    sec=[x for x in L if x['cmd']=='stress-s']; e=[x for x in L if x['cmd']=='stress']; ex=[x for x in L if x['cmd']=='exit']
    if not sec: print(f,'no data'); continue
    if not ex: continue  # still running
    killed=not e; last=sec[-1]['s']
    old=[x['old_board_ms'] for x in sec if x['snapshot']]
    d[(v,s)].append(dict(r=r,killed=killed,at=last,worst=max(x['worst_ms'] for x in sec),disk=max(x['disk_worst_ms'] for x in sec),gap=e[0]['no_progress_s'] if e else None,per_s=e[0]['per_s'] if e else sum(x['moves'] for x in sec)/len(sec),p99=e[0]['p99'] if e else None,anon=max(x['anon_mb'] for x in sec),grew=max(x['disk_mb'] for x in sec)-sec[0]['disk_mb'],old=max(old) if old else None,oldm=m(old) if old else None,bp99=e[0]['board_p99'] if e else None,bp50=e[0]['board_p50'] if e else None,load=sec[-1]['load']))
for k,v in sorted(d.items(),key=lambda x:(x[0][1],x[0][0])):
    w=[x['worst'] for x in v]; print(f"{k[0]:6} old moment {'held' if k[1]=='1' else 'not held'}: {len(v)} runs, killed {sum(x['killed'] for x in v)}, a write over 1 s in {sum(x>1000 for x in w)}, worst write ms {[round(x) for x in w]}, the disk's own worst flush {[round(x['disk']) for x in v]}")
    print('        moves/s',[round(x['per_s']) for x in v],' p99 ms',[x['p99'] for x in v],' memory of its own MB',[x['anon'] for x in v],' files grew MB',[x['grew'] for x in v]); print('        board now p50/p99 ms',[(x['bp50'],x['bp99']) for x in v],' board at the old moment, median and worst ms',[(x['oldm'],x['old']) for x in v],' load',[x['load'] for x in v],' last second',[x['at'] for x in v])
