import re,sys
d=sys.argv[1]; b=open(d+'/building.md').read()
P={}
for l in b.splitlines():
    m=re.match(r'\| (\d+\.\d+) (.*?) \| ([\d., ]*) ?\| ([ABC]) \|',l)
    if m: P[m[1]]=(m[2],[x.strip() for x in m[3].split(',') if x.strip()],m[4])
print(len(P),'pieces',{k:sum(v[2]==k for v in P.values()) for k in'ABC'})
print('unknown needs',[(k,n) for k,v in P.items() for n in v[1] if n not in P])
def up(k,s=None):
    s=set() if s is None else s
    for n in P[k][1]:
        if n not in s: s.add(n); up(n,s)
    return s
for k in P: assert k not in up(k),k
print('no cycles')
last={}
for k in P: last[k.split('.')[0]]=k
for ph,a in last.items():
    miss=[k for k in P if k.split('.')[0]==ph and k!=a and k not in up(a)]
    print('phase',ph,'attack/last',a,'does not wait for',miss)
for k in ['11.14','11.15','11.7','11.3','11.4']: print(k,'waits for in phase 11:',sorted((n for n in up(k) if n.startswith('11.')),key=lambda x:int(x[3:])))
print('pieces that need a phase 11 piece:',[k for k,v in P.items() if not k.startswith('11.') and any(n.startswith('11.') for n in v[1])])
for f in('cases.md','fabriq-match.md','languages.md'):
    bad=[]
    for i,l in enumerate(open(d+'/'+f),1):
        if l.startswith('|'):
            c=[x.strip() for x in l.strip().strip('|').split('|')][-1]
            for m in re.findall(r'^(\d+\.\d+)$|(?:^|[ ,])(\d+\.\d+)(?=,|$)',c):
                x=m[0] or m[1]
                if x not in P: bad.append((i,x))
    print(f,'unknown pieces',bad)
rows=[l for l in open(d+'/cases.md') if re.search(r'\| 11\.\d+ \|$',l.strip())]
from collections import Counter
c=Counter(re.search(r'(11\.\d+) \|$',l.strip())[1] for l in rows); print('phase 11 case rows',len(rows),dict(c)); print('phase 11 pieces with no case:',[k for k in P if k.startswith('11.') and k not in c])
