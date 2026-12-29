#!/usr/bin/env python3
"""Puts the built game files into the launcher and writes their versions and checksums into catalog.json.

  resources/runyxclient/<Minecraft>/RunyxClient.jar           from <mod>/build/all
  resources/performance/runyx-performance-mc<Minecraft>-*.jar  from <performance>/dist
Usage: tools/pack_resources.py <mod folder> <performance folder>"""
import hashlib, json, re, shutil, sys, zipfile
from pathlib import Path
R = Path(__file__).resolve().parent.parent / 'src-tauri' / 'resources'
mod, perf = Path(sys.argv[1]), Path(sys.argv[2])
cat = json.loads((R / 'catalog.json').read_text())


def info(jar, **extra):
    b = jar.read_bytes()
    with zipfile.ZipFile(jar) as z:
        version = json.loads(z.read('fabric.mod.json'))['version']
        assert not any('/bench/' in n for n in z.namelist()), f'{jar} contains the developer benchmark'
    return dict(version=version, file=jar.name, **extra, sha256=hashlib.sha256(b).hexdigest(), size=len(b))


def stored(src, dst):
    """The same files without compression inside: the five clients are nearly equal, so the installer packs them far better."""
    with zipfile.ZipFile(src) as a, zipfile.ZipFile(dst, 'w', zipfile.ZIP_STORED) as b:
        for i in a.infolist():
            z = zipfile.ZipInfo(i.filename, i.date_time); z.external_attr = i.external_attr
            b.writestr(z, a.read(i))
    with zipfile.ZipFile(src) as a, zipfile.ZipFile(dst) as b:
        assert [(i.filename, i.CRC, i.file_size) for i in a.infolist()] == [(i.filename, i.CRC, i.file_size) for i in b.infolist()]


for v in cat['versions']:
    mc = v['minecraft']
    jar = mod / 'build' / 'all' / mc / 'RunyxClient.jar'
    t = R / 'runyxclient' / mc; t.mkdir(parents=True, exist_ok=True)
    stored(jar, t / jar.name)
    v.pop('mlbclient', None)
    v['client'] = info(t / jar.name, dir=mc)
    (R / 'performance').mkdir(exist_ok=True)
    for old in (R / 'performance').glob(f'runyx-performance-mc{mc}-*.jar'): old.unlink()
    found = list((perf / 'dist').glob(f'runyx-performance-mc{mc}-*.jar'))
    v.pop('performance', None)
    if found:
        shutil.copy2(found[0], R / 'performance' / found[0].name)
        v['performance'] = info(found[0])
    print(mc, v['client']['version'], v.get('performance', {}).get('version', 'no performance build'))
(R / 'catalog.json').write_text(json.dumps(cat, indent=2) + '\n')
