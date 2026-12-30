// Request live backdrop blur on GTK's existing Wayland surface.
// The surface covers the output to catch outside clicks. Only the panel blurs.
#include <gdk/gdkwayland.h>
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
    gboolean supported;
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
    GtkWidget *top = gtk_widget_get_toplevel(panel);
    GdkWindow *win = gtk_widget_get_window(top);
    struct wl_surface *surface = f->supported && gtk_widget_get_mapped(panel) && win
        ? gdk_wayland_window_get_wl_surface(win) : NULL;
    GtkStyleContext *style = gtk_widget_get_style_context(panel);
    if (surface && !f->effect) {
        f->effect = ext_background_effect_manager_v1_get_background_effect(f->manager, surface);
        gtk_style_context_add_class(style, "frosted");
    } else if (!surface && f->effect) {
        reset_effect(f);
        gtk_style_context_remove_class(style, "frosted");
    }
    gtk_widget_queue_draw(panel);
}

// Use logical coordinates, even on HiDPI screens. Send state before GTK
// commits its buffer. Never commit the wl_surface independently of GTK.
static gboolean draw(GtkWidget *panel, cairo_t *cr, Frost *f) {
    // On remap GTK can emit map before the new wl_surface exists.
    if (f->supported && !f->effect && gtk_widget_get_mapped(panel))
        refresh(f);
    if (!f->effect || gtk_widget_get_opacity(panel) == 0)
        return FALSE;
    GdkRectangle rect = { .width = gtk_widget_get_allocated_width(panel),
                          .height = gtk_widget_get_allocated_height(panel) };
    if (!gtk_widget_translate_coordinates(panel, gtk_widget_get_toplevel(panel),
                                          0, 0, &rect.x, &rect.y) ||
        gdk_rectangle_equal(&rect, &f->last))
        return FALSE;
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
    return FALSE;
}

static void capabilities(void *data, struct ext_background_effect_manager_v1 *manager,
                         uint32_t flags) {
    Frost *f = data;
    f->supported = (flags & EXT_BACKGROUND_EFFECT_MANAGER_V1_CAPABILITY_BLUR) != 0;
    refresh(f);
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

static void release(gpointer data) {
    Frost *f = data;
    reset_effect(f);
    if (f->manager)
        ext_background_effect_manager_v1_destroy(f->manager);
    wl_registry_destroy(f->registry);
    g_free(f);
}

void frost_attach(GtkWidget *panel, int radius) {
    GdkDisplay *display = gtk_widget_get_display(panel);
    if (!GDK_IS_WAYLAND_DISPLAY(display) || g_object_get_data(G_OBJECT(panel), "search-frost"))
        return;
    Frost *f = g_new0(Frost, 1);
    f->panel = panel;
    f->radius = radius;
    f->compositor = gdk_wayland_display_get_wl_compositor(display);
    f->registry = wl_display_get_registry(gdk_wayland_display_get_wl_display(display));
    wl_registry_add_listener(f->registry, &registry_listener, f);
    g_object_set_data_full(G_OBJECT(panel), "search-frost", f, release);
    g_signal_connect_swapped(panel, "map", G_CALLBACK(refresh), f);
    g_signal_connect_swapped(panel, "unmap", G_CALLBACK(refresh), f);
    g_signal_connect(panel, "draw", G_CALLBACK(draw), f);
}
