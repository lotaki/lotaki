# the journal limit, 128 MB against 512 MB, paired round by round
import json,glob,statistics as st
from verdicts import rounds
for w in (1,64):
    R=[x for f in sorted(glob.glob(f'results/sj-lane-w{w}-*.jsonl')) for x in rounds(f)]
    if not R: continue
    print(f'{w} writers, {len(R)} rounds, load',min(j['load'] for x in R for j in x.values()),'..',max(j['load'] for x in R for j in x.values()))
    for v in ('flush-1KB','limit512','limit128'):
        X=[x[v] for x in R if v in x]
        print(f"  {v:10}",*(f"{k} {st.median(y[k] for y in X):.2f} ({min(y[k] for y in X):.2f}..{max(y[k] for y in X):.2f})" for k in ('p50','p99','per_s')), 'under 25 ms' if w==64 else 'under 2 flushes', sum((y[v]['p99']<25) if w==64 else (y[v]['p99']<2*y['flush-1KB']['p50']) for y in R if v in y),'/',len(X))
    for k in ('per_s','p99'):
        z=sorted(x['limit128'][k]/x['limit512'][k] for x in R if 'limit128' in x and 'limit512' in x); print(f"  128/512 {k}: median {st.median(z):.2f}x, middle half {z[len(z)//4]:.2f}..{z[3*len(z)//4]:.2f}, higher in {sum(y>1 for y in z)}/{len(z)}")
for f in sorted(glob.glob('results/sj-lane*.jsonl')): print(f,[l.strip() for l in open(f) if 'lane-check' in l or 'panick' in l])
for f in sorted(glob.glob('results/sj-mem-*.jsonl')):
    s=[json.loads(l) for l in open(f) if l.startswith('{"cmd":"stress-s"')]; x=[json.loads(l) for l in open(f) if l.startswith('{"cmd":"exit"')]
    if s: print(f[15:-6],'seconds',len(s),'exit',x and x[0]['code'],'most memory',max(y['anon_mb'] for y in s),'MB; moves/s',st.median(y['moves'] for y in s),'; worst move',max(y['worst_ms'] for y in s),'worst raw flush',max(y['disk_worst_ms'] for y in s),'; disk MB',max(y['disk_mb'] for y in s),'load',s[-1]['load'])
