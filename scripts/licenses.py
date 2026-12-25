#!/usr/bin/env python3
"""Writes assets/licenses.txt: the license texts of the fonts and libraries inside the app. Run it after changing Cargo.lock."""
import glob, json, os, re, subprocess
R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
args = ['cargo', 'metadata', '--format-version', '1', '--locked'] + [a for t in ('aarch64', 'x86_64') for a in ('--filter-platform', f'{t}-apple-darwin')]
meta = json.loads(subprocess.run(args, cwd=R, capture_output=True, check=True).stdout)
used = set()
for t in ('aarch64', 'x86_64'):
    out = subprocess.run(['cargo', 'tree', '--locked', '--prefix', 'none', '-e', 'normal', '--target', f'{t}-apple-darwin', '--format', '{p}'], cwd=R, capture_output=True, text=True, check=True).stdout
    used |= {tuple(l.split()[:2]) for l in out.splitlines() if l.strip()}
texts, none = {}, []
for p in sorted(meta['packages'], key=lambda p: p['name']):
    if (p['name'], 'v' + p['version']) not in used or p['name'] == 'updater': continue
    d = os.path.dirname(p['manifest_path'])
    f = sorted(x for x in glob.glob(d + '/*') if re.search(r'(licen[sc]e|copying|unlicense|notice|copyright)', os.path.basename(x), re.I) and os.path.isfile(x))
    f += sorted(glob.glob(d + '/fonts/*.txt'))
    mit = [x for x in f if 'mit' in os.path.basename(x).lower()]
    who = f"{p['name']} {p['version']} ({p['license']})"
    if not f: none.append(who + (' by ' + ', '.join(re.sub(r'\s*<.*?>', '', a) for a in p['authors']) if p['authors'] else '') + (' ' + p['repository'] if p['repository'] else '')); continue
    for x in (f if ' AND ' in p['license'] else mit or f): texts.setdefault(open(x, errors='replace').read().strip(), []).append(who)
o = ['The SpaceKidLabs app contains these fonts and libraries.', '', '=' * 80, open(R + '/assets/fonts/OFL.txt').read().strip()]
for t, w in texts.items(): o += ['', '=' * 80, *dict.fromkeys(w), '', t]
o += ['', '=' * 80, 'These came without a license file of their own:', *none, '']
open(R + '/assets/licenses.txt', 'w').write('\n'.join(o))
print(len(texts), 'texts,', len(none), 'without a file')
