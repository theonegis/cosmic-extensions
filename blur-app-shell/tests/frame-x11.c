// Synthetic XWayland client. Black margins stand in for a toolkit's shadow.
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <assert.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    Display *d = XOpenDisplay(NULL);
    assert(d && argc == 2);
    Window win = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 660, 430, 0, 0, 0);
    Atom motif = XInternAtom(d, "_MOTIF_WM_HINTS", False);
    unsigned long hints[] = {2,0,0,0,0};
    XChangeProperty(d,win,motif,motif,32,PropModeReplace,(unsigned char *)hints,5);
    if (!strcmp(argv[1],"xframe")) {
        unsigned long margins[] = {20,20,20,20};
        XChangeProperty(d,win,XInternAtom(d,"_GTK_FRAME_EXTENTS",False),
                        XA_CARDINAL,32,PropModeReplace,(unsigned char *)margins,4);
    }
    XMapWindow(d,win);
    GC gc = XCreateGC(d,win,0,NULL);
    XSetForeground(d,gc,0xffffff);
    for (;;) {
        XFillRectangle(d,win,gc,20,20,620,390);
        XFlush(d);
        usleep(100000);
    }
}
