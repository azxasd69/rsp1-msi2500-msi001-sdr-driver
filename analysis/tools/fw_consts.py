import re
import argparse
parser = argparse.ArgumentParser(description='Find firmware descriptor signatures')
parser.add_argument('files', nargs='+')
args = parser.parse_args()
for name in args.files:
    d = open(name,'rb').read()
    print('==', name, len(d))
    # device descriptor signature: 12 01 00 02 FF FF FF 40 F7 1D 00 25
    sig = bytes.fromhex('12010002ffffff40f71d0025')
    i = d.find(sig); print(' device desc @', hex(i) if i>=0 else 'not found')
    # serial string "0000000001" utf-16le
    s = '0000000001'.encode('utf-16le')
    i = d.find(s); print(' serial str @', hex(i) if i>=0 else 'not found')
    # config desc HS 09 02 42 00
    i = d.find(bytes.fromhex('0902420001010080c8')); print(' cfg hs @', hex(i) if i>=0 else 'not found')
    i = d.find(bytes.fromhex('090412000000ffffff00')); print(' iface alt0 @', hex(i) if i>=0 else 'not found')
    i = d.find(bytes.fromhex('07058101001401')); print(' ep alt1 @', hex(i) if i>=0 else 'not found')
    # test packet AA AA
    i = d.find(bytes.fromhex('00aaaaaaaaaaaaaa'.replace(' ',''))); print(' test packet-ish @', hex(i) if i>=0 else 'not found')
