"""When may a key go, and is everything done that has to follow? Tenants move, are deleted, and arrive a second time, while people are erased. See "How a key goes" in storage-pages.md.

Every lane has a log and one or two stores, each durable up to some line, and files with search entries. Lanes stop and open again, second stores fall behind and are struck off, a lane is
lost and restored from an older backup, and so is the whole installation. `home` is tenant 1 in lane 0 and holds shared rows whose keys every tenant may open in unindexed `carried` columns
(never indexed or fast-totaled in a tenant lane), and whose erasure waits until every open lane has confirmed phase 1 (stopped lanes confirm before opening). Transactions seal their lines
first and commit later, and rows whose sealed values nobody can read any more still change. The storage for backups, which has the list of who is erased, can be out of reach. An opening
needs the key of every sealed line past the store's point. Everything that happens is one small step, begun from what's stored, so the program can end between any two.

Not covered here (modeled in scrub_model.py, turn_model.py and recovery_model.py instead): row-by-row entry scrubbing, turns for long blocks, tree byte encodings, single-tenant cross-installation restore with `(1, K_Shared)` in `carried`, and later schema indexing or fast totals on an existing `carried` column.
    python3 -I spec/key_model.py [runs] [first seed]     and then again with each rule left out, which has to be noticed"""
import copy, random, sys
class Wrong(Exception): pass
PEOPLE = ('ann', 'bob')
HOME = 1
SHARED = 'shared_ann'
class Lane:
    def __init__(s, stores): s.log = []; s.points = [0] * stores; s.struck = set(); s.up = True; s.lost = False; s.refuses = {}; s.backup = (set(), set()); s.named = set(); s.files = set()
    def stores(s): return [n for n in range(len(s.points)) if n not in s.struck]                # named: the search entries that show a value. files: what old table files still have of them
class World:
    KEPT = ('r', 'rule', 'listed', 'accepted', 'told_no', 'storage', 'next', 'run', 'saved')       # what a restore of the installation doesn't take back
    def __init__(s, r, rule):
        s.r, s.rule = r, rule; s.saved = None; s.storage = True; s.next = 2; s.run = 0
        s.listed = set(); s.accepted = set(); s.told_no = set()                                 # next to the backups: (lasting ID, person) or (tenant number, None)
        s.lanes = [Lane(r.randint(1, 2)) for _ in range(3)]; s.keys = {(HOME, SHARED)}          # keys: (tenant, ID). 0 is unbound run key, 1 is `home`, 2+ are customer tenants
        s.known = set(); s.erasing = {}; s.where = {HOME: 0}; s.target = {}; s.held = {HOME: {0}}; s.arriving = set(); s.going = set(); s.gone = set(); s.copies = {HOME: 'home'}; s.runs = {}; s.due = set()
        s.line(0, HOME, SHARED)
        s.prepared = []; s.arrive(done=True, lasting='shop')                                    # known: the copy of the list in `home`. due: lanes whose old files still have to be merged for a tenant
    def live(s): return [t for t in sorted(s.where) if t != HOME and t not in s.going | s.gone | s.arriving]
    def all_live(s): return ([HOME] if not s.lanes[0].lost else []) + s.live()
    # keys and lines
    def key(s, t, i):
        if s.rule == 'found by the ID alone': return next((k for k in sorted(s.keys) if k[1] == i), None)
        if (t, i) in s.keys: return t, i
        if i == SHARED and (HOME, SHARED) in s.keys and s.rule != '1 is passed over': return HOME, SHARED
        return (0, i) if (0, i) in s.keys and i in s.runs.get(t, ()) and s.rule != '0 is passed over' else None
    def line(s, lane, t, i):
        l = s.lanes[lane]; l.log.append((t, i))
        if i in (*PEOPLE, SHARED): l.named.add((t, i)); l.files.add((t, i))
    def last(s, lane, match): return max([n for n, l in enumerate(s.lanes[lane].log, 1) if match(l)], default=0)
    def durable(s, t, match):
        """is every store that can still need a line like this past the last one?"""
        for lane in [s.where[t]] if s.rule == 'only the lane it lives in' else sorted(s.held[t]):
            l = s.lanes[lane]
            if l.lost: return False
            if any(l.points[n] < s.last(lane, match) for n in (l.stores()[:1] if s.rule == 'first store only' else l.stores())): return False
        return True
    # transactions
    def write(s):
        if not s.live(): return
        t = s.r.choice(s.live())
        if s.r.random() < .2: s.run += 1; s.runs.setdefault(t, []).append(f'run {s.run}'); s.keys.add((0, f'run {s.run}'))
        i = s.r.choice(['own', *PEOPLE, SHARED, *s.runs.get(t, [])])
        lanes = {s.where[t], s.target.get(t, s.where[t])}
        if i == SHARED:
            # A tenant can open `shared_ann` for an unindexed `carried` column (unless erased), and can never index it in its own lane.
            if not s.key(t, SHARED) and ('home', SHARED) not in s.known: raise Wrong(f'tenant {t} cannot open live shared key {SHARED} in a `carried` column')
            if any(s.lanes[l].refuses.get((HOME, SHARED), 0) >= 1 for l in lanes) or not s.key(t, SHARED): return
            for l in lanes: s.lanes[l].log.append((t, None))                                    # unindexed `carried` bytes in `row` need no key to replay
            if s.rule == 'shared key indexed in tenant' and s.where[t] != 0:                    # forbidden: an index or fast total added on `carried` in a tenant lane
                s.prepared.append((t, SHARED, False, s.where[t], s.target.get(t)))
            return
        if i in PEOPLE and s.r.random() < .2:                                                   # a row with a sealed value it had before is changed, deleted or moved. No lane has to open that value
            if s.rule == 'old sealed bytes are refused' and (not s.key(t, i) or any(s.lanes[l].refuses.get((t, i), 0) >= 2 for l in lanes)): raise Wrong('an ordinary change is refused, because the row still has a value nobody can read')
            for l in lanes: s.lanes[l].log.append((t, None))
            return
        new = s.r.random() < .7                                                                 # or only an entry that goes along with a row's change
        if not s.key(t, i) or any(s.lanes[l].refuses.get((t, i), 0) >= (1 if new else 2) for l in lanes): return
        s.prepared.append((t, i, new, s.where[t], s.target.get(t)))
        if s.r.random() < .7: s.commit()
    def commit(s):
        if not s.prepared: return
        t, i, new, lane, target = s.prepared.pop(s.r.randrange(len(s.prepared))); lanes = {lane, target} - {None}
        if t not in s.live() or s.where[t] != lane or s.target.get(t) != target or not all(s.lanes[l].up for l in lanes): return
        ref_key = (HOME, SHARED) if i == SHARED else (t, i)
        phase = max(s.lanes[l].refuses.get(ref_key, 0) for l in lanes)                          # what the lanes know by themselves: 1 refuses new values, 2 every line with the key
        if phase >= 2 and s.rule != 'phase 2 lets entries through' or phase == 1 and new: return
        if phase == 1 and s.rule == 'phase 1 refuses entries too': raise Wrong("an ordinary change is refused, although the pass hasn't reached its row")
        if s.rule != 'a late one goes in' and not s.key(t, i): return
        for l in lanes: s.line(l, t, i)
    # tenants
    def arrive(s, done=False, lasting=None):
        lane = s.r.randrange(3)
        if s.next > 6 or not s.lanes[lane].up or not s.storage: return
        t = s.next; s.next += 1; s.copies[t] = lasting or s.r.choice(['shop', 'shop', 'bank']); s.arriving.add(t); s.held[t] = {lane}; s.where[t] = lane
        for i in ('own', *PEOPLE): s.keys.add((t, i)); s.line(lane, t, i)
        if done: s.arriving.discard(t)
    def arrival(s):
        for t in sorted(s.arriving):
            if s.r.random() < .5:
                if not s.storage: continue
                s.arriving.discard(t)
                if s.rule != 'an arriving copy opens as it is': s.compare()
            else:                                                                               # it stopped, and what it brought is cleared away
                s.arriving.discard(t); s.end(t)
                if s.rule == 'a stopped arrival just goes': s.keys = {k for k in s.keys if k[0] != t}
                if s.rule == 'a stopped arrival stays': s.going.discard(t); s.gone.add(t)
    def move(s):
        if not s.live(): return
        t = s.r.choice(s.live()); a = s.where[t]
        if t in s.target:
            b = s.target[t]
            if not (s.lanes[a].up and s.lanes[b].up): return
            s.where[t] = b; del s.target[t]; s.lanes[a].named = {k for k in s.lanes[a].named if k[0] != t}; s.lanes[a].log.append((t, None))
            if s.rule != "a move out isn't noted": s.due.add((a, t))
            if s.rule == 'forgotten once it moved': s.held[t] = {b}
            return
        if any(k[0] == t and step == 'wait' for k, step in s.erasing.items()) and s.rule != 'move beside an erasure': return       # one that hasn't begun step 2 waits for the move
        free = [n for n, l in enumerate(s.lanes) if l.up and n != a]
        if not free or not s.lanes[a].up: return
        b = s.r.choice(free); s.target[t] = b; s.held[t].add(b); s.due.discard((b, t))
        for i in ('own', *PEOPLE):
            if (t, i) in s.lanes[a].named: s.line(b, t, i)
    def left(s):
        """a lane that a tenant has left is crossed out when none of its stores needs a line of the tenant any more"""
        for t in s.held:
            if t == HOME: continue
            for lane in sorted(s.held[t] - {s.where[t], s.target.get(t)}):
                l = s.lanes[lane]
                if not l.lost and all(l.points[n] >= s.last(lane, lambda x: x[0] == t) for n in l.stores()): s.held[t].discard(lane)
    def end(s, t):
        """record 22 takes the tenant out of its lanes. It has nothing sealed. A move ends first"""
        if t in s.target and s.rule != "a delete doesn't end the move": del s.target[t]
        s.going.add(t); s.listed.add((t, None)); s.known.add((t, None))
        for l in s.held[t]: s.lanes[l].log.append((t, None)); s.lanes[l].named = {k for k in s.lanes[l].named if k[0] != t}; s.due.add((l, t))
        if s.rule == 'run keys looked up too late': s.runs.pop(t, 0)
    def delete(s):
        if s.live() and s.storage:
            t = s.r.choice(s.live())
            if all(s.lanes[l].up for l in {s.where[t], s.target.get(t, s.where[t])}): s.accepted.add((t, None)); s.end(t)
    def deleted(s):
        for t in sorted(s.going - s.gone):
            if t not in s.target and (s.rule == 'tenant key after record 22' or s.durable(t, lambda x: x[0] == t and x[1])): s.keys -= {k for k in s.keys if k[0] == t or k[0] == 0 and k[1] in s.runs.get(t, ())}; s.gone.add(t)
    # erasing people
    def ask(s):
        choices = [(s.copies[t], p) for t in s.live() for p in PEOPLE] + ([('home', SHARED)] if (HOME, SHARED) in s.keys else [])
        if not choices: return
        k = s.r.choice(choices); x = s.r.random()
        if k in s.known | s.listed: return
        if not s.storage: return                                                                # it doesn't begin, and you're told
        if s.rule != 'on the list at the end': s.listed.add(k)
        if x < .1:                                                                              # the storage has it, and its answer is lost
            if s.rule == 'no answer is a no': s.told_no.add(k)
            return
        if x < .2: return                                                                       # the program ends before `home` knows, and the opening finds it on the list
        s.accepted.add(k); s.begin(k)
    def begin(s, k):
        s.known.add(k)
        if k == ('home', SHARED):
            if (HOME, SHARED) in s.keys and s.erasing.get((HOME, SHARED)) in (None, 'files'): s.erasing[HOME, SHARED] = 'refuse'
            return
        for t in s.live()[:1 if s.rule == 'only one copy' else None]:
            if s.copies[t] == k[0] and (t, k[1]) in s.keys and s.erasing.get((t, k[1])) in (None, 'files'): s.erasing[t, k[1]] = 'refuse'
    def compare(s):
        """an opening, or a tenant that arrives, looks at the list. One that can't reach it goes by the copy in `home` and looks again later"""
        for k in sorted(s.listed if s.storage else s.known, key=str):
            if k[1] is None:
                if k[0] in s.where and k[0] not in s.going | s.gone: s.end(k[0])
                s.known.add(k)
            else: s.begin(k)
    def look(s):
        if s.rule != "an opening doesn't look at the list": s.compare()
    def erase(s):
        if not s.erasing: return
        t, i = k = s.r.choice(sorted(s.erasing)); step = s.erasing[k]; lane = s.lanes[s.where[t]]
        if t in s.going: del s.erasing[k]                                                       # everything of the tenant goes
        elif step == 'refuse':
            if t == HOME:
                # Asynchronous per-lane confirmation: one up lane confirms per step; stopped lanes confirm before opening.
                unconfirmed = [n for n, l in enumerate(s.lanes) if l.up and k not in l.refuses]
                if unconfirmed:
                    s.lanes[unconfirmed[0]].refuses.setdefault(k, 1)
                    if len(unconfirmed) > 1 and s.rule != 'shared pass begins before lanes confirm': return
            else:
                for l in s.held[t]: s.lanes[l].refuses.setdefault(k, 1)                         # a stopped one confirms before it opens
            s.erasing[k] = 'clean'
        elif step == 'clean':
            if t in s.target and s.rule != 'move beside an erasure': return
            if t == HOME and any(l.up and k not in l.refuses for l in s.lanes) and s.rule != 'shared pass begins before lanes confirm':
                s.erasing[k] = 'refuse'; return
            if t == HOME and any(l.up and k not in l.refuses for l in s.lanes):
                raise Wrong('`home` began step 2 for a shared key before every open lane confirmed phase 1')
            if k not in lane.refuses and s.rule != 'the pass begins before phase 1': s.erasing[k] = 'refuse'
            elif lane.up: s.line(s.where[t], t, i); lane.named.discard(k); s.erasing[k] = 'wait'; lane.refuses.update({k: 2} if k in lane.refuses else {})                    # the last line with this key, which takes the entries away
        elif step == 'wait':
            if s.rule != 'goes without waiting' and not s.durable(t, lambda x: x == k): return
            s.keys.discard(k); s.listed.add((s.copies[t], i)); s.erasing[k] = 'files'
            for l in s.lanes: l.refuses.pop(k, 0)
            if s.rule == 'forgotten once the key is gone': del s.erasing[k]
        else:
            for l in s.lanes:
                if l.up and k not in l.named: l.files.discard(k)
            if not any(k in l.files for l in s.lanes): del s.erasing[k]
    def merge(s):
        for lane, t in sorted(s.due):
            l = s.lanes[lane]
            if l.up: l.files = {x for x in l.files if x[0] != t}; s.due.discard((lane, t))
    # machines
    def flush(s):
        l = s.r.choice(s.lanes)
        if l.up:
            n = s.r.randrange(len(l.points))
            if n not in l.struck: l.points[n] = s.r.randint(l.points[n], len(l.log))
    def stop(s): s.r.choice(s.lanes).up = False
    def open(s, lane=None):
        n = s.r.randrange(3) if lane is None else lane; l = s.lanes[n]
        if l.up or l.lost: return
        for store in l.stores():
            for t, i in l.log[l.points[store]:]:
                if i and not s.key(t, i): raise Wrong(f'lane {n}, store {store} needs a line with the key {i} of tenant {t}, and it is gone')
        if (HOME, SHARED) in s.erasing and s.erasing[HOME, SHARED] != 'files':
            l.refuses.setdefault((HOME, SHARED), 2 if s.erasing[HOME, SHARED] == 'wait' else 1)
        l.up = True
    def strike(s):
        l = s.r.choice(s.lanes)
        if len(l.points) > 1: l.struck.add(1)
    def reach(s): s.storage = not s.storage
    def backup(s):
        if not s.storage: return
        for n, l in enumerate(s.lanes):
            if l.up: l.backup = ({t for t in s.all_live() if s.where[t] == n}, set(l.named))
        if s.r.random() < .3: s.saved = copy.deepcopy({k: v for k, v in s.__dict__.items() if k not in s.KEPT})
    def lose(s): l = s.r.choice(s.lanes); l.up = False; l.lost = True
    def restore_lane(s):
        """a lane comes back from a backup that can be older than anything. Nothing sealed is opened, entries are made again, and second stores start anew"""
        if not s.storage: return
        for n, l in enumerate(s.lanes):
            if not l.lost: continue
            l.lost = False; l.up = True; l.struck = set(range(1, len(l.points))); there, named = l.backup
            l.named |= {k for k in named if s.where.get(k[0]) == n and k[0] not in s.going | s.gone}
            if s.rule != 'a restored lane shows erased names': l.named = {(t, i) for t, i in l.named if (s.copies[t], i) not in s.listed}
            l.refuses = {k: 2 if step == 'wait' else 1 for k, step in s.erasing.items() if step != 'files' and (k[0] == HOME or n in s.held[k[0]])} if s.rule != "a restored lane doesn't ask `home`" else {}       # its own `meta` 4 is as old as the backup
            l.files = set(l.named); l.points[0] = len(l.log)
            for t in sorted(there):
                if t == HOME or s.where.get(t) == n and t not in s.going | s.gone or t not in s.where: continue
                if s.rule == "a restored lane isn't compared with `home`":
                    for i in PEOPLE:
                        if (t, i) in s.keys and (s.copies[t], i) not in s.listed: s.line(n, t, i)
                else: l.log.append((t, None)); s.held[t].add(n); s.due.add((n, t))               # it lives somewhere else by now, or nowhere
    def restore_all(s):
        """the whole installation comes back from its backup. Only the list says who has to stay erased, and which tenants have to stay deleted"""
        if not s.saved or not s.storage: return
        s.__dict__.update(copy.deepcopy(s.saved)); s.prepared = []
        for l in s.lanes: l.lost = False; l.up = True; l.points = [len(l.log)] * len(l.points)
        if s.rule != "a restore doesn't look at the list": s.compare()
    def check(s):
        known = s.known if s.rule != '`home` has no copy of the list' else s.listed if s.storage else set()
        for k in s.accepted - s.known: raise Wrong(f'{k} is erased or deleted, and nobody here knows it')
        if not s.lanes[0].lost:
            if not s.key(HOME, SHARED) and ('home', SHARED) not in known: raise Wrong('shared key is missing without erasure')
            if s.key(HOME, SHARED) and ('home', SHARED) in s.known and s.erasing.get((HOME, SHARED), 'files') == 'files': raise Wrong('shared key is erased and `home` still reads it')
        for t in s.live():
            for i in ('own', *PEOPLE, *s.runs.get(t, [])):
                k = (s.copies[t], i)
                if not s.key(t, i) and k not in known: raise Wrong(f"the key {i} of tenant {t} is missing, and nothing says that it's erased")
                if s.key(t, i) and k in s.known and s.erasing.get((t, i), 'files') == 'files': raise Wrong(f'{i} is erased, and tenant {t} still reads the values')
def run(seed, rule=''):
    r = random.Random(seed); s = World(r, rule)
    often = [s.write] * 4 + [s.commit] * 2 + [s.flush] * 3 + [s.erase] * 4 + [s.move] * 2 + [s.left, s.deleted, s.arrival, s.stop, s.open, s.open, s.merge]
    for _ in range(r.randrange(20, 110)):
        x = r.random()
        (s.ask if x < .06 else s.arrive if x < .09 else s.delete if x < .11 else s.strike if x < .12 else s.lose if x < .13 else s.restore_lane if x < .16 else s.look if x < .19 else s.backup if x < .22 else s.reach if x < .24
         else s.restore_all if x < .245 else r.choice(often))(); s.check()
    s.storage = True; s.restore_lane(); s.look()
    for _ in range(600):                                                                        # now everything comes back, and all of it has to get done
        s.commit()
        for n, l in enumerate(s.lanes): s.open(n); l.points = [p if k in l.struck else len(l.log) for k, p in enumerate(l.points)]
        s.arrival(); s.look(); s.deleted(); s.left(); s.erase(); s.merge()
        for _ in s.target.copy(): s.move()
        s.check()
        if not s.erasing and not s.going - s.gone and not s.target and not s.arriving: break
    else: raise Wrong(f'it never gets done: {s.erasing} {s.going - s.gone} {s.target}')
    s.merge()
    for k in s.accepted - s.listed: raise Wrong(f"{k} is accepted, and isn't on the list")
    for k in s.told_no & s.listed: raise Wrong(f'you were told that erasing {k} did not begin, and it did')
    for t, i in s.keys:
        if (s.copies.get(t), i) in s.listed: raise Wrong(f'{i} is erased in {s.copies[t]}, and tenant {t}, a copy of it, still has the key')
        if t in s.gone or not t and not any(i in v for u, v in s.runs.items() if u not in s.gone): raise Wrong(f'a tenant is gone, and the key {i} it had, or that its run had, is still there')
    for n, l in enumerate(s.lanes):
        for what, shown in (('an entry', l.named), ('an old file', l.files)):
            for t, i in shown:
                if t not in s.copies or t in s.gone or (s.copies[t], i) in s.listed or s.where[t] != n: raise Wrong(f'{what} in lane {n} still shows {i} of tenant {t}, who is erased, deleted or living somewhere else')
    for a in s.accepted:
        if a[1] is None and a[0] in s.where and a[0] not in s.gone: raise Wrong(f'tenant {a[0]} is deleted, and it is back')
    return sum(1 for k in s.listed if k[1]), len(s.gone)
RULES = {'old sealed bytes are refused': 'a lane in phase 2, or one whose key is gone, refuses a row that still has old sealed values', 'found by the ID alone': 'a key is looked up by its ID alone', '0 is passed over': "a run's key is passed over because it has tenant 0", '1 is passed over': 'a shared key of `home` (tenant 1) cannot be opened for a `carried` column in a tenant',
         'shared key indexed in tenant': 'an index or fast total is built in a tenant lane over a `carried` column sealed with a shared key', 'shared pass begins before lanes confirm': '`home` begins step 2 for a shared key before every open lane has confirmed phase 1',
         'run keys looked up too late': "a deleted tenant's run keys are looked up after its rows are gone",
         'a late one goes in': "a transaction that comes late isn't compared with the keys that are left", 'phase 2 lets entries through': 'a lane in phase 2 still takes entries with the key', 'phase 1 refuses entries too': 'a lane in phase 1 refuses entries too, and not only new values',
         "a restored lane doesn't ask `home`": "a restored lane opens without asking `home` who is being erased", 'the pass begins before phase 1': 'the pass begins before the lane refuses new values', 'only the lane it lives in': 'the wait leaves out lanes that a tenant has left or is moving to',
         'forgotten once it moved': 'a lane is crossed out as soon as the tenant has moved', "a move out isn't noted": 'nothing remembers that the old files have to be merged after a move', 'first store only': 'the wait leaves out second stores',
         'goes without waiting': "the person's key goes without waiting", 'tenant key after record 22': "a tenant's keys go once record 22 is flushed", 'move beside an erasure': 'a move and step 2 run side by side',
         "a delete doesn't end the move": 'a tenant is deleted and its move is left as it is', 'on the list at the end': 'the list is written after the key is gone', 'no answer is a no': "an answer of the storage that's lost is taken for a no",
         '`home` has no copy of the list': '`home` has no copy of the list', 'only one copy': 'one copy of a tenant is erased and not the other', 'an arriving copy opens as it is': "an arriving copy isn't compared with the list",
         "an opening doesn't look at the list": "an opening doesn't look at the list", "a restore doesn't look at the list": "a restore of everything doesn't look at the list", 'forgotten once the key is gone': 'the erasure is forgotten as soon as the key is gone',
         "a restored lane isn't compared with `home`": "a restored lane isn't compared with `home`", 'a restored lane shows erased names': 'a restored lane shows the names in its backup again', 'a stopped arrival just goes': 'the keys of a stopped arrival go at once',
         'a stopped arrival stays': 'the keys of a stopped arrival stay'}
def by_hand(rule=''):
    """deterministic edge cases that rare random seeds can miss"""
    # 1. `home` enters step 2 (`clean`) once open lanes confirm, even when another lane is lost (step 3 waits for the lost lane).
    s = World(random.Random(1), rule)
    s.lanes[2].up = False; s.lanes[2].lost = True
    s.erasing[HOME, SHARED] = 'refuse'
    s.known.add(('home', SHARED)); s.listed.add(('home', SHARED))
    s.erase(); s.erase()
    if s.erasing.get((HOME, SHARED)) != 'clean':
        raise Wrong('`home` stalled in step 1 waiting on a lost lane instead of entering step 2 once open lanes confirmed')
    # 2. "a late one goes in": a prepared transaction carrying a destroyed key must be refused on commit.
    s = World(random.Random(2), rule)
    t = s.live()[0]; lane = s.where[t]
    s.prepared.append((t, 'ann', True, lane, None))
    s.keys.discard((t, 'ann'))
    s.listed.add((s.copies[t], 'ann')); s.known.add((s.copies[t], 'ann'))
    before = len(s.lanes[lane].log)
    s.commit()
    if len(s.lanes[lane].log) != before:
        raise Wrong('a late transaction with a destroyed key went into the log')
    # 3. "a restored lane doesn't ask home": restoring a lost lane while an erasure is active must restore its refuses phase from home.
    s = World(random.Random(3), rule)
    t = s.live()[0]; lane = s.where[t]
    s.erasing[t, 'ann'] = 'clean'
    s.lanes[lane].up = False; s.lanes[lane].lost = True
    s.restore_lane()
    if s.lanes[lane].refuses.get((t, 'ann'), 0) < 1:
        raise Wrong("a restored lane opened without asking `home` who is being erased")
if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 10_000; first = int(sys.argv[2]) if len(sys.argv) > 2 else 0; people = tenants = 0
    by_hand()
    for x in range(first, first + n):
        try: a, b = run(x)
        except Wrong as e: raise SystemExit(f'run {x}: {e}')
        people += a; tenants += b
    print(f'{n} runs, {people} people erased and {tenants} tenants gone. Every lane opened whenever it was tried, and everything got done')
    missed = []
    for rule, why in RULES.items():
        try:
            by_hand(rule)
        except Wrong as e:
            print(f'{why}: noticed by hand: {str(e)[:150]}'); continue
        for x in range(first, first + n):
            try: run(x, rule)
            except Wrong as e: print(f'{why}: noticed in run {x}: {str(e)[:150]}'); break
        else: missed.append(why); print(f'{why}: NOT NOTICED')
    if missed: raise SystemExit(1)
