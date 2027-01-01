// SPDX-License-Identifier: GPL-3.0-only
// COSMIC's overlap protocol supplies layer-local coordinates even when both
// surfaces occupy the bottom layer. Never infer widget positions from files.
#include <gdk/wayland/gdkwayland.h>
#include <gtk/gtk.h>
#include <wayland-client.h>
#include <string.h>

extern struct wl_proxy *gtk_layer_get_zwlr_layer_surface_v1(GtkWindow *window);

// Wire signatures for zcosmic_overlap_notify_v1, version 1. GTK owns the
// zwlr_layer_surface_v1. No dependency on the compositor or a second connection.
static const struct wl_interface *untyped[8] = {0};
static const struct wl_message events[] = {
    {"toplevel_enter", "oiiii", untyped}, {"toplevel_leave", "o", untyped},
    {"layer_enter", "ssuuiiii", untyped}, {"layer_leave", "s", untyped},
};
static const struct wl_message release[] = {{"destroy", "", NULL}};
static const struct wl_interface notification = {
    "zcosmic_overlap_notification_v1", 1, 1, release, 4, events
};
static const struct wl_interface *args[] = {&notification, NULL};
static const struct wl_message requests[] = {{"notify_on_overlap", "no", args}};
static const struct wl_interface manager = {"zcosmic_overlap_notify_v1", 1, 1, requests, 0, NULL};

typedef struct {
    GtkWindow *window; // owns this state
    struct wl_registry *registry;
    struct wl_proxy *subscription;
    GHashTable *widgets;
} Desktop;

static void update(Desktop *d) {
    GdkSurface *surface = gtk_native_get_surface(GTK_NATIVE(d->window));
    if (!surface || gdk_surface_is_destroyed(surface)) return;
    cairo_rectangle_int_t bounds = {
        0, 0, gdk_surface_get_width(surface), gdk_surface_get_height(surface)
    };
    cairo_region_t *input = cairo_region_create_rectangle(&bounds);
    GHashTableIter iter;
    g_hash_table_iter_init(&iter, d->widgets);
    gpointer rect;
    while (g_hash_table_iter_next(&iter, NULL, &rect))
        cairo_region_subtract_rectangle(input, rect);
    gdk_surface_set_input_region(surface, input);
    cairo_region_destroy(input);
    gtk_widget_queue_draw(GTK_WIDGET(d->window));
}

static int dispatch(const void *impl, void *target, uint32_t op,
                    const struct wl_message *msg, union wl_argument *a) {
    Desktop *d = wl_proxy_get_user_data(target);
    switch (op) {
    case 2: // layer_enter(identifier, namespace, exclusive, layer, x, y, w, h)
        if (!g_str_has_prefix(a[1].s, "cosmic-desktop-")) return 0;
        cairo_rectangle_int_t *rect = g_new(cairo_rectangle_int_t, 1);
        *rect = (cairo_rectangle_int_t){a[4].i, a[5].i, a[6].i, a[7].i};
        g_hash_table_replace(d->widgets, g_strdup(a[0].s), rect);
        update(d);
        break;
    case 3:
        if (g_hash_table_remove(d->widgets, a[0].s)) update(d);
        break;
    }
    return 0;
}

static void global(void *data, struct wl_registry *registry, uint32_t name,
                   const char *interface, uint32_t version) {
    Desktop *d = data;
    if (d->subscription || strcmp(interface, manager.name)) return;
    struct wl_proxy *layer = gtk_layer_get_zwlr_layer_surface_v1(d->window);
    if (!layer) return;
    struct wl_proxy *m = wl_registry_bind(registry, name, &manager, 1);
    d->subscription = wl_proxy_marshal_flags(m, 0, &notification, 1, 0, NULL, layer);
    wl_proxy_add_dispatcher(d->subscription, dispatch, NULL, d);
    wl_proxy_destroy(m);
}
static void removed(void *data, struct wl_registry *registry, uint32_t name) {}
static const struct wl_registry_listener listener = {global, removed};
static void cleanup(gpointer data) {
    Desktop *d = data;
    if (d->subscription)
        wl_proxy_marshal_flags(d->subscription, 0, NULL, 1, WL_MARSHAL_FLAG_DESTROY);
    wl_registry_destroy(d->registry);
    g_hash_table_unref(d->widgets);
    g_free(d);
}
static void resize(GdkSurface *surface, int width, int height, GtkWindow *window) {
    Desktop *d = g_object_get_data(G_OBJECT(window), "desktop-overlap");
    if (d && g_hash_table_size(d->widgets)) update(d);
}
void desktop_overlap(GtkWindow *window) {
    GdkSurface *s = gtk_native_get_surface(GTK_NATIVE(window));
    if (!s || !GDK_IS_WAYLAND_DISPLAY(gdk_surface_get_display(s))) return;
    Desktop *d = g_new0(Desktop, 1);
    d->window = window;
    d->widgets = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, g_free);
    d->registry = wl_display_get_registry(gdk_wayland_display_get_wl_display(gdk_surface_get_display(s)));
    wl_registry_add_listener(d->registry, &listener, d);
    g_object_set_data_full(G_OBJECT(window), "desktop-overlap", d, cleanup);
    g_signal_connect_object(s, "layout", G_CALLBACK(resize), window, 0);
}
