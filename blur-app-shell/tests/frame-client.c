// Synthetic Wayland client. All modes use identical pixels, only metadata varies.
#define _GNU_SOURCE
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include "xdg-shell.h"
#include "xdg-dialog.h"

static struct xdg_wm_dialog_v1 *dialogs;

static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static int ready;
static void global(void *data, struct wl_registry *r, uint32_t n, const char *s, uint32_t v) {
    if (!strcmp(s,"xdg_wm_dialog_v1"))
        dialogs=wl_registry_bind(r,n,&xdg_wm_dialog_v1_interface,1);
    if (!strcmp(s,"wl_compositor")) comp=wl_registry_bind(r,n,&wl_compositor_interface,1);
    if (!strcmp(s,"wl_shm")) shm=wl_registry_bind(r,n,&wl_shm_interface,1);
    if (!strcmp(s,"xdg_wm_base")) shell=wl_registry_bind(r,n,&xdg_wm_base_interface,1);
}
static void configure(void *data, struct xdg_surface *s, uint32_t serial) {
    xdg_surface_ack_configure(s,serial);
    ready=1;
}
static void ping(void *data,struct xdg_wm_base *s,uint32_t serial) {
    xdg_wm_base_pong(s,serial);
}
int main(int argc,char **argv) {
    assert(argc==2);
    struct wl_display *d=wl_display_connect(NULL);
    assert(d);
    struct wl_registry *r=wl_display_get_registry(d);
    const struct wl_registry_listener rl={.global=global};
    wl_registry_add_listener(r,&rl,NULL);
    wl_display_roundtrip(d);
    assert(comp && shell && shm);
    const struct xdg_wm_base_listener sl={.ping=ping};
    xdg_wm_base_add_listener(shell,&sl,NULL);
    struct wl_surface *surface=wl_compositor_create_surface(comp);
    struct xdg_surface *xdg=xdg_wm_base_get_xdg_surface(shell,surface);
    const struct xdg_surface_listener xl={.configure=configure};
    xdg_surface_add_listener(xdg,&xl,NULL);
    struct xdg_toplevel *top=xdg_surface_get_toplevel(xdg);
    // Generate an app ID that could not have been known at build time.
    char app_id[80];
    snprintf(app_id, sizeof app_id, "org.example.FrameTest.%ld", (long)getpid());
    xdg_toplevel_set_app_id(top, app_id);
    int fixed = !strcmp(argv[1], "fixed") || !strcmp(argv[1], "fixed-geometry");
    int gtk = !strcmp(argv[1], "gtk-main");
    int modal = !strcmp(argv[1], "modal") || !strcmp(argv[1], "modal-geometry");
    if (fixed) {
        xdg_toplevel_set_min_size(top,620,390);
        xdg_toplevel_set_max_size(top,620,390);
    }
    if (gtk) xdg_toplevel_set_min_size(top,300,180);
    if (modal || gtk || !strcmp(argv[1], "nonmodal")) {
        assert(dialogs);
        struct xdg_dialog_v1 *dialog=xdg_wm_dialog_v1_get_xdg_dialog(dialogs, top);
        if (modal) xdg_dialog_v1_set_modal(dialog);
    }
    wl_surface_commit(surface);
    while(!ready) assert(wl_display_dispatch(d)>=0);
    enum { W=660,H=430,N=W*H*4 };
    int left=20,right=20,top_margin=20,bottom=20;
    if (!strcmp(argv[1],"geometry-offset")) { left=7; right=35; top_margin=13; bottom=41; }
    if (!strcmp(argv[1],"geometry-wide")) { left=51; right=29; top_margin=9; bottom=33; }
    int w=W-left-right,h=H-top_margin-bottom;
    int fd=memfd_create("frame-test",MFD_CLOEXEC);
    assert(fd>=0 && ftruncate(fd,N)==0);
    uint32_t *pixels=mmap(NULL,N,PROT_WRITE,MAP_SHARED,fd,0);
    assert(pixels!=MAP_FAILED);
    for(int y=0;y<H;y++) for(int x=0;x<W;x++)
        pixels[y*W+x]=(x>=left && x<W-right && y>=top_margin && y<H-bottom)?0xffffffff:0;
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,N);
    struct wl_buffer *buf=wl_shm_pool_create_buffer(pool,0,W,H,4*W,WL_SHM_FORMAT_ARGB8888);
    if(gtk || strstr(argv[1], "geometry"))
        xdg_surface_set_window_geometry(xdg,left,top_margin,w,h);
    if(!strcmp(argv[1],"input")) {
        struct wl_region *reg=wl_compositor_create_region(comp);
        wl_region_add(reg,left,top_margin,w,h);
        wl_surface_set_input_region(surface,reg);
        wl_region_destroy(reg);
    }
    wl_surface_attach(surface,buf,0,0);
    wl_surface_damage(surface,0,0,W,H);
    wl_surface_commit(surface);
    while(wl_display_dispatch(d)>=0) {}
}
