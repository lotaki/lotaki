import re,glob,os
b=open('building.md').read(); P={}
for m in re.finditer(r'^\| (\d+\.\d+) ([^|]*)\| ([^|]*)\| ([ABC]) \|$',b,flags=re.M): P[m[1]]=m[2].strip()
key=lambda s:tuple(map(int,s.split('.')))
for f in sorted(glob.glob('*.md')):
    s=open(f).read()
    prose=re.sub(r'^ *```[\s\S]*?^ *```','',s,flags=re.M)
    bad=[l for l in re.findall(r'\]\((?!https?:|mailto:|#)([^)\s]+)\)',prose) if l.startswith(('/','..')) or (l.split('#')[0] and not os.path.exists(l.split('#')[0]))]
    pcs=[x for x in re.findall(r'[Pp]ieces? (\d+\.\d+)',s)+re.findall(r'\| (\d+\.\d+) \|$',s,flags=re.M) if x not in P]
    cols=[];last=None
    for i,l in enumerate(s.split('\n'),1):
        if l.startswith('|'):
            n=len(re.sub(r'`[^`]*`','x',l).rstrip()[1:-1].split('|'))
            if last and n!=last: cols.append(i)
            last=n
        else: last=None
    fences=s.count('```')%2
    print(f"{f:22} draft {re.search(r'draft (\d+)',s)[1]} words {len(s.split()):5} em {s.count(chr(8212))} links {bad} pieces {pcs} tables {cols} fence {fences} rather/instead {len(re.findall('rather than|instead of',s))}")
c=open('cases.md').read(); rows=re.findall(r'^\| (?!Case|---|Use case|What)(.*) \|$',c,flags=re.M)
print('case rows',len([l for l in c.split('\n') if re.search(r'\| (\d+\.\d+|\d+\.\d+ later) \|$',l)]))
print('pieces with no case row:',[p for p in P if not re.search(rf'\| {re.escape(p)} \|$',c+open('fabriq-match.md').read(),flags=re.M)].__len__())
