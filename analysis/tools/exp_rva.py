import pefile
import argparse
parser = argparse.ArgumentParser(description='Inspect exported API addresses')
parser.add_argument('files', nargs='+')
args = parser.parse_args()
for p in args.files:
    pe = pefile.PE(p)
    ex = {s.name.decode(): s.address for s in pe.DIRECTORY_ENTRY_EXPORT.symbols}
    print('==', p)
    for k in ['sdrplay_api_Open','sdrplay_api_GetDevices','sdrplay_api_Init','sdrplay_api_Update','sdrplay_api_Close','sdrplay_api_ApiVersion']:
        print('  %-28s %08x' % (k, ex.get(k,0)))
