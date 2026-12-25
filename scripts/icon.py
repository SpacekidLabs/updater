"""assets/icon.icns from assets/icon.png (1024 x 1024). Run with ~/venvs/refrag_lab/bin/python3."""
import os, subprocess, tempfile
from PIL import Image
im = Image.open('assets/icon.png').convert('RGBA'); t = tempfile.mkdtemp()+'/icon.iconset'; os.mkdir(t)
for s in (16, 32, 128, 256, 512):
    for m in (1, 2): im.resize((s*m, s*m), Image.LANCZOS).save(f'{t}/icon_{s}x{s}{"@2x" if m == 2 else ""}.png')
subprocess.run(['iconutil', '-c', 'icns', t, '-o', 'assets/icon.icns'], check=True)
