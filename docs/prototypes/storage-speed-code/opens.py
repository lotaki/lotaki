import json,sys,statistics as st
from collections import defaultdict
d=defaultdict(list)
for f in sys.argv[1:]:
    for l in open(f):
        try: j=json.loads(l)
        except: continue
        if j['cmd']=='open': d[j['v'],j['label']].append(j)
print(f"{'':52} n  ready: median (range) s        check  open  journal  cached before  read from disk  size  memory  load  log rows")
for (v,l),r in sorted(d.items()):
    m=lambda k: st.median(x[k] for x in r)
    print(f"{v:6}{l:46}{len(r):2}  {m('ready_s'):7.3f} ({min(x['ready_s'] for x in r):.3f}..{max(x['ready_s'] for x in r):.3f})  {m('check_s'):6.3f} {m('open_s'):6.3f}  {m('journal_mb'):6.0f}MB  {max(x['cached_before'] for x in r)*100:5.1f}%  {m('device_mb'):7.0f}MB {m('disk_mb'):6.0f}MB {m('rss_mb'):6.0f}MB  {m('load'):.0f}  {max(x['log'] for x in r)}")
