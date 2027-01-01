// Compile twice: a test-only event source behind drag.so and a consumer
// using the same public API as cosmic-comp. No device access or injection.
#include <libinput.h>
#include <linux/input-event-codes.h>
#include <assert.h>
#include <stddef.h>
#include <stdio.h>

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
static struct libinput_device pad={"GXTP7863:00 27C6:01E0 Touchpad",0,0};
static struct libinput_device other={"other",0,0};
void feed(struct libinput_device *,enum libinput_event_type,int,uint64_t,double,double,int);
void check_empty(void);
static struct libinput_event *take(enum libinput_event_type type,struct libinput_device *dev) {
    struct libinput_event *e=libinput_get_event(NULL);
    assert(e && libinput_event_get_type(e)==type && libinput_event_get_device(e)==dev);
    return e;
}
static void empty(void) {
    assert(!libinput_get_event(NULL));
    assert(libinput_next_event_type(NULL)==LIBINPUT_EVENT_NONE);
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
static void fast(void) {
    begin();
    move(110000,5,-9); empty();
    pass(&other,UPDATE,3);
    move(185000,8,2);
    struct libinput_event *press=take(BUTTON,&pad);
    assert(libinput_next_event_type(NULL)==MOTION);
    motion(185000,13,-7);
    button(press,185000,PRESS); // A batch may be destroyed out of order.
    empty();
}
int main(void) {
    pass(&other,LIBINPUT_EVENT_DEVICE_ADDED,0);
    pass(&pad,LIBINPUT_EVENT_DEVICE_ADDED,0);
    assert(!other.enabled && pad.enabled==LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG);
    pass(&pad,LIBINPUT_EVENT_POINTER_SCROLL_FINGER,0);
    pass(&pad,LIBINPUT_EVENT_GESTURE_PINCH_BEGIN,3);
    pass(&pad,LIBINPUT_EVENT_GESTURE_HOLD_BEGIN,3);
    pass(&pad,BUTTON,0);
    pass(&other,BEGIN,3); pass(&other,UPDATE,3); pass(&other,END,3);
    pass(&pad,BEGIN,4); pass(&pad,UPDATE,4); pass(&pad,END,4);
    begin(); move(185000,0,0); empty(); end(0); done();
    // Slow starts cancel the provisional swipe. Native events pass untouched.
    begin(); move(140000,2,1); empty(); end(1); done();
    pass(&pad,BUTTON,0); pass(&pad,MOTION,0); pass(&pad,BUTTON,0);
    // Three to four fingers before the decision, then after pressing.
    begin(); move(125000,6,2); empty(); end(1); done();
    pass(&pad,BEGIN,4); pass(&pad,END,4);
    fast(); end(1); button(take(BUTTON,&pad),200000,RELEASE); done();
    pass(&pad,BEGIN,4); pass(&pad,END,4);
    fast(); move(195000,-2,4); motion(195000,-2,4);
    end(0); button(take(BUTTON,&pad),200000,RELEASE); done();
    // Finished before the decision timeout, all three outputs must be drained.
    begin(); move(120000,9,1); empty(); feed(&pad,END,3,130000,0,0,0);
    button(take(BUTTON,&pad),130000,PRESS); motion(130000,9,1);
    assert(libinput_next_event_type(NULL)==BUTTON);
    button(take(BUTTON,&pad),130000,RELEASE); done();
    begin(); pass(&pad,LIBINPUT_EVENT_DEVICE_REMOVED,0); done();
    fast(); feed(&pad,LIBINPUT_EVENT_DEVICE_REMOVED,0,0,0,0,0);
    button(take(BUTTON,&pad),185000,RELEASE);
    libinput_event_destroy(take(LIBINPUT_EVENT_DEVICE_REMOVED,&pad)); done();
    puts("three-finger drag: passed");
}
#endif
