import sys,mmap,re
from google.protobuf import descriptor_pb2
exe,out=sys.argv[1],sys.argv[2]
fh=open(exe,'rb'); m=mmap.mmap(fh.fileno(),0,access=mmap.ACCESS_READ)
def varint(b,i):
    r=s=0
    while True:
        c=b[i];i+=1;r|=(c&0x7f)<<s;s+=7
        if c<0x80:return r,i
for name in [b'sc/game/telemetry/v1/types.proto',b'sc/game/telemetry/v1/api.proto']:
    for mt in re.finditer(re.escape(name),m):
        st=mt.start()-2  # 0x0a <len> name
        if m[st]!=0x0a or m[st+1]!=len(name): continue
        # grow end until parse succeeds with a sane, maximal descriptor
        best=None
        data=m[st:st+200000]
        # walk top-level fields
        i=0
        try:
            while i<len(data):
                tag,j=varint(data,i); f,wt=tag>>3,tag&7
                if wt!=2 or f<1 or f>14: break
                ln,j=varint(data,j)
                if j+ln>len(data): break
                i=j+ln
        except Exception: pass
        fd=descriptor_pb2.FileDescriptorProto(); fd.ParseFromString(bytes(data[:i]))
        print(name.decode(), i, 'bytes', len(fd.message_type),'msgs',len(fd.enum_type),'enums',len(fd.service),'svcs')
        open(f"{out}/{name.decode().split('/')[-1]}.desc",'wb').write(bytes(data[:i]))
        break
