import json,glob
for f in sorted(glob.glob('results/v6-*.jsonl')):
    r=None; s=[]; ex=None; o=None; last=''
    for l in open(f):
        try: j=json.loads(l)
        except: last=l.strip()[:150]; continue
        c=j['cmd']
        if c=='stress': r=j
        elif c=='stress-s': s.append(j)
        elif c=='exit': ex=j
        elif c=='stress-open': o=j
        elif c=='verify': print(f, j)
    if o: print(f"\n{f}: opened in {o['secs']} s, {o['disk_mb']:.0f} MB on disk; exit {ex and ex['code']} {ex and ex['events']} {last}")
    if s:
        for k,g in ((0,[x for x in s if not x['snapshot']]),(1,[x for x in s if x['snapshot']])):
            if g: print(f"   snapshot held={k}: moves/s median {sorted(x['moves'] for x in g)[len(g)//2]}, worst {max(x['worst_ms'] for x in g):.0f} ms, seconds with no move {sum(x['moves']==0 for x in g)}, disk {g[0]['disk_mb']}..{max(x['disk_mb'] for x in g)}..{g[-1]['disk_mb']} MB, anon max {max(x['anon_mb'] for x in g)} MB, load {min(x['load'] for x in g):.0f}..{max(x['load'] for x in g):.0f}")
    if r: print('   ',{k:v for k,v in r.items() if k not in('cmd','v','label')})
