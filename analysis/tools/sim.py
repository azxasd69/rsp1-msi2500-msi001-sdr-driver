import difflib
import argparse
from pathlib import Path

parser = argparse.ArgumentParser(description='Compute similarity between two binaries')
parser.add_argument('reference', type=Path)
parser.add_argument('candidate', type=Path)
args = parser.parse_args()
a = args.reference.read_bytes()
b = args.candidate.read_bytes()
sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
print('binary similarity ratio: %.3f' % sm.ratio())
blocks = [bl for bl in sm.get_matching_blocks() if bl.size >= 16]
print('matching blocks >=16 bytes:', len(blocks), 'total matched:', sum(bl.size for bl in blocks))
for bl in blocks[:25]:
    print('  a %04x b %04x len %d' % (bl.a, bl.b, bl.size))
