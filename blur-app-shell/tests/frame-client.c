// Synthetic Wayland client. All modes use identical pixels, only metadata varies.
#define _GNU_SOURCE
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include "xdg-shell.h"

static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static int ready;
static void global(void *data, struct wl_registry *r, uint32_t n, const char *s, uint32_t v) {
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
    xdg_toplevel_set_app_id(top,argv[1]);
    wl_surface_commit(surface);
    while(!ready) assert(wl_display_dispatch(d)>=0);
    enum { W=660,H=430,M=20,N=W*H*4 };
    int fd=memfd_create("frame-test",MFD_CLOEXEC);
    assert(fd>=0 && ftruncate(fd,N)==0);
    uint32_t *pixels=mmap(NULL,N,PROT_WRITE,MAP_SHARED,fd,0);
    assert(pixels!=MAP_FAILED);
    for(int y=0;y<H;y++) for(int x=0;x<W;x++)
        pixels[y*W+x]=(x>=M && x<W-M && y>=M && y<H-M)?0xffffffff:0;
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,N);
    struct wl_buffer *buf=wl_shm_pool_create_buffer(pool,0,W,H,4*W,WL_SHM_FORMAT_ARGB8888);
    if(!strcmp(argv[1],"geometry"))
        xdg_surface_set_window_geometry(xdg,M,M,W-2*M,H-2*M);
    if(!strcmp(argv[1],"input")) {
        struct wl_region *reg=wl_compositor_create_region(comp);
        wl_region_add(reg,M,M,W-2*M,H-2*M);
        wl_surface_set_input_region(surface,reg);
        wl_region_destroy(reg);
    }
    wl_surface_attach(surface,buf,0,0);
    wl_surface_damage(surface,0,0,W,H);
    wl_surface_commit(surface);
    while(wl_display_dispatch(d)>=0) {}
}
