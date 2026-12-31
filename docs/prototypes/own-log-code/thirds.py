# thirds.py : V6, moves a second and worst write before, while and after an old moment is held (seconds 5-24, 25-49, 50-74)
import json, glob, re
from statistics import mean
for f in sorted(glob.glob('results/v6/*.jsonl')):
    s=[json.loads(l) for l in open(f) if '"stress-s"' in l]; t=[s[5:25],s[25:50],s[50:75]]
    if len(s)<75: continue
    print(f"{re.sub('.*/|.jsonl','',f):14}", '  '.join(f"{mean(x['moves'] for x in p):7.0f}/s worst {max(x['worst_ms'] for x in p):6.0f} ms (disk {max(x['disk_worst_ms'] for x in p):5.0f})" for p in t))
