// SPDX-License-Identifier: GPL-3.0-only
#pragma once
#include <algorithm>
#include <map>
#include <set>
#include "../../../switch/focus.h"
#include <utility>
#include <optional>
#include <string>
#include <string_view>

inline bool eligible(std::string_view frontend, std::string_view program,
                     bool focused, bool restricted) {
    return frontend == "wayland_v2" && program.empty() && focused && !restricted;
}

// Handles identify windows only during their lifetime. Multiple windows share
// the same choice, which disappears together with the final window.
class Memory {
    using Key = void *;
    struct Window {
        std::string app;
        std::set<Key> spaces;
        bool known = false, activated = false, minimized = false, sticky = false;
    };
    std::map<Key, Window> windows;
    std::set<Key> activeSpaces;
    std::map<std::string, std::string> saved;
    bool settled = false;

    const std::string *target() const {
        dam_focus choice{};
        for (const auto &[key, window] : windows) {
            bool here = std::any_of(window.spaces.begin(), window.spaces.end(),
                [&](Key space) { return activeSpaces.contains(space); });
            dam_focus_add(&choice, key, window.known, window.activated,
                          window.minimized, window.sticky, here);
        }
        auto key = dam_focus_result(choice, settled);
        if (!key) return nullptr;
        const auto &app = windows.at(key).app;
        return app.empty() ? nullptr : &app;
    }

public:
    void reset() { saved.clear(); }
    void workspace(Key space, bool active) {
        settled = false;
        if (active) activeSpaces.insert(space);
        else activeSpaces.erase(space);
    }
    void removeSpace(Key space) {
        workspace(space, false);
        for (auto &item : windows) item.second.spaces.erase(space);
    }
    void done() { settled = true; }
    bool ready() const { return settled; }
    void membership(Key key, Key space, bool enter) {
        auto &spaces = windows[key].spaces;
        if (enter) spaces.insert(space);
        else spaces.erase(space);
    }
    void identify(Key key, const std::string &app) {
        auto &entry = windows[key].app;
        if (entry == app) return;
        auto old = std::exchange(entry, app);
        if (!old.empty() && std::none_of(windows.begin(), windows.end(),
            [&](const auto &item) { return item.second.app == old; })) saved.erase(old);
    }
    void focus(Key key, bool on, bool minimized = false, bool sticky = false) {
        auto &window = windows[key];
        window.known = true;
        window.activated = on;
        window.minimized = minimized;
        window.sticky = sticky;
    }
    void close(Key key) {
        identify(key, {});
        windows.erase(key);
    }
    std::optional<std::string> wanted() const {
        auto app = target();
        if (!app) return {};
        auto it = saved.find(*app);
        return it == saved.end() ? "keyboard-us" : it->second;
    }
    static bool supported(const std::string &name) {
        return name == "keyboard-us" || name == "wowtype";
    }
    bool save(const std::string &name) {
        auto app = target();
        if (!app || !supported(name)) return false;
        saved[*app] = name;
        return true;
    }
};
