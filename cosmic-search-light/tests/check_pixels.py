"""Assert real background motion, sharp surroundings and a shrinking blur mask."""
from pathlib import Path
from PIL import Image, ImageStat

home = Path.home()
frames = {}
for phase in ('init', 'open', 'blue', 'small', 'plain'):
    x, y, width, height, active = map(int, (home / f'{phase}.txt').read_text().split())
    assert active == (phase != 'plain'), phase
    frames[phase] = Image.open(home / f'{phase}.png').convert('RGB')


suggestions = list(map(int, (home / 'suggestions.txt').read_text().split()))
small = list(map(int, (home / 'small.txt').read_text().split()))
assert suggestions[3] >= small[3] + 7 * 54
assert suggestions[1] + suggestions[3] <= frames['init'].height
assert suggestions[4] == 1


def sample(phase, dy, dx=364):
    area = (x + dx, y + dy, x + dx + 168, y + dy + 18)
    return ImageStat.Stat(frames[phase].crop(area))


# Background stripes are black/white, then black/blue, then black/white.
for phase in ('init', 'open', 'blue', 'small'):
    assert sample(phase, 22).stddev[2] < 4, phase
    # The fullscreen click target must not tint the desktop outside the panel.
    assert sample(phase, 22, -210).extrema[2] == (0, 255), phase
assert sample('open', 160).stddev[0] < 4
assert sample('small', 160).stddev[0] > 95
assert sample('open', 160).mean[0] - sample('blue', 160).mean[0] > 12
assert sample('plain', 22).mean[0] - sample('init', 22).mean[0] > 12
print('PASS: live backdrop, panel bounds, resize, fallback')
