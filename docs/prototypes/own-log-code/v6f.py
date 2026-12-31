# v6f.py <folder> [from] [to] : for runs without a held moment, the seconds to compare with the held ones (25 to 50). V6 of the final code, the time before, while and after a moment is held
import json, glob, re, sys
from collections import defaultdict
from statistics import median as m
d=defaultdict(list); F=sys.argv[1]; P=[int(x) for x in sys.argv[2:4]] or [25,50]
for f in sorted(glob.glob(f'results/{F}/*.jsonl')):
    v,t,r=re.match(r'.*/(\w+)-(held|free)-r(\d+)',f).groups(); L=[json.loads(l) for l in open(f) if l.startswith('{')]
    S=[x for x in L if x['cmd']=='stress-s']; e=[x for x in L if x['cmd']=='stress']; ex=[x for x in L if x['cmd']=='exit']
    if not ex: continue
    if not S: print(f,'no data'); continue
    H=[i for i,x in enumerate(S) if x['snapshot']]; z=len(S); a,b=(H[0],H[-1]+1) if H else (min(P[0],z),min(P[1],z))
    def part(i,j): p=S[i:j]; return (sum(x['moves'] for x in p)/max(1,len(p)),max([x['worst_ms'] for x in p] or [0]))
    old=[x['old_board_ms'] for x in S if x['snapshot']]
    d[(t,v)].append(dict(r=int(r),done=bool(e),before=part(0,a),held=part(a,b),after=part(b,z),worst=max(x['worst_ms'] for x in S),disk=max(x['disk_worst_ms'] for x in S),anon=max(x['anon_mb'] for x in S),d0=S[0]['disk_mb'],dh=max(x['disk_mb'] for x in S[a:b]),de=S[-1]['disk_mb'],dmax=max(x['disk_mb'] for x in S),old=(m(old),max(old)) if old else None,load=(min(x['load'] for x in S),max(x['load'] for x in S)),oom=ex[0]['events'].split('oom_kill ')[1].split()[0],tot=e[0]['per_s'] if e else 0,p99=e[0]['p99'] if e else None,gap=e[0]['no_progress_s'] if e else None))
sp=lambda q: f"{m(q):.0f} ({min(q):.0f} to {max(q):.0f})"
for (t,v),x in sorted(d.items()):
    print(f"{t} {v}: {len(x)} runs, finished {sum(y['done'] for y in x)}, killed for memory {sum(int(y['oom']) for y in x)}, load {min(y['load'][0] for y in x):.0f} to {max(y['load'][1] for y in x):.0f}")
    if True:
        print(f"   moves/s before {sp([y['before'][0] for y in x])}, held {sp([y['held'][0] for y in x])}, after {sp([y['after'][0] for y in x])}; held/before {m([y['held'][0]/y['before'][0] for y in x]):.2f} {[round(y['held'][0]/y['before'][0],2) for y in x]}")
        if t=='held': print(f"   old board ms, median {m([y['old'][0] for y in x]):.1f}, worst {max(y['old'][1] for y in x):.0f} (20 boards of 200 rows in turn, one each second)")
    print(f"   moves/s whole run {sp([y['tot'] for y in x])}, p99 ms {sp([y['p99'] or 0 for y in x])}; worst write ms {[round(y['worst']) for y in x]}, over 1 s in {sum(y['worst']>1000 for y in x)}; longest without any answer s {[y['gap'] for y in x]}; the disk's own worst flush ms {[round(y['disk']) for y in x]}")
    print(f"   own memory MB, most {[y['anon'] for y in x]}; files MB start {[y['d0'] for y in x]}, most while held {[y['dh'] for y in x]}, most {[y['dmax'] for y in x]}, end {[y['de'] for y in x]}")
