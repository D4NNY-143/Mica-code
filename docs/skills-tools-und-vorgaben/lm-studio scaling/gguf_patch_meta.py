"""
GGUF metadata patcher - edits key/value pairs in place.

Only values whose encoded size stays identical are allowed (u32/i32/f32/u64/i64/f64/bool,
or strings of exactly the same byte length). That keeps every following byte - including
the tensor info table and all tensor data offsets - at its original position, so the file
stays valid without rewriting 7 GB.

Usage:
  python gguf_patch_meta.py FILE --list
  python gguf_patch_meta.py FILE --set gemma4.context_length=1048576 [--dry-run]
  python gguf_patch_meta.py FILE --restore backup.json
"""
import struct, sys, json, os, hashlib, shutil

FMT = {0: "<B", 1: "<b", 2: "<H", 3: "<h", 4: "<I", 5: "<i", 6: "<f", 10: "<Q", 11: "<q", 12: "<d"}
NAMES = {0: "u8", 1: "i8", 2: "u16", 3: "i16", 4: "u32", 5: "i32", 6: "f32", 7: "bool",
         8: "str", 9: "array", 10: "u64", 11: "i64", 12: "f64"}


class Reader:
    def __init__(self, f):
        self.f = f

    def raw(self, n):
        b = self.f.read(n)
        if len(b) != n:
            raise EOFError("unexpected end of file")
        return b

    def u32(self):
        return struct.unpack("<I", self.raw(4))[0]

    def u64(self):
        return struct.unpack("<Q", self.raw(8))[0]

    def string(self):
        n = self.u64()
        return self.raw(n).decode("utf-8", "surrogateescape")

    def value(self, t):
        if t in FMT:
            return struct.unpack(FMT[t], self.raw(struct.calcsize(FMT[t])))[0]
        if t == 7:
            return self.raw(1)[0] != 0
        if t == 8:
            return self.string()
        if t == 9:
            at = self.u32()
            n = self.u64()
            skip_array(self.f, at, n)
            return f"<array {NAMES.get(at, at)}[{n}]>"
        raise ValueError(f"unknown value type {t}")


def skip_value(f, t):
    if t in FMT:
        f.seek(struct.calcsize(FMT[t]), 1)
    elif t in (7,):
        f.seek(1, 1)
    elif t in (8,):
        n = struct.unpack("<Q", f.read(8))[0]
        f.seek(n, 1)
    elif t == 9:
        at = struct.unpack("<I", f.read(4))[0]
        n = struct.unpack("<Q", f.read(8))[0]
        skip_array(f, at, n)
    else:
        raise ValueError(f"unknown value type {t}")


def skip_array(f, at, n):
    if at in FMT:
        f.seek(struct.calcsize(FMT[at]) * n, 1)
    elif at == 7:
        f.seek(n, 1)
    elif at == 8:
        for _ in range(n):
            ln = struct.unpack("<Q", f.read(8))[0]
            f.seek(ln, 1)
    else:
        raise ValueError(f"unsupported array element type {at}")


def parse(path, with_offsets=False):
    out = {"kvs": {}, "order": [], "offset": None}
    with open(path, "rb") as f:
        r = Reader(f)
        if r.raw(4) != b"GGUF":
            raise SystemExit("not a GGUF file")
        ver = r.u32()
        n_tensors = r.u64()
        n_kv = r.u64()
        out["version"] = ver
        out["n_tensors"] = n_tensors
        for _ in range(n_kv):
            key = r.string()
            t = r.u32()
            vstart = f.tell()
            v = r.value(t)
            vend = f.tell()
            rec = {"type": t, "value": v}
            if with_offsets:
                rec["vstart"] = vstart
                rec["vlen"] = vend - vstart
            out["kvs"][key] = rec
            out["order"].append(key)
        out["offset"] = f.tell()
        # tensor info table (name, n_dims, dims, type, offset) - read to verify it stays intact
        tensors = []
        for _ in range(n_tensors):
            name = r.string()
            nd = r.u32()
            dims = [r.u64() for _ in range(nd)]
            ttype = r.u32()
            off = r.u64()
            tensors.append((name, nd, tuple(dims), ttype, off))
        out["tensors"] = tensors
        out["data_offset_pos"] = f.tell()
        # alignment padding + absolute start of tensor data
        pad = (-out["data_offset_pos"]) % 32
        out["data_start"] = out["data_offset_pos"] + pad
    out["size"] = os.path.getsize(path)
    return out


def encode(t, value):
    if t == 7:
        return b"\x01" if value else b"\x00"
    if t == 8:
        b = value.encode("utf-8")
        return struct.pack("<Q", len(b)) + b
    if t in FMT:
        return struct.pack(FMT[t], value)
    raise SystemExit(f"cannot encode type {NAMES.get(t, t)}")


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return
    path = sys.argv[1]
    args = sys.argv[2:]

    if args[0] == "--list":
        m = parse(path)
        for k in m["order"]:
            v = m["kvs"][k]
            s = v["value"]
            if isinstance(s, str) and len(s) > 70:
                s = s[:70] + "..."
            print(f"{k:<45} {NAMES[v['type']]:<6} = {s}")
        print(f"\nmetadata ends at {m['offset']}, tensor data at {m['data_start']}, "
              f"file size {m['size']}")
        return

    if args[0] == "--restore":
        bk = json.load(open(args[1], encoding="utf-8"))
        with open(path, "r+b") as f:
            for r in bk["patched"]:
                f.seek(r["vstart"])
                f.write(bytes.fromhex(r["orig_hex"]))
        print(f"restored {len(bk['patched'])} value(s)")
        for r in bk["patched"]:
            print(f"  {r['key']} -> {r['orig_value']}")
        return

    if args[0] != "--set":
        print(__doc__)
        return

    dry = "--dry-run" in args
    assigns = [a for a in args[1:] if "=" in a]
    if not assigns:
        raise SystemExit("nothing to set")

    m = parse(path, with_offsets=True)
    pending = []
    for a in assigns:
        key, raw = a.split("=", 1)
        if key not in m["kvs"]:
            raise SystemExit(f"key not found: {key}")
        rec = m["kvs"][key]
        t = rec["type"]
        old = rec["value"]
        if t == 7:
            new = raw.lower() in ("1", "true", "yes")
        elif t == 8:
            new = raw
        elif t in FMT:
            new = float(raw) if t in (6, 12) else int(raw)
        else:
            raise SystemExit(f"{key}: type {NAMES[t]} is not patchable in place")

        new_bytes = encode(t, new)
        if len(new_bytes) != rec["vlen"]:
            raise SystemExit(
                f"{key}: encoded size would change {rec['vlen']} -> {len(new_bytes)} bytes; "
                f"refusing (would shift all tensor data)")
        pending.append((key, rec["vstart"], rec["vlen"], old, new, new_bytes))
        print(f"{key}: {old} -> {new}  ({rec['vlen']} bytes at offset {rec['vstart']})")

    if dry:
        print("\n[dry-run] nothing written")
        return

    backup = {
        "file": path,
        "sha256_before": None,
        "patched": [{"key": k, "vstart": o, "len": l,
                     "orig_value": old, "orig_hex": open(path, "rb").read(o + l)[o:o + l].hex()}
                    for k, o, l, old, new, nb in pending],
    }
    with open(path, "r+b") as f:
        for k, o, l, old, new, nb in pending:
            f.seek(o)
            f.write(nb)

    after = parse(path)
    ok = (after["n_tensors"] == m["n_tensors"]
          and after["tensors"] == m["tensors"]
          and after["size"] == m["size"]
          and after["data_start"] == m["data_start"])
    for k, o, l, old, new, nb in pending:
        got = after["kvs"][k]["value"]
        ok = ok and (got == new or (isinstance(got, float) and abs(got - new) < 1e-6))
        print(f"verify {k} = {got}")

    bkpath = path + ".meta-backup.json"
    json.dump(backup, open(bkpath, "w", encoding="utf-8"), indent=1)
    print(f"backup of original bytes: {bkpath}")
    print("tensor table + offsets unchanged:", ok)
    if not ok:
        raise SystemExit("VERIFICATION FAILED - restore with --restore")


if __name__ == "__main__":
    main()
