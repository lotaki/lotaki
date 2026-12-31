import json, glob
for f in ['written','written1','writtenfull','writtenR16']:
    for l in open(f'results/{f}.jsonl'):
        j=json.loads(l)
        if j['moves'] and j['at'] in('landed','settled'): print(f"{f:12} {j['v']:6} {j['at']:8} moves {j['moves']:7} in {j['secs']:5.1f} s  {j['written_mb']*1e6/j['moves']:8.0f} bytes per move  files {j['disk_mb']} MB  memory {j['mem_mb']} MB  load {j['load']}  {j['info'][-60:]}")
