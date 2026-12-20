import sys, pefile

for p in sys.argv[1:]:
    pe = pefile.PE(p, fast_load=False)
    oh = pe.OPTIONAL_HEADER
    print('==', p)
    print(' machine %s time %d linker %d.%d char %s' % (hex(pe.FILE_HEADER.Machine), pe.FILE_HEADER.TimeDateStamp, oh.MajorLinkerVersion, oh.MinorLinkerVersion, hex(pe.FILE_HEADER.Characteristics)))
    print(' subsystem %d imagebase %s entry %s dllchar %s' % (oh.Subsystem, hex(oh.ImageBase), hex(oh.AddressOfEntryPoint), hex(oh.DllCharacteristics)))
    for s in pe.sections:
        print('  sec %-8s va=%08x vsize=%08x raw=%08x ptr=%08x flags=%08x' % (s.Name.rstrip(b'\0').decode(errors='replace'), s.VirtualAddress, s.Misc_VirtualSize, s.SizeOfRawData, s.PointerToRawData, s.Characteristics))
    names = {pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_'+n]: n for n in ('EXPORT','IMPORT','RESOURCE','DEBUG','BASERELOC','SECURITY','LOAD_CONFIG','TLS') if hasattr(pefile.DIRECTORY_ENTRY, 'IMAGE_DIRECTORY_ENTRY_'+n)}
    for i,d in enumerate(oh.DATA_DIRECTORY):
        if d.VirtualAddress: print('  dir', i, 'va=%08x size=%08x' % (d.VirtualAddress, d.Size))
    for d in getattr(pe, 'DIRECTORY_ENTRY_DEBUG', []):
        try: print('  debug:', pefile.DbgString(d.entry.PointerToRawData, d.entry.SizeOfData, pe).rstrip('\0'))
        except Exception: print('  debug entry type', d.struct.Type)
    print('  rich header:', bool(pe.RICH_HEADER))
    if hasattr(pe, 'DIRECTORY_ENTRY_EXPORT'):
        print('  exports:', len(pe.DIRECTORY_ENTRY_EXPORT.symbols), 'dllname:', pe.DIRECTORY_ENTRY_EXPORT.name)
    if hasattr(pe, 'DIRECTORY_ENTRY_IMPORT'):
        print('  imports:', [(e.dll.decode(), len(e.imports)) for e in pe.DIRECTORY_ENTRY_IMPORT])
