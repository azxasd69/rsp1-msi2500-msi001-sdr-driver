import re
import sys

path = sys.argv[1]
mode = sys.argv[2] if len(sys.argv) > 2 else 'both'
pat = sys.argv[3] if len(sys.argv) > 3 else None
minlen = int(sys.argv[4]) if len(sys.argv) > 4 else 5

data = open(path, 'rb').read()
res = []
if mode in ('a', 'both'):
    for m in re.finditer(rb'[\x20-\x7e]{%d,}' % minlen, data):
        res.append(('A', m.start(), m.group().decode('ascii', 'replace')))
if mode in ('u', 'both'):
    for m in re.finditer(rb'(?:[\x20-\x7e]\x00){%d,}' % minlen, data):
        res.append(('U', m.start(), m.group().decode('utf-16le', 'replace')))

rx = re.compile(pat, re.I) if pat else None
for t, off, s in res:
    if rx and not rx.search(s):
        continue
    print(f'{t} {off:08x} {s[:400]}')
