from pathlib import Path
from PIL import Image, ImageStat, ImageChops

home = Path.home()
def stats(name):
    return list(map(int, (home / (name + '.txt')).read_text().split()))

def frame(name):
    return Image.open(home / (name + '.png')).convert('RGB')

x, y, w, h, frost, count, col, row = stats('full')
assert (x * 2 + w, y * 2 + h) == (1280, 800)
assert h <= 640 and frost and col == 120 and w == 10 * col + 36
for name in ('few', 'search'):
    a, b, width, height, active, n, tile, r = stats(name)
    assert (a, width, tile, r) == (x, w, col, row)
    assert height == 96 + row and 2*b + height == 800 and active
assert count > 10 and stats('search')[5] == 1
band = (80, y+5, 360, y+15)
old = ImageStat.Stat(frame('full').crop(band))
blue = ImageStat.Stat(frame('blue').crop(band))
outside = ImageStat.Stat(frame('full').crop((80,10,360,35)))
assert old.stddev[0] < 12 and outside.stddev[0] > 60
assert old.mean[0] - blue.mean[0] > 8
def delta(a,b):
    return sum(ImageStat.Stat(ImageChops.difference(frame('key'+str(a)),frame('key'+str(b)))).mean)
assert delta(1,2) > 10 and delta(2,4) < 4
assert delta(4,5) > 10 and delta(5,15) < 4 and delta(1,19) < 4 and delta(5,20) < 4 and delta(5,7) < 4 and delta(1,6) < 4
print('PASS centered grid, 10 columns, adaptive height, search, live blur, Super+Space, startup reactivation and Escape')
assert delta(8,9) < 4 and delta(9,10) > 10 and delta(5,10) < 4
assert delta(12,13) > 10 and delta(5,13) < 4
# The caption wraps within the tile. No tooltip or change to adjacent tiles.
hover = ImageChops.difference(frame('hover'), frame('key1'))
assert ImageStat.Stat(hover.crop((1128,244,1230,277))).mean[0] > 16
assert ImageStat.Stat(hover.crop((1070,229,1114,273))).mean[0] < 4
print('PASS inline hover and outside clicks, with and without a search')

def change(left, right):
    return sum(ImageStat.Stat(ImageChops.difference(frame(left), frame(right))).mean)

assert change('step0', 'step1') < 4 and change('step0', 'step3') < 4
assert change('step0', 'step2') > 1
print('PASS resident Alt+Space toggle, disabled Super and Super+/')

for app in ['cosmic-app-grid', 'cosmic-search-light']:
    assert change(app+'-before', app+'-during') > 0.2, app
    assert change(app+'-before', app+'-after') < 0.2, app
assert change('step2', 'plain') > 0.2
print('PASS live desktop catalog reload and per-invocation blur preference')
