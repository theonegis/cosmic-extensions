// SPDX-License-Identifier: GPL-3.0-only
#pragma once

// COSMIC can leave a fullscreen window activated on a hidden workspace.
// Consider each live window exactly once, independent of event order.
struct dam_focus {
    void *candidate;
    int invalid;
};

static inline int dam_focus_eligible(int activated, int minimized, int sticky, int here) {
    return activated && !minimized && (sticky || here);
}

static inline void dam_focus_add(struct dam_focus *choice, void *window, int received,
                                 int activated, int minimized, int sticky, int here) {
    if (!received) {
        choice->invalid=1;
    } else if (dam_focus_eligible(activated,minimized,sticky,here)) {
        if (choice->candidate) choice->invalid=1;
        choice->candidate=window;
    }
}

static inline void *dam_focus_result(struct dam_focus choice, int workspace_ready) {
    return workspace_ready && !choice.invalid ? choice.candidate : 0;
}
