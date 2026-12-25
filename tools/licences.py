"""Writes the licences of everything that is inside the app into one text file. It goes into the download.
Use: python3 -I tools/licences.py <folder with Cargo.toml> <system> <file>"""
import json, pathlib, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent.parent
where, system, out = sys.argv[1:]
run = subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', system], cwd=where, capture_output=True, encoding='utf-8')
if run.returncode: sys.exit(run.stderr)
m = json.loads(run.stdout)
libs = {p['id']: p for p in m['packages']}
nodes = {n['id']: n for n in m['resolve']['nodes']}
macro = lambda p: any('proc-macro' in t['kind'] for t in p['targets'])

# Only what ends up in the app, not the tools that build it.
seen, todo = set(), [m['resolve']['root']]
while todo:
    i = todo.pop()
    if i in seen or macro(libs[i]): continue
    seen.add(i)
    todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
seen.remove(m['resolve']['root'])

# For a library that comes without the text: who owns it, from the licence in its repository.
OWNER = {
    'https://github.com/madsmtm/objc2': 'Copyright 2026 Mads Marquart',
    'https://github.com/robertknight/rten': 'Copyright (c) 2026 RTen project contributors.',
}
MIT = '''Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.'''

texts = {}
for p in sorted((libs[i] for i in seen), key=lambda p: p['name']):
    files = [f for f in sorted(pathlib.Path(p['manifest_path']).parent.iterdir()) if f.is_file() and f.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'UNLICENSE'))]
    # Where there is a choice, the short one is enough.
    short = [f for f in files if 'MIT' in f.name.upper()]
    if 'MIT' in p['license'] and short: files = short + [f for f in files if 'NOTICE' in f.name.upper()]
    text = '\n\n'.join(f.read_text(encoding='utf-8', errors='replace').strip() for f in files)
    if not text:
        if 'MIT' not in p['license'] or p['repository'] not in OWNER: sys.exit(f"{p['name']} has no licence text ({p['license']}, {p['repository']})")
        text = f"MIT License, {p['repository']}\n{OWNER[p['repository']]}\n\n{MIT}"
    texts.setdefault(text, []).append(f"{p['name']} {p['version']}")

line = '\n\n' + '=' * 78 + '\n'
parts = ["""Sanzhi 三只
Free for personal use. PolyForm Noncommercial License 1.0.0, https://polyformproject.org/licenses/noncommercial/1.0.0
Required Notice: Copyright 2026 ShiroCotton (https://github.com/ShiroCotton)
The pictures of Shiro, King and Cotton are not a part of that licence.

The app also has parts that other people made. Thank you! Their licences are below."""]
parts.append("""CC-CEDICT, the dictionary, published by MDBG
CEDICT - Copyright (C) 1997, 1998 Paul Andrew Denisowski
https://cc-cedict.org, licence CC BY-SA 4.0, https://creativecommons.org/licenses/by-sa/4.0/
Changed for this app: meanings are shorter, left out or written again. The changed dictionary has the same licence, CC BY-SA 4.0.""")
if 'windows' in system:
    parts.append('PP-OCRv6, the model that reads the characters\nhttps://github.com/PaddlePaddle/PaddleOCR, Apache License 2.0\n\n' + (HERE / 'windows/models/LICENSE').read_text(encoding='utf-8').strip())
    parts.append('The Chinese word list of ICU (cjdict)\nhttps://github.com/unicode-org/icu\n\n' + (HERE / 'windows/cjdict-LICENSE.txt').read_text(encoding='utf-8').strip())
parts.append(f'The Rust standard library\nhttps://github.com/rust-lang/rust, MIT or Apache 2.0\n\nCopyright (c) The Rust Project Contributors\n\n{MIT}')
parts += [', '.join(names) + '\n\n' + text for text, names in texts.items()]
with open(out, 'w', encoding='utf-8', newline='\r\n' if 'windows' in system else '\n') as f: f.write(line.join(parts).replace('\r', '') + '\n')
print(f'{out}: {len(seen)} libraries, {len(texts)} licence texts')
