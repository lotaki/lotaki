import re,sys
t=open('spec/access.md').read()
g=re.search(r'```ebnf\n(.*?)```',t,re.S).group(1); g=re.sub(r'\(\*.*?\*\)','',g,flags=re.S)
def lex(s): return re.findall(r'"[^"]*"|[A-Za-z_]+|[=|;{}\[\]()]|,',s)
def parse(tok):
    def alt():
        o=[seq()]
        while p[0]<len(tok) and tok[p[0]]=='|': p[0]+=1; o.append(seq())
        return ('alt',o)
    def seq():
        o=[]
        while p[0]<len(tok) and tok[p[0]] not in ('|',')',']','}'):
            x=tok[p[0]]; p[0]+=1
            if x==',': continue
            if x=='(' : o.append(alt()); p[0]+=1
            elif x=='[': o.append(('opt',alt())); p[0]+=1
            elif x=='{': o.append(('rep',alt())); p[0]+=1
            elif x[0]=='"': o.append(('lit',x[1:-1]))
            else: o.append(('ref',x))
        return ('seq',o)
    p=[0]; r=alt(); assert p[0]==len(tok),tok[p[0]:]; return r
R={}
for m in re.finditer(r'(\w+)\s*=(.*?)\s;(?=\s*(?:\n|$))',g,re.S): R[m[1]]=parse(lex(m[2]))
KW={'when','except','approved','unless','within','of','with','from','as','for'}
used=set()
def refs(n):
    if n[0]=='ref': yield n[1]
    elif n[0] in('alt','seq'):
        for x in n[1]: yield from refs(x)
    elif n[0] in('opt','rep'): yield from refs(n[1])
prim={'expression','integer','string','name','table','link','column','columns','rank','value','line_end','type'}
print('names without a rule:',sorted({r for v in R.values() for r in refs(v)}-set(R)-prim))
def m(n,T,i):
    k=n[0]
    if k=='lit':
        lit=re.findall(r'\w+|==|!=|>=|<=|[^\w\s]',n[1]);
        if [x for x in T[i:i+len(lit)]]==lit: yield i+len(lit)
    elif k=='alt':
        for x in n[1]: yield from m(x,T,i)
    elif k=='seq':
        def go(j,i):
            if j==len(n[1]): yield i; return
            for e in m(n[1][j],T,i): yield from go(j+1,e)
        yield from go(0,i)
    elif k=='opt': yield from m(n[1],T,i); yield i
    elif k=='rep':
        for e in m(n[1],T,i):
            if e>i: yield from m(n,T,e)
        yield i
    elif n[1] in R: used.add(n[1]); yield from set(m(R[n[1]],T,i))
    elif n[1]=='expression':
        stop={'and','or','not','when','unless','is','within','where','except','has','approved','==','!=','<','>','<=','>=','in','same'}
        d=0
        for e in range(i,len(T)):
            if d==0 and T[e] in stop: break
            if e>i and re.match(r'[\w"]',T[e]) and re.match(r'[\w")\]]',T[e-1]): break   # two words side by side are no expression
            if T[e] in '([' : d+=1
            if T[e] in ')]':
                d-=1
                if d<0: break
            if d==0 and T[e]==',': break
            if d==0: yield e+1
    elif i<len(T):
        x=T[i]; r=n[1]
        if r=='line_end' and x=='\n': yield i+1
        if r=='integer' and x.isdigit() or r=='string' and x[0]=='"' or r in('name','table','link','column','rank','type') and re.fullmatch(r'[a-z_]\w*',x) or r=='value' and (x[0]=='"' or x.isdigit()): yield i+1
        if r=='columns':
            e=i
            while re.fullmatch(r'[a-z_]\w*',T[e]):
                e+=1; yield e
                if e<len(T)-1 and T[e]==',': e+=1
                else: break
WORDS={'and','or','not','==','!=','<','>','<=','>=','in'}
def two_readings(T):
    """A bare ?? in the same stretch, at the same depth, as not, and, or or a comparison."""
    seen=[[False,False]]; behind=[False]
    for x in T:
        if x in '([': behind.append(False)
        elif x in ')]' and len(behind)>1: behind.pop()
        elif x=='where': behind[-1]=True
        elif x in ('and','or') and behind[-1]: return True
        elif x in ('except','when','unless'): behind[-1]=False
    for x in T:
        if x in '([': seen.append([False,False]); continue
        if x in ')]' and len(seen)>1:
            if all(seen.pop()): return True
            continue
        if x in ('when','unless','require','except','where'):
            if all(seen[-1]): return True
            seen[-1]=[False,False]
        if x=='??': seen[-1][0]=True
        if x in WORDS: seen[-1][1]=True
    return any(all(q) for q in seen)
def ok(rule,s):
    s=re.sub(r',[ \t]*\n\s*',', ',s)
    s=re.sub(r'\n\s*(?=(and|or|when|unless|except|approved|within)\b(?! level [a-z_]+[ \t]*(\n|$)| label [a-z_]+([ \t]*,[ \t]*[a-z_]+)*[ \t]*(\n|$)| opens (freely|with)\b))',' ',s) if rule=='table_rule' else s
    if rule=='table_rule' and '\n' in s.strip(): return False
    if re.search(r'(cleared for|cleared to|take|membership of|fact) \w+, (?!cleared |membership |fact |take |"|\w+\.)',s) and 'may give' in s: return False
    if re.match(r'(table|role)\s+lotaki\b',s.strip()): return False
    for lp in re.findall(r'\blotaki\.(\w+)|"lotaki\.([^"]*)"',s):
        if (lp[0] or lp[1]) not in ('keys','access_log','settings','tenants','server'): return False
    if re.match(r'allow\b.*\bold\s*\.',s): return False
    T=re.findall(r'"[^"]*"|\w+|==|!=|>=|<=|\?\?|\n|[^\w\s]',s)
    if rule!='role_block': T=[x for x in T if x!='\n']
    return not two_readings(T) and any(e==len(T) for e in m(('ref',rule),T,0))
src=re.search(r'## An example.*?```\n(.*?)```',t,re.S).group(1); src=re.sub(r'\n {8,}',' ',src); n=bad=0
def chk(rule,s):
    global n,bad; n+=1
    if not ok(rule,s): bad+=1; print('NOT ACCEPTED',rule,':',s)
i=0; L=[l.strip() for l in src.split('\n')]
while i<len(L):
    l=L[i]; i+=1
    if not l: continue
    if l.startswith('table'):
        while L[i]!='}':
            if L[i]: chk('table_rule',re.sub(r'\s+',' ',L[i]))
            i+=1
        i+=1
    elif l.startswith('role'):
        while '}' not in l: l+='\n'+L[i]; i+=1
        chk('role_block',l)
    elif l.startswith('never lent'): chk('lent',l)
    elif l.startswith('fact'): chk('fact',l)
    elif l.startswith('rules'): chk('functions',l)
    elif l.startswith('levels'): chk('levels',l)
    elif l.startswith('labels'): chk('labels',l)
    elif l.startswith('never'): chk('giving',l)
    elif l.startswith('total'):
        b=l
        while not L[i]=='}': b+=' '+L[i]; i+=1
        i+=1; chk('total',b+' }')
print(n,'lines,',bad,'not accepted; rules never used by the example:',sorted(set(R)-used))
for r,s in [('table_rule','allow read'),('table_rule','require set price'),('table_rule','limit one side'),('role_block','role x { give y }'),('table_rule','share owner > editor'),('table_rule','show card as first(4)'),('table_rule','allow read of name when member'),('table_rule','allow insert of name when member'),('table_rule','allow read, update of name when member'),('table_rule','require not data.blocked ?? true'),('table_rule','require site != user.site ?? "HQ"'),('role_block','role x { may give y asset.read }'),('role_block','role x { emergency }'),('table_rule','require has team.member where person == user.id and until > now() except support'),('table_rule','allow update when old.a == 1'),('role_block','role x { may give cleared for medical, legal }'),('role_block','role x { may give membership of night, day }'),('role_block','role x { may give cleared to secret, clerk }'),('role_block','role x { may give take on_call, clerk }'),('role_block','role x { lotaki.made_up }'),('role_block','role x { "lotaki.made_up" }')]: assert not ok(r,s),s
for s in ['require site == "A"\n  and level secret','require site == "A"\n  or label legal, medical','require site == "A"\n  or opens freely','allow read when','allow read when a and','require not','allow read when has','require x within days','allow read when (member','allow read when a is full','require sum(amount, 7 days)','require sum(amount, same supplier, 7 days) > 10000']: assert not ok('table_rule',s),s
for s in ['allow read when not (member and a == 1) or b is not empty','require has team.member where (person == user.id and until > now()) except support','require site in [1, 2] and not blocked','require not (data.blocked ?? true)','allow read when data.open ?? false','level from secrecy','salary level secret','label from kind','owner can hand on','allow update of a, b when member','require site == "A"\n  and level < 5','require site == "A"\n  or label == "x"','require sum(amount, same supplier, by paid_at, 7 days where status == "paid") <= 10000','require count(by created_at, 1 hours) < 10','limit 200 different patient via patient per person per day']: assert ok('table_rule',s),s
for s in ['role x { may give a, b; asset.read }','role x {\n  may give a, b\n  asset.read,\n  asset.update\n}','role x { cleared to secret; may give cleared for legal, membership of night and pass on }','role x { may give cleared for medical, "asset.pay" }','role x { take on_call; may give clerk, cleared for medical, cleared for legal, take on_call }','role x { lotaki.keys, lotaki.access_log, lotaki.settings, lotaki.tenants }']: assert ok('role_block',s),s
assert ok('functions','rules may use inside, near')
print('wrong lines refused and harder ones accepted')
p=open('permissions.md').read()+'\n'+open('dx.md').read()
for b in [b for lang,b in re.findall(r'^```(\w*)\n(.*?)^```$',p,re.S|re.M) if not lang]:
    b=re.sub(r'//.*','',b); b=re.sub(r'\n {8,}',' ',b);
    for mm in re.finditer(r'table \w+ \{\n(.*?)\n\}',b,re.S):
        for l in mm[1].split('\n'):
            if l.strip(): chk('table_rule',re.sub(r'\s+',' ',l.strip()))
    for mm in re.finditer(r'^role [^{\n]*\{[^}]*\}',b,re.M): chk('role_block',mm[0])
print('with permissions.md and dx.md:',n,'lines,',bad,'not accepted')

import json
G=lambda c:[('role_block' if x.startswith('role') else x.split()[0],x) for x in c]
k=0
for f in ('decisions','shown','saving'):
    d=json.load(open(f'spec/cases/access/{f}.json'))
    for r,l in G(d['schema']): assert ok(r,l),l
    for c in d['cases']:
        k+=1
        if 'role' in c: assert ok('role_block',c['role'])==(c.get('refused')!='unexpected'),c; continue
        for l in c['lines']+c.get('folder_lines',[]):
            by_grammar=c.get('refused') in ('unexpected','missing','brackets_needed') or (c.get('refused')=='not_allowed_here' and l.startswith('allow'))
            assert ok('table_rule',l)==(not by_grammar),(c['name'],l)
print(k,'cases read')
