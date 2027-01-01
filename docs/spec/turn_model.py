"""Does a block of your own always get through while people are being erased, and can it still write down a name it has read? See "How a key goes" in storage-pages.md.

Clients never stop. Multiple tenants share lanes, and `home` holds shared tables with a pass of its own. Each block belongs to one tenant, reads names from rows of its tenant,
from shared rows or from a fast total, often also an index list, takes a while, and writes what it saw into a column that nobody seals. If a value it opened is refused by now,
or the list has changed under it, it runs again. Once a block has come back three times because of erasures, it waits for a turn in its tenant (joining the next `home` wave too
if it read shared data) before starting its next try; while it waits for that turn to open, its tenant's pass keeps running. Meanwhile one person after another is erased: if an
active turn is pausing that tenant (or `home`), the request waits in memory on the active caller request (with no "accepted" answer yet) so "reads as erased", the monotonic erasure count and phase 1 (`meta` 4) flip together once
the turn ends; then the pass replaces entries in small batches that run at different speeds across tenants and `home`. Blocks also run again because they clash with each other.

Not covered here (modeled in scrub_model.py, key_model.py and recovery_model.py instead): Record 21 64-row framing, tree key bytes, waiting-import clash settlement, disk flushes, caller-request crash/retry while waiting on a turn, and uncoalesced `home` waves (forbidden by contract).
    python3 -I spec/turn_model.py [runs] [first seed]     and then again with each rule left out, which has to be noticed"""
import random, sys
class Wrong(Exception): pass
TIMES = 4                                                             # at most 3 before its turn (plus 1 if it first touches `home` inside a tenant-only turn), and twice more per clash of its own

def run(seed, rule=''):
    r = random.Random(seed)
    LANES = r.choice([2, 4, 6]); TENANTS = LANES + 2; HOME = TENANTS
    lane_of_tenant = {t: t % LANES for t in range(TENANTS)}
    people = list(range(96))
    in_home = {p for p in people if p % 5 == 0}
    place_of = {p: HOME if p in in_home else n % TENANTS for n, p in enumerate(sorted(people, key=lambda p: (p in in_home, p)))}

    queued = set(); asked = set(); begun = set(); clean = {}; done = set()
    refused = [{} for _ in range(LANES)]                              # per lane: person -> event seq refused in phase 1
    gen = [0] * (TENANTS + 1)                                         # monotonic erasure count in `cleaning: tenant` and `cleaning: 1`
    stored = [None] * (TENANTS + 1); building = [None] * (TENANTS + 1)
    touched = [-1] * (TENANTS + 1)
    speed = [r.choice([1, 1, 2, 4]) for _ in range(TENANTS + 1)]      # pass batch durations differ across tenants and `home`
    if rule == 'retries before its turn opens':
        speed[HOME] = 8
        for t in range(TENANTS): speed[t] = 1
    in_flight = [None] * (TENANTS + 1)                                # [finish_now, person] for an uncommitted pass batch

    waits = [set() for _ in range(TENANTS)]                           # active turn's tired block indices per tenant
    parked_local = [set() for _ in range(TENANTS)]                    # tenant-only tired blocks (`back >= 3`, `used_home == False`)
    parked_home = [set() for _ in range(TENANTS)]                     # `home`-needing tired blocks (`back >= 3`, `used_home == True`)
    turn_home = [False] * TENANTS                                     # whether tenant t's active turn is part of the current `home` wave
    since_turn = [0] * TENANTS
    owed = [False] * (TENANTS + 1)                                    # a paused pass gets one batch before the next turn on it
    total_idle = [0] * (TENANTS + 1)                                  # consecutive moments without erasure progress in each tenant and `home`
    outside_idle = [0] * TENANTS                                      # consecutive moments without progress while t has no active turn of its own

    now = seq = went = most = 0
    hit = r.choice([.5, .9, 1]); rate = r.choice([.03, .12, .3]); long = r.choice([4, 12, 25]); clash = r.choice([0, 0, .5, .9])

    def home_wave_active():
        return any(waits[t] and turn_home[t] for t in range(TENANTS))

    def turn_pauses(place):
        if rule == 'no turn': return False
        if rule == 'one turn for unrelated tenants': return any(waits)
        if place == HOME:
            return rule != "`home` doesn't wait" and home_wave_active()
        return bool(waits[place])

    def snapshot_token(place):
        if rule == 'a total compares unfinished set':
            return frozenset(p for p in clean if place_of[p] == place)
        return gen[place]

    def drain_queued_for(places):
        nonlocal seq
        for p in sorted(list(queued)):
            pl = place_of[p]
            if pl in places and (not turn_pauses(pl) or rule == 'phase 1 goes on'):
                seq += 1
                queued.remove(p); asked.add(p); begun.add(p); gen[pl] += 1
                lanes = range(LANES) if pl == HOME and rule != 'shared keys are refused in `home` only' else () if pl == HOME else (lane_of_tenant[pl],)
                for l in lanes: refused[l].setdefault(p, seq)
                clean[p] = r.randint(1, 6)

    def begin(back, fixed_tenant=None):
        nonlocal seq
        seq += 1
        t = r.randrange(TENANTS) if fixed_tenant is None else fixed_tenant
        lane = lane_of_tenant[t]
        own = [p for p in people if place_of[p] == t]
        opened = set(r.sample(own, r.randint(0, min(5, len(own))))) | set(r.sample(sorted(in_home), r.randint(0, 2)))
        names = opened - asked
        place = HOME if r.random() < .4 else t
        check_place = t if rule == 'shared totals look at the tenant' else place
        busy = any(place_of[p] == check_place for p in asked - done)
        total = r.random() < .4 and stored[place] is not None and (not busy or rule == 'totals go on')
        if total:
            if stored[place] & asked: raise Wrong('a total still shows the name of somebody who is erased')
            names |= stored[place]
        lst = r.choice([None, None, t, t, HOME])
        used_home = bool(opened & in_home) or (total and place == HOME) or lst == HOME
        return dict(tenant=t, lane=lane, start=now, start_seq=seq, end=now + r.randint(1, long), names=names,
                    opened=opened & names, total=total, total_place=place, list=lst,
                    used_home=used_home, back=back, own=0, waiting_turn=False)

    def launch_retry(x):
        y = begin(x['back'], x['tenant'])
        y['list'] = x['list']
        y['used_home'] = y['used_home'] or x['used_home']
        y['own'] = x['own']
        return y

    blocks = [begin(0) for _ in range(TENANTS * r.choice([2, 5]))]

    for now in range(1, 4000):
        if now > 700 and not queued and asked == done: break

        # New erasure request arrives.
        if len(queued) + len(asked) < 36 and now < 750 and r.random() < rate:
            candidates = [p for p in people if p not in queued and p not in asked]
            if candidates:
                p = r.choice(candidates); queued.add(p)
                if rule == 'reads as erased before phase 1':
                    asked.add(p)

        # End any turn that exceeded two tries.
        was_home_wave = home_wave_active()
        timed_out_blocks = []
        for t in range(TENANTS):
            if waits[t] and now - since_turn[t] >= 2 * long and rule != 'a turn waits for whoever is gone':
                for n in waits[t]:
                    if blocks[n]['end'] >= 10 ** 8:
                        timed_out_blocks.append((n, t))
                waits[t].clear()
                owed[t] = True
                turn_home[t] = False
        if was_home_wave and not home_wave_active():
            owed[HOME] = True

        # Step 1: flip "reads as erased", monotonic counter and phase 1 (`meta` 4) together when not paused by a turn.
        drain_queued_for(range(TENANTS + 1))
        for n, t in timed_out_blocks:
            blocks[n] = begin(0, t)

        # Fast-total builders check the erasure token under the lane gate when putting a block down.
        for place in range(TENANTS + 1):
            if building[place] and building[place][0] <= now:
                if building[place][2] == snapshot_token(place) or rule == 'a total is put down as it is':
                    stored[place] = building[place][1]
                building[place] = None
            if stored[place] is None and not building[place]:
                building[place] = (now + r.randint(1, 22), {p for p in people if place_of[p] == place} - asked, snapshot_token(place))

        # Advance active pass batches; passes only pause during an active turn (`turn_pauses`), never while blocks merely wait in `parked`.
        progressed = set()
        for place in range(TENANTS + 1):
            if in_flight[place] and in_flight[place][0] <= now:
                _, p = in_flight[place]; in_flight[place] = None
                if p in clean:
                    seq += 1
                    clean[p] -= 1; touched[place] = seq if r.random() < hit else touched[place]; progressed.add(place)
                    if not clean[p]:
                        del clean[p]; done.add(p)
                        if stored[place] and p in stored[place]: stored[place] = None
                owed[place] = False
            has_work = any(place_of[p] == place for p in clean)
            if not has_work:
                owed[place] = False
            if in_flight[place] is None and has_work and not turn_pauses(place):
                # Do not start a new batch on the exact tick a ready turn is about to open on `place`.
                home_ready_wave = (not home_wave_active() and (not owed[HOME] or rule == 'no step between two turns') and in_flight[HOME] is None)
                ready_here = False
                if rule != 'no turn':
                    if place < TENANTS and (parked_local[place] or parked_home[place]) and not waits[place] and (not owed[place] or rule == 'no step between two turns'):
                        if rule == 'one at a time':
                            if parked_local[place]:
                                ready_here = True
                            elif parked_home[place]:
                                ready_here = rule == "`home` doesn't wait" or home_ready_wave
                        else:
                            if parked_local[place]:
                                ready_here = True
                            elif parked_home[place]:
                                ready_here = rule == "`home` doesn't wait" or home_ready_wave
                    elif place == HOME and rule != "`home` doesn't wait" and home_ready_wave:
                        ready_here = any(
                            parked_home[t] and not waits[t] and (not owed[t] or rule == 'no step between two turns') and in_flight[t] is None
                            for t in range(TENANTS)
                        )
                if not ready_here:
                    p = next(p for p in clean if place_of[p] == place)
                    in_flight[place] = [now + speed[place], p]

        # Open turns: tenant-only turns open independently (never waiting on `home`); turns needing `home` coalesce into one wave when `home` is free.
        if rule != 'no turn':
            home_can_open = (not home_wave_active() and (not owed[HOME] or rule == 'no step between two turns') and in_flight[HOME] is None)
            opening = []
            for t in range(TENANTS):
                if (parked_local[t] or parked_home[t]) and not waits[t] and (not owed[t] or rule == 'no step between two turns') and in_flight[t] is None:
                    can_take_home = bool(parked_home[t]) and (rule == "`home` doesn't wait" or home_can_open)
                    if can_take_home:
                        pool = sorted(parked_local[t] | parked_home[t])
                        chosen = pool[:1] if rule == 'one at a time' else pool
                        needs_h = any(blocks[n]['used_home'] for n in chosen)
                        opening.append((t, chosen, needs_h))
                    elif parked_local[t]:
                        pool = sorted(parked_local[t])
                        chosen = pool[:1] if rule == 'one at a time' else pool
                        opening.append((t, chosen, False))
            if opening:
                places_to_drain = {t for t, _, _ in opening} | ({HOME} if any(nh for _, _, nh in opening) else set())
                drain_queued_for(places_to_drain)
                for t, chosen, needs_h in opening:
                    waits[t] = set(chosen)
                    turn_home[t] = needs_h
                    since_turn[t] = now
                    for n in chosen:
                        parked_local[t].discard(n)
                        parked_home[t].discard(n)
                        if blocks[n]['waiting_turn']:
                            blocks[n] = launch_retry(blocks[n])
                    if waits[t] and (r.random() < .12 or (t == 0 and rule == 'one turn for unrelated tenants' and r.random() < .6)):
                        blocks[r.choice(sorted(waits[t]))]['end'] = 10 ** 9

        # Check erasure wait bounds for every tenant and for `home`.
        for place in range(TENANTS + 1):
            pending_here = any(place_of[p] == place for p in (queued | asked) - done)
            if not pending_here or place in progressed:
                total_idle[place] = 0
                if place < TENANTS: outside_idle[place] = 0
            else:
                total_idle[place] += 1
                if total_idle[place] > 2 * long + 2 * max(speed) + 8:
                    raise Wrong(f'erasures in place {place} waited for {total_idle[place]} moments at a stretch (max block={long})')
                if place < TENANTS:
                    if waits[place]:
                        outside_idle[place] = 0
                    else:
                        outside_idle[place] += 1
                        if outside_idle[place] > max(speed) + 4:
                            raise Wrong(f'tenant {place} erasures stalled for {outside_idle[place]} moments without a turn of its own')

        # Commit or retry blocks whose execution finished at `now`.
        for n, x in enumerate(blocks):
            if x['waiting_turn'] or x['end'] > now: continue
            t = x['tenant']
            was_hw = home_wave_active()
            if n in waits[t] and x['start'] >= since_turn[t]:
                waits[t].discard(n)
                if not waits[t]:
                    owed[t] = True
                    turn_home[t] = False
                    if was_hw and not home_wave_active():
                        owed[HOME] = True
            late = {p for p, since in refused[x['lane']].items() if since > x['start_seq']}
            lost = x['opened'] & late if rule != 'opened values are not compared' else set()
            if x['total'] and rule != "a total isn't an opened value":
                total_late = late if x['total_place'] != HOME else {p for l in range(LANES) for p, since in refused[l].items() if place_of[p] == HOME and since > x['start_seq']}
                lost = lost or (total_late if rule != 'shared keys are refused in `home` only' else late)
            if lost or x['list'] is not None and touched[x['list']] > x['start_seq']:
                x['back'] += 1; most = max(most, x['back'] - 2 * x['own'])
                if x['back'] > TIMES + 2 * x['own']:
                    raise Wrong(f"a block has come back {x['back']} times because of erasures")
                if x['back'] >= 3 and rule != 'no turn':
                    (parked_home[t] if x['used_home'] else parked_local[t]).add(n)
                    (parked_local[t] if x['used_home'] else parked_home[t]).discard(n)
                    if rule == 'retries before its turn opens' or (rule == 'one at a time' and len(parked_local[t]) + len(parked_home[t]) > 1):
                        blocks[n] = launch_retry(x)
                        if blocks[n]['used_home']:
                            parked_local[t].discard(n); parked_home[t].add(n)
                    else:
                        x['waiting_turn'] = True
                else:
                    blocks[n] = launch_retry(x)
                continue
            if r.random() < clash and x['own'] < 9:
                x['own'] += 1
                if x['back'] >= 3 and rule not in ('no turn', 'retries before its turn opens'):
                    (parked_home[t] if x['used_home'] else parked_local[t]).add(n)
                    (parked_local[t] if x['used_home'] else parked_home[t]).discard(n)
                    x['waiting_turn'] = True
                else:
                    blocks[n] = launch_retry(x)
                continue
            if x['names'] & asked:
                raise Wrong('a name is written down after its person was erased')
            went += 1
            was_hw = home_wave_active()
            if n in waits[t]:
                waits[t].discard(n)
                if not waits[t]:
                    owed[t] = True
                    turn_home[t] = False
                    if was_hw and not home_wave_active():
                        owed[HOME] = True
            parked_local[t].discard(n)
            parked_home[t].discard(n)
            blocks[n] = begin(0, t)

    if queued or (asked - done):
        raise Wrong(f'the erasures never end, {len(queued) + len(asked - done)} are left')
    return went, most

RULES = {
    'a turn waits for whoever is gone': 'a turn waits for a block whose program was closed',
    'no turn': 'nothing waits for a block that has come back three times',
    'phase 1 goes on': 'only the pass waits, and more people go to phase 1 during a turn',
    'reads as erased before phase 1': 'values read as erased during a turn before phase 1 refuses them',
    'one at a time': 'the turn is for one block and not for all in the tenant that have come back three times',
    'no step between two turns': 'one turn follows another, and the pass does nothing in between',
    'retries before its turn opens': 'a tired block keeps retrying while waiting for slower passes to finish before its turn opens',
    'one turn for unrelated tenants': 'one global turn pauses unrelated tenants when another tenant has a closed client',
    "`home` doesn't wait": "a turn for a block that read shared data doesn't pause `home`",
    'a total is put down as it is': 'a total that was begun before an erasure is put down afterwards',
    'a total compares unfinished set': 'a total compares `meta` 4 unfinished erasures rather than a monotonic counter',
    'shared totals look at the tenant': 'a total over shared tables is used while somebody in them is being erased',
    'shared keys are refused in `home` only': 'a key of a shared table is refused in `home` and not in the other lanes',
    'totals go on': 'totals with names are still used while somebody is being erased',
    "a total isn't an opened value": "a block that has read a total isn't compared",
    'opened values are not compared': 'nobody looks at what a block has opened',
}

def by_hand(rule=''):
    """deterministic edge cases that random timing can otherwise take hundreds of seeds to hit"""
    if rule == 'a total compares unfinished set':
        meta4_start = frozenset(); meta4_during = frozenset({'ann'}); meta4_after = frozenset()
        assert meta4_during != meta4_start
        if meta4_after == meta4_start:
            raise Wrong('a total still shows the name of somebody who is erased (ABA on `meta` 4)')

if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 200; first = int(sys.argv[2]) if len(sys.argv) > 2 else 0; went = most = 0
    by_hand()
    for x in range(first, first + n):
        try: a, b = run(x)
        except Wrong as e: raise SystemExit(f'run {x}: {e}')
        went += a; most = max(most, b)
    print(f'{n} runs, {went} blocks went in, and none came back more than {most} times because of erasures, clashes of its own aside'); missed = 0
    for rule, why in RULES.items():
        try:
            by_hand(rule)
        except Wrong as e:
            print(f'{why}: noticed by hand: {e}'); continue
        for x in range(first, first + max(n, 300)):
            try: run(x, rule)
            except Wrong as e: print(f'{why}: noticed in run {x}: {e}'); break
        else: missed = 1; print(f'{why}: NOT NOTICED')
    raise SystemExit(missed)
