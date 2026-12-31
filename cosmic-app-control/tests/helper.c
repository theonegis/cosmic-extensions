// SPDX-License-Identifier: GPL-3.0-only
#include <gtk/gtk.h>
#include <signal.h>
#include <stdio.h>
#include <sys/prctl.h>
#include <unistd.h>

// Deliberately block the UI thread after mapping the test window.
static gboolean hang(gpointer unused) {
    (void)unused;
    printf("blocked\n");
    fflush(stdout);
    sleep(75);
    return G_SOURCE_REMOVE;
}

int main(int argc, char **argv) {
    g_set_prgname("example.fixture");
    gtk_init(&argc, &argv);
    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(window), "Fixture");
    gtk_window_set_default_size(GTK_WINDOW(window), 420, 310);
    gtk_widget_show_all(window);
    pid_t parent = getpid();
    pid_t child = fork();
    if (child == 0) {
        prctl(PR_SET_PDEATHSIG, SIGTERM);
        if (getppid() != parent) return 1;
        while (1) pause();
    }
    printf("%d %d\n", parent, child);
    fflush(stdout);
    g_timeout_add(900, hang, NULL);
    gtk_main();
}
