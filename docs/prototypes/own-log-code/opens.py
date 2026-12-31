import json, sys, statistics as S, collections
d = collections.defaultdict(list)
for l in open(sys.argv[1]):
    try: j = json.loads(l)
    except ValueError: continue
    d[j['label']].append(j)
for k, v in d.items():
    g = lambda f: [x[f] for x in v]; print(f"{k:8} ready {S.median(g('ready_s')):7.2f} s ({min(g('ready_s')):.2f} to {max(g('ready_s')):.2f})  own check {S.median(g('check_s')):.2f}  memory {max(g('rss_mb'))} MB  read {S.median(g('device_mb')):.0f} MB  files {S.median(g('disk_mb')):.0f} MB  {len(v)} rounds  load {min(g('load'))} to {max(g('load'))}  {v[-1].get('own','')}")
