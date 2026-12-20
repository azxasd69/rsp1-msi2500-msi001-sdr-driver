import argparse
import ctypes
import os
from pathlib import Path

parser = argparse.ArgumentParser(description='Enumerate devices via the SDRplay-compatible API')
parser.add_argument('--dll', default=os.environ.get('SDRPLAY_API_DLL', r'C:\Program Files\SDRplay\API\x64\sdrplay_api.dll'))
args = parser.parse_args()
dll = ctypes.WinDLL(str(Path(args.dll).resolve()))


class DeviceT(ctypes.Structure):
    _fields_ = [
        ('SerNo', ctypes.c_char * 64),
        ('hwVer', ctypes.c_ubyte),
        ('tuner', ctypes.c_int),
        ('rspDuoMode', ctypes.c_int),
        ('valid', ctypes.c_ubyte),
        ('rspDuoSampleFreq', ctypes.c_double),
        ('dev', ctypes.c_void_p),
    ]


dll.sdrplay_api_ApiVersion.argtypes = [ctypes.POINTER(ctypes.c_float)]
dll.sdrplay_api_GetDevices.argtypes = [ctypes.POINTER(DeviceT), ctypes.POINTER(ctypes.c_uint), ctypes.c_uint]
dll.sdrplay_api_GetErrorString.restype = ctypes.c_char_p
dll.sdrplay_api_GetErrorString.argtypes = [ctypes.c_int]

err = dll.sdrplay_api_Open()
print('Open ->', err, dll.sdrplay_api_GetErrorString(err))
if err:
    raise SystemExit(1)

try:
    ver = ctypes.c_float()
    err = dll.sdrplay_api_ApiVersion(ctypes.byref(ver))
    print('ApiVersion ->', err, round(ver.value, 3))
    if err:
        raise SystemExit(1)

    n = ctypes.c_uint(0)
    devs = (DeviceT * 4)()
    err = dll.sdrplay_api_GetDevices(devs, ctypes.byref(n), len(devs))
    print('GetDevices ->', err, dll.sdrplay_api_GetErrorString(err), 'count =', n.value)
    if err or not n.value or n.value > len(devs):
        raise SystemExit(1)
    for i in range(n.value):
        d = devs[i]
        print('  dev', i, 'serial =', d.SerNo.decode(errors='replace'), 'hwVer =', d.hwVer,
              'tuner =', d.tuner, 'valid =', d.valid)
finally:
    err = dll.sdrplay_api_Close()
    print('Close ->', err, dll.sdrplay_api_GetErrorString(err))
