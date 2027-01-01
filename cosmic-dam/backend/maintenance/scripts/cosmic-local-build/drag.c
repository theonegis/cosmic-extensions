#define _GNU_SOURCE
#include <libinput.h>
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <limits.h>
#include <string.h>
#include <pthread.h>
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
#include <errno.h>
#include "swipe.h"
#include "pointer.h"
static _Thread_local struct swipe state;
static void *run_action(void *action) {
    const char *name=action;
    char path[PATH_MAX];
    const char *home=getenv("HOME");
    const int launch=name[0]!='-';
    if (launch && (!home || snprintf(path,sizeof path,"%s/.local/bin/%s",home,name)>=(int)sizeof path))
        return NULL;
    char *start[]={"systemd-run","--user","--quiet","--collect","--no-block","--",path,NULL};
    char *args[]={"systemctl","--user","kill","--kill-whom=main",action,"dam-window.service",NULL};
    pid_t pid;
    if (!posix_spawn(&pid,launch?"/usr/bin/systemd-run":"/usr/bin/systemctl",
                     NULL,NULL,launch?start:args,environ)) {
        while (waitpid(pid,NULL,0)<0 && errno==EINTR) {}
    }
    return NULL;
}
// All action names are static literals. Never wait for a child on the compositor thread.
static void dispatch(const char *action) {
    pthread_t thread;
    if (action && !pthread_create(&thread,NULL,run_action,(void *)action))
        pthread_detach(thread);
}
__attribute__((constructor)) static void init(void) {
    unsetenv("LD_PRELOAD");
#define LOAD(name) real_##name=dlsym(RTLD_NEXT,"libinput_" #name);
    INPUT_FUNCTIONS(LOAD)
#undef LOAD
}

// libinput 1.31 emits a provisional swipe for up to 80 ms. A slow start
// cancels it and switches to native dragging. Keep that path untouched.
#define NATIVE_DECISION_US 80000
static _Thread_local struct {
    struct pointer *release; // Reserve before pressing, even on allocation failure.
    struct delta pending;
    uint64_t start;
    int pressed;
} drag;

// One input can produce at most a press, a motion and a release. Drain
// these before reading another input, including on a short, completed flick.
static _Thread_local struct {
    struct libinput *ctx;
    struct libinput_event *events[3];
    unsigned read, count;
} queue;

static void emit(void *event) {
    queue.events[queue.count++]=event;
}

enum libinput_event_type libinput_next_event_type(struct libinput *ctx) {
    if (ctx==queue.ctx && queue.read<queue.count)
        return libinput_event_get_type(queue.events[queue.read]);
    return real_next_event_type(ctx);
}

static void flush_motion(uint64_t time) {
    struct delta d=drag.pending;
    if (!d.x && !d.y && !d.raw_x && !d.raw_y) return;
    struct libinput_device *dev=drag.release->device;
    struct pointer *motion=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_MOTION);
    if (!motion) return;
    if (!drag.pressed) {
        struct pointer *press=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_BUTTON);
        if (!press) {
            libinput_event_destroy((struct libinput_event *)motion);
            return;
        }
        press->button=LIBINPUT_BUTTON_STATE_PRESSED;
        emit(press);
        drag.pressed=1;
    }
    motion->d=d;
    emit(motion);
    drag.pending=(struct delta){0};
}

static void stop_drag(uint64_t time) {
    if (!drag.release) return;
    if (drag.pressed) {
        drag.release->time=time;
        emit(drag.release);
    } else {
        libinput_event_destroy((struct libinput_event *)drag.release);
    }
    drag=(__typeof__(drag)){0};
}

static void process(struct libinput_event *event) {
    enum libinput_event_type type=real_event_get_type(event);
    if (type!=LIBINPUT_EVENT_DEVICE_ADDED && type!=LIBINPUT_EVENT_DEVICE_REMOVED &&
        (type<LIBINPUT_EVENT_GESTURE_SWIPE_BEGIN || type>LIBINPUT_EVENT_GESTURE_SWIPE_END))
        return emit(event);
    struct libinput_device *dev=real_event_get_device(event);
    if (!dev || strcmp(libinput_device_get_name(dev),"GXTP7863:00 27C6:01E0 Touchpad"))
        return emit(event);
    if (type==LIBINPUT_EVENT_DEVICE_ADDED) {
        if (libinput_device_config_3fg_drag_get_finger_count(dev)>=3) {
            int rc=libinput_device_config_3fg_drag_set_enabled(dev,LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG);
            fprintf(stderr,"COSMIC native three-finger drag: %s\n",
                !rc && libinput_device_config_3fg_drag_get_enabled(dev)==LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG ? "enabled":"failed");
        }
        return emit(event);
    }
    if (type==LIBINPUT_EVENT_DEVICE_REMOVED) {
        if (drag.release && drag.release->device==dev) stop_drag(drag.release->time);
        state=(struct swipe){0};
        return emit(event);
    }
    struct libinput_event_gesture *g=libinput_event_get_gesture_event(event);
    int fingers=libinput_event_gesture_get_finger_count(g);
    uint64_t time=libinput_event_gesture_get_time_usec(g);
    if (type==LIBINPUT_EVENT_GESTURE_SWIPE_BEGIN) {
        stop_drag(time);
        state=(struct swipe){.active=fingers==4};
        if (fingers==3) {
            drag.start=time;
            drag.release=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_BUTTON);
            if (drag.release) drag.release->button=LIBINPUT_BUTTON_STATE_RELEASED;
        }
    }
    if (fingers==3 && drag.release && drag.release->device==dev) {
        drag.release->time=time;
        if (type==LIBINPUT_EVENT_GESTURE_SWIPE_UPDATE) {
            drag.pending.x+=libinput_event_gesture_get_dx(g);
            drag.pending.y+=libinput_event_gesture_get_dy(g);
            drag.pending.raw_x+=libinput_event_gesture_get_dx_unaccelerated(g);
            drag.pending.raw_y+=libinput_event_gesture_get_dy_unaccelerated(g);
            if (time>=drag.start+NATIVE_DECISION_US) flush_motion(time);
        } else if (type==LIBINPUT_EVENT_GESTURE_SWIPE_END) {
            if (!libinput_event_gesture_get_cancelled(g)) flush_motion(time);
            stop_drag(time);
        }
        return real_event_destroy(event);
    }
    if (state.active && fingers==4 && type==LIBINPUT_EVENT_GESTURE_SWIPE_UPDATE)
        update(&state,libinput_event_gesture_get_dx(g),libinput_event_gesture_get_dy(g));
    else if (state.active && fingers==4 && type==LIBINPUT_EVENT_GESTURE_SWIPE_END)
        dispatch(finish(&state,libinput_event_gesture_get_cancelled(g)));
    emit(event);
}

struct libinput_event *libinput_get_event(struct libinput *ctx) {
    if (queue.read<queue.count && queue.ctx!=ctx) return real_get_event(ctx);
    while (queue.read==queue.count) {
        struct libinput_event *event=real_get_event(ctx);
        if (!event) return NULL;
        queue.ctx=ctx;
        queue.read=queue.count=0;
        process(event);
    }
    return queue.events[queue.read++];
}
