import json,glob
tot={}
for f in sorted(glob.glob('results/v6-*r[34567].jsonl')):
    if 'alone' in f: continue
    s=[json.loads(l) for l in open(f) if l.startswith('{"cmd":"stress-s"')]; e=f.split('-')[1]
    for i,x in enumerate(s):
        if x['worst_ms']>1000:
            near=max(y['disk_worst_ms'] for y in s[max(0,i-1):i+2]); t=tot.setdefault(e,[0,0]); t[0]+=1; t[1]+=near>0.7*x['worst_ms']
            print(f,'second',x['s'],'worst move',x['worst_ms'],'ms; worst raw flush within a second of it',near,'ms')
print({k:f"{v[0]} seconds with a move over 1 s, {v[1]} of them with the disk itself stalled as long" for k,v in tot.items()})
