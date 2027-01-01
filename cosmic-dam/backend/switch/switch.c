// Track only Wayland handles in memory, without storing titles or keyboard input.
#include <wayland-client.h>
#include <poll.h>
#include <signal.h>
#include <sys/signalfd.h>
#include <unistd.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <focus.h>
#include "ext-workspace-v1.h"
#include "ext-foreign-toplevel-list-v1.h"
#include "cosmic-toplevel-info-unstable-v1.h"
#include "cosmic-toplevel-management-unstable-v1.h"

static struct ext_foreign_toplevel_list_v1 *list;
static struct zcosmic_toplevel_info_v1 *info;
static struct zcosmic_toplevel_manager_v1 *manager;
static struct wl_seat *seat;
static struct ext_workspace_manager_v1 *workspaces;
static uint32_t workspace_id;
static int workspace_ready;
static struct wl_list spaces, outputs;
struct monitor {
    struct wl_list link;
    uint32_t id;
    struct wl_output *output;
    struct ext_workspace_group_handle_v1 *group;
};
struct space {
    struct wl_list link;
    struct ext_workspace_handle_v1 *handle;
    struct ext_workspace_group_handle_v1 *group;
    uint32_t index;
    int active;
};
struct membership {
    struct wl_list link;
    struct ext_workspace_handle_v1 *handle;
};
struct window {
    int known, activated, fullscreen, pending, sticky, minimized;
    int maximized, was_maximized;
    struct space *origin, *destination;
    struct wl_list memberships;
    struct wl_list link;
    struct ext_foreign_toplevel_handle_v1 *handle;
    struct zcosmic_toplevel_handle_v1 *cosmic;
};
static struct wl_list windows;
static int can_activate, can_minimize, can_maximize;
static struct window *focused;

// Toplevel v3 can announce more than one workspace for the same window.
static int belongs(struct window *w, struct ext_workspace_handle_v1 *handle) {
    struct membership *m;
    wl_list_for_each(m,&w->memberships,link)
        if (m->handle==handle) return 1;
    return 0;
}
static void enter(struct window *w, struct ext_workspace_handle_v1 *handle) {
    if (!handle || belongs(w,handle)) return;
    struct membership *m=calloc(1,sizeof(*m));
    if (!m) exit(1);
    m->handle=handle;
    wl_list_insert(&w->memberships,&m->link);
}
static void leave(struct window *w, struct ext_workspace_handle_v1 *handle) {
    struct membership *m,*next;
    wl_list_for_each_safe(m,next,&w->memberships,link) {
        if (handle && m->handle!=handle) continue;
        wl_list_remove(&m->link);
        free(m);
    }
}
// Each monitor may have its own active workspace. Prefer the focused
// window's active workspace. Never guess across monitors on missing data.
static struct space *current_space(void) {
    struct space *s,*only=NULL,*match=NULL;
    int count=0;
    wl_list_for_each(s,&spaces,link) {
        if (!s->active) continue;
        only=s;
        count++;
        if (focused && belongs(focused,s->handle)) {
            if (match) return NULL;
            match=s;
        }
    }
    return count==1 ? only : match;
}
static struct space *space_for(struct ext_workspace_handle_v1 *handle) {
    struct space *s;
    wl_list_for_each(s,&spaces,link) if (s->handle==handle) return s;
    return NULL;
}

static struct wl_output *output_for(struct space *s) {
    struct monitor *m;
    wl_list_for_each(m,&outputs,link) if (s->group && m->group==s->group) return m->output;
    return NULL;
}

// Only the trailing empty space is COSMIC's dynamic slot. Never borrow a
// numbered gap or an empty workspace belonging to a different monitor.
static struct space *empty_tail(struct space *from) {
    struct space *s,*last=NULL;
    wl_list_for_each(s,&spaces,link) {
        if (s->group!=from->group) continue;
        if (!s->index) return NULL;
        if (!last || s->index>last->index) last=s;
    }
    if (!last || last==from) return NULL;
    struct window *w;
    wl_list_for_each(w,&windows,link)
        if (w->destination==last || (!w->sticky && belongs(w,last->handle))) return NULL;
    return last;
}

static void track_fullscreen(struct window *w, int full, int maximized) {
    // COSMIC omits fullscreen and maximized flags while minimized.
    if (w->minimized) return;
    if (full!=w->fullscreen) {
        if (full) w->was_maximized=w->maximized;
        w->fullscreen=full;
        w->pending=full || w->destination!=NULL;
    }
    if (!full) w->maximized=maximized;
}

// Use workspace identities, not indices: dynamic desktops can disappear and
// renumber while a window is fullscreen. Reserve the destination until the
// compositor publishes the move, so simultaneous requests never share it.
static void arrange_fullscreen(void) {
    if (zcosmic_toplevel_manager_v1_get_version(manager)<4) return;
    struct window *w;
    wl_list_for_each(w,&windows,link) {
        if (!w->pending || w->minimized || w->sticky || wl_list_length(&w->memberships)!=1) continue;
        struct membership *m=wl_container_of(w->memberships.next,m,link);
        struct space *from=space_for(m->handle);
        if (!from || !from->group) continue;
        struct wl_output *output=output_for(from);
        if (!output) continue;
        struct space *to;
        if (w->fullscreen) {
            to=empty_tail(from);
            if (!to) continue;
            w->origin=from;
            w->destination=to;
        } else {
            to=w->origin;
            w->origin=NULL;
            w->pending=0;
            int returning=from==w->destination;
            w->destination=NULL;
            if (!returning || !to || from->group!=to->group) continue;
            struct window *other;
            int busy=0;
            wl_list_for_each(other,&windows,link)
                if (other->fullscreen && belongs(other,to->handle)) busy=1;
            if (busy) continue;
        }
        w->pending=0;
        zcosmic_toplevel_manager_v1_move_to_ext_workspace(manager,w->cosmic,to->handle,output);
        // Moving a window drops the maximized state COSMIC just restored.
        // Requests on the same connection run in order, before activation.
        if (!w->fullscreen && w->was_maximized && can_maximize)
            zcosmic_toplevel_manager_v1_set_maximized(manager,w->cosmic);
        if (w==focused && from->active)
            zcosmic_toplevel_manager_v1_activate(manager,w->cosmic,seat);
    }
}

// Preserve the global ordering when switching workspaces or moving windows.
static struct window *cycle_window(int reverse) {
    struct space *s=current_space();
    if (!s) return NULL;
    struct wl_list *start=focused && belongs(focused,s->handle) ? &focused->link : &windows;
    struct wl_list *link=start;
    for (;;) {
        link=reverse ? link->prev : link->next;
        if (link==start) return NULL;
        if (link==&windows) continue;
        struct window *w=wl_container_of(link,w,link);
        if (belongs(w,s->handle)) return w;
    }
}

// A swipe down must never fall back to another window, even on an empty workspace.
static struct window *minimize_target(void) {
    if (!can_minimize) return NULL;
    struct dam_focus choice={0};
    struct window *w;
    wl_list_for_each(w,&windows,link) {
        int here=0;
        struct space *s;
        wl_list_for_each(s,&spaces,link) {
            if (s->active && belongs(w,s->handle)) { here=1; break; }
        }
        dam_focus_add(&choice,w,w->known,w->activated,w->minimized,w->sticky,here);
    }
    return dam_focus_result(choice,workspace_ready);
}

static int check_cycle(void) {
    static struct window w[5]={0};
    static struct space a={.active=1},b={0};
    a.handle=(void *)&a;
    b.handle=(void *)&b;
    wl_list_insert(&spaces,&a.link);
    wl_list_insert(&spaces,&b.link);
    if (cycle_window(0)) return 1;
    for (int i=0;i<5;i++) {
        wl_list_init(&w[i].memberships);
        wl_list_insert(windows.prev,&w[i].link);
        if (i<4) enter(&w[i],i==1 ? b.handle : a.handle);
    }
    for (int i=0;i<5;i++) w[i].known=1;
    w[0].activated=1;
    if (minimize_target()) return 1;
    can_minimize=1;
    if (minimize_target()) return 1; // no workspace done yet
    workspace_ready=1;
    focused=&w[1]; // hidden fullscreen state arrived last
    w[1].activated=1;
    if (minimize_target()!=&w[0]) return 1;
    w[0].activated=0;
    if (minimize_target()) return 1;
    w[1].sticky=1;
    if (minimize_target()!=&w[1]) return 1;
    w[1].sticky=0;
    b.active=1;
    w[0].activated=1;
    if (minimize_target()) return 1;
    w[1].minimized=1;
    if (minimize_target()!=&w[0]) return 1;
    w[2].known=0;
    if (minimize_target()) return 1;
    b.active=0;
    w[2].known=1;
    w[0].activated=w[1].activated=w[1].minimized=0;
    focused=&w[0];
    if (cycle_window(0)!=&w[2] || cycle_window(1)!=&w[3]) return 1;
    focused=&w[3];
    if (cycle_window(0)!=&w[0] || cycle_window(1)!=&w[2]) return 1;
    b.active=1; // second output, focus remains on a
    if (cycle_window(0)!=&w[0]) return 1;
    focused=NULL;
    if (cycle_window(1)) return 1;
    focused=&w[1];
    if (cycle_window(0) || cycle_window(1)) return 1;
    a.active=0;
    enter(&w[2],b.handle);
    if (cycle_window(1)!=&w[2]) return 1;
    leave(&w[2],b.handle);
    if (cycle_window(0)) return 1;
    leave(&w[0],a.handle);
    enter(&w[0],b.handle);
    if (cycle_window(0)!=&w[0]) return 1;
    wl_list_remove(&w[0].link);
    if (cycle_window(0)) return 1;
    b.active=0;
    if (cycle_window(0)) return 1;
    // A higher index on a different output must never win. A slot
    // reserved by another move is unavailable even before the enter event.
    static struct space tail={.index=2},remote={.index=4};
    a.group=tail.group=(void *)&a;
    b.group=remote.group=(void *)&b;
    a.index=b.index=1;
    tail.handle=(void *)&tail;
    remote.handle=(void *)&remote;
    wl_list_insert(&spaces,&tail.link);
    wl_list_insert(&spaces,&remote.link);
    if (empty_tail(&a)!=&tail || empty_tail(&b)!=&remote || empty_tail(&tail)) return 1;
    w[2].destination=&tail;
    if (empty_tail(&a)) return 1;
    w[2].destination=NULL;
    // A fullscreen update, focus change or temporary minimization must
    // never replace the state saved for this window at entry.
    track_fullscreen(&w[2],0,1);
    track_fullscreen(&w[2],1,0);
    if (!w[2].pending || !w[2].was_maximized) return 1;
    w[2].destination=&tail;
    w[2].pending=0;
    w[2].minimized=1;
    track_fullscreen(&w[2],0,0);
    if (!w[2].fullscreen || w[2].pending) return 1;
    w[2].minimized=0;
    track_fullscreen(&w[2],1,0);
    track_fullscreen(&w[2],0,0);
    if (!w[2].pending || !w[2].was_maximized) return 1;
    w[2].destination=NULL;
    track_fullscreen(&w[2],1,0);
    if (w[2].was_maximized) return 1;
    track_fullscreen(&w[2],0,0);
    if (w[2].pending) return 1;
    enter(&w[1],tail.handle);
    if (empty_tail(&a)) return 1;
    wl_list_remove(&tail.link);
    wl_list_remove(&remote.link);
    for (int i=0;i<5;i++) leave(&w[i],NULL);
    puts("Window cycle OK: active workspace, reverse, wrap, move, close, multiple outputs, unknown, empty");
    return 0;
}
static void watch(void *, void *);

static int event(const void *ctx, void *target, uint32_t op,
                 const struct wl_message *msg, union wl_argument *args) {
    struct window *w=(void *)ctx;
    if (target==workspaces) {
        if (!strcmp(msg->name,"workspace")) {
            struct space *s=calloc(1,sizeof(*s));
            if (!s) exit(1);
            s->handle=(void *)args[0].o;
            wl_list_insert(&spaces,&s->link);
            watch(s->handle,s);
        } else if (!strcmp(msg->name,"workspace_group")) {
            watch(args[0].o,NULL);
        } else if (!strcmp(msg->name,"done")) workspace_ready=1;
        else if (!strcmp(msg->name,"finished")) exit(1);
    } else if (!strcmp(wl_proxy_get_class(target),"ext_workspace_handle_v1")) {
        struct space *s=(void *)ctx;
        if (!strcmp(msg->name,"state")) {
            workspace_ready=0;
            s->active=!!(args[0].u & EXT_WORKSPACE_HANDLE_V1_STATE_ACTIVE);
        } else if (!strcmp(msg->name,"coordinates")) {
            struct wl_array *coords=args[0].a;
            if (coords->size==sizeof(uint32_t)) s->index=*(uint32_t *)coords->data;
        } else if (!strcmp(msg->name,"removed")) {
            workspace_ready=0;
            struct window *item;
            wl_list_for_each(item,&windows,link) {
                leave(item,s->handle);
                if (item->origin==s) item->origin=NULL;
                if (item->destination==s) item->destination=NULL;
            }
            wl_list_remove(&s->link);
            ext_workspace_handle_v1_destroy(s->handle);
            free(s);
        }
    } else if (!strcmp(wl_proxy_get_class(target),"ext_workspace_group_handle_v1")) {
        struct space *s;
        struct monitor *m;
        if (!strcmp(msg->name,"workspace_enter") || !strcmp(msg->name,"workspace_leave")) {
            s=space_for((void *)args[0].o);
            if (s) s->group=!strcmp(msg->name,"workspace_enter") ? target : NULL;
        } else if (!strcmp(msg->name,"output_enter") || !strcmp(msg->name,"output_leave")) {
            wl_list_for_each(m,&outputs,link) if (m->output==(void *)args[0].o)
                m->group=!strcmp(msg->name,"output_enter") ? target : NULL;
        } else if (!strcmp(msg->name,"removed")) {
            wl_list_for_each(s,&spaces,link) if (s->group==target) s->group=NULL;
            wl_list_for_each(m,&outputs,link) if (m->group==target) m->group=NULL;
            ext_workspace_group_handle_v1_destroy(target);
        }
    } else if (target==list && !strcmp(msg->name,"toplevel")) {
        w=calloc(1,sizeof(*w));
        if (!w) exit(1);
        wl_list_init(&w->memberships);
        wl_list_insert(windows.prev,&w->link);
        w->handle=(void *)args[0].o;
        watch(w->handle,w);
        w->cosmic=zcosmic_toplevel_info_v1_get_cosmic_toplevel(info,w->handle);
        watch(w->cosmic,w);
    } else if (target==manager && !strcmp(msg->name,"capabilities")) {
        uint32_t *value;
        can_activate=can_minimize=can_maximize=0;
        wl_array_for_each(value,args[0].a) {
            if (*value==ZCOSMIC_TOPLEVEL_MANAGER_V1_ZCOSMIC_TOPLELEVEL_MANAGEMENT_CAPABILITIES_V1_ACTIVATE) can_activate=1;
            if (*value==ZCOSMIC_TOPLEVEL_MANAGER_V1_ZCOSMIC_TOPLELEVEL_MANAGEMENT_CAPABILITIES_V1_MAXIMIZE) can_maximize=1;
            if (*value==ZCOSMIC_TOPLEVEL_MANAGER_V1_ZCOSMIC_TOPLELEVEL_MANAGEMENT_CAPABILITIES_V1_MINIMIZE) can_minimize=1;
        }
    } else if (w && !strcmp(msg->name,"ext_workspace_enter")) {
        enter(w,(void *)args[0].o);
    } else if (w && !strcmp(msg->name,"ext_workspace_leave")) {
        leave(w,(void *)args[0].o);
    } else if (w && !strcmp(msg->name,"closed")) {
        leave(w,NULL);
        if (focused == w) focused = NULL;
        wl_list_remove(&w->link);
        zcosmic_toplevel_handle_v1_destroy(w->cosmic);
        ext_foreign_toplevel_handle_v1_destroy(w->handle);
        free(w);
    } else if (w && !strcmp(msg->name,"state")) {
        w->known=1;
        if (focused==w) focused=NULL;
        uint32_t *value;
        int full=0, maximized=0;
        w->activated=w->sticky=w->minimized=0;
        wl_array_for_each(value,args[0].a) {
            if (*value==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_ACTIVATED) w->activated=1;
            if (*value==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_MAXIMIZED) maximized=1;
            if (*value==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_FULLSCREEN) full=1;
            if (*value==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_STICKY) w->sticky=1;
            if (*value==ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_MINIMIZED) w->minimized=1;
        }
        if (w->activated) focused=w;
        track_fullscreen(w,full,maximized);
    }
    return 0;
}
static void watch(void *obj,void *ctx) {
    if (!obj || wl_proxy_add_dispatcher(obj,event,ctx,NULL)) exit(1);
}
static void add(void *data,struct wl_registry *r,uint32_t id,const char *name,uint32_t v) {
    if (!strcmp(name,"ext_workspace_manager_v1")) workspace_id=id;
    if (!strcmp(name,"zcosmic_toplevel_info_v1") && v>=3)
        info=wl_registry_bind(r,id,&zcosmic_toplevel_info_v1_interface,3);
    if (!strcmp(name,"ext_foreign_toplevel_list_v1"))
        list=wl_registry_bind(r,id,&ext_foreign_toplevel_list_v1_interface,1);
    if (!strcmp(name,"zcosmic_toplevel_manager_v1"))
        manager=wl_registry_bind(r,id,&zcosmic_toplevel_manager_v1_interface,v>=4 ? 4 : 1);
    if (!strcmp(name,"wl_output")) {
        struct monitor *m=calloc(1,sizeof(*m));
        if (!m) exit(1);
        m->id=id;
        m->output=wl_registry_bind(r,id,&wl_output_interface,v>=3 ? 3 : 1);
        watch(m->output,NULL);
        wl_list_insert(&outputs,&m->link);
    }
    if (!seat && !strcmp(name,"wl_seat")) seat=wl_registry_bind(r,id,&wl_seat_interface,1);
}
static void removed(void *data,struct wl_registry *r,uint32_t id) {
    struct monitor *m;
    wl_list_for_each(m,&outputs,link) if (m->id==id) {
        wl_list_remove(&m->link);
        if (wl_output_get_version(m->output)>=3) wl_output_release(m->output);
        else wl_output_destroy(m->output);
        free(m);
        return;
    }
}
int main(int argc,char **argv) {
    sigset_t mask;
    sigemptyset(&mask);
    sigaddset(&mask,SIGUSR1);
    sigaddset(&mask,SIGUSR2);
    sigaddset(&mask,SIGRTMIN+1);
    sigaddset(&mask,SIGRTMIN+2);
    if (sigprocmask(SIG_BLOCK,&mask,NULL)<0) return 1;
    int fd=signalfd(-1,&mask,SFD_CLOEXEC);
    wl_list_init(&windows);
    wl_list_init(&spaces);
    wl_list_init(&outputs);
    if (argc==2 && !strcmp(argv[1],"--self-test")) return check_cycle();
    struct wl_display *d=wl_display_connect(NULL);
    if (!d || fd<0) return 1;
    const struct wl_registry_listener listener={add,removed};
    struct wl_registry *registry=wl_display_get_registry(d);
    wl_registry_add_listener(registry,&listener,NULL);
    if (wl_display_roundtrip(d)<0 || !workspace_id || !info || !manager || !list || !seat) return 1;
    // Bind outputs first so the initial group snapshot includes output_enter.
    workspaces=wl_registry_bind(registry,workspace_id,&ext_workspace_manager_v1_interface,1);
    watch(workspaces,NULL); watch(info,NULL); watch(manager,NULL); watch(list,NULL); watch(seat,NULL);
    for (int i=0;i<3;i++) if (wl_display_roundtrip(d)<0) return 1;
    // COSMIC can defer initial toplevel state until the next frame.
    // Bound the wait on startup only. Windows without membership stay out.
    for (int i=0;i<40;i++) {
        struct window *w;
        int pending=0;
        wl_list_for_each(w,&windows,link) if (!w->known) pending++;
        if (!pending) break;
        usleep(20000);
        if (wl_display_roundtrip(d)<0) return 1;
    }
    if (!can_activate) {fprintf(stderr,"COSMIC activation unavailable\n");return 2;}
    if (argc==2 && !strcmp(argv[1],"--check")) {
        printf("Minimize supported: %s, focused: %s\n", can_minimize?"yes":"no", minimize_target()?"yes":"no");
        struct space *s=current_space();
        struct window *w;
        printf("Fullscreen workspaces: protocol=%u, output=%s, tail=%u\n",
            zcosmic_toplevel_manager_v1_get_version(manager),s && output_for(s)?"yes":"no",
            s && empty_tail(s)?empty_tail(s)->index:0);
        int count=0;
        wl_list_for_each(w,&windows,link) if (s && belongs(w,s->handle)) count++;
        printf("COSMIC activation available, handles: %d, workspaces: %d, current: %s, windows here: %d, next: %s\n",
            wl_list_length(&windows),wl_list_length(&spaces),s?"known":"unknown",count,
            cycle_window(0)?"yes":"none");
        return 0;
    }
    // Restarting DAM must not move windows that are already fullscreen.
    struct window *existing;
    wl_list_for_each(existing,&windows,link) existing->pending=0;
    struct pollfd fds[]={{wl_display_get_fd(d),POLLIN,0},{fd,POLLIN,0}};
    while (wl_display_flush(d)>=0 && poll(fds,2,-1)>0) {
        if (fds[0].revents && wl_display_dispatch(d)<0) break;
        struct signalfd_siginfo sig={0};
        if (fds[1].revents) {
            if (read(fd,&sig,sizeof(sig))!=sizeof(sig)) break;
            if (wl_display_roundtrip(d)<0 || wl_display_roundtrip(d)<0) break;
        }
        arrange_fullscreen();
        if (sig.ssi_signo) {
            if (sig.ssi_signo==(unsigned)(SIGRTMIN+2)) {
                struct window *target=minimize_target();
                if (target) zcosmic_toplevel_manager_v1_set_minimized(manager,target->cosmic);
                continue;
            }
            struct window *w=cycle_window(sig.ssi_signo==(unsigned)(SIGRTMIN+1));
            if (!w) continue;
            if (sig.ssi_signo==SIGUSR2)
                fprintf(stderr,"Next window available (dry run)\n");
            else if (can_activate) {
                focused = w;
                zcosmic_toplevel_manager_v1_activate(manager,w->cosmic,seat);
            }
        }
    }
    return 1;
}
