// COSMIC's input event loop is single threaded. Each translated event has
// its own lifetime, including when the consumer batches several events.
// Never read or write libinput's opaque structs. Only our own handles are
// resolved here. All real events go straight to the system accessors.
#include <linux/input-event-codes.h>
struct delta { double x, y, raw_x, raw_y; };
struct pointer {
    struct pointer *next;
    struct libinput_device *device;
    enum libinput_event_type type;
    enum libinput_button_state button;
    uint64_t time;
    struct delta d;
};
static _Thread_local struct pointer *live;

#define INPUT_FUNCTIONS(X) \
    X(get_fd) X(unref) X(get_event) X(next_event_type) \
    X(event_destroy) X(event_get_type) \
    X(event_get_device) X(event_get_context) X(event_get_pointer_event) \
    X(event_pointer_get_base_event) X(event_pointer_get_time_usec) \
    X(event_pointer_get_time) X(event_pointer_get_dx) X(event_pointer_get_dy) \
    X(event_pointer_get_dx_unaccelerated) X(event_pointer_get_dy_unaccelerated) \
    X(event_pointer_get_button) X(event_pointer_get_button_state)
#define DECLARE(name) static __typeof__(libinput_##name) *real_##name;
INPUT_FUNCTIONS(DECLARE)
#undef DECLARE

static struct pointer *lookup(const void *handle) {
    for (struct pointer *p=live; p; p=p->next)
        if (p==handle) return p;
    return NULL;
}

static struct pointer *make_pointer(struct libinput_device *dev, uint64_t time,
                                    enum libinput_event_type type) {
    struct pointer *p=calloc(1,sizeof *p);
    if (!p) return NULL;
    p->device=libinput_device_ref(dev);
    p->time=time;
    p->type=type;
    p->next=live;
    live=p;
    return p;
}

void libinput_event_destroy(struct libinput_event *event) {
    for (struct pointer **link=&live; *link; link=&(*link)->next) {
        struct pointer *p=*link;
        if ((void *)p!=event) continue;
        *link=p->next;
        libinput_device_unref(p->device);
        free(p);
        return;
    }
    real_event_destroy(event);
}

#define ACCESSOR(result, name, kind, value) \
    result libinput_event_##name(struct libinput_event##kind *handle) { \
        struct pointer *p=lookup(handle); \
        return p ? (value) : real_event_##name(handle); \
    }
ACCESSOR(enum libinput_event_type, get_type, , p->type)
ACCESSOR(struct libinput_device *, get_device, , p->device)
ACCESSOR(struct libinput *, get_context, , libinput_device_get_context(p->device))
ACCESSOR(struct libinput_event_pointer *, get_pointer_event, , (struct libinput_event_pointer *)p)
ACCESSOR(struct libinput_event *, pointer_get_base_event, _pointer, (struct libinput_event *)p)
ACCESSOR(uint64_t, pointer_get_time_usec, _pointer, p->time)
ACCESSOR(uint32_t, pointer_get_time, _pointer, (uint32_t)(p->time/1000))
ACCESSOR(uint32_t, pointer_get_button, _pointer, BTN_LEFT)
ACCESSOR(enum libinput_button_state, pointer_get_button_state, _pointer, p->button)
ACCESSOR(double, pointer_get_dx, _pointer, p->d.x)
ACCESSOR(double, pointer_get_dy, _pointer, p->d.y)
ACCESSOR(double, pointer_get_dx_unaccelerated, _pointer, p->d.raw_x)
ACCESSOR(double, pointer_get_dy_unaccelerated, _pointer, p->d.raw_y)
#undef ACCESSOR
