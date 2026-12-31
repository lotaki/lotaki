import json,glob,statistics as st
A={'fjall':[], 'redb2':[]}
for f in sorted(glob.glob('results/v6-*-s?-r?.jsonl')):
    s=[];r=None;x=None
    for l in open(f):
        try: j=json.loads(l)
        except: continue
        if j['cmd']=='stress-s': s.append(j)
        elif j['cmd']=='stress': r=j
        elif j['cmd']=='exit': x=j
    e=f.split('-')[1]; w=max(y['worst_ms'] for y in s)
    if r is None: r=dict(per_s=st.median(y['moves'] for y in s),p99=None,board_p99=None,peak_anon_mb=max(y['anon_mb'] for y in s))
    A[e].append((f[11:-6],r['per_s'],r['p99'],w,r['board_p99'],r['peak_anon_mb'],x and x['code'],x and 'oom_kill 0' in x['events'],len(s),max(y.get('disk_worst_ms',0) for y in s),max(y['disk_mb'] for y in s),s[-1]['load']))
for e,v in A.items():
    print(e); [print('  ',*x) for x in v]
    print('  over 1 s in',sum(x[3]>1000 for x in v),'of',len(v),'| moves/s median',st.median(x[1] for x in v),'| board p99 median',st.median(x[4] for x in v if x[4]),'| most memory',max(x[5] for x in v),'| seconds',sum(x[8] for x in v))
