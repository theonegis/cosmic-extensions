// Compile twice: a test-only event source behind drag.so and a consumer
// using the same public API as cosmic-comp. No device access or injection.
#include <libinput.h>
#include <linux/input-event-codes.h>
#include <assert.h>
#include <stddef.h>
#include <stdio.h>
#include <sys/epoll.h>
#include <unistd.h>
#include <errno.h>

#define BEGIN LIBINPUT_EVENT_GESTURE_SWIPE_BEGIN
#define UPDATE LIBINPUT_EVENT_GESTURE_SWIPE_UPDATE
#define END LIBINPUT_EVENT_GESTURE_SWIPE_END
#define BUTTON LIBINPUT_EVENT_POINTER_BUTTON
#define MOTION LIBINPUT_EVENT_POINTER_MOTION
#define PRESS LIBINPUT_BUTTON_STATE_PRESSED
#define RELEASE LIBINPUT_BUTTON_STATE_RELEASED
struct libinput_device { const char *name; int refs, enabled; };
struct libinput_event {
    struct libinput_device *device;
    enum libinput_event_type type;
    int fingers, cancelled;
    uint64_t time;
    double dx, dy;
};
#ifdef SOURCE
static struct libinput_event input;
static int queued, owned;

void feed(struct libinput_device *device, enum libinput_event_type type,
          int fingers, uint64_t time, double x, double y, int cancelled) {
    assert(!queued && !owned);
    input=(struct libinput_event){device,type,fingers,cancelled,time,x,y};
    queued=1;
}
void check_empty(void) { assert(!queued && !owned); }
struct libinput_event *libinput_get_event(struct libinput *ctx) {
    (void)ctx;
    if (!queued) return NULL;
    queued=0;
    owned=1;
    return &input;
}
enum libinput_event_type libinput_next_event_type(struct libinput *ctx) {
    (void)ctx;
    return queued ? input.type : LIBINPUT_EVENT_NONE;
}
void libinput_event_destroy(struct libinput_event *e) {
    assert(e==&input && owned);
    owned=0;
}
enum libinput_event_type libinput_event_get_type(struct libinput_event *e) { return e->type; }
struct libinput_device *libinput_event_get_device(struct libinput_event *e) { return e->device; }
const char *libinput_device_get_name(struct libinput_device *d) { return d->name; }
struct libinput_device *libinput_device_ref(struct libinput_device *d) { d->refs++; return d; }
struct libinput_device *libinput_device_unref(struct libinput_device *d) {
    assert(d->refs>0);
    d->refs--;
    return d;
}
int libinput_device_config_3fg_drag_get_finger_count(struct libinput_device *d) {
    assert(d->name);
    return 4;
}
enum libinput_config_status libinput_device_config_3fg_drag_set_enabled(
        struct libinput_device *d, enum libinput_config_3fg_drag_state enabled) {
    d->enabled=enabled;
    return LIBINPUT_CONFIG_STATUS_SUCCESS;
}
enum libinput_config_3fg_drag_state libinput_device_config_3fg_drag_get_enabled(
        struct libinput_device *d) { return d->enabled; }
struct libinput_event_gesture *libinput_event_get_gesture_event(struct libinput_event *e) {
    assert(e==&input);
    return (void *)e;
}
#define READ(result, name, value) \
    result libinput_event_gesture_get_##name(struct libinput_event_gesture *g) { \
        assert((void *)g==&input); return value; \
    }
READ(int, finger_count, input.fingers)
READ(int, cancelled, input.cancelled)
READ(uint64_t, time_usec, input.time)
READ(double, dx, input.dx)
READ(double, dy, input.dy)
READ(double, dx_unaccelerated, 2*input.dx)
READ(double, dy_unaccelerated, 2*input.dy)
#else
static struct libinput *ctx;
static struct libinput_device pad={"GXTP7863:00 27C6:01E0 Touchpad",0,0};
static struct libinput_device other={"other",0,0};
void feed(struct libinput_device *,enum libinput_event_type,int,uint64_t,double,double,int);
void check_empty(void);
static struct libinput_event *take(enum libinput_event_type type,struct libinput_device *dev) {
    struct libinput_event *e=libinput_get_event(ctx);
    assert(e && libinput_event_get_type(e)==type && libinput_event_get_device(e)==dev);
    return e;
}
static void empty(void) {
    assert(!libinput_get_event(ctx));
    assert(libinput_next_event_type(ctx)==LIBINPUT_EVENT_NONE);
    check_empty();
}
static void done(void) {
    empty();
    assert(!pad.refs && !other.refs);
}
static void pass(struct libinput_device *dev, enum libinput_event_type type, int fingers) {
    feed(dev,type,fingers,0,0,0,0);
    libinput_event_destroy(take(type,dev));
    empty();
}
static void begin(void) { feed(&pad,BEGIN,3,100000,0,0,0); empty(); }
static void move(uint64_t time, double x, double y) { feed(&pad,UPDATE,3,time,x,y,0); }
static void end(int cancel) { feed(&pad,END,3,200000,0,0,cancel); }
static struct libinput_event_pointer *pointer(struct libinput_event *e, uint64_t time) {
    struct libinput_event_pointer *p=libinput_event_get_pointer_event(e);
    assert(libinput_event_pointer_get_base_event(p)==e);
    assert(libinput_event_pointer_get_time_usec(p)==time);
    assert(libinput_event_pointer_get_time(p)==time/1000);
    return p;
}
static void button(struct libinput_event *e,uint64_t time,enum libinput_button_state state) {
    struct libinput_event_pointer *p=pointer(e,time);
    assert(libinput_event_pointer_get_button(p)==BTN_LEFT);
    assert(libinput_event_pointer_get_button_state(p)==state);
    libinput_event_destroy(e);
}
static void motion(uint64_t time, double x, double y) {
    struct libinput_event *e=take(MOTION,&pad);
    struct libinput_event_pointer *p=pointer(e,time);
    assert(libinput_event_pointer_get_dx(p)==x && libinput_event_pointer_get_dy(p)==y);
    assert(libinput_event_pointer_get_dx_unaccelerated(p)==2*x);
    assert(libinput_event_pointer_get_dy_unaccelerated(p)==2*y);
    libinput_event_destroy(e);
}
static void start(uint64_t time, double x, double y) {
    begin();
    move(time,x,y);
    struct libinput_event *press=take(BUTTON,&pad);
    assert(libinput_next_event_type(ctx)==MOTION);
    motion(time,x,y);
    button(press,time,PRESS); // A batch may be destroyed out of order.
    empty();
}
static void cancelled(void) {
    end(1);
    button(take(BUTTON,&pad),200000,RELEASE);
    done();
}
static int no_open(const char *path,int flags,void *data) {
    (void)path; (void)flags; (void)data;
    return -EPERM;
}
static void no_close(int fd,void *data) { (void)fd; (void)data; }
static void continuation(void) {
    // Use a real, empty libinput context. Drive its fd from an outer event
    // loop just like the compositor, without opening a physical device.
    const struct libinput_interface api={no_open,no_close};
    ctx=libinput_path_create_context(&api,NULL);
    assert(ctx);
    int fd=libinput_get_fd(ctx), loop=epoll_create1(EPOLL_CLOEXEC);
    assert(fd>=0 && fd==libinput_get_fd(ctx));
    struct epoll_event ready={.events=EPOLLIN};
    assert(epoll_ctl(loop,EPOLL_CTL_ADD,fd,&ready)==0);
    assert(libinput_unref(libinput_ref(ctx))==ctx);
    assert(libinput_get_fd(ctx)==fd);
    start(105000,3,2); end(0); empty();
    assert(epoll_wait(loop,&ready,1,20)==0);
    feed(&pad,BEGIN,3,240000,0,0,0); empty();
    move(250000,1,0); motion(250000,1,0); empty();
    assert(epoll_wait(loop,&ready,1,280)==0);
    feed(&pad,END,3,500000,0,0,0); empty();
    assert(epoll_wait(loop,&ready,1,1000)==1);
    assert(libinput_dispatch(ctx)==0);
    assert(libinput_next_event_type(ctx)==BUTTON);
    button(take(BUTTON,&pad),740000,RELEASE); done();
    assert(epoll_wait(loop,&ready,1,0)==0);
    start(115000,6,0); end(0); empty();
    feed(&pad,BEGIN,4,225000,0,0,0);
    button(take(BUTTON,&pad),225000,RELEASE);
    libinput_event_destroy(take(BEGIN,&pad)); done();
    pass(&pad,END,4);
    start(115000,5,2); end(0); empty();
    feed(&other,BUTTON,0,210000,0,0,0);
    button(take(BUTTON,&pad),200000,RELEASE);
    libinput_event_destroy(take(BUTTON,&other)); done();
    start(115000,5,2); end(0); empty();
    feed(&pad,LIBINPUT_EVENT_POINTER_SCROLL_FINGER,0,230000,0,0,0);
    button(take(BUTTON,&pad),200000,RELEASE);
    libinput_event_destroy(take(LIBINPUT_EVENT_POINTER_SCROLL_FINGER,&pad)); done();
    start(115000,5,2); end(0); empty();
    feed(&pad,LIBINPUT_EVENT_DEVICE_REMOVED,0,230000,0,0,0);
    button(take(BUTTON,&pad),200000,RELEASE);
    libinput_event_destroy(take(LIBINPUT_EVENT_DEVICE_REMOVED,&pad)); done();
    assert(epoll_wait(loop,&ready,1,280)==0);
    close(loop);
    assert(!libinput_unref(ctx));
    ctx=NULL;
}
int main(void) {
    pad.enabled=other.enabled=LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG;
    pass(&other,LIBINPUT_EVENT_DEVICE_ADDED,0);
    pass(&pad,LIBINPUT_EVENT_DEVICE_ADDED,0);
    assert(other.enabled==LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG);
    assert(pad.enabled==LIBINPUT_CONFIG_3FG_DRAG_DISABLED);
    pass(&pad,LIBINPUT_EVENT_POINTER_SCROLL_FINGER,0);
    pass(&pad,LIBINPUT_EVENT_GESTURE_PINCH_BEGIN,3);
    pass(&pad,LIBINPUT_EVENT_GESTURE_HOLD_BEGIN,3);
    pass(&pad,BUTTON,0);
    pass(&other,BEGIN,3); pass(&other,UPDATE,3); pass(&other,END,3);
    pass(&pad,BEGIN,4); pass(&pad,UPDATE,4); pass(&pad,END,4);
    // Sub-threshold noise is never replayed, even if the gesture ends.
    begin(); move(110000,.5,0); empty(); move(115000,-.5,0); empty(); end(0); done();
    begin(); move(110000,.5,0); empty(); move(120000,1,0);
    button(take(BUTTON,&pad),120000,PRESS); motion(120000,1,0);
    move(125000,.25,0); motion(125000,.25,0); cancelled();
    // Slow, fast and short strokes: same path, no timer before movement.
    start(185000,1,1); cancelled();
    start(105000,5,-9); move(110000,8,2); motion(110000,8,2); cancelled();
    start(104000,9,1); feed(&pad,END,3,112000,0,0,0);
    button(take(BUTTON,&pad),112000,RELEASE); done(); // No fd: immediate release.
    begin(); move(105000,.25,0); empty(); end(1); done();
    pass(&pad,BEGIN,4); pass(&pad,END,4);
    start(105000,4,0); cancelled(); pass(&pad,BEGIN,4); pass(&pad,END,4);
    begin(); pass(&pad,LIBINPUT_EVENT_DEVICE_REMOVED,0); done();
    start(105000,3,2); feed(&pad,LIBINPUT_EVENT_DEVICE_REMOVED,0,0,0,0,0);
    button(take(BUTTON,&pad),105000,RELEASE);
    libinput_event_destroy(take(LIBINPUT_EVENT_DEVICE_REMOVED,&pad)); done();
    continuation();
    puts("three-finger drag: passed");
}
#endif
