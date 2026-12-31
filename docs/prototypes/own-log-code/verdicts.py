# verdicts.py <file> <1|64> [names] : pass marks round by round. V2: p99 under twice the p99 of the disk's own 1 KB flush in the same round. V3: p99 under 25 ms
import json, sys, statistics as S
rounds = []; cur = None
for l in open(sys.argv[1]):
    try: j = json.loads(l)
    except ValueError: continue
    if j['cmd'] == 'run': run = j['run']; seen = {}
    if j['cmd'] != 'lane' or j['round'] < 0: continue
    if j['round'] not in seen: seen[j['round']] = {}; rounds.append(seen[j['round']])
    seen[j['round']][j['v']] = j
med = lambda q: f'{S.median(q):8.2f} ({min(q):.2f} to {max(q):.2f})'
ls = [x['load'] for r in rounds for x in r.values()]; print(len(rounds), 'rounds, load', min(ls), S.median(ls), max(ls))
for v in ['flush-1KB'] + (sys.argv[3:] or ['L', 'R', 'fjall', 'redb2']):
    q = [r for r in rounds if v in r and 'flush-1KB' in r]; g = lambda k: [r[v][k] for r in q]
    met = sum(r[v]['p99'] < (2 * r['flush-1KB']['p99'] if sys.argv[2] == '1' else 25) for r in q)
    print(f"{v:10} per s {med(g('per_s'))}  p50 {med(g('p50'))}  p99 {med(g('p99'))}  max {med(g('max'))}  met in {met} of {len(q)}" + (f"  group {S.median(g('group')):.0f}" if 'group' in q[0][v] else ''))
