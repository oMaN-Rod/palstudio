"""Cross-check a UE4SS CXX header dump against the object dump of the same session.

usage: python3 -I dumpcheck.py <dumps/<build> dir>
"""
import collections
import os
import re
import sys

root = sys.argv[1]
objdump = os.path.join(root, "UE4SS_ObjectDump.txt")
hdrdir = os.path.join(root, "CXXHeaderDump")

LINE = re.compile(r"^\[[0-9A-F]+\] (\S+) (\S+)")
classes, structs, enums = set(), set(), set()
props = collections.defaultdict(set)   # owner -> member names
funcs = collections.defaultdict(set)
bp_classes = set()
type_counts = collections.Counter()
with open(objdump, encoding="utf-8", errors="replace") as fh:
    for line in fh:
        m = LINE.match(line)
        if not m:
            continue
        kind, path = m.groups()
        type_counts[kind] += 1
        if kind in ("BlueprintGeneratedClass", "WidgetBlueprintGeneratedClass", "AnimBlueprintGeneratedClass"):
            bp_classes.add(path.rsplit(".", 1)[-1])
        if not path.startswith("/Script/Pal."):
            continue
        rest = path[len("/Script/Pal."):]
        if kind == "Class":
            classes.add(rest)
        elif kind == "ScriptStruct":
            structs.add(rest)
        elif kind == "Enum":
            enums.add(rest)
        elif kind == "Function" and rest.count(":") == 1:
            o, n = rest.split(":"); funcs[o].add(n)
        elif kind.endswith("Property") and rest.count(":") == 1:
            # direct member of a class/struct (function params have 2 colons)
            o, n = rest.split(":")
            if not o.endswith("__DelegateSignature"):
                props[o].add(n)

pal_hpp = open(os.path.join(hdrdir, "Pal.hpp"), encoding="utf-8", errors="replace").read()
pal_enums = open(os.path.join(hdrdir, "Pal_enums.hpp"), encoding="utf-8", errors="replace").read()

def norm(n):
    n = n[1:]
    return n[len("DEPRECATED_"):] if n.startswith("DEPRECATED_") else n


hdr_classes = {norm(m.group(1)) for m in re.finditer(r"^class ([UAI][A-Za-z0-9_]+)", pal_hpp, re.M)}
hdr_structs = {m.group(1)[1:] for m in re.finditer(r"^struct (F[A-Za-z0-9_]+)", pal_hpp, re.M)}
hdr_enums = {m.group(1) for m in re.finditer(r"^enum class ([A-Za-z0-9_]+)", pal_enums, re.M)}

# members + functions per class/struct block in Pal.hpp, plus offset gaps
hdr_body = {}
gap_blocks, gap_bytes = 0, 0
BLOCK = re.compile(r"^(?:class|struct) ([A-Z][A-Za-z0-9_]+)[^\n]*\n\{\n(.*?)^\};", re.M | re.S)
MEMBER = re.compile(r";\s*// 0x([0-9A-F]+) \(size: 0x([0-9A-F]+)\)")
for m in BLOCK.finditer(pal_hpp):
    name, body = norm(m.group(1)), m.group(2)
    hdr_body[name] = body
    members = MEMBER.findall(body)
    end = None
    big = 0
    for off, size in members:
        off, size = int(off, 16), int(size, 16)
        if end is not None and off - end >= 8:
            big += off - end
        end = max(end or 0, off + size)
    if big:
        gap_blocks += 1
        gap_bytes += big


def report(label, mem, hdr):
    missing = sorted(mem - hdr)
    extra = sorted(hdr - mem)
    print(f"{label:<9} in memory {len(mem):>5}   in headers {len(hdr):>5}   missing from headers {len(missing):>4}   only in headers {len(extra):>4}")
    if missing:
        print("          e.g. missing:", ", ".join(missing[:8]))


print("== Native /Script/Pal types: object dump vs CXX headers ==")
report("classes", classes, hdr_classes)
report("structs", structs, hdr_structs)
report("enums", enums, hdr_enums)

def has_member(owner, name):
    body = hdr_body.get(owner)
    return body is not None and re.search(r"[\s*&>]" + re.escape(name) + r";", body) is not None


def has_func(owner, name):
    body = hdr_body.get(owner)
    return body is not None and re.search(r"[\s*&>]" + re.escape(name) + r"\(", body) is not None


def compare(label, table, check):
    total = sum(len(v) for v in table.values())
    miss = [(o, n) for o, names in table.items() for n in names if not check(o, n)]
    print(f"{label:<9} in memory {total:>6}   found in headers {total - len(miss):>6}   missing {len(miss)}")
    for o, n in miss[:8]:
        print(f"          missing: {o}.{n}")


compare("variables", props, has_member)
compare("functions", funcs, has_func)
print("\n== What reflection cannot see ==")
print(f"{gap_blocks} Pal classes/structs have unexplained gaps >= 8 bytes between variables "
      f"({gap_bytes:,} bytes total): non-UPROPERTY C++ members, invisible to every dumper")

print("\n== Blueprint (/Game) classes ==")
bp_hdr = {f[:-4] for f in os.listdir(hdrdir) if f.endswith(".hpp") and not f.endswith("_enums.hpp")}
print(f"BP classes loaded at dump time {len(bp_classes)}, BP header files {len(bp_hdr - {'Pal'})}")
print("(only BPs loaded when you pressed Ctrl+H are dumped; the game ships many more)")
