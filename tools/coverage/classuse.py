import os, struct, zlib, collections, re

def cd_entries(data):
    # central directory parse
    if len(data)<22: return []
    scan=len(data)-22; eocd=None
    while True:
        if data[scan:scan+4]==b'PK\x05\x06': eocd=scan; break
        if scan==0: return []
        scan-=1
        if len(data)-scan>66000: return []
    count=struct.unpack('<H',data[eocd+10:eocd+12])[0]
    cpos=struct.unpack('<I',data[eocd+16:eocd+20])[0]
    out=[]
    for _ in range(count):
        if cpos+46>len(data) or data[cpos:cpos+4]!=b'PK\x01\x02': break
        method=struct.unpack('<H',data[cpos+10:cpos+12])[0]
        csize=struct.unpack('<I',data[cpos+20:cpos+24])[0]
        nlen=struct.unpack('<H',data[cpos+28:cpos+30])[0]
        elen=struct.unpack('<H',data[cpos+30:cpos+32])[0]
        clen=struct.unpack('<H',data[cpos+32:cpos+34])[0]
        lho=struct.unpack('<I',data[cpos+42:cpos+46])[0]
        nm=data[cpos+46:cpos+46+nlen].decode('utf-8','replace')
        cpos+=46+nlen+elen+clen
        out.append((nm,method,csize,lho))
    return out

def entry_bytes(data,lho,csize,method):
    if lho+30>len(data): return b''
    nlen=struct.unpack('<H',data[lho+26:lho+28])[0]
    elen=struct.unpack('<H',data[lho+28:lho+30])[0]
    start=lho+30+nlen+elen
    raw=data[start:start+csize]
    if method==8:
        try: return zlib.decompress(raw,-15)
        except Exception: return b''
    return raw

uses=collections.Counter()
d='/Users/devin/apk-samples'
files=[f for f in sorted(os.listdir(d)) if f.endswith('.apk')][:30]
for f in files:
    p=os.path.join(d,f)
    data=open(p,'rb').read()
    for nm,method,csize,lho in cd_entries(data):
        if not (nm.startswith('classes') and nm.endswith('.dex')): continue
        dexbytes=entry_bytes(data,lho,csize,method)
        if len(dexbytes)<8 or dexbytes[:3]!=b'dex': continue
        # extract type strings: scan for Ljava/ Ljavax/ descriptors in the string data — crude byte scan
        for m in re.finditer(rb'L(?:java|javax)/[A-Za-z0-9_/]+;', dexbytes):
            uses[m.group(0).decode()]+=1
        break  # first dex enough for usage scan
print('scanned',len(files))
for cls,cnt in uses.most_common(400):
    print(cnt,cls)
