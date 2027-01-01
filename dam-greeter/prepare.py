"""Make a metadata-free, blurred copy as the desktop user, never as root."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

if os.geteuid()==0:
    sys.exit('请以桌面用户生成壁纸')
directory = Path(__file__).resolve().parent/'build'
directory.mkdir(exist_ok=True)
cosmic = Path.home()/'.config/cosmic'
dark = cosmic/'com.system76.CosmicTheme.Mode/v1/is_dark'
mode = 'Dark' if dark.exists() and dark.read_text().strip()=='true' else 'Light'
if sys.argv[1:]:
    src=Path(sys.argv[1])
else:
    setting=cosmic/f'com.system76.CosmicBackground.{mode}/v1/all'
    path = re.search(r'source:\s*Path\(("(?:[^"\\]|\\.)*")\)',setting.read_text())
    if not path:
        sys.exit('请指定登录壁纸图片路径')
    src=Path(json.loads(path[1]))
if not src.is_file():
    sys.exit('请选择单张壁纸')
subprocess.run(['/usr/bin/convert', str(src.resolve())+'[0]', '-auto-orient', '-resize','1440x1440>',
                '-blur','0x13','-strip','-quality','90',directory/'wallpaper.jpg'],check=True)
