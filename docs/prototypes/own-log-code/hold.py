# hold.py : what an old moment costs while it's held, from results/hold.jsonl
import json
from collections import defaultdict
d=defaultdict(list); cur=[]; worst=0; old=[]
for l in open('results/hold.jsonl'):
    j=json.loads(l)
    if j['at']=='start': worst=0; old=[]; d0=j['disk_mb']
    worst=max(worst,j['worst_commit_ms']);
    if j['old_board_ms']==j['old_board_ms'] and j['moves']: old.append(j['old_board_ms'])
    if j['at'] in('stopped',): d[(j['v'],j['hold'])].append((round(j['moves']/j['secs']),j['mem_mb'],j['disk_mb']-d0,round(j['written_mb']*1e6/j['moves']),worst,max(old) if old else None,j['load'],j['moves']))
for k,v in sorted(d.items()): print(k,'moves/s, memory MB, disk grew MB, bytes written per move, worst commit ms, slowest old board ms, load, moves'); [print('    ',x) for x in v]
