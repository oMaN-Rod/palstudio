"""Check every game name PS Amity looks up against a UE4SS object dump, offline.

Run it after a Palworld update, with a fresh dump, to see which ops would lose a
symbol before launching the game. It is the static twin of the mod's startup
resolution report (`[PSAmity] resolve ...` in UE4SS.log).

What it checks, in every .cpp/.hpp under mod/:
  - object paths      "/Script/Pal.Class" and "/Script/Pal.Class:Function"
  - alias groups      {STR("A"), STR("B"), ...}: resolved when ANY alias exists
  - direct lookups    GetPropertyByNameInChain / GetValuePtrByPropertyNameInChain /
                      FindAllOf / FindFirstOf with a single STR("...")

A name "exists" when some object in the dump ends in it: a class, struct, enum,
property, function or function parameter. That is deliberately loose (it does not
check the owner), so a miss is certain and a hit is very likely.

usage: python3 -I tools/namecheck.py <dump dir with UE4SS_ObjectDump.txt> [mod dir]
exit status: 0 when everything resolves, 1 otherwise
"""
import os
import re
import sys

if len(sys.argv) < 2:
    sys.exit(__doc__)
dump_dir = sys.argv[1]
mod_dir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mod")

LINE = re.compile(r"^\[[0-9A-F]+\] \S+ (\S+)")
paths, leaves = set(), set()
with open(os.path.join(dump_dir, "UE4SS_ObjectDump.txt"), encoding="utf-8", errors="replace") as fh:
    for line in fh:
        m = LINE.match(line)
        if m:
            path = m.group(1)
            paths.add(path)
            leaves.add(re.split(r"[.:]", path)[-1])

PATH = re.compile(r'/Script/Pal\.[A-Za-z0-9_]+(?::[A-Za-z0-9_]+)?')
GROUP = re.compile(r'\{\s*STR\("[^"]+"\)(?:\s*,\s*STR\("[^"]+"\))*\s*\}')
DIRECT = re.compile(r'(?:GetPropertyByNameInChain|GetValuePtrByPropertyNameInChain(?:<[^>]*>)?|FindAllOf|FindFirstOf)\(\s*STR\("([^"]+)"\)')
NAME = re.compile(r'STR\("([^"]+)"\)')

missing_paths, missing_groups = [], []
n_paths = n_groups = 0
seen = set()
sources = sorted(
    os.path.relpath(os.path.join(root, f), mod_dir)
    for root, _, files in os.walk(mod_dir)
    for f in files
    if f.endswith((".cpp", ".hpp"))
)
for fname in sources:
    text = open(os.path.join(mod_dir, fname), encoding="utf-8", errors="replace").read()
    for p in sorted(set(PATH.findall(text))):
        if p in seen:
            continue
        seen.add(p)
        n_paths += 1
        if p not in paths:
            missing_paths.append((fname, p))
    groups = [tuple(NAME.findall(g)) for g in GROUP.findall(text)]
    groups += [(n,) for n in DIRECT.findall(text)]
    for g in groups:
        key = ("g",) + g
        if key in seen:
            continue
        seen.add(key)
        n_groups += 1
        if not any(alias in leaves for alias in g):
            missing_groups.append((fname, g))

print(f"object paths  {n_paths:>4} checked, {len(missing_paths)} missing")
for fname, p in missing_paths:
    print(f"  {fname}: {p}")
print(f"name lookups  {n_groups:>4} checked, {len(missing_groups)} with no alias in the dump")
for fname, g in missing_groups:
    print(f"  {fname}: {' | '.join(g)}")
sys.exit(1 if missing_paths or missing_groups else 0)
