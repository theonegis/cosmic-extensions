// Request live backdrop blur on GTK's existing Wayland surface.
// The surface covers the output to catch outside clicks. Only the panel blurs.
#include <gdk/wayland/gdkwayland.h>
#include <gtk/gtk.h>
#include <math.h>
#include <string.h>
#include "background.h"

typedef struct {
    GtkWidget *panel;  // owns this state
    struct wl_registry *registry;
    struct wl_compositor *compositor;  // borrowed from GDK
    uint32_t global;
    struct ext_background_effect_manager_v1 *manager;
    struct ext_background_effect_surface_v1 *effect;
    gboolean supported, enabled;
    GdkFrameClock *clock;
    gulong layout;

    int radius;
    GdkRectangle last;
} Frost;

static void reset_effect(Frost *f) {
    if (f->effect)
        ext_background_effect_surface_v1_destroy(f->effect);
    f->effect = NULL;
    f->last = (GdkRectangle){0};
}

static void refresh(Frost *f) {
    GtkWidget *panel = f->panel;
    GtkNative *top = gtk_widget_get_native(panel);
    GdkSurface *win = top ? gtk_native_get_surface(top) : NULL;
    struct wl_surface *surface = f->enabled && f->supported &&
        gtk_widget_get_mapped(panel) && win ? gdk_wayland_surface_get_wl_surface(win) : NULL;
    if (surface && !f->effect) {
        f->effect = ext_background_effect_manager_v1_get_background_effect(f->manager, surface);
        gtk_widget_add_css_class(panel, "frosted");
    } else if (!surface && f->effect) {
        reset_effect(f);
        gtk_widget_remove_css_class(panel, "frosted");
    }
}

// GTK 4 does layout before paint. Submit a region in logical pixels for GTK's
// next commit, including when only the number of search results changed.
static void layout(GdkFrameClock *clock, Frost *f) {
    GtkWidget *panel = f->panel;
    refresh(f);
    if (!f->effect) return;
    graphene_rect_t r;
    if (!gtk_widget_compute_bounds(panel, GTK_WIDGET(gtk_widget_get_native(panel)), &r)) return;
    GdkRectangle rect = {roundf(r.origin.x),roundf(r.origin.y),roundf(r.size.width),roundf(r.size.height)};
    if (rect.width < 1 || rect.height < 1 || gdk_rectangle_equal(&rect,&f->last)) return;
    int radius = MIN(f->radius, MIN(rect.width, rect.height) / 2);
    struct wl_region *region = wl_compositor_create_region(f->compositor);
    if (rect.height > 2 * radius)
        wl_region_add(region, rect.x, rect.y + radius, rect.width, rect.height - 2 * radius);
    for (int row = 0; row < radius; row++) {
        double dy = radius - row - 0.5;
        int inset = (int)round(radius - sqrt(radius * radius - dy * dy));
        int span = rect.width - 2 * inset;
        if (span > 0) {
            wl_region_add(region, rect.x + inset, rect.y + row, span, 1);
            wl_region_add(region, rect.x + inset, rect.y + rect.height - row - 1, span, 1);
        }
    }
    ext_background_effect_surface_v1_set_blur_region(f->effect, region);
    wl_region_destroy(region);
    f->last = rect;
}

static void capabilities(void *data, struct ext_background_effect_manager_v1 *manager,
                         uint32_t flags) {
    Frost *f = data;
    f->supported = (flags & EXT_BACKGROUND_EFFECT_MANAGER_V1_CAPABILITY_BLUR) != 0;
    refresh(f);
    gtk_widget_queue_allocate(f->panel);
}

static const struct ext_background_effect_manager_v1_listener listener = { capabilities };

static void global(void *data, struct wl_registry *registry, uint32_t id,
                   const char *interface, uint32_t version) {
    Frost *f = data;
    if (!f->manager && !strcmp(interface, ext_background_effect_manager_v1_interface.name)) {
        f->global = id;
        f->manager = wl_registry_bind(registry, id, &ext_background_effect_manager_v1_interface, 1);
        ext_background_effect_manager_v1_add_listener(f->manager, &listener, f);
    }
}

static void removed(void *data, struct wl_registry *registry, uint32_t id) {
    Frost *f = data;
    if (f->manager && id == f->global) {
        f->supported = FALSE;
        refresh(f);
        ext_background_effect_manager_v1_destroy(f->manager);
        f->manager = NULL;
    }
}

static const struct wl_registry_listener registry_listener = { global, removed };

static void unmap(Frost *f) {
    if (f->clock) {
        g_signal_handler_disconnect(f->clock, f->layout);
        g_clear_object(&f->clock);
    }
    reset_effect(f);
    gtk_widget_remove_css_class(f->panel, "frosted");
}

static void mapped(Frost *f) {
    f->clock = g_object_ref(gtk_widget_get_frame_clock(f->panel));
    f->layout = g_signal_connect_after(f->clock, "layout", G_CALLBACK(layout), f);
    refresh(f);
    gtk_widget_queue_allocate(f->panel);
}

static void release(gpointer data) {
    Frost *f = data;
    if (f->clock) {
        g_signal_handler_disconnect(f->clock, f->layout);
        g_object_unref(f->clock);
    }
    reset_effect(f);
    if (f->manager)
        ext_background_effect_manager_v1_destroy(f->manager);
    wl_registry_destroy(f->registry);
    g_free(f);
}

void frost_configure(GtkWidget *panel, int radius, int enabled) {
    Frost *existing = g_object_get_data(G_OBJECT(panel), "search-frost");
    if (existing) {
        existing->enabled = enabled;
        refresh(existing);
        gtk_widget_queue_allocate(panel);
        return;
    }
    GdkDisplay *display = gtk_widget_get_display(panel);
    if (!GDK_IS_WAYLAND_DISPLAY(display) || g_object_get_data(G_OBJECT(panel), "search-frost"))
        return;
    Frost *f = g_new0(Frost, 1);
    f->enabled = enabled;
    f->panel = panel;
    f->radius = radius;
    f->compositor = gdk_wayland_display_get_wl_compositor(display);
    f->registry = wl_display_get_registry(gdk_wayland_display_get_wl_display(display));
    wl_registry_add_listener(f->registry, &registry_listener, f);
    g_object_set_data_full(G_OBJECT(panel), "search-frost", f, release);
    g_signal_connect_swapped(panel, "map", G_CALLBACK(mapped), f);
    g_signal_connect_swapped(panel, "unmap", G_CALLBACK(unmap), f);

}
