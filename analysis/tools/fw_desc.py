import argparse
from pathlib import Path

parser = argparse.ArgumentParser(description='Inspect the historical descriptor offsets in two original firmware revisions')
parser.add_argument('reference', type=Path)
parser.add_argument('candidate', type=Path)
args = parser.parse_args()
d = args.reference.read_bytes()
b = args.candidate.read_bytes()
print('installed device desc @0xD0B:', d[0xD0B:0xD0B+18].hex(' '))
print('built46   device desc @0xD05:', b[0xD05:0xD05+18].hex(' '))
print('installed const/XINIT boundary guess: const start 0xCCA? bytes @0xCCA:', d[0xCCA:0xCCE].hex(' '))
print('built46 const start 0xCC4:', b[0xCC4:0xCC8].hex(' '))
print('installed str desc "0000000001" @0xD81:', d[0xD81:0xD81+22].decode('utf-16le',errors='replace'))
print('tail installed:', d[-24:].hex(' '))
print('tail built46  :', b[-24:].hex(' '))
