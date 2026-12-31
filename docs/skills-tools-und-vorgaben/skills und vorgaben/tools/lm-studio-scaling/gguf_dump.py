import struct, sys, json
sys.stdout.reconfigure(encoding="utf-8", errors="replace")

PATH = sys.argv[1]

T = {0:"u8",1:"i8",2:"u16",3:"i16",4:"u32",5:"i32",6:"f32",7:"bool",8:"str",9:"arr",10:"u64",11:"i64",12:"f64"}
FMT = {0:"<B",1:"<b",2:"<H",3:"<h",4:"<I",5:"<i",6:"<f",10:"<Q",11:"<q",12:"<d"}

class R:
    def __init__(self, f): self.f=f
    def raw(self,n): 
        b=self.f.read(n)
        if len(b)!=n: raise EOFError
        return b
    def u32(self): return struct.unpack("<I", self.raw(4))[0]
    def u64(self): return struct.unpack("<Q", self.raw(8))[0]
    def i32(self): return struct.unpack("<i", self.raw(4))[0]
    def string(self):
        n=self.u64()
        return self.raw(n).decode("utf-8","replace")
    def val(self, t):
        if t in FMT:
            return struct.unpack(FMT[t], self.raw(struct.calcsize(FMT[t])))[0]
        if t==7:
            return self.raw(1)[0]!=0
        if t==8:
            return self.string()
        if t==9:
            at=self.u32(); n=self.u64()
            return [self.val(at) for _ in range(n)]
        raise ValueError(f"type {t}")

with open(PATH,"rb") as f:
    r=R(f)
    magic=r.raw(4)
    print("magic:", magic)
    ver=r.u32(); nt=r.u64(); nkv=r.u64()
    print(f"gguf_version={ver} tensors={nt} kv_count={nkv}")
    kvs=[]
    for i in range(nkv):
        k=r.string(); t=r.u32(); v=r.val(t)
        kvs.append((k,T[t],v))
        show = v if not isinstance(v,list) else (v if len(v)<=8 else f"<array len={len(v)} head={v[:6]}>")
        if isinstance(show,str) and len(show)>80: show = show[:80]+"..."
        print(f"{k}  [{T[t]}]  = {show}")
    print("offset_after_metadata:", f.tell())
    json.dump([{ "key":k,"type":t,"value":v} for k,t,v in kvs], open(sys.argv[2],"w",encoding="utf-8"), ensure_ascii=False, indent=1)
