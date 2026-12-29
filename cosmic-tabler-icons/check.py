"""Render the embedded assets with librsvg and check state distinctions."""
from pathlib import Path
import ctypes as c

from PIL import Image

root=Path(__file__).resolve().parent
icons=root/'build/icons'
r=c.CDLL('librsvg-2.so.2')
g=c.CDLL('libgdk_pixbuf-2.0.so.0')
o=c.CDLL('libgobject-2.0.so.0')
def func(lib,name,ret,*args):
    f=getattr(lib,name)
    f.restype=ret
    f.argtypes=args
    return f
ptr=c.c_void_p
new=func(r,'rsvg_handle_new_from_data',ptr,c.c_char_p,c.c_size_t,ptr)
render=func(r,'rsvg_handle_get_pixbuf',ptr,ptr)
pixels=func(g,'gdk_pixbuf_get_pixels',ptr,ptr)
free=func(o,'g_object_unref',None,ptr)
def alpha(file):
    data=file.read_bytes()
    h=new(data,len(data),None)
    assert h,file
    p=render(h)
    assert p,file
    im=Image.frombytes('RGBA',(24,24),c.string_at(pixels(p),24*24*4)).getchannel('A')
    free(p);free(h)
    assert im.getbbox(),file
    return im
frames={p.stem:alpha(p) for p in icons.glob('*.svg')}
def series(prefix,values):
    images=[frames[prefix+i+'-symbolic'] for i in values]
    assert len({im.tobytes() for im in images})==len(images)
    return images
wifi=series('network-wireless-signal-',['weak','ok','good','excellent'])
assert [sum(im.tobytes()) for im in wifi]==sorted(sum(im.tobytes()) for im in wifi)
battery=series('cosmic-applet-battery-level-',[str(n)+s for n in [0,5,10,20,35,50,80,90,100] for s in ['','-limited','-charging','-limited-charging']])
audio=series('audio-volume-',['muted','low','medium','high','overamplified'])
bell=series('cosmic-applet-notification',['','-new','-disabled'])
weather=series('weather-',['clear','clear-night','few-clouds','few-clouds-night','overcast','showers','storm','snow','fog'])
rows=[wifi+audio+bell,battery[::4]+[battery[21],battery[22],battery[23]],weather+[frames['com.system76.CosmicAppletTiling.'+x] for x in ('On','Off')]+[frames['hub-symbolic']]]
sheet=Image.new('RGB',(600,288))
for i,(bg,fg) in enumerate([('#eeeeee','#191919'),('#242427','#f2f2f2')]):
    sheet.paste(bg,(0,i*144,600,i*144+144))
    for y,row in enumerate(rows):
        for x,im in enumerate(row):
            a,b=x*50+13,y*48+12+i*144
            sheet.paste(fg,(a,b,a+24,b+24),im)
sheet.save(root/'build/states.png')
print(len(frames),'rendered')
