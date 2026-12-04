import sys
from google.protobuf import descriptor_pb2 as d
T={v:k[5:].lower() for k,v in d.FieldDescriptorProto.Type.items()}
def enum(e,ind):
    s=f"{ind}enum {e.name} {{\n"+"".join(f"{ind}  {v.name} = {v.number};\n" for v in e.value)+f"{ind}}}\n"; return s
def msg(m,ind=""):
    s=f"{ind}message {m.name} {{\n"
    for e in m.enum_type: s+=enum(e,ind+"  ")
    for n in m.nested_type:
        if not n.options.map_entry: s+=msg(n,ind+"  ")
    for f in m.field:
        t=f.type_name.split('.')[-1] if f.type_name else T[f.type]
        lab="repeated " if f.label==3 else ("optional " if f.proto3_optional else "")
        oo=f"  // oneof {m.oneof_decl[f.oneof_index].name}" if f.HasField('oneof_index') and not f.proto3_optional else ""
        s+=f"{ind}  {lab}{t} {f.name} = {f.number};{oo}\n"
    return s+f"{ind}}}\n"
for p in sys.argv[1:]:
    fd=d.FileDescriptorProto(); fd.ParseFromString(open(p,'rb').read())
    print(f"// {fd.name}\nsyntax = \"{fd.syntax or 'proto2'}\";\npackage {fd.package};\n"+"".join(f'import "{x}";\n' for x in fd.dependency))
    for e in fd.enum_type: print(enum(e,""))
    for m in fd.message_type: print(msg(m))
    for sv in fd.service:
        print(f"service {sv.name} {{")
        for r in sv.method: print(f"  rpc {r.name}({'stream ' if r.client_streaming else ''}{r.input_type.split('.')[-1]}) returns ({'stream ' if r.server_streaming else ''}{r.output_type.split('.')[-1]});")
        print("}")
