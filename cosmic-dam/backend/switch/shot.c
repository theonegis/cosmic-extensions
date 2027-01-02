// One-shot COSMIC window or output capture. Never read window titles.
#define _GNU_SOURCE
#include <poll.h>
#include <stdlib.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <sys/mman.h>
#include <png.h>
#include <wayland-client.h>
#include <focus.h>
#include "ext-workspace-v1.h"
#include "ext-foreign-toplevel-list-v1.h"
#include "cosmic-toplevel-info-unstable-v1.h"
#include "ext-image-capture-source-v1.h"
#include "ext-image-copy-capture-v1.h"

static struct wl_display *display;
static struct wl_shm *shm;
static struct wl_output *first;
static struct ext_workspace_manager_v1 *workspaces;
static struct ext_foreign_toplevel_list_v1 *list;
static struct zcosmic_toplevel_info_v1 *info;
static struct ext_image_copy_capture_manager_v1 *copy;
static struct ext_foreign_toplevel_image_capture_source_manager_v1 *wins;
static struct ext_output_image_capture_source_manager_v1 *screens;
static uint32_t width,height,fmt=UINT32_MAX,transform;
static int state, workspace_ready;
struct space {
    struct ext_workspace_handle_v1 *handle;
    int active;
    struct space *next;
};
struct membership {
    struct space *space;
    struct membership *next;
};
struct window {
    struct ext_foreign_toplevel_handle_v1 *handle;
    struct wl_output *output;
    int active,closed,received,minimized,sticky;
    const char *app_id;
    struct membership *spaces;
    struct window *next;
};
// In calibration mode select a single visible app window, never the settings
// window merely because it has keyboard focus. No titles or output fallback.
static char **wanted;
static int matches;
static struct window *windows;
static struct space *spaces;

static void die(const char *msg) {
    fprintf(stderr,"%s\n",msg);
    exit(1);
}

static void membership(struct window *w, void *handle, int enter) {
    struct space *s=spaces;
    while (s && s->handle!=handle) s=s->next;
    if (!s) return;
    struct membership **p=&w->spaces;
    while (*p && (*p)->space!=s) p=&(*p)->next;
    if (enter && !*p) {
        *p=calloc(1,sizeof(**p));
        if (!*p) die("out of memory");
        (*p)->space=s;
    } else if (!enter && *p) {
        struct membership *old=*p;
        *p=old->next;
        free(old);
    }
}

static int on_active_workspace(const struct window *w) {
    for (struct membership *m=w->spaces;m;m=m->next)
        if (m->space->active) return 1;
    return 0;
}

static struct window *focused(void) {
    struct dam_focus choice={0};
    for (struct window *w=windows;w;w=w->next) {
        if (w->closed) continue;
        dam_focus_add(&choice,w,w->received,w->active,w->minimized,w->sticky,on_active_workspace(w));
    }
    return dam_focus_result(choice,workspace_ready);
}

static struct window *selected(void) {
    if (!wanted) return focused();
    struct window *found=NULL;
    matches=0;
    if (!workspace_ready) return NULL;
    for (struct window *w=windows;w;w=w->next) {
        if (!w->app_id || w->closed || !w->received || w->minimized ||
            (!w->sticky && !on_active_workspace(w))) continue;
        matches++;
        found=w;
    }
    return matches==1 ? found : NULL;
}

static int event(const void *,void *,uint32_t,const struct wl_message *,union wl_argument *);
static void watch(void *obj,void *data) {
    if (!obj || wl_proxy_add_dispatcher(obj,event,data,NULL)) die("Failed to subscribe");
}

static int event(const void *ctx,void *target,uint32_t op,const struct wl_message *msg,union wl_argument *a) {
    const char *name=msg->name;
    if (target==workspaces) {
        if (!strcmp(name,"workspace")) {
            struct space *s=calloc(1,sizeof(*s));
            if (!s) die("out of memory");
            s->handle=(void *)a[0].o;
            s->next=spaces;
            spaces=s;
            watch(s->handle,s);
        } else if (!strcmp(name,"workspace_group")) watch(a[0].o,NULL);
        else if (!strcmp(name,"done")) workspace_ready=1;
        else if (!strcmp(name,"finished")) die("Workspace manager stopped");
    } else if (!strcmp(wl_proxy_get_class(target),"ext_workspace_handle_v1")) {
        struct space *s=(void *)ctx;
        if (!strcmp(name,"state")) {
            s->active=!!(a[0].u & EXT_WORKSPACE_HANDLE_V1_STATE_ACTIVE);
            workspace_ready=0;
        } else if (!strcmp(name,"removed")) {
            s->active=0;
            s->handle=NULL;
            workspace_ready=0;
        }
    } else if (target==list && !strcmp(name,"toplevel")) {
        struct window *w=calloc(1,sizeof(*w));
        if (!w) die("out of memory");
        w->next=windows;
        windows=w;
        w->handle=(void *)a[0].o;
        watch(w->handle,w);
        watch(zcosmic_toplevel_info_v1_get_cosmic_toplevel(info,w->handle),w);
    } else if (ctx) {
        struct window *w=(void *)ctx;
        if (wanted && !strcmp(name,"app_id")) {
            w->app_id=NULL;
            for (char **arg=wanted; *arg; ++arg)
                if (a[0].s && **arg && !strcasecmp(a[0].s,*arg)) w->app_id=*arg;
        } else if (!strcmp(name,"state")) {
            uint32_t *s;
            w->received=1;
            w->active=w->minimized=w->sticky=0;
            wl_array_for_each(s,a[0].a) {
                if (*s==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_ACTIVATED) w->active=1;
                if (*s==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_MINIMIZED) w->minimized=1;
                if (*s==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_STICKY) w->sticky=1;
            }
        } else if (!strcmp(name,"ext_workspace_enter")) membership(w,a[0].o,1);
        else if (!strcmp(name,"ext_workspace_leave")) membership(w,a[0].o,0);
        else if (!strcmp(name,"closed")) w->closed=1;
        else if (!strcmp(name,"output_enter") && !w->output) w->output=(void *)a[0].o;
        else if (!strcmp(name,"output_leave") && w->output==(void *)a[0].o) w->output=NULL;
    } else if (!strcmp(name,"buffer_size")) {
        width=a[0].u;
        height=a[1].u;
    } else if (!strcmp(name,"shm_format")) {
        uint32_t f=a[0].u;
        if (f==WL_SHM_FORMAT_ARGB8888 || f==WL_SHM_FORMAT_XRGB8888 ||
            f==WL_SHM_FORMAT_ABGR8888 || f==WL_SHM_FORMAT_XBGR8888)
            if (fmt==UINT32_MAX || f==WL_SHM_FORMAT_ARGB8888) fmt=f;
    } else if (!strcmp(name,"stopped") || !strcmp(name,"failed")) state=-1;
    else if (!strcmp(name,"ready")) state=1;
    else if (!strcmp(name,"transform")) transform=a[0].u;
    return 0;
}

static void global(void *data,struct wl_registry *r,uint32_t id,const char *name,uint32_t version) {
#define BIND(var,iface,v) if(!strcmp(name,iface##_interface.name)&&version>=v){var=wl_registry_bind(r,id,&iface##_interface,v);return;}
    BIND(shm,wl_shm,1)
    BIND(workspaces,ext_workspace_manager_v1,1)
    BIND(info,zcosmic_toplevel_info_v1,3)
    BIND(list,ext_foreign_toplevel_list_v1,1)
    BIND(copy,ext_image_copy_capture_manager_v1,1)
    BIND(wins,ext_foreign_toplevel_image_capture_source_manager_v1,1)
    BIND(screens,ext_output_image_capture_source_manager_v1,1)
    if (!first) { BIND(first,wl_output,1) }
    if (!strcmp(name,"wl_output")) wl_registry_bind(r,id,&wl_output_interface,1);
}
static void removed(void *d,struct wl_registry *r,uint32_t id) {}
static void sync_display(void) {
    if (wl_display_roundtrip(display)<0) die("Wayland error");
}

static struct window *snapshot(void) {
    display=wl_display_connect(NULL);
    if (!display) die("No display");
    struct wl_registry *registry=wl_display_get_registry(display);
    const struct wl_registry_listener listener={global,removed};
    wl_registry_add_listener(registry,&listener,NULL);
    sync_display();
    if (!first || !shm || !list || !info || !wins || (!wanted && !screens) || !copy)
        die("Required protocol unavailable");
    if (workspaces) watch(workspaces,NULL);
    watch(list,NULL);
    watch(info,NULL);
    sync_display();
    sync_display();
    // A compositor frame may defer the initial window state. Wait only
    // for pending events, with a bounded timeout during this invocation.
    struct pollfd fd={.fd=wl_display_get_fd(display),.events=POLLIN};
    for (int i=0;workspaces && i<15 && !selected();i++) {
        // An idle COSMIC may only flush deferred properties on a new sync.
        if (poll(&fd,1,20)<0) die("Wayland wait failed");
        sync_display();
    }
    return selected();
}

int main(int argc,char **argv) {
    int check=argc==2 && !strcmp(argv[1],"--check-focus");
    if (argc>=3 && !strcmp(argv[1],"--titlebar")) wanted=argv+2;
    if (!wanted && !check && (argc!=3 || (strcmp(argv[1],"screen") && strcmp(argv[1],"window"))))
        die("usage: cosmic-quickshot screen|window FILE or --check-focus or --titlebar APP_ID [ALIAS ...]");
    alarm(10);
    struct window *active=snapshot();
    if (check) {
        int count=0, candidates=0, pending=0, current=0;
        for (struct space *s=spaces;s;s=s->next) current+=s->active;
        for (struct window *w=windows;w;w=w->next) {
            if (w->closed) continue;
            pending+=!w->received;
            count+=w->active;
            candidates+=w->received && dam_focus_eligible(w->active,w->minimized,w->sticky,on_active_workspace(w));
        }
        printf("active_workspaces=%d activated=%d eligible=%d pending=%d unique=%d\n",
               current,count,candidates,pending,!!active);
        return active ? 0 : 1;
    }
    if (wanted && !active) return matches>1 ? 4 : 3;
    const char *target_id=wanted ? active->app_id : NULL;
    int win=wanted || !strcmp(argv[1],"window");
    if (win && !active) die("No unique focused window on an active workspace");
    struct ext_image_capture_source_v1 *src=win ?
        ext_foreign_toplevel_image_capture_source_manager_v1_create_source(wins,active->handle):
        ext_output_image_capture_source_manager_v1_create_source(screens,active && active->output ? active->output:first);
    struct ext_image_copy_capture_session_v1 *session=ext_image_copy_capture_manager_v1_create_session(copy,src,0);
    watch(session,NULL);
    sync_display();
    if (state<0 || !width || !height || width>16384 || height>16384 || fmt==UINT32_MAX)
        die("Invalid buffer");
    if (win && active!=selected()) die("Window focus changed before capture");
    const uint32_t W=width,H=height,F=fmt;
    size_t n=(size_t)W*H*4;
    int fd=memfd_create("quickshot",MFD_CLOEXEC);
    if (fd<0 || ftruncate(fd,n)) die("Cannot allocate buffer");
    unsigned char *buf=mmap(NULL,n,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
    if (buf==MAP_FAILED) die("Cannot map buffer");
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,n);
    struct wl_buffer *buffer=wl_shm_pool_create_buffer(pool,0,W,H,W*4,F);
    wl_shm_pool_destroy(pool);
    close(fd);
    struct ext_image_copy_capture_frame_v1 *frame=ext_image_copy_capture_session_v1_create_frame(session);
    watch(frame,NULL);
    ext_image_copy_capture_frame_v1_attach_buffer(frame,buffer);
    ext_image_copy_capture_frame_v1_damage_buffer(frame,0,0,W,H);
    ext_image_copy_capture_frame_v1_capture(frame);
    while (!state) if (wl_display_dispatch(display)<0) die("Capture failed");
    if (state<0) die("Capture rejected");
    if (win && active!=selected()) die("Window focus changed during capture");
    alarm(0);

    int bgr=F==WL_SHM_FORMAT_XRGB8888 || F==WL_SHM_FORMAT_ARGB8888;
    int alpha=F==WL_SHM_FORMAT_ARGB8888 || F==WL_SHM_FORMAT_ABGR8888;
    if (wanted) {
        if (active->app_id!=target_id || transform || width!=W || height!=H || fmt!=F) die("Window changed");
        // Only send the top right grayscale strip over a private pipe.
        unsigned w=W<512?W:512, h=H<144?H:144;
        printf("%s\n%u %u\n",active->app_id,w,h);
        for (unsigned y=0;y<h;++y) for (unsigned x=W-w;x<W;++x) {
            unsigned char *p=buf+4*((size_t)y*W+x);
            unsigned gray=(77*p[bgr?2:0]+150*p[1]+29*p[bgr?0:2])>>8;
            if (alpha && p[3]<255) gray=p[3] ? (gray*255u/p[3]) : 127;
            putchar(gray>255?255:gray);
        }
        return fflush(stdout)!=0;
    }
    png_image img={.version=PNG_IMAGE_VERSION,.width=(transform&1)?H:W,
                   .height=(transform&1)?W:H,.format=PNG_FORMAT_RGBA};
    unsigned char *out=malloc(n);
    if (!out) die("Out of memory");
    for (uint32_t y=0;y<H;y++) for (uint32_t x=0;x<W;x++) {
        uint32_t u=(transform&4)?W-1-x:x,v=y,dx=u,dy=v;
        switch (transform&3) {
            case 1: dx=v;dy=W-1-u;break;
            case 2: dx=W-1-u;dy=H-1-v;break;
            case 3: dx=H-1-v;dy=u;break;
        }
        unsigned char *p=buf+4*(y*W+x),*q=out+4*(dy*img.width+dx);
        q[3]=alpha?p[3]:255;
        for (int i=0;i<3;i++) {
            unsigned c=p[bgr?2-i:i];
            if (q[3] && q[3]<255) c=(c*255+q[3]/2)/q[3];
            q[i]=c>255?255:c;
        }
    }
    if (!png_image_write_to_file(&img,argv[2],0,out,0,NULL)) die(img.message);
    return 0;
}
