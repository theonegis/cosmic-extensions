// SPDX-License-Identifier: GPL-3.0-only
#pragma once
#include <algorithm>
#include <map>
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
    using Key = const void *;
    std::map<Key, std::string> windows;
    std::map<std::string, std::string> saved;
    Key active = nullptr;

public:
    void reset() { saved.clear(); }
    void identify(Key key, const std::string &app) {
        auto &entry = windows[key];
        if (entry == app) return;
        auto old = std::exchange(entry, app);
        if (!old.empty() && std::none_of(windows.begin(), windows.end(),
            [&](const auto &item) { return item.second == old; })) saved.erase(old);
    }
    void focus(Key key, bool on) {
        if (on) active = key;
        else if (active == key) active = nullptr;
    }
    void close(Key key) {
        focus(key, false);
        identify(key, {});
        windows.erase(key);
    }
    std::optional<std::string> wanted() const {
        auto w = windows.find(active);
        if (w == windows.end() || w->second.empty()) return {};
        auto it = saved.find(w->second);
        return it == saved.end() ? "keyboard-us" : it->second;
    }
    static bool supported(const std::string &name) {
        return name == "keyboard-us" || name == "wowtype";
    }
    bool save(const std::string &name) {
        if (!supported(name) || !wanted()) return false;
        saved[windows.at(active)] = name;
        return true;
    }
};
