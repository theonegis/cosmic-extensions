// Synthetic XWayland client. Black margins stand in for a toolkit's shadow.
#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    Display *d = XOpenDisplay(NULL);
    assert(d && argc == 2);
    Window win = XCreateSimpleWindow(d, DefaultRootWindow(d), 0, 0, 660, 430, 0, 0, 0);
    Atom motif = XInternAtom(d, "_MOTIF_WM_HINTS", False);
    unsigned long hints[] = {2,0,0,0,0};
    XChangeProperty(d,win,motif,motif,32,PropModeReplace,(unsigned char *)hints,5);
    char name[80];
    snprintf(name, sizeof name, "UnlistedFrameTest%ld", (long)getpid());
    XClassHint app_class = {name, name};
    XSetClassHint(d, win, &app_class);
    if (!strcmp(argv[1],"xtransient"))
        XSetTransientForHint(d, win, DefaultRootWindow(d));
    if (!strcmp(argv[1],"xfixed")) {
        XSizeHints size = {.flags=PMinSize|PMaxSize, .min_width=660, .max_width=660,
                           .min_height=430, .max_height=430};
        XSetWMNormalHints(d,win,&size);
    }
    if (!strcmp(argv[1],"xskip")) {
        Atom skip = XInternAtom(d,"_NET_WM_STATE_SKIP_TASKBAR",False);
        XChangeProperty(d,win,XInternAtom(d,"_NET_WM_STATE",False),
                        XA_ATOM,32,PropModeReplace,(unsigned char *)&skip,1);
    }
    if (!strcmp(argv[1],"xutility") || !strcmp(argv[1],"xsplash")) {
        const char *type = !strcmp(argv[1],"xutility") ?
            "_NET_WM_WINDOW_TYPE_UTILITY" : "_NET_WM_WINDOW_TYPE_SPLASH";
        Atom value = XInternAtom(d,type,False);
        XChangeProperty(d,win,XInternAtom(d,"_NET_WM_WINDOW_TYPE",False),
                        XA_ATOM,32,PropModeReplace,(unsigned char *)&value,1);
    }
    int left=20,right=20,top_margin=20,bottom=20;
    if (!strcmp(argv[1],"xframe-offset")) { left=7; right=35; top_margin=13; bottom=41; }
    if (!strcmp(argv[1],"xframe-wide")) { left=51; right=29; top_margin=9; bottom=33; }
    if (!strncmp(argv[1],"xframe",6)) {
        unsigned long margins[] = {left,right,top_margin,bottom};
        XChangeProperty(d,win,XInternAtom(d,"_GTK_FRAME_EXTENTS",False),
                        XA_CARDINAL,32,PropModeReplace,(unsigned char *)margins,4);
    }
    if (!strncmp(argv[1], "wps-", 4) || !strcmp(argv[1], "transerr")) {
        char *name = !strcmp(argv[1], "transerr") ? "transerr" : "wpsoffice";
        if (!strcmp(argv[1], "wps-transient")) {
            name = "wps";
            XSetTransientForHint(d, win, DefaultRootWindow(d));
        }
        // Only the shell and document windows get an outer frame. Make
        // even the splash/dialog titles look like a main window.
        const char *title = "WPS Office";
        if (!strcmp(argv[1], "wps-doc")) title = "Draft - Q1 - WPS Office";
        if (!strcmp(argv[1], "wps-standalone")) {
            name = "et";
            title = "Report - WPS Spreadsheets - Compatibility Mode";
        }
        if (!strcmp(argv[1], "wps-unmarked")) title = "Cloud Settings";
        if (!strcmp(argv[1], "wps-export")) {
            name = "wps";
            title = "Export to PDF";
            Atom modal = XInternAtom(d, "_NET_WM_STATE_MODAL", False);
            XChangeProperty(d, win, XInternAtom(d, "_NET_WM_STATE", False),
                            XA_ATOM, 32, PropModeReplace, (unsigned char *)&modal, 1);
        }
        XStoreName(d, win, title);
        XClassHint hint = {name, name};
        XSetClassHint(d, win, &hint);
        // WPS advertises NORMAL after SPLASH on the welcome screen.
        if (!strcmp(argv[1], "wps-splash") || !strcmp(argv[1], "wps-main") ||
            !strcmp(argv[1], "wps-export") || !strcmp(argv[1], "wps-unmarked")) {
            Atom types[] = {
                XInternAtom(d, "_NET_WM_WINDOW_TYPE_SPLASH", False),
                XInternAtom(d, "_KDE_NET_WM_WINDOW_TYPE_OVERRIDE", False),
                XInternAtom(d, "_NET_WM_WINDOW_TYPE_NORMAL", False),
            };
            int offset = strcmp(argv[1], "wps-splash") != 0;
            XChangeProperty(d, win, XInternAtom(d, "_NET_WM_WINDOW_TYPE", False),
                            XA_ATOM, 32, PropModeReplace, (unsigned char *)(types + offset), 3 - offset);
        }
        if (!strcmp(argv[1], "wps-dialog")) {
            Atom dialog = XInternAtom(d, "_NET_WM_WINDOW_TYPE_DIALOG", False);
            XChangeProperty(d, win, XInternAtom(d, "_NET_WM_WINDOW_TYPE", False),
                            XA_ATOM, 32, PropModeReplace, (unsigned char *)&dialog, 1);
        }
    }
    if (!strcmp(argv[1], "xmodal") || !strcmp(argv[1], "xnonmodal") || !strcmp(argv[1], "xframe-dialog")) {
        Atom dialog = XInternAtom(d, "_NET_WM_WINDOW_TYPE_DIALOG", False);
        XChangeProperty(d, win, XInternAtom(d, "_NET_WM_WINDOW_TYPE", False),
                        XA_ATOM, 32, PropModeReplace, (unsigned char *)&dialog, 1);
        if (!strcmp(argv[1], "xmodal")) {
            Atom modal = XInternAtom(d, "_NET_WM_STATE_MODAL", False);
            XChangeProperty(d, win, XInternAtom(d, "_NET_WM_STATE", False),
                            XA_ATOM, 32, PropModeReplace, (unsigned char *)&modal, 1);
        }
    }
    XMapWindow(d,win);
    GC gc = XCreateGC(d,win,0,NULL);
    XSetForeground(d,gc,0xffffff);
    for (;;) {
        XFillRectangle(d,win,gc,left,top_margin,660-left-right,430-top_margin-bottom);
        XFlush(d);
        usleep(100000);
    }
}
