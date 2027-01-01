"""Check the compositor-side protocol in the private software-rendered session."""
from pathlib import Path
import re
import sys

xdg = {}
effects = {}
tiny = {}
pending = {}
verified = 0
for line in Path(sys.argv[1]).read_text(errors='replace').splitlines():
    match = re.search(r'<- (\w+)@(\d+)\.(\w+), \(([\d, ]*)\)', line)
    if not match:
        continue
    interface, obj, op, args = match.groups()
    obj = int(obj)
    args = [int(n) for n in args.split(',') if n]
    if op == 'get_xdg_surface':
        xdg[args[0]] = args[1]
    elif interface == 'xdg_surface' and op == 'get_popup':
        pending[xdg[obj]] = False
    elif op == 'get_background_effect':
        effects[args[0]] = args[1]
    elif op == 'set_blur_region' and effects.get(obj) in pending:
        pending[effects[obj]] = bool(args[0])
    elif interface == 'wl_shm_pool' and op == 'create_buffer':
        tiny[args[0]] = max(args[2:4]) <= 4
    elif interface == 'wl_surface' and op == 'attach' and obj in pending and args[0]:
        if tiny[args[0]]:
            assert not pending[obj], 'blur on placeholder'
        else:
            assert pending.pop(obj), 'first content missing blur'
            verified += 1
assert verified == 4, verified
print('verified frosted first content:', verified)
