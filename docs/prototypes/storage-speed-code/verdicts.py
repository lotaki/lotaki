# V2 and V3 round by round, so sessions that were cut off before the pooled summary count too. Pairs compare variants inside one round.
import json,glob,statistics as st
from collections import defaultdict
def rounds(f):
    r=defaultdict(dict)
    for l in open(f):
        try: j=json.loads(l)
        except: continue
        if j.get('cmd')=='lane' and j['round']>=0: r[j['round']][j['v']]=j
    return [r[k] for k in sorted(r)]
def show(name,files,mark):
    R=[x for f in files for x in rounds(f)]; print(f"{name}: {len(R)} rounds, load {min(j['load'] for x in R for j in x.values()):.0f}..{max(j['load'] for x in R for j in x.values()):.0f}")
    for v in ['flush-1KB','flush-12pages','fjall-plain','fjall-safe','redb1','redb2','fjall-x20']:
        X=[x for x in R if v in x]
        if not X: continue
        g=lambda k:[x[v][k] for x in X]; q=lambda a:f"{st.median(a):8.2f} ({min(a):.2f}..{max(a):.2f})"
        ok=sum(mark(x,v) for x in X if 'flush-1KB' in x); 
        print(f"  {v:14} p50 {q(g('p50')):28} p99 {q(g('p99')):28} per s {q(g('per_s')):30} meets the mark in {ok}/{sum('flush-1KB' in x for x in X)}")
    for a,b in [('fjall-safe','fjall-plain'),('redb2','redb1'),('redb2','fjall-safe'),('redb1','fjall-safe'),('fjall-x20','fjall-safe')]:
        for k in ['per_s','p99']:
            z=sorted(x[a][k]/x[b][k] for x in R if a in x and b in x)
            if z: print(f"    {a}/{b} {k}: median {st.median(z):.2f}x, middle half {z[len(z)//4]:.2f}..{z[(3*len(z))//4]:.2f}, higher in {sum(y>1 for y in z)}/{len(z)}")
two=lambda x,v:x[v]['p99']<2*x['flush-1KB']['p50']; ms=lambda x,v:x[v]['p99']<25
if __name__=='__main__':
    G=lambda p:sorted(glob.glob('results/'+p))
    show('V2 macOS, 1 writer',G('lane-w1-?.jsonl'),two)
    R=[x for f in G('lane-w1-?.jsonl') for x in rounds(f)]
    for v in ['fjall-plain','fjall-safe','redb1','redb2']: print('   against twice the p99 of the raw flush in the same round:',v,sum(x[v]['p99']<2*x['flush-1KB']['p99'] for x in R if v in x and 'flush-1KB' in x),'of',len(R))
    show('V3 macOS, 64 writers',G('lane-w64.jsonl')+G('lane-w64-[bcdef].jsonl'),ms)
    for f in ['lane-w64','lane-w64-b','lane-w64-c','lane-w64-d','lane-w64-e','lane-w64-f']: show('  only '+f,G(f+'.jsonl'),ms)
    R=[x for f in G('lane-w64-read*.jsonl') for x in rounds(f)]; print('V4 beside 64 writers:',len(R),'rounds, load',min(j['load'] for x in R for j in x.values()),'..',max(j['load'] for x in R for j in x.values()))
    for v in ['fjall-plain','fjall-safe','redb1','redb2']:
        g=lambda k:[x[v+'/boards'][k] for x in R if v+'/boards' in x]; print(f"  {v:12} p50 {st.median(g('p50')):.2f} ({min(g('p50')):.2f}..{max(g('p50')):.2f})  p99 {st.median(g('p99')):.2f} ({min(g('p99')):.2f}..{max(g('p99')):.2f})  under 5 ms in {sum(y<5 for y in g('p99'))}/{len(g('p99'))}")
    for n in ['full','data']:
        show(f'V2 Linux 1 writer, fjall with {"fsync" if n=="full" else "fdatasync"}',G(f'linux-lane-w1-{n}.jsonl'),two)
        show(f'V3 Linux 64 writers, fjall with {"fsync" if n=="full" else "fdatasync"}',G(f'linux-lane-w64-{n}.jsonl'),ms)
