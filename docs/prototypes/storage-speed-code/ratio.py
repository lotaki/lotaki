# Per round, each variant's time divided by `none` in the same round. Prints the median ratio, the middle half, and the median time.
import json,sys,statistics as st
from collections import defaultdict
f=sys.argv[1]; key=sys.argv[2] if len(sys.argv)>2 else 'us'; base=sys.argv[3] if len(sys.argv)>3 else 'none'
d=defaultdict(dict); L=[]
for l in open(f):
    try: j=json.loads(l)
    except: continue
    if key in j and 'round' in j: d[(j.get('what','write'),j['v'])][j['round']]=j[key]; L.append(j['load'])
print(f, key, 'load %.0f to %.0f (median %.0f)'%(min(L),max(L),st.median(L)))
for w in dict.fromkeys(k[0] for k in d):
    for (x,v),r in d.items():
        if x!=w: continue
        b=d[(w,base)]; q=sorted((r[i]/b[i]-1)*100 for i in r if i in b); n=len(q)
        print(f"  {w:9}{v:10} rounds={n:3} median={st.median(r.values()):9.3f} us  vs {base}: {st.median(q):+6.1f}%  middle half {q[n//4]:+.1f}..{q[3*n//4]:+.1f}%  95% range of the median {q[max(0,int(n/2-0.98*n**.5))]:+.1f}..{q[min(n-1,int(n/2+0.98*n**.5))]:+.1f}%")
