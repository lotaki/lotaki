# Rules of merging.md, draft 4. A server applies transactions in arrival order; the result must not depend on it.
# Covers: numbers per device and branch, server-side "just after", ties, deletes per place, whole items, plain value against inside,
# markers for removed places, undo, refused edits sent again. Leaves out: text formatting, access, clocks across restarts, two lives.
import random,sys,copy
SEEN=True
def fresh(): return dict(log={},seen={},undone=set(),answers={})
def eff(st,i,memo):                                  # own time, or just after what it replaced
    if i in memo: return memo[i]
    e=st['log'][i]; t=(e['t'],0,i[0])
    r=e.get('rep')
    if r is not None and r in st['log']:
        b=eff(st,r,memo)
        if b>=t: t=(b[0],b[1]+1,i[0])
    memo[i]=t+(i[1],i[2]); return memo[i]
def apply(st,e):
    i=e['id']; key=(i[0],i[1]); n=i[2]; have=st['seen'].get(key,0)
    if n<=have: return st['answers'][i]              # the saved answer, whatever it was
    if n>have+1: return 'missing'
    st['seen'][key]=n
    st['answers'][i]='ok'; st['log'][i]=e; return 'ok'
def view(st,mark=True):
    m={}; L={i:e for i,e in st['log'].items() if i not in st['undone']}
    T=lambda i: eff(st,i,m)
    best={}
    def put(place,i,v):
        if place not in best or T(i)>best[place][0]: best[place]=(T(i),v,i)
    cnt=0; dels=[]
    for i,e in L.items():
        k=e['k']
        if k=='val': put('val',i,e['v'])
        elif k=='cnt': cnt+=e['v']
        elif k=='tag+': put(('tag',e['v'],i),i,1)
        elif k in('ins','mov'): put(('pos',e['i']),i,(i,e['ref']))
        elif k=='fld': put(('fld',e['i'],e['v'][0]),i,e['v'][1])
        elif k=='set':
            put(('map',)+e['p'],i,e['v'])
            if e.get('sees') and SEEN: dels.append(e)      # replacing also removes what its author saw on the other side
        elif k=='del': dels.append(e)
    # a deletion names, for every place it removed, the newest edit its author had seen there; anything not newer goes
    cut={}
    for e in dels:
        for place,i in e['sees'].items():
            if i in st['log']: cut[place]=max(cut.get(place,(-1,)),T(i))
    alive=lambda pl: best[pl][0]>cut.get(pl,(-1,))
    tags=set()
    for pl in best:
        if pl[0]=='tag' and best[pl][0]>cut.get(('tag',pl[1]),(-1,)): tags.add(pl[1])
    items=[pl[1] for pl in best if pl[0]=='pos' if alive(pl) or any(alive(q) for q in best if q[0]=='fld' and q[1]==pl[1])]
    # places: every insert or move ever accepted is a place, removed ones stay as markers while something hangs on them
    slots={i:e['ref'] for i,e in st['log'].items() if e['k'] in('ins','mov')}
    used={best[('pos',x)][2] for x in items}
    if mark:
        while True:
            hang=set(slots.values()); drop=[i for i in slots if i not in used and i not in hang]
            if not drop: break
            for i in drop: del slots[i]
    kids={}
    for i,r in slots.items(): kids.setdefault(r,[]).append(i)
    order=[]
    stack=sorted(kids.get(None,[]),key=T)
    while stack:
        i=stack.pop(); order.append(i); stack+=sorted(kids.get(i,[]),key=T)
    items.sort(key=lambda x:order.index(best[('pos',x)][2]))
    lst=[(x,tuple(sorted((q[2],best[q][1]) for q in best if q[0]=='fld' and q[1]==x))) for x in items]
    mp={pl[1:]:(best[pl][0],best[pl][1]) for pl in best if pl[0]=='map' and alive(pl)}
    def tidy(ps,depth):                               # newest side decides plain value or inside, that side stays whole
        plain=[p for p in ps if len(p)==depth]; inside=[p for p in ps if len(p)>depth]
        if plain and inside:
            if mp[plain[0]][0]>max(mp[p][0] for p in inside): inside=[]
            else: plain=[]
        out=list(plain)
        for k in sorted({p[depth] for p in inside}): out+=tidy([p for p in inside if p[depth]==k],depth+1)
        return out
    keep=[]
    for k in {p[0] for p in mp}: keep+=tidy([p for p in mp if p[0]==k],1)
    return dict(val=best.get('val',(0,None))[1],cnt=cnt,tags=sorted(tags),list=lst,map={p:mp[p][1] for p in sorted(keep)}),best
def history(rng,nd=3,rounds=12):
    srv=fresh(); dev={d:dict(st=fresh(),wait=[],n={0:0,1:0}) for d in range(1,nd+1)}; E=[]; now=100; und=[]
    for _ in range(rounds*nd):
        now+=rng.choice([0,0,1,5]); d=rng.choice(list(dev)); D=dev[d]
        if rng.random()<.3:
            for e in D['wait']: assert apply(srv,copy.deepcopy(e))=='ok'
            D['wait']=[]; D['st']=copy.deepcopy(srv); continue
        st=D['st']; v,best=view(st); br=rng.choice([0,0,1]); D['n'][br]+=1; i=(d,br,D['n'][br]); e=dict(id=i,t=now+rng.choice([0,0,0,-40,30])*1)
        k=rng.choice(['val','cnt','tag+','tag-','ins','ins','mov','mov','fld','fld','del','set','set','unset']); live=[x for x,_ in v['list']]
        if k in('mov','fld','del') and not live: k='ins'
        def rep(pl): 
            if pl in best: e['rep']=best[pl][2]
        if k=='val': rep('val'); e['v']=i
        elif k=='cnt': e['v']=rng.choice([-1,1,2])
        elif k=='tag+': e['v']=rng.choice('abc')
        elif k=='tag-':
            t=rng.choice('abc'); s=[pl for pl in best if pl[0]=='tag' and pl[1]==t]; e['sees']={('tag',t):best[max(s,key=lambda q:best[q][0])][2]} if s else {}
            k='del'
        elif k in('ins','mov'):
            e['ref']=rng.choice([None]+[best[('pos',x)][2] for x in live]); e['i']=i if k=='ins' else rng.choice(live); rep(('pos',e['i']))
        elif k=='fld': x=rng.choice(live); f=rng.choice('xy'); e['i']=x; e['v']=(f,i); rep(('fld',x,f))
        elif k=='del': x=rng.choice(live); e['sees']={pl:best[pl][2] for pl in best if pl[0] in('pos','fld') and pl[1]==x}
        else:
            p=rng.choice([('a',),('a','b'),('a','b','c'),('a','z'),('d',)]); near=[pl for pl in best if pl[0]=='map' and (pl[1:][:len(p)]==p or p[:len(pl)-1]==pl[1:])]
            if k=='set':
                e['p']=p; e['v']=i
                if near: e['rep']=best[max(near,key=lambda q:best[q][0])][2]
                e['sees']={pl:best[pl][2] for pl in near if pl[1:]!=p}
            else: e['sees']={pl:best[pl][2] for pl in near if pl[1:][:len(p)]==p}; k='del'
        e['k']=k; assert apply(st,copy.deepcopy(e))=='ok'; D['wait'].append(e); E.append(e)
    return E
def run(E,rng,undo=None,mark=True):
    q={}; st=fresh()
    for e in E: q.setdefault((e['id'][0],e['id'][1]),[]).append(e)
    at=rng.randrange(len(E)+1) if undo else None; n=0; pend=undo
    while any(q.values()):
        if pend and n>=at and pend in st['log']: st['undone'].add(pend); pend=None
        d=rng.choice([d for d in q if q[d]]); e=q[d].pop(0); assert apply(st,copy.deepcopy(e))=='ok'; n+=1
        if rng.random()<.2: assert apply(st,copy.deepcopy(e))=='ok'
    if pend: st['undone'].add(pend)
    return view(st,mark)[0]
def alone(seed):                                      # one person, always online: nothing they replaced or removed may return
    r=random.Random(seed); st=fresh()
    for n in range(1,10):
        v,best=view(st); p=r.choice([('a',),('a','b'),('a','c'),('a','b','x')]); near=[pl for pl in best if pl[0]=='map' and (pl[1:][:len(p)]==p or p[:len(pl)-1]==pl[1:])]
        i=(1,0,n); before=set(v['map'].items())
        if r.random()<.25: e=dict(id=i,t=n,k='del',sees={pl:best[pl][2] for pl in near if pl[1:][:len(p)]==p}); new=set()
        else:
            e=dict(id=i,t=n,k='set',p=p,v=i,sees={pl:best[pl][2] for pl in near if pl[1:]!=p}); new={(p,i)}
            if near: e['rep']=best[max(near,key=lambda q:best[q][0])][2]
        apply(st,e)
        if set(view(st)[0]['map'].items())-before-new: return True
    return False
# ---- numbers and identities: phones restored from backups, copied profiles, crashes after sending, a restored server
def counting(seed,own=True):
    r=random.Random(seed); uid=[0]; ids=[0]; made=0
    def newid(): ids[0]+=1; return ids[0]
    srv=dict(n={},seen={},val=0); snap=copy.deepcopy(srv)
    dev=[dict(id=newid(),num=0,wait=[]) for _ in range(2)]; back=copy.deepcopy(dev); must=set(); body={}
    def send(d,crash):
        """one round trip; crash: the answers never reach the device's disk"""
        w=copy.deepcopy(d); tries=0
        while w['wait'] and tries<30:
            tries+=1; u,n=w['wait'][0]; have=srv['n'].get(w['id'],0); key=u if own else (w['id'],n)
            if key in srv['seen'] and (own or srv['seen'][key]==1): w['wait'].pop(0); continue
            if n!=have+1:                                  # used for something else, or a gap: a new ID, and new numbers for what waits
                w['id']=newid(); w['wait']=[(x,k) for k,(x,_) in enumerate(w['wait'],1)]; w['num']=len(w['wait']); continue
            srv['n'][w['id']]=n; srv['seen'][key]=1; srv['val']+=1; must.add(u); w['wait'].pop(0)
        if not crash: d.update(w)
    for _ in range(40):
        k=r.random(); j=r.randrange(len(dev)); d=dev[j]
        if k<.45: uid[0]+=1; d['num']+=1; d['wait'].append((uid[0],d['num']))
        elif k<.68: send(d,False)
        elif k<.78: send(d,True)
        elif k<.84: back[j]=copy.deepcopy(d)
        elif k<.90: dev[j]=copy.deepcopy(back[j])         # what only that phone had is gone with it
        elif k<.93 and len(dev)<4: dev.append(copy.deepcopy(d)); back.append(copy.deepcopy(d))
        elif k<.96: snap=copy.deepcopy(srv); smust=set(must)
        elif k<.98 and 'smust' in dir(): srv=copy.deepcopy(snap); must=set(smust)
    for d in dev: must|={u for u,_ in d['wait']}
    for d in dev: send(d,False)
    return srv['val'],len(must)
if __name__=='__main__':
    n=int(sys.argv[1]); base=int(sys.argv[2]) if len(sys.argv)>2 else 0; bad=ubad=twice=0
    for seed in range(base,base+n):
        r=random.Random(seed); E=history(r)
        if not E: continue
        V=[run(E,r) for _ in range(4)]; bad+=any(v!=V[0] for v in V)
        ids=[x for x,_ in V[0]['list']]; twice+=len(ids)!=len(set(ids))
        for p in V[0]['map']: assert not any(q!=p and q[:len(p)]==p for q in V[0]['map'])
        u=r.choice(E)['id']; U=[run(E,r,undo=u) for _ in range(4)]; ubad+=any(v!=U[0] for v in U)
    print(f'{n} histories: order matters {bad}, with an undo {ubad}, item twice {twice}')
    a=sum(alone(s) for s in range(4000)); SEEN=False; b=sum(alone(s) for s in range(4000)); SEEN=True
    print(f'something replaced on purpose comes back: {a} of 4000, with draft 3: {b}')
    c=[counting(s) for s in range(4000)]; o=[counting(s,False) for s in range(4000)]
    print('counted wrong, own identity:',sum(x!=y for x,y in c),'of',len(c),' by device and number only:',sum(x!=y for x,y in o))
