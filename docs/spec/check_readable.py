"""Does everything that holds data have a line under "What may be readable" in storage-pages.md? Run from the docs folder: python3 -I spec/check_readable.py

Collects the trees from format.md, the tables of the core's own from the pages in storage-pages.md, and the kinds of records from format.md. One without a line is an
error, and so is a line for something that doesn't exist or two lines for one thing. The files of a lane come from format.md too. COPIES below names the other files
and copies, and it's kept by hand. What this can't see: whether a line is right, and a new column in a table that has its line. Piece 7.8 tests that with a marked word. Then it takes out one line after the other and shows that this is noticed."""
import re, sys
COPIES = ['Key files and their backup', 'Files a plugin keeps for its index', 'Content of stored files, on the disk, in object storage and in backups', 'The numbers and the list of erased keys next to the backups', 'The offline copy on a device',
          'Files of the access log', 'Temporary files of a sort or a large result', 'Backup', 'The copy of roles next to the backups', 'A tenant on its way to another lane', 'A second store', 'Errors, `status`, metrics, crash reports', 'An export you asked for']
def lane_files(cell):
    """what a file in the lane's folder is called in the list"""
    return ['Log files' if n.endswith('.log') else 'Table files' if n.startswith('tables/') else n for n in re.findall(r'`([^`]+)`', cell)]
def cells(line): return [c.strip() for c in line.strip().strip('|').split('|')]
def tables(text):
    """every table on a page as (head, lines)"""
    out = []
    for block in re.findall(r'(?:^\|.*\n)+', text, re.M):
        rows = [cells(l) for l in block.splitlines()]; out.append((rows[0], rows[2:]))
    return out
def kinds(cell):
    """'10 to 14, 16' as numbers"""
    out = []
    for part in cell.split(','):
        a, _, b = part.partition(' to '); out += range(int(a), int(b or a) + 1)
    return out
def names(cell): return re.findall(r'`([a-z_]+)`', cell)
def wanted(pages, form):
    trees = {n for head, rows in tables(form) if head[:2] == ['Number', 'Tree'] for r in rows for n in names(r[1])}
    records = {k for head, rows in tables(form) if head[:2] == ['Kind', 'What it is'] for r in rows for k in kinds(r[0])}
    own = set(re.findall(r'`([a-z_]+): ', pages)) - trees                       # `clash: tenant, layer, …`
    for head, rows in tables(pages):
        if head[0] in ('Table', '') and head[1:2] == ['Key']: own |= {n for r in rows for n in names(r[0])}
    files = {n for head, rows in tables(form) if head[:2] == ['Name', 'What it is'] for r in rows for n in lane_files(r[0])} | set(COPIES)
    return trees, own, records, files
def missing(pages, form):
    a = pages.index('## What may be readable'); b = pages.index('\n## ', a); rest = pages[:a] + pages[b:]
    trees, own, records, files = wanted(rest, form); have = {'Tree': [], 'Table': [], 'Record in the log': [], 'File or copy': []}
    for head, rows in tables(pages[a:b]):
        for r in rows:
            if len(r) != 3 or not (r[1] or r[2]): return [f'a line that says nothing: {r[0]}']
            have[head[0]] += kinds(r[0]) if head[0].startswith('Record') else [r[0]] if head[0] == 'File or copy' and not r[0].startswith('`') else re.findall(r'`([^`]+)`', r[0]) or [r[0]]
    out = []
    for what, need in (('Tree', trees), ('Table', own), ('Record in the log', records), ('File or copy', files)):
        got = have[what]; out += [f'{what} {n}: no line' for n in sorted(need - set(got), key=str)] + [f'{what} {n}: two lines' for n in sorted({x for x in got if got.count(x) > 1}, key=str)]
        out += [f'{what} {n}: a line for something that is not there' for n in sorted(set(got) - need, key=str) if n not in ('shared tables', 'the actor record')]
    return out
def uncleaned(pages, form):
    """trees and tables that have no line under "What cleans what", or two"""
    a = pages.index('**What cleans what:**'); said = re.findall(r'`([a-z_]+)`', ' '.join(r[0] for _, rows in tables(pages[a:pages.index('\n## ', a)]) for r in rows)); trees, own, *_ = wanted(pages, form)
    return sorted((trees | own) - set(said)) + sorted({x for x in said if said.count(x) > 1} - {'block'})      # `block` has one for rows and one for totals
if __name__ == '__main__':
    pages, form = open('storage-pages.md').read(), open('format.md').read(); bad = missing(pages, form)
    if bad: raise SystemExit('\n'.join(bad))
    if uncleaned(pages, form): raise SystemExit(f'nothing says how these are cleaned: {uncleaned(pages, form)}')
    a = pages.index('**What cleans what:**'); lines = [l for l in pages[a:pages.index('\n## ', a)].splitlines() if l.startswith('| ') and '`' in l.split('|')[1] and '`block`' not in l.split('|')[1]]
    for line in lines:
        if not uncleaned(pages.replace(line + '\n', '', 1), form): raise SystemExit(f'nobody noticed that this line is gone: {line[:80]}')
    a = pages.index('## What may be readable'); b = pages.index('\n## ', a); n = 0
    for head, rows in tables(pages[a:b]):
        for r in rows:
            if r[0] in ('shared tables', 'the actor record'): continue
            line = next(l for l in pages[a:b].splitlines() if l.startswith(f'| {r[0]} |') and cells(l) == r); n += 1
            if not missing(pages[:a] + pages[a:b].replace(line + '\n', '', 1) + pages[b:], form): raise SystemExit(f'nobody noticed that the line for {r[0]} is gone')
    t, o, k, f = wanted(pages[:a] + pages[b:], form); print(f'{len(t)} trees, {len(o)} tables and {len(k)} kinds of records and {len(f)} files and copies have their line, and each of the {n} lines is missed when it is gone')
