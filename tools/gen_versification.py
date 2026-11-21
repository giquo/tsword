#!/usr/bin/env python3
"""Genera src/sword/versification_data.rs a partir de los canon*.h de SWORD.

Uso: gen_versification.py <dir-con-canon-h> > src/sword/versification_data.rs

Solo se extraen datos (nombres de libros, capítulos y versículos por
capítulo); las tablas de mapeo entre versificaciones no se usan todavía.
"""
import re, sys, os

SYSTEMS = [  # (nombre, otbooks, ntbooks, vm) igual que versificationmgr.cpp
    ("KJV", "otbooks", "ntbooks", "vm"),
    ("Leningrad", "otbooks_leningrad", None, "vm_leningrad"),
    ("MT", "otbooks_mt", None, "vm_mt"),
    ("KJVA", "otbooks_kjva", "ntbooks", "vm_kjva"),
    ("NRSV", "otbooks", "ntbooks", "vm_nrsv"),
    ("NRSVA", "otbooks_nrsva", "ntbooks", "vm_nrsva"),
    ("Synodal", "otbooks_synodal", "ntbooks_synodal", "vm_synodal"),
    ("SynodalProt", "otbooks_synodalProt", "ntbooks_synodal", "vm_synodalProt"),
    ("Vulg", "otbooks_vulg", "ntbooks_vulg", "vm_vulg"),
    ("German", "otbooks_german", "ntbooks", "vm_german"),
    ("Luther", "otbooks_luther", "ntbooks_luther", "vm_luther"),
    ("Catholic", "otbooks_catholic", "ntbooks", "vm_catholic"),
    ("Catholic2", "otbooks_catholic2", "ntbooks", "vm_catholic2"),
    ("LXX", "otbooks_lxx", "ntbooks", "vm_lxx"),
    ("Orthodox", "otbooks_orthodox", "ntbooks", "vm_orthodox"),
    ("Calvin", "otbooks", "ntbooks", "vm_calvin"),
    ("DarbyFr", "otbooks", "ntbooks", "vm_darbyfr"),
    ("Segond", "otbooks", "ntbooks", "vm_segond"),
]

src = ""
d = sys.argv[1]
for f in sorted(os.listdir(d)):
    if f.startswith("canon") and f.endswith(".h"):
        src += open(os.path.join(d, f), encoding="utf-8", errors="replace").read() + "\n"
src = re.sub(r"/\*.*?\*/", "", src, flags=re.S)
src = re.sub(r"//[^\n]*", "", src)

books, vms = {}, {}
for m in re.finditer(r"struct\s+sbook\s+(\w+)\s*\[\]\s*=\s*\{(.*?)\};", src, re.S):
    books[m.group(1)] = [
        (a, b, int(n))
        for a, b, _c, n in re.findall(r'\{\s*"([^"]*)"\s*,\s*"([^"]*)"\s*,\s*"([^"]*)"\s*,\s*(\d+)\s*\}', m.group(2))
        if int(n) > 0
    ]
for m in re.finditer(r"int\s+(vm\w*)\s*\[\]\s*=\s*\{(.*?)\};", src, re.S):
    vms[m.group(1)] = [int(x) for x in re.findall(r"\d+", m.group(2))]

out = ["// @generated por tools/gen_versification.py a partir de los canon*.h de SWORD.",
       "// No editar a mano.", "", "use super::versification::{BookDef, SystemDef};", ""]
for name, ot, nt, vm in SYSTEMS:
    otb, ntb, counts = books[ot], books[nt] if nt else [], vms[vm]
    need = sum(b[2] for b in otb + ntb)
    assert len(counts) == need, (name, len(counts), need)
    i = 0
    lines = []
    for bl, testament in ((otb, 1), (ntb, 2)):
        for long, osis, ch in bl:
            vs = counts[i:i + ch]; i += ch
            lines.append(f'    BookDef {{ name: "{long}", osis: "{osis}", testament: {testament}, verses: &{vs} }},')
    out.append(f"const {name.upper()}: &[BookDef] = &[")
    out += lines
    out.append("];")
    out.append("")
out.append("pub static SYSTEMS: &[SystemDef] = &[")
for name, *_ in SYSTEMS:
    out.append(f'    SystemDef {{ name: "{name}", books: {name.upper()} }},')
out.append("];")
print("\n".join(out))
