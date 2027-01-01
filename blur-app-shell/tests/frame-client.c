// Synthetic Wayland client. Transparent margins may disagree with protocol hints.
#define _GNU_SOURCE
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include "xdg-shell.h"
#include "xdg-dialog.h"
#include "xdg-decoration.h"

static struct zxdg_decoration_manager_v1 *decorations;
static uint32_t configured_mode;
static void mode_changed(void *data,struct zxdg_toplevel_decoration_v1 *obj,uint32_t mode) {
    assert(mode==*(uint32_t *)data);
    configured_mode=mode;
}

static struct xdg_wm_dialog_v1 *dialogs;

static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static int ready, configured_w, configured_h;
static void toplevel_size(void *data, struct xdg_toplevel *t, int32_t w, int32_t h, struct wl_array *states) {
    configured_w=w;
    configured_h=h;
}
static void global(void *data, struct wl_registry *r, uint32_t n, const char *s, uint32_t v) {
    if (!strcmp(s,"zxdg_decoration_manager_v1"))
        decorations=wl_registry_bind(r,n,&zxdg_decoration_manager_v1_interface,1);
    if (!strcmp(s,"xdg_wm_dialog_v1"))
        dialogs=wl_registry_bind(r,n,&xdg_wm_dialog_v1_interface,1);
    if (!strcmp(s,"wl_compositor")) comp=wl_registry_bind(r,n,&wl_compositor_interface,3);
    if (!strcmp(s,"wl_shm")) shm=wl_registry_bind(r,n,&wl_shm_interface,1);
    if (!strcmp(s,"xdg_wm_base")) shell=wl_registry_bind(r,n,&xdg_wm_base_interface,1);
}
static void configure(void *data, struct xdg_surface *s, uint32_t serial) {
    xdg_surface_ack_configure(s,serial);
    if (data && ready) wl_surface_commit(data);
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
    int controls=!strncmp(argv[1],"controls-",9);
    const char *profile=controls ? getenv("TEST_CONTROLS_APP") : NULL;
    if (!profile) profile="chatgpt";
    int flclash=controls && !strcmp(profile,"com.follow.clash");
    int frameless=controls && (flclash || !strcmp(profile,"wechat") || !strcmp(profile,"wemeetapp"));
    const char *state=controls ? argv[1]+9 : argv[1];
    int cover=!strcmp(state,"maximized") || !strcmp(state,"fullscreen");
    xdg_surface_add_listener(xdg,&xl,cover ? surface : NULL);
    struct xdg_toplevel *top=xdg_surface_get_toplevel(xdg);
    const struct xdg_toplevel_listener tl={.configure=toplevel_size};
    if (cover) xdg_toplevel_add_listener(top,&tl,NULL);
    uint32_t requested=0;
    const struct zxdg_toplevel_decoration_v1_listener dl={.configure=mode_changed};
    int probe=!strncmp(argv[1],"check-",6);
    int use_default=!strcmp(argv[1],"check-default");
    int splash=!strcmp(argv[1],"check-splash") || use_default;
    int dialog=!strcmp(argv[1],"check-dialog");
    if ((controls && !frameless) || probe || !strcmp(argv[1],"wl-csd") || !strcmp(argv[1],"wl-ssd")) {
        assert(decorations);
        struct zxdg_toplevel_decoration_v1 *dec=
            zxdg_decoration_manager_v1_get_toplevel_decoration(decorations,top);
        requested=probe || !strcmp(argv[1],"wl-ssd") ? ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE
                                          : ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE;
        zxdg_toplevel_decoration_v1_add_listener(dec,&dl,&requested);
        if (!use_default) zxdg_toplevel_decoration_v1_set_mode(dec,requested);
        if (splash) requested=ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE;
    }
    // Generate an app ID that could not have been known at build time.
    char app_id[80];
    snprintf(app_id, sizeof app_id, "org.example.FrameTest.%ld", (long)getpid());
    if (!strcmp(argv[1], "wl-splash"))
        strcpy(app_id,"org.example.Product.SplashScreen");
    if (!strcmp(argv[1], "wl-welcome"))
        xdg_toplevel_set_title(top, "Example - 欢迎页");
    if (splash || dialog) xdg_toplevel_set_title(top, "Example - Splash Screen");
    if (!strcmp(argv[1], "wl-document") || !strcmp(argv[1],"check-main"))
        xdg_toplevel_set_title(top, "Splash Screen.md - Editor");
    if (controls) {
        snprintf(app_id,sizeof app_id,"%s",profile);
        if (!strcmp(profile,"com.rokartur.rscode")) {
            xdg_toplevel_set_min_size(top,400,270);
            xdg_toplevel_set_max_size(top,16384,16384);
        } else if (flclash) {
            xdg_toplevel_set_min_size(top,380,400);
        } else if (frameless) {
            xdg_toplevel_set_min_size(top,!strcmp(profile,"wechat")?800:377,500);
        } else xdg_toplevel_set_min_size(top,480,600);
    }
    xdg_toplevel_set_app_id(top, app_id);
    int fixed = !strcmp(argv[1], "fixed") || !strcmp(argv[1], "fixed-geometry");
    int gtk = !strcmp(argv[1], "gtk-main");
    int modal = dialog || !strncmp(argv[1], "modal", 5);
    if (!strcmp(state,"maximized")) xdg_toplevel_set_maximized(top);
    if (!strcmp(state,"fullscreen")) xdg_toplevel_set_fullscreen(top,NULL);
    if (fixed) {
        xdg_toplevel_set_min_size(top,620,390);
        xdg_toplevel_set_max_size(top,620,390);
    }
    if (gtk) xdg_toplevel_set_min_size(top,300,180);
    if (modal || gtk || !strncmp(argv[1], "nonmodal", 8)) {
        assert(dialogs);
        struct xdg_dialog_v1 *dialog=xdg_wm_dialog_v1_get_xdg_dialog(dialogs, top);
        if (modal) xdg_dialog_v1_set_modal(dialog);
    }
    wl_surface_commit(surface);
    while(!ready) assert(wl_display_dispatch(d)>=0);
    const char *mode=argv[1];
    // Commit the initial size and acknowledge subsequent state changes.
    int W=cover?configured_w:660,H=cover?configured_h:430;
    if (controls && !cover) { W=900; H=680; }
    assert(W>0 && H>0);
    int scale=strstr(mode,"hidpi")?2:1;
    int N=W*H*4*scale*scale;
    wl_surface_set_buffer_scale(surface,scale);
    int left=20,right=20,top_margin=20,bottom=20;
    if (!strcmp(argv[1],"geometry-offset")) { left=7; right=35; top_margin=13; bottom=41; }
    if (!strcmp(argv[1],"geometry-wide")) { left=51; right=29; top_margin=9; bottom=33; }
    if (!strcmp(mode,"halo-offset") || !strcmp(mode,"halo-hidpi")) {
        left=7; right=35; top_margin=13; bottom=41;
    }
    int inset_square = !strcmp(mode,"inset-square") || !strcmp(mode,"inset-square-hidpi");
    if (!strcmp(mode,"alpha-solid") || !strcmp(mode,"opaque-understated") || inset_square)
        left=right=top_margin=bottom=0;
    int solid=cover || !strncmp(mode,"popup",5) || !strcmp(mode,"plain") || !strcmp(mode,"wl-document") ||
              !strcmp(mode,"wl-csd") || !strcmp(mode,"wl-ssd");
    if (solid) left=right=top_margin=bottom=0;
    if (!strcmp(mode,"input-thin")) { left=1; right=3; top_margin=2; bottom=1; }
    if (!strcmp(mode,"input-subtract") || !strcmp(mode,"geometry-one")) {
        left=right=top_margin=0;
        bottom=11;
    }
    if (!strcmp(mode,"modal-hidpi-border"))
        left=right=top_margin=bottom=1;
    int w=W-left-right,h=H-top_margin-bottom;
    int fd=memfd_create("frame-test",MFD_CLOEXEC);
    assert(fd>=0 && ftruncate(fd,N)==0);
    uint32_t *pixels=mmap(NULL,N,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
    assert(pixels!=MAP_FAILED);
    int rounded=!strncmp(mode,"modal-round",11) ||
                !strcmp(mode,"modal-gains-shadow") || !strcmp(mode,"modal-loses-shadow");
    int halo=!strncmp(mode,"halo-",5) || !strcmp(mode,"modal-shadow") ||
             !strcmp(mode,"modal-round-shadow") || !strcmp(mode,"modal-loses-shadow") ||
             !strcmp(mode,"modal-hidpi-border");
    for(int y=0;y<H*scale;y++) for(int x=0;x<W*scale;x++) {
        int inside=x>=left*scale && x<(W-right)*scale &&
                   y>=top_margin*scale && y<(H-bottom)*scale;
        // Warp's one-logical-pixel frame stops short of each corner.
        // The solid terminal background immediately inside it stays square.
        if (inset_square) {
            int dx = x < W*scale/2 ? x : W*scale-1-x;
            int dy = y < H*scale/2 ? y : H*scale-1-y;
            if ((dx < scale && dy < 6*scale) || (dy < scale && dx < 6*scale))
                inside=0;
        }
        if (rounded && inside) {
            int dx=7-2*((x<W/2?x:W-1-x)-left);
            int dy=7-2*((y<H/2?y:H-1-y)-top_margin);
            if(dx>0 && dy>0 && dx*dx+dy*dy>64) inside=0;
        }
        pixels[y*W*scale+x]=inside?0xffffffff:(halo?0x30000000:0);
        if (controls && inside && y>=top_margin && y<top_margin+36)
            pixels[y*W*scale+x]=0xffd0e0f0 - 0x010201*(y-top_margin);
    }
    // Distinctive native strokes must disappear under the overlay. A blank
    // title bar cannot distinguish a replacement from a transparent tint.
    if (controls) {
        int pitch=flclash || !strcmp(profile,"com.rokartur.rscode") ? 46 :
                  !strcmp(profile,"wechat") ? 44 : 32;
        int center=top_margin+(!strcmp(profile,"wemeetapp") ? 12 :
                   pitch==44 || flclash ? 16 : 18);
        for (int n=0;n<3;n++) {
            int cx=W-right-pitch/2-n*pitch;
            for (int y=-5;y<=5;y++) for (int x=-5;x<=5;x++) {
                int mark=n==0 ? abs(x)==abs(y) : n==1 ? abs(x)==5 || abs(y)==5 : y==4;
                if (mark) pixels[(center+y)*W+cx+x]=0xffff00ff;
            }
        }
    }
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,N);
    struct wl_buffer *buf=wl_shm_pool_create_buffer(pool,0,W*scale,H*scale,4*W*scale,
        solid?WL_SHM_FORMAT_XRGB8888:WL_SHM_FORMAT_ARGB8888);
    if(controls || gtk || strstr(argv[1], "geometry"))
        xdg_surface_set_window_geometry(xdg,left,top_margin,w,h);
    // Partial frame extents still include ten pixels of transparent margin.
    if (!strcmp(mode,"geometry-partial"))
        xdg_surface_set_window_geometry(xdg,10,10,W-20,H-20);
    // Some toolkits report the entire buffer as the window, including padding.
    if (!strncmp(mode,"input-",6) || !strcmp(mode,"opaque-inset") || !strcmp(mode,"alpha-full"))
        xdg_surface_set_window_geometry(xdg,0,0,W,H);
    if (!strncmp(mode,"input",5) || !strcmp(mode,"geometry-union") || !strcmp(mode,"opaque-inset")) {
        struct wl_region *reg=wl_compositor_create_region(comp);
        if (!strcmp(mode,"input-subtract")) {
            wl_region_add(reg,0,0,W,H);
            wl_region_subtract(reg,0,H-bottom,W,bottom);
        } else if (!strcmp(mode,"input-split") || !strcmp(mode,"geometry-union")) {
            wl_region_add(reg,left,top_margin,w,h/2);
            wl_region_add(reg,left,top_margin+h/2,w,h-h/2);
        } else {
            wl_region_add(reg,left,top_margin,w,h);
        }
        if (!strcmp(mode,"opaque-inset") || !strcmp(mode,"geometry-union"))
            wl_surface_set_opaque_region(surface,reg);
        if (strcmp(mode,"opaque-inset")) wl_surface_set_input_region(surface,reg);
        wl_region_destroy(reg);
    }
    if (!strcmp(mode,"opaque-understated")) {
        struct wl_region *reg=wl_compositor_create_region(comp);
        wl_region_add(reg,5,5,W-10,H-10);
        wl_surface_set_opaque_region(surface,reg);
        wl_region_destroy(reg);
    }
    // A mapped window may submit a transparent placeholder before the UI.
    if (!strcmp(mode,"late-body")) {
        int empty_fd=memfd_create("initial-transparent",MFD_CLOEXEC);
        assert(empty_fd>=0 && ftruncate(empty_fd,N)==0);
        struct wl_shm_pool *empty_pool=wl_shm_create_pool(shm,empty_fd,N);
        struct wl_buffer *empty=wl_shm_pool_create_buffer(empty_pool,0,W,H,4*W,WL_SHM_FORMAT_ARGB8888);
        wl_surface_attach(surface,empty,0,0);
        wl_surface_damage(surface,0,0,W,H);
        wl_surface_commit(surface);
        wl_display_roundtrip(d);
        usleep(250000);
    }
    wl_surface_attach(surface,buf,0,0);
    wl_surface_damage(surface,0,0,W,H);
    wl_surface_commit(surface);
    if (probe) {
        assert(wl_display_roundtrip(d)>=0 && configured_mode==requested);
        printf("%s mode=%u\n",mode,configured_mode);
        if (splash) {
            requested=ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE;
            xdg_toplevel_set_title(top,"Editor");
            wl_surface_commit(surface);
            assert(wl_display_roundtrip(d)>=0 && configured_mode==requested);
            printf("restored mode=%u\n",configured_mode);
        }
        wl_display_disconnect(d);
        return 0;
    }
    // A user switching focus or appearance may change only edge alpha.
    if (!strcmp(mode,"modal-gains-shadow") || !strcmp(mode,"modal-loses-shadow")) {
        wl_display_roundtrip(d);
        usleep(420000);
        int f=memfd_create("changed-shadow",MFD_CLOEXEC);
        assert(f>=0 && ftruncate(f,N)==0);
        uint32_t *px=mmap(NULL,N,PROT_WRITE,MAP_SHARED,f,0);
        assert(px!=MAP_FAILED);
        for (int i=0;i<W*H;i++)
            px[i]=pixels[i]==0xffffffff ? 0xffffffff :
                (!strcmp(mode,"modal-gains-shadow")?0x30000000:0);
        struct wl_shm_pool *pp=wl_shm_create_pool(shm,f,N);
        struct wl_buffer *pb=wl_shm_pool_create_buffer(pp,0,W,H,W*4,WL_SHM_FORMAT_ARGB8888);
        wl_surface_attach(surface,pb,0,0);
        wl_surface_damage(surface,0,0,W,H);
        wl_surface_commit(surface);
    }
    // Real xdg_popup over a white parent. Equal geometry and padding,
    // only one paints a low-alpha native shadow in the margin.
    if (!strncmp(mode,"popup",5)) {
        wl_display_roundtrip(d);
        struct wl_surface *child=wl_compositor_create_surface(comp);
        struct xdg_surface *cs=xdg_wm_base_get_xdg_surface(shell,child);
        xdg_surface_add_listener(cs,&xl,NULL);
        struct xdg_positioner *pos=xdg_wm_base_create_positioner(shell);
        enum { A=220, B=140, P=20, U=A+2*P, V=B+2*P };
        xdg_positioner_set_size(pos,A,B);
        xdg_positioner_set_anchor_rect(pos,W/2-1,H/2-1,2,2);
        xdg_surface_get_popup(cs,xdg,pos);
        ready=0;
        wl_surface_commit(child);
        while(!ready) assert(wl_display_dispatch(d)>=0);
        int f=memfd_create("popup-test",MFD_CLOEXEC);
        assert(f>=0 && ftruncate(f,U*V*4)==0);
        uint32_t *px=mmap(NULL,U*V*4,PROT_WRITE,MAP_SHARED,f,0);
        assert(px!=MAP_FAILED);
        uint32_t outside=strstr(mode,"shadow")?0x30000000:0;
        uint32_t fill=!strcmp(mode,"popup-white")?0xffffffff:0xffff0000;
        // A self-drawn radius smaller than the theme must survive. No hints.
        int radius=strstr(mode,"wide")?12:(strstr(mode,"round")?4:0);
        for (int y=0;y<V;y++) for(int x=0;x<U;x++) {
            int i=(x<U/2 ? x : U-1-x)-P, j=(y<V/2 ? y : V-1-y)-P;
            int dx=2*(radius-i)-1, dy=2*(radius-j)-1;
            int corner=dx>0 && dy>0 && dx*dx+dy*dy>4*radius*radius;
            px[y*U+x]=i>=0 && j>=0 && !corner ? fill : outside;
        }
        struct wl_shm_pool *pp=wl_shm_create_pool(shm,f,U*V*4);
        struct wl_buffer *pb=wl_shm_pool_create_buffer(pp,0,U,V,U*4,WL_SHM_FORMAT_ARGB8888);
        xdg_surface_set_window_geometry(cs,P,P,A,B);
        wl_surface_attach(child,pb,0,0);
        wl_surface_damage(child,0,0,U,V);
        wl_surface_commit(child);
    }
    while(wl_display_dispatch(d)>=0) {}
}
