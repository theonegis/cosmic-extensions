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
#include <sys/epoll.h>
#include <sys/timerfd.h>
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

// The compositor watches a single fd. Combine libinput readiness with a
// one-shot release timer, without altering libinput's own event loop.
#define REGRIP_US 240000
static _Thread_local struct {
    struct libinput *ctx;
    int fd, timer;
} wake;

int libinput_get_fd(struct libinput *ctx) {
    if (wake.ctx) return wake.ctx==ctx ? wake.fd : real_get_fd(ctx);
    int input=real_get_fd(ctx);
    if (input<0) return input;
    int fd=epoll_create1(EPOLL_CLOEXEC);
    if (fd<0) return input;
    int timer=timerfd_create(CLOCK_MONOTONIC,TFD_CLOEXEC|TFD_NONBLOCK);
    struct epoll_event event={.events=EPOLLIN};
    if (timer<0 || epoll_ctl(fd,EPOLL_CTL_ADD,input,&event)<0 ||
        epoll_ctl(fd,EPOLL_CTL_ADD,timer,&event)<0) {
        if (timer>=0) close(timer);
        close(fd);
        return input;
    }
    wake=(__typeof__(wake)){ctx,fd,timer};
    return fd;
}

static _Thread_local struct {
    struct pointer *release; // Reserve before pressing, even on allocation failure.
    double x,y;
    int pressed, waiting;
} drag;

static _Thread_local struct {
    struct libinput *ctx;
    struct libinput_event *events[2]; // press + movement, or release + original
    unsigned read, count;
} queue;

struct libinput *libinput_unref(struct libinput *ctx) {
    int watched=ctx && ctx==wake.ctx;
    struct libinput *result=real_unref(ctx);
    if (!result && watched) {
        close(wake.fd);
        close(wake.timer);
        wake=(__typeof__(wake)){0};
        // libinput destroys device references along with the context.
        while (live) {
            struct pointer *p=live;
            live=p->next;
            free(p);
        }
        drag=(__typeof__(drag)){0};
        queue=(__typeof__(queue)){0};
        state=(struct swipe){0};
    }
    return result;
}

static void emit(void *event) {
    queue.events[queue.count++]=event;
}

static int set_wait(int enable) {
    if (!wake.ctx || wake.ctx!=queue.ctx) return 0;
    struct itimerspec t={0};
    if (enable) t.it_value.tv_nsec=REGRIP_US*1000L;
    if (timerfd_settime(wake.timer,0,&t,NULL)<0) return 0;
    drag.waiting=enable;
    return 1;
}

static void stop_drag(uint64_t time) {
    if (!drag.release) return;
    if (drag.waiting) set_wait(0);
    if (drag.pressed) {
        drag.release->time=time;
        emit(drag.release);
    } else {
        libinput_event_destroy((struct libinput_event *)drag.release);
    }
    drag=(__typeof__(drag)){0};
}

// Consume the timeout even if there is no physical input after lift-off.
static void expire(struct libinput *ctx) {
    if (!drag.waiting || wake.ctx!=ctx || queue.read!=queue.count) return;
    uint64_t count;
    ssize_t n;
    do n=read(wake.timer,&count,sizeof count); while (n<0 && errno==EINTR);
    if (n<0 && errno==EAGAIN) return;
    queue.read=queue.count=0;
    stop_drag(drag.release->time+REGRIP_US);
}

enum libinput_event_type libinput_next_event_type(struct libinput *ctx) {
    expire(ctx);
    if (ctx==queue.ctx && queue.read<queue.count)
        return libinput_event_get_type(queue.events[queue.read]);
    return real_next_event_type(ctx);
}

static void motion(struct libinput_event_gesture *g,uint64_t time) {
    struct delta d={libinput_event_gesture_get_dx(g),libinput_event_gesture_get_dy(g),
                    libinput_event_gesture_get_dx_unaccelerated(g),
                    libinput_event_gesture_get_dy_unaccelerated(g)};
    if (!d.x && !d.y) return;
    if (!drag.pressed) {
        // libinput already classified a swipe. Ignore residual jitter (~0.05 mm)
        // without replaying it or waiting for a particular speed or duration.
        drag.x+=d.raw_x;
        drag.y+=d.raw_y;
        if (drag.x*drag.x+drag.y*drag.y<4) return;
    }
    struct libinput_device *dev=drag.release->device;
    struct pointer *move=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_MOTION);
    if (!move) return;
    if (!drag.pressed) {
        struct pointer *press=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_BUTTON);
        if (!press) {
            libinput_event_destroy((struct libinput_event *)move);
            return;
        }
        press->button=LIBINPUT_BUTTON_STATE_PRESSED;
        emit(press);
        drag.pressed=1;
    }
    move->d=d;
    emit(move);
}

static void process(struct libinput_event *event) {
    enum libinput_event_type type=real_event_get_type(event);
    int swipe=type>=LIBINPUT_EVENT_GESTURE_SWIPE_BEGIN && type<=LIBINPUT_EVENT_GESTURE_SWIPE_END;
    if (!swipe && type!=LIBINPUT_EVENT_DEVICE_ADDED && type!=LIBINPUT_EVENT_DEVICE_REMOVED) {
        if (drag.release && (type==LIBINPUT_EVENT_POINTER_BUTTON ||
             type==LIBINPUT_EVENT_GESTURE_PINCH_BEGIN ||
             (drag.waiting && type>=LIBINPUT_EVENT_POINTER_MOTION &&
              type<=LIBINPUT_EVENT_POINTER_SCROLL_CONTINUOUS)))
            stop_drag(drag.release->time);
        return emit(event);
    }
    struct libinput_device *dev=real_event_get_device(event);
    if (!dev || strcmp(libinput_device_get_name(dev),"GXTP7863:00 27C6:01E0 Touchpad"))
        return emit(event);
    if (type==LIBINPUT_EVENT_DEVICE_ADDED) {
        // Keep classification in libinput, but never run two drag recognizers.
        if (libinput_device_config_3fg_drag_get_enabled(dev)!=LIBINPUT_CONFIG_3FG_DRAG_DISABLED)
            libinput_device_config_3fg_drag_set_enabled(dev,LIBINPUT_CONFIG_3FG_DRAG_DISABLED);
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
        state=(struct swipe){.active=fingers==4};
        if (fingers==3 && drag.waiting && drag.release->device==dev &&
            time<drag.release->time+REGRIP_US && set_wait(0)) {
            drag.release->time=time;
            return real_event_destroy(event);
        }
        stop_drag(time);
        if (fingers==3 && libinput_device_config_3fg_drag_get_enabled(dev)==LIBINPUT_CONFIG_3FG_DRAG_DISABLED) {
            drag.release=make_pointer(dev,time,LIBINPUT_EVENT_POINTER_BUTTON);
            if (drag.release) drag.release->button=LIBINPUT_BUTTON_STATE_RELEASED;
        }
    }
    if (fingers==3 && drag.release && drag.release->device==dev) {
        drag.release->time=time;
        if (type==LIBINPUT_EVENT_GESTURE_SWIPE_UPDATE) motion(g,time);
        else if (type==LIBINPUT_EVENT_GESTURE_SWIPE_END &&
                 (!drag.pressed || libinput_event_gesture_get_cancelled(g) || !set_wait(1)))
            stop_drag(time);
        return real_event_destroy(event);
    }
    if (state.active && fingers==4 && type==LIBINPUT_EVENT_GESTURE_SWIPE_UPDATE)
        update(&state,libinput_event_gesture_get_dx(g),libinput_event_gesture_get_dy(g));
    else if (state.active && fingers==4 && type==LIBINPUT_EVENT_GESTURE_SWIPE_END)
        dispatch(finish(&state,libinput_event_gesture_get_cancelled(g)));
    emit(event);
}

struct libinput_event *libinput_get_event(struct libinput *ctx) {
    if ((wake.ctx && wake.ctx!=ctx) || (queue.read<queue.count && queue.ctx!=ctx))
        return real_get_event(ctx);
    expire(ctx);
    while (queue.read==queue.count) {
        struct libinput_event *event=real_get_event(ctx);
        if (!event) return NULL;
        queue.ctx=ctx;
        queue.read=queue.count=0;
        process(event);
    }
    return queue.events[queue.read++];
}
