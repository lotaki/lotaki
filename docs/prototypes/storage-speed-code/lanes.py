import json,sys,statistics as st
from collections import defaultdict
for f in sys.argv[1:]:
    d=defaultdict(list); pool={}; L=[]; chk=[]
    for l in open(f):
        try: j=json.loads(l)
        except: continue
        if j['cmd']=='lane-check': chk.append(f"{j['v']} {j['acknowledged']}={j['in_log']}"); continue
        if j['round']<0: pool[j['v']]=j
        else: d[j['v']].append(j); L.append(j['load'])
    if not L: print(f,'EMPTY'); continue
    print(f"{f}  load {min(L):.0f}..{max(L):.0f} (median {st.median(L):.0f})")
    print(f"  {'':22}{'n':>8} {'per s':>8} {'p50':>8} {'p99':>8} {'max':>8}   rounds: p50 range, p99 range, per-second range; group; conflicts; idle marks")
    for v,r in d.items():
        p=pool.get(v,{}); q=lambda k:f"{min(x[k] for x in r):.2f}..{max(x[k] for x in r):.2f}"
        print(f"  {v:22}{p.get('n',0):8} {st.median(x['per_s'] for x in r):8.0f} {p.get('p50',0):8.2f} {p.get('p99',0):8.2f} {p.get('max',0):8.1f}   {q('p50')}  {q('p99')}  {min(x['per_s'] for x in r)}..{max(x['per_s'] for x in r)}  g={st.median(x.get('group',0) for x in r):.1f} c={sum(x.get('conflicts',0) for x in r)} i={sum(x.get('idle_marks',0) for x in r)}")
    print('  acknowledged=in log:', ', '.join(chk))
