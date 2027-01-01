// Test-only driver for an isolated, single-output COSMIC session.
#define main capture_main
#include "../../switch/shot.c"
#undef main

int main(int argc,char **argv) {
    if (argc!=2 || !getenv("DAM_TEST_DESKTOP")) return 2;
    alarm(5);
    snapshot();
    if (!strcmp(argv[1],"counts")) {
        int activated=0,here=0,away=0;
        for (struct window *w=windows;w;w=w->next) {
            if (w->closed) continue;
            if (!w->received) return 1;
            activated+=w->active;
            if (w->minimized) {
                if (on_active_workspace(w)) here++;
                else away++;
            }
        }
        printf("%d %d %d\n",activated,here,away);
        return 0;
    }
    int empty=!strcmp(argv[1],"empty");
    if (!empty && strcmp(argv[1],"occupied")) return 2;
    for (struct space *s=spaces;s;s=s->next) {
        if (!s->handle || s->active) continue;
        int used=0;
        for (struct window *w=windows;w;w=w->next)
            for (struct membership *m=w->spaces;m;m=m->next)
                if (!w->closed && m->space==s) used=1;
        if (used==empty) continue;
        ext_workspace_handle_v1_activate(s->handle);
        ext_workspace_manager_v1_commit(workspaces);
        sync_display();
        return 0;
    }
    return 1;
}
