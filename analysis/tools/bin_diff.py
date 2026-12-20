import argparse
from pathlib import Path

parser = argparse.ArgumentParser(description='Compare two firmware binaries')
parser.add_argument('reference', type=Path)
parser.add_argument('candidate', type=Path)
args = parser.parse_args()
a = args.reference.read_bytes()
b = args.candidate.read_bytes()
print('installed', len(a), 'built46', len(b))
n = min(len(a), len(b))
diffs = [i for i in range(n) if a[i] != b[i]]
print('diff bytes in common prefix:', len(diffs))
# group diff ranges
ranges=[]
for i in diffs:
    if ranges and i <= ranges[-1][1]+1: ranges[-1][1]=i
    else: ranges.append([i,i])
print('diff ranges:', [(hex(s),hex(e),e-s+1) for s,e in ranges][:40])
for s,e in ranges[:20]:
    print(hex(s), 'inst:', a[s:e+1].hex(), 'built:', b[s:e+1].hex())
print('tail installed after common:', a[n:].hex()[:120])
print('tail built after common:', b[n:].hex()[:120])
