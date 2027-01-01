"""Slow, simple reference for format.md. Writes the test values that the Rust version has to match.
python3 -I format_reference.py check            random checks of order, prefixes and round trips
python3 -I format_reference.py cases <folder>   writes the test files"""
import json, math, random, struct, sys, unicodedata
from fractions import Fraction

# ---------- keys: comparing bytes gives the order of the values
def key(kind, v, desc=False):
    if v is None: b = b'\x00'
    else: b = b'\x01' + body(kind, v)
    return bytes(255 - x for x in b) if desc else b
def flip(v, n):
    if not -(1 << (8 * n - 1)) <= v < 1 << (8 * n - 1): raise ValueError('out of range')
    return (v + (1 << (8 * n - 1))).to_bytes(n, 'big')
def body(kind, v):
    k = kind[0]
    if k == 'bool': return bytes([v])
    if k == 'int': return flip(v, 8)
    if k == 'date': return flip(v, 4)                        # days since 1970-01-01
    if k == 'time': return flip(v, 8)                        # microseconds since 1970-01-01, UTC
    if k == 'uuid': return v
    if k == 'decimal': return flip(scaled(v, kind[2]), 16)
    if k == 'float':
        if math.isnan(v): raise ValueError('NaN')
        n = struct.unpack('>Q', struct.pack('>d', 0.0 if v == 0 else v))[0]
        return ((~n & (1 << 64) - 1) if n >> 63 else n | 1 << 63).to_bytes(8, 'big')
    if k in ('text', 'bytes'):
        raw = unicodedata.normalize('NFC', v).encode() if k == 'text' else v
        return raw.replace(b'\x00', b'\x00\xff') + b'\x00\x00'
    raise ValueError(k)
def scaled(v, scale):
    x = Fraction(v) * 10 ** scale
    if x.denominator != 1: raise ValueError('too many decimal places')
    if abs(x) >= 10 ** 38: raise ValueError('more than 38 digits')
    return int(x)
def order(kind, v):
    if v is None: return (0,)
    if kind[0] == 'text': return (1, unicodedata.normalize('NFC', v).encode())
    if kind[0] == 'decimal': return (1, Fraction(v))
    return (1, v)

# ---------- xxh3, 64 bits, with a seed
SECRET = bytes.fromhex('''
b8fe6c3923a44bbe7c01812cf721ad1cded46de9839097db7240a4a4b7b3671fcb79e64eccc0e578825ad07dccff7221b8084674f743248ee03590e6813a264c
3c2852bb91c300cb88d0658b1b532ea371644897a20df94e3819ef46a9deacd8a8fa763fe39c343ff9dcbbc7c70b4f1d8a51e04bcdb45931c89f7ec9d9787364
eac5ac8334d3ebc3c581a0fffa1363eb170ddd51b7f0da49d316552629d4689e2b16be587d47a1fc8ff8b8d17ad031ce45cb3a8f95160428afd7fbcabb4b407e''')
M = (1 << 64) - 1
P32 = 0x9E3779B1, 0x85EBCA77, 0xC2B2AE3D
P64 = 0x9E3779B185EBCA87, 0xC2B2AE3D27D4EB4F, 0x165667B19E3779F9, 0x85EBCA77C2B2AE63, 0x27D4EB2F165667C5
def le(b, i, n=8): return int.from_bytes(b[i:i + n], 'little')
def fold(a, b): p = a * b; return (p ^ p >> 64) & M
def mix(h): h ^= h >> 37; h = h * 0x165667919E3779F9 & M; return h ^ h >> 32
def mix64(h): h ^= h >> 33; h = h * P64[1] & M; h ^= h >> 29; h = h * P64[2] & M; return h ^ h >> 32
def swap(v, n): return int.from_bytes(v.to_bytes(n, 'little'), 'big')
def rotl(v, n): return (v << n | v >> 64 - n) & M
def mix16(d, i, s, j, seed): return fold(le(d, i) ^ (le(s, j) + seed & M), le(d, i + 8) ^ (le(s, j + 8) - seed & M))
def xxh3(d, seed=0):
    n = len(d); s = SECRET
    if n == 0: return mix64(seed ^ le(s, 56) ^ le(s, 64))
    if n < 4:
        v = d[0] << 16 | d[n >> 1] << 24 | d[-1] | n << 8
        return mix64(v ^ (le(s, 0, 4) ^ le(s, 4, 4)) + seed & M)
    if n < 9:
        seed ^= swap(seed & 0xFFFFFFFF, 4) << 32
        h = le(d, n - 4, 4) + (le(d, 0, 4) << 32) ^ (le(s, 8) ^ le(s, 16)) - seed & M
        h ^= rotl(h, 49) ^ rotl(h, 24); h = h * 0x9FB21C651E98DF25 & M
        h ^= (h >> 35) + n; h = h * 0x9FB21C651E98DF25 & M
        return h ^ h >> 28
    if n < 17:
        a = le(d, 0) ^ (le(s, 24) ^ le(s, 32)) + seed & M; b = le(d, n - 8) ^ (le(s, 40) ^ le(s, 48)) - seed & M
        return mix(n + swap(a, 8) + b + fold(a, b) & M)
    if n < 129:
        h = n * P64[0]
        for i in range((n - 1) // 32, -1, -1): h += mix16(d, 16 * i, s, 32 * i, seed) + mix16(d, n - 16 * (i + 1), s, 32 * i + 16, seed)
        return mix(h & M)
    if n < 241:
        h = n * P64[0] + sum(mix16(d, 16 * i, s, 16 * i, seed) for i in range(8)); h = mix(h & M)
        h += sum(mix16(d, 16 * i, s, 16 * (i - 8) + 3, seed) for i in range(8, n // 16)) + mix16(d, n - 16, s, 119, seed)
        return mix(h & M)
    if seed: s = b''.join((le(s, i) + (seed if i % 16 == 0 else -seed) & M).to_bytes(8, 'little') for i in range(0, 192, 8))
    acc = [P32[2], P64[0], P64[1], P64[2], P64[3], P32[1], P64[4], P32[0]]
    def stripe(i, j):
        for k in range(8):
            v = le(d, i + 8 * k); x = v ^ le(s, j + 8 * k)
            acc[k ^ 1] = acc[k ^ 1] + v & M; acc[k] = acc[k] + (x & 0xFFFFFFFF) * (x >> 32) & M
    whole = (n - 1) // 1024
    for b in range(whole + 1):
        for i in range(16 if b < whole else (n - 1 - 1024 * whole) // 64): stripe(1024 * b + 64 * i, 8 * i)
        if b < whole:
            for k in range(8): acc[k] = ((acc[k] ^ acc[k] >> 47) ^ le(s, 128 + 8 * k)) * P32[0] & M
    stripe(n - 64, 121)
    return mix(n * P64[0] + sum(fold(acc[2 * k] ^ le(s, 11 + 16 * k), acc[2 * k + 1] ^ le(s, 19 + 16 * k)) for k in range(4)) & M)

# ---------- rows
def uv(n):
    o = b''
    while n > 127: o += bytes([n & 127 | 128]); n >>= 7
    return o + bytes([n])
def zz(n): return uv(n << 1 if n >= 0 else (-n << 1) - 1)
def rv(b, i):
    n = s = 0
    while True:
        if i >= len(b) or s > 63: raise ValueError('damaged')
        x = b[i]; i += 1; n |= (x & 127) << s; s += 7
        if x < 128:
            if x == 0 and s > 7: raise ValueError('not the shortest form')
            if n >> 64: raise ValueError('more than 64 bits')
            return n, i
def cell(kind, v):
    k = kind[0]
    if k == 'bool': return bytes([v])
    if k in ('int', 'date', 'time'): flip(v, 4 if k == 'date' else 8); return zz(v)       # flip only checks the range
    if k == 'float':
        if math.isnan(v): raise ValueError('NaN')
        return struct.pack('>d', v)
    if k == 'decimal': flip(scaled(v, kind[2]), 16); return signed(scaled(v, kind[2]))
    if k == 'text': return unicodedata.normalize('NFC', v).encode()
    return v
def uncell(kind, b):
    """Refuses everything that isn't the one way to write a value."""
    v = read(kind, b)
    if cell(kind, v) != b: raise ValueError('not the one way to write it')
    return v
def read(kind, b):
    k = kind[0]
    if k in ('bool', 'float', 'uuid') and len(b) != {'bool': 1, 'float': 8, 'uuid': 16}[k]: raise ValueError('wrong length')
    if k == 'bool': return b == b'\x01'
    if k in ('int', 'date', 'time'):
        n, i = rv(b, 0)
        if i != len(b): raise ValueError('damaged')
        return n >> 1 if n & 1 == 0 else -(n + 1 >> 1)
    if k == 'float': return struct.unpack('>d', b)[0]
    if k == 'decimal': return str(Fraction(int.from_bytes(b, 'big', signed=True), 10 ** kind[2]))
    return b.decode() if k == 'text' else b
def row(cols):
    """cols: {number: (flag, bytes)}. The list of columns: how many, then number (as a step), flag, length, bytes."""
    o = uv(len(cols)); last = 0
    for n in sorted(cols):
        f, b = cols[n]; o += uv((n - last) << 4 | f); last = n
        if f not in (1, 4): o += uv(len(b)) + b                   # empty and erased have no bytes
    return o
def unrow(b):
    n, i = rv(b, 0); last = 0; o = {}
    for k in range(n):
        h, i = rv(b, i); step = h >> 4
        if step == 0: raise ValueError('column twice')
        last += step; f = h & 15; c = b''
        if f not in (1, 4):
            l, i = rv(b, i); c = b[i:i + l]; i += l
            if len(c) != l: raise ValueError('damaged')
        if last > 65535: raise ValueError('column number too large')
        o[last] = (f, c)
    if i != len(b): raise ValueError('something after the end')
    return o

# ---------- arrays and JSON in a row
ITEMS = {'bool': 1, 'int': 2, 'date': 3, 'time': 4, 'float': 5, 'decimal': 6, 'text': 7, 'bytes': 8, 'uuid': 9}
def bb(b): return uv(len(b)) + b
def array(kind, items):
    return bytes([ITEMS[kind[0]]]) + uv(len(items)) + b''.join(b'\0' if v is None else uv(len(cell(kind, v)) + 1) + cell(kind, v) for v in items)
def unarray(kind, b):
    if not b or b[0] != ITEMS[kind[0]]: raise ValueError('another type')
    n, i = rv(b, 1); o = []
    for _ in range(n):
        l, i = rv(b, i)
        if l == 0: o.append(None); continue
        if i + l - 1 > len(b): raise ValueError('damaged')
        o.append(uncell(kind, b[i:i + l - 1])); i += l - 1
    if i != len(b): raise ValueError('something after the end')
    return o
class Num(str): """a number exactly as the JSON text has it"""
def number(t):
    if t in ('NaN', 'Infinity', '-Infinity'): raise ValueError('not a number JSON has')
    if not any(c in t for c in '.eE') and t != '-0' and len(t) <= 20 and -(1 << 63) <= int(t) < 1 << 63: return b'\x03' + zz(int(t))
    neg = t.startswith('-')
    s = t[1:] if neg else t
    e_str = None
    for sep in ('e', 'E'):
        if sep in s:
            s, e_str = s.split(sep, 1)
            break
    if '.' in s:
        whole, frac = s.split('.', 1)
        digits = whole + frac
        frac_len = len(frac)
    else:
        digits = s
        frac_len = 0
    stripped = digits.strip('0')
    if not stripped: return b'\x04' + struct.pack('>d', -0.0 if neg else 0.0)
    offset = (len(digits) - len(digits.rstrip('0'))) - frac_len
    if e_str is not None:
        e_neg = e_str.startswith('-')
        e_raw = e_str[1:] if e_neg or e_str.startswith('+') else e_str
        if not (e_raw and e_raw.isascii() and e_raw.isdigit()): raise ValueError('bad exponent')
        e_mag = e_raw.lstrip('0')
        limit = abs(offset + len(stripped) - 1) + 400
        if not e_mag: exp = 0
        elif len(e_mag) > len(str(limit)): raise ValueError('too many places' if e_neg else 'too large')
        else: exp = -int(e_mag) if e_neg else int(e_mag)
    else:
        exp = 0
    adj_exp = exp + offset
    top = adj_exp + len(stripped) - 1
    if top > 309: raise ValueError('too large')
    if top < -325: raise ValueError('too many places')
    norm = f"{'-' if neg else ''}{stripped}e{adj_exp}"
    x = Fraction(norm); f = float(norm)
    if math.isfinite(f) and Fraction(repr(f)) == x: return b'\x04' + struct.pack('>d', f)
    p = 0
    while x.denominator != 1:
        if p == 400: raise ValueError('too many digits')
        x *= 10; p += 1
    if len(str(abs(int(x)))) > 38 or p > 38: raise ValueError('too many digits')
    return b'\x05' + uv(p) + bb(signed(int(x)))
def signed(v): return v.to_bytes((v.bit_length() if v >= 0 else (v + 1).bit_length()) // 8 + 1, 'big', signed=True)
def jenc(v, deep=0):
    if v is None: return b'\0'
    if isinstance(v, bool): return bytes([1 + v])
    if isinstance(v, Num): return number(v)
    if isinstance(v, str): return b'\x06' + bb(v.encode())
    if isinstance(v, (list, Pairs)) and deep == 100: raise ValueError('too deep')
    if isinstance(v, list): return b'\x07' + uv(len(v)) + b''.join(jenc(x, deep + 1) for x in v)
    names = sorted((k.encode(), x) for k, x in v)
    if len({k for k, _ in names}) != len(names): raise ValueError('a name twice')
    return b'\x08' + uv(len(names)) + b''.join(bb(k) + jenc(x, deep + 1) for k, x in names)
def parse_json(t): return json.loads(t, parse_int=Num, parse_float=Num, parse_constant=Num, object_pairs_hook=Pairs)
class Pairs(tuple): pass
def unjson(b):
    """Refuses everything that isn't the one way to write a value. Gives numbers back as text, in which a float has a point or an exponent."""
    v, i = junc(b, 0)
    if i != len(b): raise ValueError('something after the end')
    if jenc(v) != b: raise ValueError('not the one way to write it')
    return v
def junc(b, i, deep=0):
    def run(i):
        l, i = rv(b, i)
        if i + l > len(b): raise ValueError('damaged')
        return b[i:i + l], i + l
    if i >= len(b) or deep > 100: raise ValueError('damaged')
    k = b[i]; i += 1
    if k < 3: return (None, False, True)[k], i
    if k == 3: n, i = rv(b, i); return Num(n >> 1 if n & 1 == 0 else -(n + 1 >> 1)), i
    if k == 4:
        if i + 8 > len(b): raise ValueError('damaged')
        x = struct.unpack('>d', b[i:i + 8])[0]
        if not math.isfinite(x): raise ValueError('not a number JSON has')
        return Num(repr(x)), i + 8
    if k == 5:
        p, i = rv(b, i); n, i = run(i)
        if p > 38 or not 0 < len(n) <= 16: raise ValueError('too many digits')
        return Num(f"{int.from_bytes(n, 'big', signed=True)}e-{p}"), i
    if k == 6: s, i = run(i); return s.decode(), i
    if k > 8: raise ValueError('no kind of JSON')
    n, i = rv(b, i); o = []
    for _ in range(n):
        if k == 8: s, i = run(i)
        v, i = junc(b, i, deep + 1); o.append(v if k == 7 else (s.decode(), v))
    return (o if k == 7 else Pairs(o)), i

# ---------- trees, values, records, groups, files
TREE = {n: i + 1 for i, n in enumerate('meta row unique index link plugin block past past_order at brought once'.split())}
def be(v, n): return v.to_bytes(n, 'big')
def lb(v, n): return v.to_bytes(n, 'little')
def short(b):
    if len(b) > 1024: raise ValueError('key too long')
    return b
def values(vs): return short(b''.join(key(k, v, d) for k, v, d in vs))                      # [(kind, value, descending)]
def row_key(tenant, table, vs, part, column=None, entry=None):
    if (column is not None) != (part > 127): raise ValueError('parts from 128 on have entries, the others have none')
    return be(tenant, 8) + be(table, 4) + values(vs) + be(part, 1) + (b'' if column is None else be(column, 2) + bytes([entry[0]]) + sized(entry))
def sized(entry):
    if len(entry[1]) != {1: 8, 2: 8, 3: 18, 4: 18}[entry[0]]: raise ValueError('wrong length')
    return entry[1]
def index_key(tenant, index, vs, rk):
    if not vs: raise ValueError('no values')
    return be(tenant, 8) + be(index, 4) + values(vs) + row_keyed(rk)
def once_key(fp, rk):
    if len(fp) != 16: raise ValueError('wrong fingerprint length')
    return b'\1' + fp + be(len(row_keyed(rk)), 2) + rk
def past_key(tree, k, lsn): return k[:8] + bytes([TREE[tree]]) + k[8:] + be(lsn, 8)
def order_key(moment, tree, k, lsn): return k[:8] + be(moment, 8) + bytes([TREE[tree]]) + k[8:] + be(lsn, 8)
POINT = b'\xff' * 8
def holds(kind, tree, k):
    """does a value of this kind hold anything? An "absent here" on a unique value names the row it hides, since that row isn't in the key"""
    return kind == 1 or kind == 2 and (tree == 3 or tree == 8 and k[8:9] == b'\3')
def stored(tree, k, lsn, contents=b'', kind=1, older=None):
    if kind != 1 and bool(contents) != holds(kind, TREE[tree], k): raise ValueError('this kind holds nothing')
    h = bytes([kind | (128 if older is not None else 0)]) + lb(lsn, 8) + (lb(older, 8) if older is not None else b'')
    return h + lb(xxh3(bytes([TREE[tree]]) + k + h + contents), 8) + contents
def unstored(tree, k, b):
    n = 17 if b and b[0] & 128 else 9
    if len(b) < n + 8 or b[0] & 127 not in (1, 2, 3, 4): raise ValueError('damaged')
    h, c = b[:n], b[n + 8:]
    if xxh3(bytes([TREE[tree]]) + k + h + c) != le(b, n) or (b[0] & 127 != 1 and bool(c) != holds(b[0] & 127, TREE[tree], k)): raise ValueError('damaged')
    return b[0] & 127, le(b, 1), le(b, 9) if n == 17 else None, c
def record(kind, fields): return bytes([kind]) + bb(fields)
def many(xs): return uv(len(xs)) + b''.join(xs)
def origin(layer=None, by=None): return bytes([(layer is not None) + 2 * (by is not None)]) + (uv(layer) if layer is not None else b'') + (bytes([by[0]]) + uv(by[1]) if by else b'')
def place(tenant, table, rk, part): return uv(tenant) + uv(table) + bb(rk) + bytes([part])
def now(kind=1, lsn=None, note=None):
    """what the key holds afterwards: 0 for nothing; `lsn` only if it isn't this transaction's"""
    return bytes([kind | (64 if lsn is not None else 0) | (128 if note is not None else 0)]) + b''.join(uv(x) for x in (lsn, note) if x is not None)
def kept(*es):
    """what goes into `past`: (kind, the LSN it carries, its note, contents, the LSN it's filed under if it isn't this transaction's)"""
    return many([bytes([k | (64 if at is not None else 0) | (128 if note is not None else 0)]) + b''.join(uv(x) for x in (at, lsn, note) if x is not None) + (bb(c) if k == 1 or c else b'') for k, lsn, note, c, at in es])
class Cut:
    """reads fields and refuses whatever isn't there"""
    def __init__(s, b): s.b, s.i = b, 0
    def take(s, n):
        if s.i + n > len(s.b): raise ValueError('cut off')
        s.i += n; return s.b[s.i - n:s.i]
    def u8(s, allowed=range(256)):
        v = s.take(1)[0]
        if v not in allowed: raise ValueError('not allowed here')
        return v
    def n(s):
        v, s.i = rv(s.b, s.i); return v
    def bytes(s): return s.take(s.n())
    def end(s):
        if s.i != len(s.b): raise ValueError('something after the end')
def misfit(why): raise ValueError(why)
def read_now(c, kinds, lsn):
    b = c.u8()
    if b == 0 and 0 in kinds: return 0, lsn, None
    if b & 63 not in kinds or not b & 63: misfit('not allowed here')
    l = c.n() if b & 64 else None; note = c.n() if b & 128 else None
    if (l is not None and not 0 < l < lsn) or (note is not None and not 0 < note <= lsn): misfit('LSNs that do not fit')
    return b & 63, lsn if l is None else l, note
def read_kept(c, lsn, kinds, of, part):
    out = []
    for _ in range(c.n()):
        b = c.u8()
        if b & 63 not in kinds: misfit('not allowed in *kept*')
        at = c.n() if b & 64 else lsn; carried = c.n(); note = c.n() if b & 128 else None
        if (b & 64 and at >= lsn) or not 0 < carried <= at or (note is not None and not 0 < note <= carried) or (out and out[-1][0] >= at): misfit('LSNs that do not fit')
        if b & 63 == 3 and carried != at: misfit('LSNs that do not fit')
        full = b & 63 == 1 or b & 63 == 2 and of == 3; body = c.bytes() if full else b''
        if full: contents(of, part, body)
        out.append((at, b & 63, carried, note, body))
    return out
LAST = (1 << 64) - 1                                                            # its bytes are eight FF, where each tree has its point and its marks
def tenant_no(c):
    """the number of a tenant, a branch or a layer"""
    n = c.n(); return n if n < LAST else misfit('no number of a tenant')
def row_keyed(b): return b if 0 < len(b) <= 1024 else misfit('no row key')
def read_place(c, whose=True):
    if whose:
        f = c.u8(range(4))
        if f & 1: tenant_no(c)
        if f & 2: c.u8(range(1, 6)); c.n()
    t, table, rk, part = tenant_no(c), c.n(), row_keyed(c.bytes()), c.u8()
    if table >> 32: misfit('no place')
    return be(t, 8) + be(table, 4) + rk + bytes([part]), part
def sealed_enough(cols):
    """a sealed column has a key ID or the number of a key list, a nonce and a tag"""
    if any(len(b) < {2: 44, 3: 36}.get(f, 0) for f, b in cols.values()): misfit('too short to be sealed')
    return cols
def read_part(b, part):
    """a row part: (version or None, columns). What the entries of a row hold isn't known before phase 10."""
    if part > 127: return None, {}
    v, i = rv(b, 0) if part == 0 else (None, 0)
    if v == 0: misfit('a row has no version 0')
    return v, sealed_enough(unrow(b[i:]))
ALLOWED = {1: ((0, 1), ()), 2: ((0, 1, 2), (1, 2, 3)), 3: ((0, 1, 2), (1, 2)), 4: ((0, 1, 2), (1, 2)), 5: ((0, 1, 2), (1, 2)), 6: ((0, 1, 2), (1, 2)), 8: ((0, 1, 2, 3), ()), 9: ((0, 1, 4), ()), 11: ((0, 1), ())}
AREAS = range(2, 8)                                                             # the trees `past` keeps old values of
def valid_bytes_key(b):
    if len(b) < 3 or len(b) > 1024 or b[0] != 1 or b[-2:] != b'\0\0': return False
    i = 1
    while i < len(b) - 2:
        if b[i] == 0:
            if i + 1 >= len(b) - 2 or b[i + 1] != 255: return False
            i += 2
        else: i += 1
    return True
def tree_key(tree, k, lsn, entry):
    """what a key says about itself: (the tree its contents belong to, the part of a row or None, the LSN it's filed under or None)"""
    if not 8 < len(k) <= 4096 or k[:8] == POINT: misfit('no key of this tree')
    of, rest, at = tree, k[8:], None
    if tree in (8, 9):
        if tree == 9: moment, rest = int.from_bytes(rest[:8], 'big'), rest[8:]
        if len(rest) < 10 or rest[0] not in AREAS: misfit('no key of this tree')
        of, at, rest = rest[0], int.from_bytes(rest[-8:], 'big'), rest[1:-8]
        if not 0 < at <= lsn or tree == 9 and not 0 < moment < at: misfit('LSNs that do not fit')
    if tree == 1 and rest not in (b'\1', b'\2', b'\3', b'\4') or tree in (10, 11) and len(rest) != 8 or tree == 12 and not valid_once(rest): misfit('no key of this tree')
    if of in range(2, 8) and len(rest) < ({2: 6, 4: 6, 5: 6, 6: 7}.get(of, 5)): misfit('no key of this tree')
    if tree == 10 and not 0 < int.from_bytes(rest, 'big') <= lsn or tree == 11 and not 0 < int.from_bytes(rest, 'big') < lsn: misfit('LSNs that do not fit')
    if len(rest) > {2: 1050 if entry else 1029, 3: 1028, 4: 2052, 5: 2052, 6: 1028}.get(of, 4096): misfit('a key that is too long')
    if entry and of != 2: misfit('only a row has entries')
    if of == 3 and rest[4] in (0, 255): misfit('an empty value in a unique rule')
    if of == 6 and not valid_bytes_key(rest[4:]): misfit('no key of this tree')
    if of == 2 and not entry and rest[-1] > 127: misfit('no part of a row')
    if of == 2 and entry and not (17 <= len(rest) <= 1040 and rest[-12] >= 128 and rest[-9] in (1, 2) or 27 <= len(rest) <= 1050 and rest[-22] >= 128 and rest[-19] in (3, 4)): misfit('no entry of a row')
    return of, (128 if entry else rest[-1]) if of == 2 else None, at
def timelines(c, lsn):
    """oldest first, and only the last one is open"""
    n, end = c.n(), 0
    for i in range(n):
        c.take(8); a, b = c.n(), c.n(); c.take(4)
        if not end < a <= lsn or (b != 0 if i == n - 1 else not a <= b <= lsn): misfit('timelines that do not follow each other')
        end = b
    if not n: misfit('no timeline')
def earlier(n, lsn): return n if 0 < n < lsn else misfit('LSNs that do not fit')
def valid_once(k):
    if k[:1] == b'\2': return len(k) == 19
    if k[:1] != b'\1' or len(k) < 21: return False
    n = int.from_bytes(k[17:19], 'big')
    return 2 <= n <= 1024 and len(k) == 19 + n and k[19] in (1, 254)
def tenant_keys(c):
    c.take(48); prev = -1
    for _ in range(c.n()):
        m = c.n(); c.take(16)
        if m <= prev: misfit('months out of order')
        prev = m
def erasing_keys(c):
    prev = b''
    for _ in range(c.n()):
        kid = c.take(16); c.u8((1, 2))
        if kid <= prev: misfit('IDs out of order')
        prev = kid
def contents(of, part, b, k=b'', lsn=0):
    """refuses contents that this tree doesn't hold"""
    if of == 2: read_part(b, part)
    elif of in (4, 5) and b: misfit('contents where nothing belongs')
    elif of in (1, 3):
        c = Cut(b)
        if of == 3: row_keyed(c.bytes())
        elif k[8] == 1: earlier(c.n(), lsn + 1)
        elif k[8] == 2: timelines(c, lsn)
        elif k[8] == 3: tenant_keys(c)
        else: erasing_keys(c)
        c.end()
    elif of == 11:
        if transactions(b, int.from_bytes(k[8:], 'big')) != 1: misfit('not one transaction')
        l, j = rv(b, 1)
        if int.from_bytes(k[:8], 'big') not in head(Cut(b[j:j + l]))[0]: misfit('whose transaction is it')
def fits(h, keep, lsn):
    if h[0] and keep and h[2] != keep[-1][0]: misfit('the note does not name what was kept')
BOUNDS = {1: (0,), 2: (0, 4), 3: (0, 4), 4: (0, 4), 5: (0, 4), 6: (0, 4), 7: (0, 4, 12), 8: (0, 1, 5), 9: (0, 8, 9), 11: (0, 8), 12: (0,)}      # how many bytes may follow the tenant
LSN_LIMIT = 1 << 48
def valid_bound(tree, x, upper):
    r = len(x) - 8
    if r not in BOUNDS[tree]: return False
    if tree == 8 and r >= 1:
        return x[8] in AREAS or upper and r == 1 and x[8] == 8
    if tree == 9 and r >= 8:
        m = int.from_bytes(x[8:16], 'big')
        if r == 8: return 1 <= m <= LSN_LIMIT if upper else 1 <= m < LSN_LIMIT
        return 1 <= m < LSN_LIMIT and (x[16] in AREAS or upper and x[16] == 8)
    if tree == 11 and r == 8:
        l = int.from_bytes(x[8:16], 'big')
        return 1 <= l <= LSN_LIMIT if upper else 1 <= l < LSN_LIMIT
    return True
def sealed_both(was, now):
    """a column that's sealed from now on has its old value sealed in the record as well"""
    if any(f in (2, 3) and was.get(n, (1,))[0] == 0 for n, (f, _) in now.items()): misfit('the old value of a sealed column stands in the open')
def columns(kind, c, k, part, lsn):
    """records 2, 3, 5 and 23: a row part, whole or in columns"""
    h = read_now(c, (1,), lsn)
    if kind == 2: body, how = c.bytes(), 'whole'
    elif kind in (3, 23): how = 'columns' if c.u8((0, 1)) else 'whole'; was = read_part(c.bytes(), part); body = c.bytes()
    else:
        c.u8(range(1, 5)); given, body = c.bytes(), c.bytes(); a, b = sealed_enough(unrow(given)), sealed_enough(unrow(body)); how = 'columns'
        if len(a) != 1 or a.keys() != b.keys() or [x[0] for x in a.values()] != [x[0] for x in b.values()] or list(a.values())[0][0] not in (0, 2, 3): misfit('one column, given and result alike')
        if c.u8((0, 1)): body, how = c.bytes(), 'whole'
    keep = read_kept(c, lsn, (1, 2, 3), 2, part); c.end(); fits(h, keep, lsn)
    if kind != 5 or how == 'whole': read_part(body, part)
    if kind in (3, 23) and how == 'columns' and read_part(body, part)[1].keys() != was[1].keys(): misfit('old and new are of other columns')
    new = read_part(body, part)[1] if kind != 5 or how == 'whole' else unrow(body)
    if kind in (3, 23): sealed_both(was[1], new)
    for e in keep:
        if e[1] == 1: sealed_both(read_part(e[4], part)[1], new)
    if how == 'columns' and keep and keep[-1][1] != 1: misfit('there is no part these columns could go into')
    return [(2, k, how, *h, body, keep)]
def line(c, lsn, tenants, sets, used):
    """one line of record 26"""
    f = c.u8(range(7)); s = c.n() if f & 1 else None; owner = tenant_no(c) if f & 2 else None
    if bool(f & 2) != (len(tenants) > 1) or f & 2 and owner not in tenants or f & 5 == 5: misfit('whose line is it')
    if f & 1:                                                                   # sealed, and this program has no keys
        tree, b = c.u8(ALLOWED), c.bytes(); used.add(s)
        if s >= len(sets) or len(b) < 28 or tree in (1, 2, 11): misfit('no sealed line')
        return tree, b'', 'sealed', 0, lsn, None, b, []
    tree = c.u8(ALLOWED); k = c.bytes()
    if f & 2 and int.from_bytes(k[:8], 'big') in set(tenants) - {owner}: misfit('whose line is it')
    of, part, at = tree_key(tree, k, lsn, f & 4); nows, keeps = ALLOWED[tree]; h = read_now(c, nows, lsn)
    full = h[0] == 1 or h[0] == 2 and of == 3; body = c.bytes() if full else b''; keep = read_kept(c, lsn, keeps, of, part); fits(h, keep, lsn)
    if tree == 8 and h[0] and (h[1] > at or h[2] is not None and h[2] > h[1] or h[0] == 3 and (of != 2 or h[1] != at)): misfit('an old value under the wrong LSN')
    if full:
        if tree == 9 and body: misfit('contents where nothing belongs')
        if tree != 9: contents(of, part, body, k, lsn)
    return tree, k, 'whole', *h, body, keep
def ids(c):
    o = [c.take(16) for _ in range(c.n())]
    return o if o and o == sorted(set(o)) else misfit('no set of keys')
def changes(kind, f, lsn, tenants=(0,)):
    """What a record does to the trees: [(tree, key, how, kind, LSN, note, contents, kept)]. `how` is whole, columns, range or sealed. Refuses every kind it doesn't know, and every field that doesn't fit."""
    c = Cut(f); out = []
    if kind in (2, 3, 5, 23): return columns(kind, c, *read_place(c), lsn)
    if kind == 4:
        k, part = read_place(c); h = read_now(c, (0, 2), lsn); keep = read_kept(c, lsn, (1, 2, 3), 2, part); old = c.bytes(); c.end(); fits(h, keep, lsn)
        if bool(old) == any(e[1] == 1 for e in keep): misfit('the old contents stand in one place')
        if old: read_part(old, part)
        return [(2, k, 'whole', *h, b'', keep)]
    if kind == 22:
        t, tree, a, b = tenant_no(c), c.u8(BOUNDS), c.bytes(), c.bytes(); own, after = be(t, 8), be(t + 1, 8)
        if len(tenants) > 1 or a >= b or a[:8] != own or not valid_bound(tree, a, False) or b != after and (b[:8] != own or not valid_bound(tree, b, True)): misfit('no range of this tenant')
        out = [(tree, a, 'range', 0, 0, None, b, [])]
    elif kind == 26:
        sets = [ids(c) for _ in range(c.n())]; used = set(); n = c.n()
        if not n or len({tuple(s) for s in sets}) < len(sets): misfit('nothing in it, or a set twice')
        out = [line(c, lsn, tenants, sets, used) for _ in range(n)]
        if used != set(range(len(sets))): misfit('a set of keys that no line uses')
    elif kind == 9:
        k = c.bytes(); v = Cut(c.bytes()); v.n(); v.take(16); v.u8((1, 2)); flag = v.u8(range(5)); answer = b'' if flag in (1, 4) else v.bytes(); v.end(); sealed_enough({1: (flag, answer)})
        if not valid_once(k): misfit('no key of `once`')
    elif kind == 10:
        if tenant_no(c) == tenant_no(c): misfit('a branch of itself')
        earlier(c.n(), lsn), c.take(8), c.n()
    elif kind in (11, 12, 14, 16): tenant_no(c)
    elif kind == 13: tenant_no(c), c.u8(range(1, 5))
    elif kind == 15: tenant_no(c), c.u8((0, 1))
    elif kind == 17: tenant_no(c), c.take(20), timelines(c, lsn), c.n()
    elif kind == 18: tenant_no(c), c.take(4)
    elif kind == 19: c.n()
    elif kind == 20: c.n(), c.n(), c.take(4)
    elif kind == 21: ids(c), [read_place(c, whose=False) for _ in range(c.n())]
    elif kind == 24: c.take(8), earlier(c.n(), lsn)
    elif kind == 25: c.u8((1, 2)), c.n()
    elif kind == 28:
        c.take(16)
        if c.n() >= lsn: misfit('LSNs that do not fit')
    elif kind == 29:
        if tenants != [tenant_no(c)]: misfit('the mark of somebody else')
        c.take(8)
    elif kind < 128: misfit('a record nobody knows, or not here')
    else: return []
    c.end(); return out
def combined(kind, part, old, body):
    """the whole part, from the one that was there and the changed columns"""
    v, i = rv(old, 0) if part == 0 else (None, 0); cols = unrow(old[i:])
    if kind in (3, 23) and part == 0: v, j = rv(body, 0); body = body[j:]
    return (uv(v) if part == 0 else b'') + row({**cols, **unrow(body)})
class Seen(dict):
    """the keys that one transaction has named so far. Only the first record of a key keeps something, and a note to this transaction needs it"""
    def add(s, lines, lsn):
        for tree, k, how, kind, _, note, _, keep in lines:
            if how in ('range', 'sealed'): continue
            if (tree, k) in s and keep: misfit('kept twice for one key')
            if kind and note == lsn and not keep and not s.get((tree, k)): misfit('a note to nothing')
            s[tree, k] = s.get((tree, k)) or any(e[0] == lsn for e in keep)
def commit(time, tenants, who, home, schema, changes, task=b'', before=0):
    return record(1, zz(time) + many([uv(t) for t in tenants]) + many([bb(w) for w in who]) + bb(task) + uv(before) + lb(home[0], 8) + uv(home[1]) + uv(schema) + uv(len(changes))) + b''.join(changes)
def others(es):
    """[(tree, key, now, contents, kept)], of the only tenant, with nothing sealed and no entry of a row"""
    return record(26, uv(0) + many([b'\0' + bytes([TREE[t]]) + bb(k) + n + (bb(c) if n[0] & 63 == 1 else b'') + keep for t, k, n, c, keep in es]))
GROUP = bytes.fromhex('a74c4772')
def group(contents, first, last, flushed, before, lane, seed, kind=1):
    if flushed >= first: raise ValueError('flushed past its own start')
    h = GROUP + lb(len(contents), 4) + lb(first, 8) + lb(last, 8) + lb(flushed, 8) + lb(before, 8) + lb(lane, 4) + lb(kind, 4)
    return h + lb(xxh3(h, xxh3(contents, seed)), 8) + contents
def ungroup(b, seed, lane):
    if len(b) < 56 or b[:4] != GROUP or le(b, 4, 4) > len(b) - 56: raise ValueError('damaged')
    n = le(b, 4, 4); first, last, flushed, before = (le(b, i) for i in (8, 16, 24, 32)); kind = le(b, 44, 4); c = b[56:56 + n]
    if xxh3(b[:48], xxh3(c, seed)) != le(b, 48): raise ValueError('damaged')
    if le(b, 40, 4) != lane or kind not in (1, 2, 3) or flushed >= first: raise ValueError('damaged')
    if kind != 1 and (last != first - 1 or any(c)): raise ValueError('damaged')
    if kind == 1:
        commits = transactions(c, first, last)
        if last - first + 1 != commits: raise ValueError('damaged')
    return kind, first, last, flushed, before, c, 56 + n
def transactions(c, first, last=None):
    """how many there are, every record whole and as many as each commit says. Only a group, which has a last LSN, can hold a jump"""
    i = commits = 0
    while i < len(c):
        l, j = rv(c, i + 1); f = Cut(c[j:j + l])
        if len(f.b) != l: raise ValueError('cut off')
        if c[i] == 27 and not i and last is not None:
            to = f.n(); f.end()
            if j + l != len(c): raise ValueError('a jump stands alone')
            if not last < to < 1 << 48: raise ValueError('a jump that goes nowhere')
            return 1
        if c[i] != 1: raise ValueError('a change without its commit')
        at = first + commits; tenants, left = head(f); i = j + l; commits += 1; named = Seen()
        for _ in range(left):
            if i >= len(c) or c[i] == 1: raise ValueError('fewer changes than the commit says')
            l, j = rv(c, i + 1)
            if j + l > len(c): raise ValueError('cut off')
            named.add(changes(c[i], c[j:j + l], at, tenants), at); i = j + l
    return commits
def head(c):
    """the tenants of a commit record, and how many changes it says it has"""
    c.n(); tenants = [tenant_no(c) for _ in range(c.n())]
    if not tenants or tenants != sorted(set(tenants)): raise ValueError('tenants out of order')
    n = c.n()
    if not n: raise ValueError('nobody did it')
    for _ in range(n): row_keyed(c.bytes())
    c.bytes(), c.n(), c.take(8), c.n(), c.n(); left = c.n(); c.end()
    return tenants, left
def filling(at, last, flushed, before, lane, seed):
    n = -(at + 56) % 4096
    return group(bytes(n), last + 1, last, flushed, before, lane, seed, 2)
def log_head(lane, number, db, seed):
    h = b'LTKLOG01' + lb(lane, 4) + bytes(4) + lb(number, 8) + db + lb(seed, 8)
    return (h + lb(xxh3(h), 8)).ljust(4096, b'\0')
def lane_file(lane, db, timeline, generation, logs):
    h = b'LTKLANE1' + lb(0, 4) + lb(lane, 4) + db + lb(timeline, 8) + lb(generation, 8) + lb(1, 4) + lb(len(logs), 4) + b''.join(lb(x, 8) for l in logs for x in l)
    return h + lb(xxh3(h), 8)
def reached(lane, db, counter, lsn, group_sum):
    h = b'LTKREACH' + lb(0, 4) + lb(lane, 4) + db + lb(counter, 8) + lb(lsn, 8) + lb(group_sum, 8)
    return (h + lb(xxh3(h), 8)).ljust(4096, b'\0')

KINDS = [('bool',), ('int',), ('date',), ('time',), ('uuid',), ('decimal', 38, 2), ('decimal', 38, 0), ('decimal', 38, 9), ('float',), ('text',), ('bytes',)]
def value(r, k):
    if r.random() < .08: return None
    t = k[0]
    if t == 'bool': return r.random() < .5
    if t in ('int', 'time'): return r.choice([0, 1, -1, 255, 256, -256, 2**63 - 1, -2**63, r.getrandbits(63), -r.getrandbits(63), r.randint(-300, 300)])
    if t == 'date': return r.choice([0, -1, 2**31 - 1, -2**31, r.randint(-40000, 40000)])
    if t == 'uuid': return r.choice([bytes(16), b'\xff' * 16, r.randbytes(16)])
    if t == 'decimal': return str(Fraction(r.choice([0, 1, -1, 100, -100, r.randint(-10**6, 10**6), r.randint(-10**37, 10**37)]), 10 ** k[2]))
    if t == 'float': return r.choice([0.0, -0.0, math.inf, -math.inf, 5e-324, -5e-324, 1.5, -1.5, r.uniform(-1e3, 1e3), r.uniform(-1, 1) * 10.0 ** r.randint(-300, 300)])
    if t == 'text': return ''.join(r.choice('ab\x00\x01\u007f\u00e9\u0301e\ud7ff\uffff\U0001f600 ') for _ in range(r.randint(0, 5)))
    return bytes(r.choice([0, 1, 254, 255, 97]) for _ in range(r.randint(0, 5)))
def sign(a, b): return (a > b) - (a < b)
def check(n):
    r = random.Random(7); pairs = same = 0
    for _ in range(n):
        ks = [r.choice(KINDS) for _ in range(r.randint(1, 3))]; ds = [r.random() < .3 for _ in ks]
        a = [value(r, k) for k in ks]; b = [x if r.random() < .6 else value(r, k) for x, k in zip(a, ks)]
        ea, eb = (b''.join(key(k, x, d) for k, x, d in zip(ks, v, ds)) for v in (a, b)); want = 0
        for k, x, y, d in zip(ks, a, b, ds):
            want = sign(order(k, x), order(k, y)) * (-1 if d else 1)
            if want: break
        assert sign(ea, eb) == want, (ks, a, b, ds); pairs += 1; same += want == 0
        if ea != eb: assert not ea.startswith(eb) and not eb.startswith(ea), (ks, a, b)
    for _ in range(n // 4):
        cols = {}; kinds = {}
        for c in r.sample(range(1, 65536), r.randint(0, 6)):
            k = r.choice(KINDS); v = value(r, k); kinds[c] = (k, v); cols[c] = (1, b'') if v is None else (0, cell(k, v))
            if r.random() < .1: cols[c] = (r.choice([2, 3, 5, 9]), r.randbytes(9)); kinds[c] = None
        e = row(cols); assert unrow(e) == cols
        for c, kv in kinds.items():
            if kv and kv[1] is not None: assert order(kv[0], uncell(kv[0], cols[c][1])) == order(*kv), kv
        for cut in range(len(e)):
            try: unrow(e[:cut]); assert False, 'a cut row was accepted'
            except ValueError: pass
    print(f'{pairs} pairs of keys in the right order ({same} equal), none the start of another; {n // 4} rows there and back, every cut noticed')
def refused(f, *a):
    try: f(*a)
    except ValueError: return True
    return False
def check_files(n):
    r = random.Random(3); db = bytes(range(16)); keys = 0
    for _ in range(n):                                                          # no key of a tree is the start of another one
        vs = [(k, value(r, k), r.random() < .3) for k in (r.choice(KINDS) for _ in range(r.randint(1, 2)))]; t, b = r.randint(16, 18), r.randint(1, 3); lsn = r.choice([1, 256, 3 << 48, r.getrandbits(60)])
        def one():
            p = r.choice([0, 1, 127, 128, 129, 255]); rk = row_key(t, b, vs, p) if p < 128 else row_key(t, b, vs, p, r.randint(0, 3), r.choice([(1, be(lsn, 8)), (3, r.randbytes(18))]))
            ok = be(t, 8) + (b'\2' + r.randbytes(18) if r.random() < .3 else once_key(r.randbytes(16), values([(k, v or (0 if k[0] in ('int', 'date', 'time', 'bool', 'float') else 'a' if k[0] == 'text' else '0' if k[0] == 'decimal' else bytes(16) if k[0] == 'uuid' else b'a'), d) for k, v, d in vs])))
            return {'row': rk, 'past': past_key('row', rk, r.choice([lsn, lsn + 1])), 'past_order': order_key(5, 'row', rk, lsn), 'once': ok}
        x, y = one(), one()
        for t2 in x:
            a, c = x[t2], y[t2]; keys += 1
            assert a == c or not a.startswith(c) and not c.startswith(a), (t2, a.hex(), c.hex())
        k = x['row']; v = stored('row', k, lsn, r.randbytes(r.randint(0, 300)), older=r.choice([None, lsn])); assert unstored('row', k, v)[1] == lsn
        i = r.randrange(len(v)); assert refused(unstored, 'row', k, v[:i] + bytes([v[i] ^ 1 << r.randrange(8)]) + v[i + 1:]) and refused(unstored, 'row', k + b'\0', v) and refused(unstored, 'index', k, v)
    for _ in range(n // 10):
        kind = r.choice(KINDS); items = [value(r, kind) for _ in range(r.randint(0, 5))]; e = array(kind, items)
        assert [order(kind, x) for x in unarray(kind, e)] == [order(kind, x) for x in items] and all(refused(unarray, kind, e[:c]) for c in range(len(e)))
        seed = r.getrandbits(64); g, _, _ = sample(r, seed); assert ungroup(g, seed, 3)[6] == len(g)
        i = r.randrange(len(g)); assert refused(ungroup, g[:i] + bytes([g[i] ^ 1 << r.randrange(8)]) + g[i + 1:], seed, 3) and refused(ungroup, g, seed ^ 1, 3) and refused(ungroup, g, seed, 4)
        f = filling(4096 + len(g), 7, 5, le(g, 48), 3, seed); assert (len(g) + len(f)) % 4096 == 0 and len(f) >= 56 and ungroup(f, seed, 3)[0] == 2
    print(f'{keys} pairs of tree keys, none the start of another; {n} values and {n // 10} groups, every changed bit noticed')
def sample(r, seed):
    """One group with two commits: an insert with its index entry, then an update, an add and a delete."""
    rk = values([(('text',), 'c-9', False)]); actor = values([(('int',), 1, False)]); other, third = (values([(('text',), x, False)]) for x in ('c-5', 'c-7')); t = 1_790_000_000_000_000 + r.randrange(1000)
    a, b = uv(1) + row({1: (0, b'c-9'), 2: (0, b'todo'), 3: (0, zz(5))}), uv(2) + row({1: (0, b'c-9'), 2: (0, b'done'), 3: (0, zz(5))})
    ik = lambda v: index_key(20, 5, [(('text',), v, False)], rk)
    full = lambda x: row_key(20, 1024, [(('text',), x, False)], 0); nothing = kept(); P = lambda r, *f: record(r, origin() + b''.join(f))
    c = commit(t, [20], [actor], (77, 4), 1, [record(2, origin() + place(20, 1024, rk, 0) + now() + bb(a) + nothing), others([('index', ik('todo'), now(), b'', nothing)])]) \
      + commit(t + 1, [20], [actor], (77, 4), 1, [
            record(3, origin(by=(1, 6)) + place(20, 1024, rk, 0) + now(note=7) + b'\0' + bb(uv(1) + row({2: (0, b'todo')})) + bb(b) + kept((1, 6, None, a, None))),
            P(5, place(20, 1024, other, 0), now(note=3), b'\1', bb(row({3: (0, zz(2))})), bb(row({3: (0, zz(7))})), b'\0', nothing),
            P(5, place(21, 1024, other, 0), now(note=7), b'\1', bb(row({3: (0, zz(2))})), bb(row({3: (0, zz(7))})), b'\1', bb(b), kept((3, 7, None, b'', None))),
            P(5, place(20, 1024, other, 1), now(), b'\4', bb(row({4: (2, bytes(range(44)))})), bb(row({4: (2, bytes(range(1, 45)))})), b'\0', nothing),
            record(3, origin() + place(22, 1024, rk, 0) + now(note=7) + b'\1' + bb(uv(1) + row({2: (0, b'todo')})) + bb(uv(2) + row({2: (0, b'done')})) + kept((1, 3, None, a, 5), (1, 5, None, b, None))),
            record(4, origin(layer=21) + place(20, 1024, third, 0) + now(0) + nothing + bb(b)), P(4, place(21, 1024, third, 0), now(2, note=7), kept((1, 5, 2, b, None)), bb(b'')),
            others([('index', ik('todo'), now(0), None, kept((1, 6, None, b'', None))), ('index', ik('done'), now(), b'', nothing), ('past_order', order_key(6, 'row', full('c-9'), 7), now(4), None, nothing),
                    ('row', full('came'), now(1, 2, 1), a, nothing), ('past', past_key('row', full('came'), 1), now(1, 1), a, nothing), ('row', full('fold'), now(1, 5, 5), b, kept((1, 3, None, a, 5)))]),
            record(26, many([many([bytes(16)]), many([bytes(16), b'\1' * 16])]) + many([b'\1' + uv(1) + b'\4' + bb(bytes(range(60))), b'\1' + uv(0) + b'\x09' + bb(bytes(range(70)))])),
            record(15, uv(23) + b'\1'), record(22, uv(20) + b'\4' + bb(be(20, 8) + be(5, 4)) + bb(be(20, 8) + be(6, 4))), record(29, uv(20) + bytes(range(8)))], task=b'move', before=1)
    return group(c, 6, 7, 5, 99, 3, seed), c, rk
def forbidden(rk):
    """transactions with LSN 7 that a reader has to refuse"""
    P = origin() + place(20, 1024, rk, 0); a = uv(1) + row({1: (0, b'c-9')}); inner = uv(1) + row({2: (0, b'x')}); no = kept(); full = row_key(20, 1024, [(('text',), 'c-9', False)], 0); ix = index_key(20, 5, [(('text',), 'x', False)], rk); one = lambda c, f=0: bb(row({c: (f, zz(1) if f == 0 else bytes(44))}))
    L = lambda tree, k, n, body=None, keep=no: record(26, uv(0) + uv(1) + b'\0' + bytes([tree]) + bb(k) + n + (bb(body) if body is not None else b'') + keep)
    add = lambda n, keep, col=3, more=b'\0': record(5, P + n + b'\1' + one(col) + one(col) + more + keep); sealed = lambda s, tree: record(26, many([many([bytes(16)])]) + uv(1) + b'\1' + uv(s) + bytes([tree]) + bb(bytes(40)))
    named = lambda v: index_key(20, 5, [(('text',), v, False)], rk); R = lambda tree, x, y, t=20: record(22, uv(t) + bytes([tree]) + bb(x) + bb(y)); two = [20, 21]; T = be(20, 8); S = lambda head, sets=((bytes(16),),), n=40: record(26, many([many(s) for s in sets]) + uv(1) + head + b'\4' + bb(bytes(n)))
    return [(w, r[0] if isinstance(r, tuple) else [20], r[1] if isinstance(r, tuple) else r if isinstance(r, list) else [r]) for w, r in (
        ('"inherited" outside `past`', L(2, full, now(3))), ('"added" outside `past_order`', L(4, ix, now(4))), ('"absent" in `past_order`', L(9, order_key(6, 'row', full, 7), now(2))), ('contents in `past_order`', L(9, order_key(6, 'row', full, 7), now(), b'junk')), ('contents in an index entry', L(4, ix, now(), b'junk')), ('a mark on a unique value that names no row', L(3, ix, now(2), b'')), ('a mark on an index entry that names a row', L(4, ix, now(2), bb(rk))), ('a kept mark on a unique value that names no row', L(3, ix, now(note=7), bb(rk), b'\1\2\5\0')),
        ('"added" in kept', record(2, P + now(note=7) + bb(a) + kept((4, 7, None, b'', None)))), ('"inherited" kept for an index entry', L(4, ix, now(note=7), b'', kept((3, 7, None, b'', None)))), ('something kept for `past` itself', L(8, past_key('row', full, 5), now(1, 1), a, kept((1, 5, None, a, None)))),
        ('a line for `at`', L(10, be(20, 8) + be(5, 8), now(), b'x')), ('a line for `once`', L(12, be(20, 8) + b'\2' + bytes(18), now(), b'x')), ('contents that are no row part', record(2, P + now() + bb(b'\xff\xff') + no)), ('old columns that are no row part', record(3, P + now() + b'\0' + bb(b'\xff') + bb(a) + no)),
        ('only the changed columns of an inherited row', record(3, P + now(note=7) + b'\1' + bb(inner) + bb(inner) + kept((3, 7, None, b'', None)))), ('only the combined column of an inherited row', add(now(note=7), kept((3, 7, None, b'', None)))),
        ('changed columns that differ from the old ones', record(3, P + now() + b'\1' + bb(inner) + bb(a) + no)), ('two columns in one combine', record(5, P + now() + b'\1' + bb(row({1: (0, b''), 2: (0, b'')})) * 2 + b'\0' + no)), ('a sealed value given and an open result', record(5, P + now() + b'\1' + one(3, 2) + one(3) + b'\0' + no)),
        ('a combine on column 70,000', record(5, P + now() + b'\1' + bb(uv(1) + uv(70000 * 16) + bb(b'x')) * 2 + b'\0' + no)), ('a key of 5,000 bytes', L(4, be(20, 8) + b'k' * 5000, now(), b'')), ('a record 26 with nothing in it', record(26, uv(0) + uv(0))), ('a sealed line with a set that is not there', sealed(1, 4)), ('a sealed line for `row`', sealed(0, 2)),
        ('a range that ends before it starts', record(22, uv(20) + b'\2' + bb(be(20, 8) + be(7, 4)) + bb(be(20, 8) + be(6, 4)))), ('a range of another tenant', record(22, uv(20) + b'\2' + bb(be(21, 8) + be(6, 4)) + bb(be(21, 8) + be(7, 4)))),
        ('a value that carries LSN 0', L(2, full, now(1, 0), a)), ('a note to LSN 0', record(2, P + now(note=0) + bb(a) + no)), ('a note to this transaction, and nothing was kept', record(2, P + now(note=7) + bb(a) + no)), ('something was kept and the note names something else', record(2, P + now(note=5) + bb(a) + kept((1, 5, None, a, None)))),
        ('this LSN written out', record(2, P + now(1, 7) + bb(a) + no)), ('two old values under one LSN', record(2, P + now(note=5) + bb(a) + kept((1, 3, None, a, 5), (1, 4, None, a, 5)))), ('"inherited" with an LSN of its own', record(2, P + now(note=7) + bb(a) + kept((3, 5, None, b'', None)))), ('something after the end', record(2, P + now() + bb(a) + no + b'\0')),
        ('a range with a name in its bounds', R(4, named('Ann'), named('Ben'))), ('the same in `past`', R(8, past_key('index', named('Ann'), 3), past_key('index', named('Ben'), 3))), ('a range that reaches into the next tenant', R(2, T, be(21, 8) + be(2000, 4))), ('a range in `at`', R(10, T, be(21, 8))), ('a range in a transaction of two tenants', (two, [R(2, T, be(21, 8))])),
        ('a `past` range from inner tree 0', R(8, T + b'\0', T + b'\2')),
        ('a `past` range from inner tree 8', R(8, T + b'\x08', be(21, 8))),
        ('a `past` range from inner tree 12', R(8, T + b'\x0c', T + b'\x0d')),
        ('a `past` range from inner tree 99', R(8, T + b'\x63', T + b'\x64')),
        ('a `past` range to inner tree 8 with table number', R(8, T + b'\7', T + b'\x08' + be(1, 4))),
        ('a `past_order` range from moment 0', R(9, T + be(0, 8), T + be(1, 8))),
        ('a `past_order` range from moment at limit', R(9, T + be(LSN_LIMIT, 8), be(21, 8))),
        ('a `past_order` range to moment past limit', R(9, T + be(1, 8), T + be(LSN_LIMIT + 1, 8))),
        ('a `past_order` range from moment above 63 bits', R(9, T + be(1 << 63, 8), be(21, 8))),
        ('a `past_order` range from inner tree 99', R(9, T + be(6, 8) + b'\x63', T + be(6, 8) + b'\x64')),
        ('a `past_order` range to limit moment with inner tree', R(9, T + be(1, 8), T + be(LSN_LIMIT, 8) + b'\2')),
        ('a `brought` range from LSN 0', R(11, T + be(0, 8), T + be(1, 8))),
        ('a `brought` range from LSN at limit', R(11, T + be(LSN_LIMIT, 8), be(21, 8))),
        ('a `brought` range from LSN above 63 bits', R(11, T + be(1 << 63, 8), be(21, 8))),
        ('a `brought` range to LSN past limit', R(11, T + be(1, 8), T + be(LSN_LIMIT + 1, 8))),
        ('a key where a tree has its point', L(4, POINT, now(), b'')), ('a key where a mark stands', L(4, POINT + T, now(), b'')), ('a change for the tenant whose number is all ones', record(2, origin() + uv(LAST) + uv(1024) + bb(rk) + b'\0' + now() + bb(a) + no)), ('a key that ends too early', L(4, T + be(5, 4), now(), b'')),
        ('a line for `row` whose contents are no row part', L(2, full, now(), b'\xff\xff\xff')), ('a line for `row` whose key ends in part 200', L(2, full[:-1] + b'\xc8', now(), a)), ('a line for `unique` without a row key', L(3, named('x'), now(), b'')), ('an old value of a row in `past` that is no row part', L(8, past_key('row', full, 5), now(1, 3), b'\xff')), ('kept contents for an index entry', L(4, named('x'), now(note=7), b'', kept((1, 5, None, b'junk', None)))),
        ('"inherited" in `past` that carries another LSN', L(8, past_key('row', full, 6), now(3, 4))), ('"inherited" in `past` for an index entry', L(8, past_key('index', named('x'), 7), now(3))), ('an old value filed before it was written', L(8, past_key('row', full, 4), now(1, 5), a)), ('a key of `past` that names no tree', L(8, T + b'\x63' + b'abc' + be(5, 8), now(1, 5), b'')), ('a moment after the change it is kept for', L(9, order_key(8, 'row', full, 7), now(), b'')),
        ('a record of kind 50', record(50, b'x')), ('a record of kind 0', record(0, b'')), ('a jump inside a transaction', record(27, uv(99))), ('a step of folding with 2 at its end', record(15, uv(23) + b'\2')), ('an unknown kind of layer', record(13, uv(23) + b'\5')), ('a branch without its start', record(10, uv(23) + uv(20))), ('a clock set in a third way', record(25, b'\3' + zz(5))), ('an erasure without a key', record(21, uv(0) + uv(0))), ('an answer that says neither applied nor refused', record(9, bb(b'\2' + bytes(18)) + bb(zz(9) + bytes(16) + b'\3\1'))),
        ('a column sealed today, with its old value in the open', record(3, P + now() + b'\0' + bb(uv(1) + row({1: (0, b'Ann')})) + bb(uv(2) + row({1: (2, bytes(44))})) + no)), ('the same in what is kept', record(3, P + now(note=7) + b'\0' + bb(uv(1) + row({1: (2, bytes(44))})) + bb(uv(2) + row({1: (2, bytes(44))})) + kept((1, 5, None, uv(1) + row({1: (0, b'Ann')}), None)))),
        ('a row of version 0', record(2, P + now() + bb(uv(0) + row({1: (0, b'c-9')})) + no)), ('a row version of 2 to the 64th', record(2, P + now() + bb(uv(1 << 64) + row({1: (0, b'c-9')})) + no)),
        ('a sealed column with 3 bytes in it', record(2, P + now() + bb(uv(1) + row({1: (2, b'abc')})) + no)), ('a sealed line of 27 bytes', S(b'\1\0', n=27)), ('a set without IDs', S(b'\1\0', sets=((),))), ('IDs in the wrong order', S(b'\1\0', sets=((b'\2' * 16, b'\1' * 16),))), ('the same set twice', S(b'\1\1', sets=((bytes(16),), (bytes(16),)))), ('a set that nobody uses', S(b'\1\0', sets=((bytes(16),), (b'\1' * 16,)))),
        ('a line that names its tenant though there is only one', S(b'\3\0' + uv(20))), ('a sealed line that does not say which of two tenants it belongs to', (two, [S(b'\1\0')])), ('a line of a tenant the commit does not name', (two, [S(b'\3\0' + uv(22))])), ('a mark taken away without its number', record(29, uv(20))), ('the mark of a tenant the commit does not name', record(29, uv(21) + bytes(8))), ('a mark taken away in a transaction of two tenants', (two, [record(29, uv(20) + bytes(8))])),
        ('an undo of LSN 0', record(24, bytes(8) + uv(0))), ('an undo of itself', record(24, bytes(8) + uv(7))), ('a branch that starts at LSN 0', record(10, uv(23) + uv(20) + uv(0) + bytes(8) + uv(1))), ('a branch that starts after its own record', record(10, uv(23) + uv(20) + uv(99) + bytes(8) + uv(1))),
        *((w, record(17, uv(20) + bytes(20) + many([bytes(8) + uv(x) + uv(y) + bytes(4) for x, y in l]) + uv(9))) for w, l in (('a tenant without a timeline', []), ('a last timeline that is closed', [(1, 5)]), ('two open timelines', [(1, 0), (6, 0)]), ('timelines that overlap', [(1, 4), (3, 0)]))),
        ('the same closed timeline in `meta`', L(1, T + b'\2', now(), many([bytes(8) + uv(1) + uv(5) + bytes(4)]))), ('a last LSN of a tenant that is still to come', L(1, T + b'\1', now(), uv(99))), ('a row key of 3,000 bytes in a line', L(2, T + be(1024, 4) + b'\1' + b'k' * 3000 + b'\0\0\0', now(), a)),
        ('a transaction in `brought` from the future', L(11, T + be(99, 8), now(), commit(1, [20], [b'\1'], (1, 1), 1, [record(2, P + now() + bb(a) + no)]))), ('a fingerprint of 20 bytes', record(9, bb(b'\1' + bytes(range(1, 21)) + be(len(rk), 2) + rk) + bb(zz(9) + bytes(16) + b'\1\1'))),
        ('a fingerprint of 15 bytes', record(9, bb(b'\1' + b'x' * 15 + be(len(key(('int',), 257)), 2) + key(('int',), 257)) + bb(zz(9) + bytes(16) + b'\1\1'))),
        ('a row key of 3,000 bytes in `once`', record(9, bb(b'\1' + bytes(16) + be(3003, 2) + b'\1' + b'k' * 3000 + b'\0\0') + bb(zz(9) + bytes(16) + b'\1\1'))),
        ('an empty actor key in `once`', record(9, bb(b'\1' + bytes(16) + be(0, 2)) + bb(zz(9) + bytes(16) + b'\1\1'))),
        ('`meta` 3 with a key ID of 15 bytes', L(1, T + b'\3', now(), bytes(48) + uv(1) + uv(0) + bytes(15))),
        ('`meta` 4 with phase 0', L(1, T + b'\4', now(), uv(1) + bytes(16) + b'\0')),
        ('`meta` 4 with a key ID of 15 bytes', L(1, T + b'\4', now(), uv(1) + bytes(15))),
        ('`meta` 4 with keys out of order', L(1, T + b'\4', now(), uv(2) + b'\2' * 16 + b'\1' + b'\1' * 16 + b'\2')),
        ('a line that names tenant 20 and has a key of tenant 21', (two, [record(26, many([]) + uv(1) + b'\2' + uv(20) + b'\4' + bb(index_key(21, 5, [(('text',), 'x', False)], rk)) + now() + bb(b'') + no)])),
        ('a branch of itself', record(10, uv(20) + uv(20) + uv(5) + bytes(8) + uv(1))), ('a lane that opens below its last LSN', record(28, bytes(16) + uv(99))),
        ('a transaction in `brought` that is somebody else\'s', L(11, T + be(4, 8), now(), commit(1, [21], [b'\1'], (1, 1), 1, [record(2, place(21, 1024, rk, 0) + now() + bb(a) + no)]))),
        ('an empty value in a unique rule', L(3, T + be(5, 4) + b'\0', now(), bb(rk))), ('an index entry without a row key', L(4, T + be(5, 4) + b'\0', now(), b'')),
        ('a plugin entry that is no value of type bytes', L(6, T + be(5, 4) + b'\2\0\0', now(), b'')), ('a plugin entry of 3,000 bytes', L(6, T + be(5, 4) + b'\1' + b'p' * 3000 + b'\0\0', now(), b'')),
        ('an entry of a row whose key has 1,025 bytes', L(2, T + be(1024, 4) + b'\1' + b'k' * 1022 + b'\0\0' + b'\x80' + be(3, 2) + b'\3' + bytes(18), now(), b'')),
        ('kept twice for one key', [add(now(note=7), kept((1, 5, None, a, None))) for _ in range(2)]))]
def allowed(rk):
    """transactions with LSN 7 that look odd and are right"""
    P = lambda part=0: origin() + place(20, 1024, rk, part); a = uv(1) + row({1: (0, b'c-9')}); inner = uv(1) + row({2: (0, b'x')}); no = kept(); full = row_key(20, 1024, [(('text',), 'c-9', False)], 0); entry = row_key(20, 1024, [(('text',), 'c-9', False)], 128, 3, (1, be(9, 8))); ix = index_key(20, 5, [(('text',), 'x', False)], rk); T = be(20, 8); one = lambda x, f=0: bb(row({3: (f, x)})); A, B = b'\1' * 16, b'\2' * 16
    line = lambda tree, k, n, body=None, keep=no, f=0, owner=b'': bytes([f]) + owner + bytes([tree]) + bb(k) + n + (bb(body) if body is not None else b'') + keep; lines = lambda *ls, sets=(): record(26, many([many(s) for s in sets]) + many(list(ls))); seal = lambda s, tree, f=1, owner=b'': bytes([f]) + uv(s) + owner + bytes([tree]) + bb(bytes(60)); R = lambda tree, x, y: record(22, uv(20) + bytes([tree]) + bb(x) + bb(y)); ts = uv(1) + bytes(8) + uv(1) + uv(0) + bytes(4)
    answer = lambda k, rest: record(9, bb(k) + bb(zz(9) + bytes(16) + b'\1' + rest)); old = commit(1, [20], [b'\1'], (1, 1), 1, [record(2, P() + now() + bb(a) + no)])
    return [(w, ts2, r) for w, ts2, r in ((x[0], x[2] if len(x) > 2 else [20], x[1]) for x in (
        ('two adds, the first keeps and the second has its note', [record(5, P() + now(note=7) + b'\1' + one(zz(1)) + one(zz(4)) + b'\0' + kept((1, 5, None, a, None))), record(5, P() + now(note=7) + b'\1' + one(zz(1)) + one(zz(5)) + b'\0' + no)]),
        ('only the changed columns, with two old values', [record(3, P() + now(note=7) + b'\1' + bb(inner) + bb(inner) + kept((1, 3, None, a, 5), (1, 5, 5, a, None)))]), ('a delete that hides, then an insert', [record(4, P() + now(2, note=7) + kept((1, 5, None, a, None)) + bb(b'')), record(2, P() + now(note=7) + bb(a) + no)]),
        ('a delete that leaves nothing, then an insert with a note to it', [record(4, P() + now(0) + kept((1, 5, None, a, None)) + bb(b'')), record(2, P() + now(note=7) + bb(a) + no)]), ('"absent" kept, then an insert', [record(2, P() + now(note=7) + bb(a) + kept((2, 5, None, b'', None)))]),
        ('part 1, sealed, only the changed columns', [record(3, P(1) + now() + b'\1' + bb(row({2: (2, bytes(44))})) * 2 + no)]), ('a new column is empty in the old ones', [record(3, P() + now() + b'\1' + bb(uv(1) + row({2: (1, b'')})) + bb(uv(2) + row({2: (0, b'x')})) + no)]), ('an append to a text with a key list', [record(5, P() + now() + b'\4' + one(bytes(40), 3) * 2 + b'\0' + no)]),
        ('worked out by Lotaki', [record(23, P(1) + now() + b'\0' + bb(row({})) + bb(row({9: (0, b'v')})) + no)]), ('a folded value, and the line that takes it out of the layer', [lines(line(2, full, now(1, 5, 5), a, kept((1, 3, None, a, 5))), line(2, be(23, 8) + full[8:], now(0)))]), ('"inherited" filed under the reveal', [lines(line(2, full, now(1, 5, 5), a, kept((3, 5, None, b'', 5))))]), ('"inherited" as a line for `past`', [lines(line(8, past_key('row', full, 6), now(3, 6)))]),
        ('an entry of a row', [lines(line(2, entry, now(), b'anything', f=4)), record(2, P(128) + now() + bb(b'anything') + no)]), ('an old entry of a row', [lines(line(8, past_key('row', entry, 6), now(1, 6), b'anything', f=4))]), ('two sealed lines of two sets', [lines(seal(1, 4), seal(0, 9), sets=[[A], [A, B]])]), ('two tenants, and each line says whose it is', [lines(seal(0, 4, 3, uv(21)), line(4, ix, now(), b'', f=2, owner=uv(20)), sets=[[A]])], [20, 21]),
        ('a unique value', [lines(line(3, ix, now(), bb(rk)))]), ('a mark on a unique value, and one that was kept', [lines(line(3, ix, now(2, note=7), bb(rk), kept((2, 5, None, bb(rk), None))), line(8, past_key('unique', ix, 6), now(2, 4), bb(rk)))]), ('`meta`', [lines(line(1, T + b'\1', now(), uv(7)), line(1, T + b'\2', now(), ts), line(1, T + b'\3', now(), bytes(48) + uv(1) + uv(684) + A), line(1, T + b'\4', now(), uv(2) + A + b'\1' + B + b'\2'))]), ('a transaction that came along', [lines(line(11, T + be(4, 8), now(), old))]), ('ranges: a tenant, an index, one tree in `past`, one moment', [R(2, T, be(21, 8)), R(4, T + be(5, 4), T + be(6, 4)), R(8, T + b'\4', T + b'\5'), R(9, T + be(6, 8) + b'\4', T + be(6, 8) + b'\5'), R(7, T + be(5, 4) + be(1, 8), T + be(5, 4) + be(9, 8))]),
        ('exclusive upper bounds in `past`, `past_order` and `brought`', [R(8, T + b'\7', T + b'\x08'), R(9, T + be(6, 8) + b'\7', T + be(6, 8) + b'\x08'), R(9, T + be(LSN_LIMIT - 1, 8), T + be(LSN_LIMIT, 8)), R(11, T + be(1, 8), T + be(LSN_LIMIT, 8))]),
        ('a range for the highest tenant ending at eight FF', [record(22, uv(LAST - 1) + b'\2' + bb(be(LAST - 1, 8)) + bb(be(LAST, 8)))], [LAST - 1]), ('a range and then a line in it', [R(4, T, be(21, 8)), lines(line(4, ix, now(), b''))]),
        ('answers', [answer(b'\2' + bytes(18), b'\1'), answer(once_key(bytes(16), rk), b'\2' + bb(bytes(44)))]), ('branches and layers', [record(10, uv(23) + uv(20) + uv(6) + bytes(8) + uv(1)), record(11, uv(23)), record(12, uv(23)), *(record(13, uv(24) + bytes([k])) for k in (1, 2, 3, 4)), record(14, uv(24)), record(15, uv(24) + b'\0'), record(16, uv(25))]),
        ('a tenant arrives and leaves', [record(17, uv(20) + bytes(16) + lb(3, 4) + ts + uv(9)), record(18, uv(20) + lb(4, 4))]), ('the rest', [record(19, uv(2)), record(20, uv(2) + uv(1) + lb(3, 4)), record(21, many([A, B]) + many([place(20, 1024, rk, 0)])), record(24, bytes(8) + uv(5)), record(25, b'\1' + zz(9)), record(28, bytes(16) + uv(6)), record(29, uv(20) + bytes(8)), record(200, b'anything')])))]
def file_cases(folder):
    r = random.Random(5); db = bytes(range(16)); seed = 0x0123456789abcdef; g, c, rk = sample(r, seed); full = row_key(20, 1024, [(('text',), 'c-9', False)], 0); part = uv(1) + row({1: (0, b'c-9')}); uk = be(20, 8) + be(7, 4) + key(('text',), 'Ann', False)
    KINDS2 = lambda t: jenc(parse_json(t)).hex()
    J = [dict(json=t, bytes=KINDS2(t)) for t in ('null', 'true', '0', '-1', '9223372036854775807', '9223372036854775808', '9007199254740993.0', '1.0', '0.1', '-0', '1e3', '0.10000000000000000001', '""', '"e\\u0301"', '[]', '[1, [null]]', '{}', '{"b": 1, "a": {"z": false}}', '2.9802322387695312e-8', '2.9802322387695313e-8', '1125899906842624.2', '1125899906842624.3', '1125899906842624.25', '5e-324', '1.7976931348623157e308', '1e22', '1e23', '0.30', '18446744073709551616.0', '1.5e-7', '-0.0', '-0e5', '-0e999999999', '0e999999999', '1' + '0' * 500 + 'e-500', '0.0', '123456789012345678900')]
    JB = [dict(json=t, why=w) for t, w in (('{"a": 1, "a": 2}', 'a name twice'), ('[' * 101 + ']' * 101, 'too deep'), ('12345678901234567891e-45', 'too many places'), ('0.' + '1' * 60, 'too many digits'), ('1e400', 'too large'), ('1e999999999', 'too large'), ('1e-999999999', 'too many places'))]
    for x in JB: assert refused(lambda t: jenc(parse_json(t)), x['json']), x
    for x in J: assert jenc(unjson(bytes.fromhex(x['bytes']))).hex() == x['bytes'], x
    JC = [dict(bytes=x, why=w) for x, w in (('05010101', 'a decimal that would be a float'), ('0500010a', 'a decimal that would be a float'), ('0501020064', 'zeros at the end'), ('047ff0000000000000', 'infinite'), ('04fff0000000000000', 'infinite'), ('047ff8000000000000', 'NaN'), ('038000', 'not the shortest form'), ('0380808080808080808002', 'more than 64 bits'),
        ('0500030000ff', 'a byte too many'), ('05271005180769e10de76676d1000000000000', 'more than 38 places'), ('0502', 'cut off'), ('043ff00000', 'cut off'), ('0602ff', 'cut off'), ('0601ff', 'not UTF-8'), ('0603eda080', 'half a pair'), ('070100ff', 'something after the end'), ('0702' + '00', 'an item is missing'), ('0802016200016100', 'names out of order'), ('0802016100016100', 'a name twice'), ('09', 'no such kind'), ('', 'no bytes'), ('0701' * 100 + '0700', 'too deep'))]
    for x in JC: assert refused(unjson, bytes.fromhex(x['bytes'])), x
    A = [dict(kind=k, items=[show(k, v) for v in i], bytes=array(k, i).hex()) for k, i in ((('int',), []), (('int',), [1, None, -300]), (('text',), ['a', '', None]), (('decimal', 38, 2), ['2', '-0.56'])) ]
    T = [dict(tree='row', what=w, key=k.hex()) for w, k in (('tenant 20, table 1024, "c-9", part 0', full), ('the same, part 128, column 3, entry 1 with number 9', row_key(20, 1024, [(('text',), 'c-9', False)], 128, 3, (1, be(9, 8)))))] + [
        dict(tree='index', what='tenant 20, index 5, "todo", row "c-9"', key=index_key(20, 5, [(('text',), 'todo', False)], rk).hex()), dict(tree='past', what='the first row, replaced at 300', key=past_key('row', full, 300).hex()),
        dict(tree='past_order', what='the same, needed by moment 250', key=order_key(250, 'row', full, 300).hex()), dict(tree='once', what='tenant 20, caller 1, a write key with the fingerprint 00 to 0f', key=(be(20, 8) + once_key(bytes(range(16)), values([(('int',), 1, False)]))).hex())]
    V = [dict(tree=t, key=k.hex(), lsn=l, kind=kd, older=o, contents=ct.hex(), value=stored(t, k, l, ct, kd, o).hex()) for t, k, l, ct, kd, o in (('row', full, 6, part, 1, None), ('row', full, 9, part, 1, 9), ('row', full, 9, b'', 2, None), ('unique', uk, 9, bb(rk), 2, None), ('past', past_key('unique', uk, 12), 9, bb(rk), 2, None), ('past', past_key('row', full, 9), 6, part, 1, None),
        ('past', past_key('row', full, 9), 9, b'', 3, None), ('past_order', order_key(7, 'row', full, 9), 9, b'', 4, None), ('row', POINT, 0, db + lb(3, 4) + uv(7) + lb(le(g, 48), 8), 1, None), ('index', POINT + be(20, 8), 0, bytes(range(8)), 1, None))]
    VB = [dict(tree='row', key=full.hex(), value=x.hex(), why=w) for x, w in ((stored('row', full, 6, part)[:-1], 'cut off'), (stored('index', full, 6, part), 'of another tree'), (stored('row', rk, 6, part), 'of another key'), (b'\x05' + stored('row', full, 6, part)[1:], 'an unknown kind'), (b'', 'nothing'))]
    for x in VB: assert refused(unstored, 'row', full, bytes.fromhex(x['value'])), x
    assert refused(stored, 'unique', uk, 9, b'', 2) and refused(stored, 'row', full, 9, bb(rk), 2)
    G = dict(seed=str(seed), lane=3, group=g.hex(), contents=c.hex(), filling=filling(4096 + len(g), 7, 5, le(g, 48), 3, seed).hex(), jump=group(record(27, uv(5000)), 8, 8, 7, le(g, 48), 3, seed).hex())
    ungroup(bytes.fromhex(G['jump']), seed, 3)
    def forged(first, last, flushed, contents):
        h = GROUP + lb(len(contents), 4) + lb(first, 8) + lb(last, 8) + lb(flushed, 8) + lb(99, 8) + lb(3, 4) + lb(1, 4); return h + lb(xxh3(h, xxh3(contents, seed)), 8) + contents
    G['damaged'] = [dict(group=x.hex(), why=w) for x, w in ((g[:-1], 'cut off'), (group(c, 6, 7, 5, 99, 3, seed ^ 1), 'with the random number of another file'), (forged(6, 7, 2 ** 64 - 1, c), 'it says that more was flushed than there was'), (forged(6, 9, 5, c), 'more LSNs than commits'), (forged(6, 6, 5, c[:-3]), 'a record that stops'), (forged(8, 8, 7, record(27, uv(3))), 'a jump that goes back'), (forged(8, 8, 7, record(27, uv(1 << 48))), 'a jump past the limit'),
        (forged(6, 6, 5, commit(1, [20], [b'\1'], (77, 4), 1, [record(2, origin() + place(20, 1024, rk, 0) + now(0) + bb(b'') + kept())])), 'an insert that leaves nothing'),
        *((forged(7, 7, 5, commit(1, ts, [b'\1'], (77, 4), 1, rs)), w) for w, ts, rs in forbidden(rk)), (forged(6, 6, 5, commit(1, [21, 20], [b'\1'], (77, 4), 1, [])), 'tenants out of order'), (forged(6, 6, 5, commit(1, [], [b'\1'], (77, 4), 1, [])), 'no tenant'), (forged(6, 6, 5, commit(1, [20], [], (77, 4), 1, [])), 'nobody did it'))]
    for x in G['damaged']: assert refused(ungroup, bytes.fromhex(x['group']), seed, 3), x
    G['right'] = [dict(group=forged(7, 7, 5, commit(1, ts, [b'\1'], (77, 4), 1, rs)).hex(), what=w) for w, ts, rs in allowed(rk)]
    for x in G['right']: assert ungroup(bytes.fromhex(x['group']), seed, 3)[0] == 1, x
    F = dict(log=log_head(3, 7, db, seed).rstrip(b'\0').hex(), lane=lane_file(3, db, 77, 9, [(6, 1, 0, 0), (7, 5000, 8, 99)]).hex(), reached=reached(3, db, 12, 7, le(g, 48)).rstrip(b'\0').hex(), note='log and reached are filled with zeros up to 4,096 bytes')
    for n, v in (('json', J), ('damaged_json', JB), ('damaged_json_bytes', JC), ('arrays', A), ('tree_keys', T), ('values', V), ('damaged_values', VB), ('groups', G), ('files', F)): json.dump(v, open(f'{folder}/{n}.json', 'w'), indent=0, ensure_ascii=True)
    print({n: len(v) for n, v in (('json', J), ('damaged_json', JB), ('arrays', A), ('tree_keys', T), ('values', V), ('damaged_values', VB), ('damaged_groups', G['damaged']), ('right_groups', G['right']))})
def show(k, v): return v.hex() if isinstance(v, bytes) else repr(v) if k[0] == 'float' and v is not None else v
def cases(folder):
    r = random.Random(11); K = []; W = []
    for k in KINDS:
        seen = set()
        for _ in range(60):
            v = value(r, k); s = json.dumps(show(k, v))
            if s in seen: continue
            seen.add(s); d = r.random() < .25; K.append(dict(kind=k, value=show(k, v), descending=d, key=key(k, v, d).hex()))
            if v is not None: W.append(dict(kind=k, value=show(k, v), cell=cell(k, v).hex()))
    R = [dict(columns={str(c): [f, b.hex()] for c, (f, b) in cols.items()}, row=row(cols).hex()) for cols in ({}, {1: (0, b'a')}, {1: (1, b''), 2: (4, b'')}, {3: (2, bytes(44)), 300: (0, zz(-5)), 65535: (5, b'')})]
    B = [dict(row=x, why=w) for x, w in (('01', 'cut off'), ('011002', 'length past the end'), ('010000', 'column number 0'), ('0210000000', 'the same column twice'), ('0000', 'something after the end'), ('8000', 'a number not in its shortest form'), ('0180804000', 'a column number over 65535'), ('0110ffffffff0f', 'a huge length'))]
    for x in B:
        try: unrow(bytes.fromhex(x['row'])); raise SystemExit('accepted ' + x['why'])
        except ValueError: pass
    C = [dict(kind=k, cell=x, why=w) for k, x, w in ((('bool',), '02', 'neither 0 nor 1'), (('bool',), '', 'no bytes'), (('bool',), '0100', 'too long'), (('int',), '8000', 'not the shortest form'), (('int',), '0000', 'something after the end'),
        (('int',), '80808080808080808002', 'more than 64 bits'), (('date',), '8080808020', 'a day outside 32 bits'), (('float',), '3ff00000000000', 'seven bytes'), (('float',), '7ff8000000000000', 'NaN'), (('float',), 'fff8000000000001', 'NaN'), (('decimal', 38, 2), '0001', 'a byte too many'),
        (('decimal', 38, 2), 'ffff', 'a byte too many'), (('decimal', 38, 2), '', 'no bytes'), (('decimal', 38, 0), '01' + '00' * 16, 'more than 128 bits'), (('text',), '6cff', 'not UTF-8'), (('text',), '65cc81', 'not NFC'), (('uuid',), '00' * 15, 'fifteen bytes'))]
    for x in C:
        try: uncell(x['kind'], bytes.fromhex(x['cell'])); raise SystemExit('accepted ' + str(x))
        except ValueError: pass
    for n, v in (('keys', K), ('cells', W), ('rows', R), ('damaged_rows', B), ('damaged_cells', C)): json.dump(v, open(f'{folder}/{n}.json', 'w'), indent=0, ensure_ascii=True)
    print({n: len(v) for n, v in (('keys', K), ('cells', W), ('rows', R), ('damaged_rows', B), ('damaged_cells', C))})
def tables(folder):
    """what a table of characters and a hash written by hand are compared with"""
    N = lambda s: unicodedata.normalize('NFC', s); every = [chr(c) for c in range(0x110000) if not 0xD800 <= c < 0xE000]; h = lambda s: ' '.join(f'{ord(c):x}' for c in s)
    hangul = lambda c: 0xAC00 <= ord(c) < 0xD7A4; classes = {}
    for c in every:
        if unicodedata.combining(c): classes.setdefault(str(unicodedata.combining(c)), []).append(h(c))
    split = [(c, [chr(int(x, 16)) for x in unicodedata.decomposition(c).split()]) for c in every if unicodedata.decomposition(c) and '<' not in unicodedata.decomposition(c) and not hangul(c)]
    r = random.Random(17); pool = [c for c, _ in split] + [x for _, d in split for x in d] + [chr(int(x, 16)) for v in classes.values() for x in v] + list('ae\u1100\u1161\u11a8\uac00\uac01\U000e0fff')
    mixed = [''.join(r.choice(pool) for _ in range(r.randint(2, 7))) for _ in range(2000)]
    U = dict(unicode=unicodedata.unidata_version, changes=[[h(c), h(N(c))] for c in every if N(c) != c], pairs=[[h(d), h(N(''.join(d)))] for _, d in split if len(d) == 2], classes=classes, mixed=[[h(s), h(N(s))] for s in mixed])
    data = bytes(i * 167 + (i >> 8) + 13 & 255 for i in range(5000)); lengths = [*range(0, 260), *range(500, 530), *range(1000, 1100), 2047, 2048, 2049, 4095, 4096, 4097, 5000]
    X = dict(note='the input is the first `length` bytes, where byte i is (i * 167 + (i >> 8) + 13) mod 256', seeds=[str(s) for s in (0, 1, 0x9E3779B97F4A7C15, 2 ** 64 - 1)])
    X['hashes'] = [[n] + [f'{xxh3(data[:n], int(s)):016x}' for s in X['seeds']] for n in lengths]
    for n, v in (('nfc', U), ('xxh3', X)): json.dump(v, open(f'{folder}/{n}.json', 'w'), indent=0, ensure_ascii=True)
    print({k: len(v) for k, v in U.items() if k != 'unicode'}, len(X['hashes']))
if __name__ == '__main__':
    if unicodedata.unidata_version != '17.0.0': sys.exit(f'this Python has Unicode {unicodedata.unidata_version}, and the format needs 17.0.0')
    if sys.argv[1] == 'check': check(200_000); check_files(20_000)
    else: cases(sys.argv[2]); file_cases(sys.argv[2]); tables(sys.argv[2])
