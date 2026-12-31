# sum.py <files> : adds up the safety results: damage cases, power cuts, kills. Everything that isn't right, refused, an error on read or the allowed loss is shown
import re,sys
from collections import Counter
for f in sys.argv[1:]:
    name=None; tot={}; 
    for l in open(f,errors='replace'):
        m=re.match(r'^(== .*|## .*)',l)
        if m:
            t=re.sub(r': \d+ (cases|runs).*','',m.group(1).strip()); name=t[:110]; tot.setdefault(name,Counter()); continue
        m=re.match(r'^ +(\d+)  +(.*?) *(right|refused by our check|refused by the engine|error on read|lost, not yet recorded as flushed|SILENT loss|SILENT wrong|process aborts|panic.*|the process.*)$',l.rstrip())
        if m and name: tot[name][m.group(3)[:60]]+=int(m.group(1))
    print('--',f.split('/')[-1])
    for n,c in tot.items(): print('  ',n,sum(c.values()),dict(c))
