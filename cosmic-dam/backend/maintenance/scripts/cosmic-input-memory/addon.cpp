// SPDX-License-Identifier: GPL-3.0-only
#include "memory.hpp"
#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>
#include <fcitx/instance.h>
#include <fcitx-module/wayland/wayland_public.h>
#include <fcitx-utils/event.h>
#include <fcitx-config/option.h>
#include <fcitx-config/iniparser.h>
#include "ext-workspace-v1.h"
#include "ext-foreign-toplevel-list-v1.h"
#include "cosmic-toplevel-info-unstable-v1.h"

namespace {
using namespace fcitx;
using Foreign = ext_foreign_toplevel_handle_v1;
using Cosmic = zcosmic_toplevel_handle_v1;
using List = ext_foreign_toplevel_list_v1;
using Info = zcosmic_toplevel_info_v1;
using Workspaces = ext_workspace_manager_v1;
using Space = ext_workspace_handle_v1;
using Group = ext_workspace_group_handle_v1;

bool usable(InputContext *ic) {
    if (!ic) return false;
    auto flags = ic->capabilityFlags();
    return eligible(ic->frontendName(), ic->program(), ic->hasFocus(),
                    flags.testAny(CapabilityFlag::PasswordOrSensitive) ||
                    flags.test(CapabilityFlag::Disable));
}

class Display {
    Instance *instance;
    FocusGroup *group;
    wl_registry *registry;
    uint32_t listId = 0, infoId = 0, workspaceId = 0;
    Workspaces *workspaces = nullptr;
    std::set<Space *> spaces;
    std::set<Group *> groups;
    List *list = nullptr;
    Info *info = nullptr;
    std::map<Foreign *, Cosmic *> handles;
    Memory memory;
    std::unique_ptr<EventSource> pending;
    bool restoring = false;
    bool enabled;
    bool adopt;
    bool receivedState = false;

    // Defer only to the end of this event dispatch. Never cache an IC pointer
    // or act on the window that was active when the callback was scheduled.
    void restore() {
        auto *ic = group->focusedInputContext();
        auto target = memory.wanted();
        if (!enabled || !target || !usable(ic)) return;
        auto current = instance->inputMethod(ic);
        // On hot-load, preserve the user's selection in the existing field.
        if (std::exchange(adopt, false)) {
            memory.save(current);
            return;
        }
        if (Memory::supported(current) && current != *target) {
            restoring = true;
            instance->setCurrentInputMethod(ic, *target, true);
            restoring = false;
        }
    }
    void schedule() {
        if (!pending) {
            pending = instance->eventLoop().addDeferEvent([this](EventSource *s) {
                s->setEnabled(false);
                restore();
                return true;
            });
        }
        pending->setOneShot();
    }
    template<class T> void listen(T *obj) {
        wl_proxy_add_dispatcher(reinterpret_cast<wl_proxy *>(obj), dispatch, this, nullptr);
    }
    void clear() {
        for (auto [window, state] : handles) {
            zcosmic_toplevel_handle_v1_destroy(state);
            ext_foreign_toplevel_handle_v1_destroy(window);
        }
        handles.clear();
        for (auto *space : spaces) ext_workspace_handle_v1_destroy(space);
        for (auto *g : groups) ext_workspace_group_handle_v1_destroy(g);
        spaces.clear();
        groups.clear();
        if (workspaces) {
            ext_workspace_manager_v1_stop(workspaces);
            ext_workspace_manager_v1_destroy(workspaces);
            workspaces = nullptr;
        }
        memory = {};
        receivedState = false;
        if (list) ext_foreign_toplevel_list_v1_destroy(list);
        if (info) zcosmic_toplevel_info_v1_destroy(info);
        list = nullptr;
        info = nullptr;
    }
    static int dispatch(const void *self, void *obj, uint32_t, const wl_message *msg, wl_argument *a) {
        auto &d = *const_cast<Display *>(static_cast<const Display *>(self));
        d.event(obj, msg->name, a);
        return 0;
    }
    void event(void *obj, std::string_view name, wl_argument *a) {
        if (obj == registry) {
            if (name == "global_remove") {
                for (auto *id : {&listId, &infoId, &workspaceId}) {
                    if (a[0].u == *id) {
                        clear();
                        *id = 0;
                    }
                }
                return;
            }
            std::string_view iface(a[1].s);
            if (iface == ext_foreign_toplevel_list_v1_interface.name) listId = a[0].u;
            if (iface == zcosmic_toplevel_info_v1_interface.name && a[2].u >= 3) infoId = a[0].u;
            if (iface == ext_workspace_manager_v1_interface.name) workspaceId = a[0].u;
            if (!info && listId && infoId && workspaceId) {
                workspaces = static_cast<Workspaces *>(wl_registry_bind(registry, workspaceId,
                    &ext_workspace_manager_v1_interface, 1));
                listen(workspaces);
                info = static_cast<Info *>(wl_registry_bind(registry, infoId,
                    &zcosmic_toplevel_info_v1_interface, 3));
                list = static_cast<List *>(wl_registry_bind(registry, listId,
                    &ext_foreign_toplevel_list_v1_interface, 1));
                listen(info);
                listen(list);
            }
        } else if (obj == workspaces) {
            if (name == "workspace") {
                auto *space = reinterpret_cast<Space *>(a[0].o);
                spaces.insert(space);
                memory.workspace(space, false);
                listen(space);
            } else if (name == "workspace_group") {
                auto *g = reinterpret_cast<Group *>(a[0].o);
                groups.insert(g);
                listen(g);
            } else if (name == "done") {
                memory.done();
                schedule();
            } else if (name == "finished") {
                ext_workspace_manager_v1_destroy(workspaces);
                workspaces = nullptr;
                workspaceId = 0;
                clear();
            }
        } else if (auto *space = static_cast<Space *>(obj); spaces.contains(space)) {
            if (name == "state") {
                memory.workspace(space, a[0].u & EXT_WORKSPACE_HANDLE_V1_STATE_ACTIVE);
            } else if (name == "removed") {
                memory.removeSpace(space);
                spaces.erase(space);
                ext_workspace_handle_v1_destroy(space);
            }
        } else if (auto *g = static_cast<Group *>(obj); groups.contains(g)) {
            if (name == "removed") {
                groups.erase(g);
                ext_workspace_group_handle_v1_destroy(g);
            }
        } else if (obj == list && name == "finished") {
            clear();
            listId = 0;
        } else if (obj == list && name == "toplevel") {
            auto *w = reinterpret_cast<Foreign *>(a[0].o);
            auto *state = zcosmic_toplevel_info_v1_get_cosmic_toplevel(info, w);
            handles.emplace(w, state);
            memory.identify(state, {});
            listen(w);
            listen(state);
        } else if (name == "ext_workspace_enter" || name == "ext_workspace_leave") {
            memory.membership(obj, a[0].o, name == "ext_workspace_enter");
            schedule();
        } else if (name == "app_id" || name == "closed" || name == "state") {
            auto before = memory.wanted();
            if (name == "state") {
                auto *values = static_cast<uint32_t *>(a[0].a->data);
                bool active = false, minimized = false, sticky = false;
                for (size_t n = 0; n < a[0].a->size / sizeof(uint32_t); ++n) {
                    active |= values[n] == ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_ACTIVATED;
                    minimized |= values[n] == ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_MINIMIZED;
                    sticky |= values[n] == ZCOSMIC_TOPLEVEL_HANDLE_V1_STATE_STICKY;
                }
                receivedState = true;
                memory.focus(obj, active, minimized, sticky);
            } else if (auto it = handles.find(static_cast<Foreign *>(obj)); it != handles.end()) {
                if (name == "closed") {
                    memory.close(it->second);
                    zcosmic_toplevel_handle_v1_destroy(it->second);
                    ext_foreign_toplevel_handle_v1_destroy(it->first);
                    handles.erase(it);
                } else {
                    memory.identify(it->second, a[0].s);
                }
            }
            if (memory.wanted() != before) schedule();
        }
    }
public:
    bool ready() const { return receivedState && memory.ready(); }
    void enable(bool on) {
        if (enabled == on) return;
        enabled = on;
        memory.reset();
        if (on) schedule();
    }
    Display(Instance *instance, wl_display *display, FocusGroup *group, bool on)
        : instance(instance), group(group), registry(wl_display_get_registry(display)),
          enabled(on), adopt(on && usable(group->focusedInputContext())) {
        listen(registry);
    }
    ~Display() {
        clear();
        wl_registry_destroy(registry);
    }
    void input(InputContext *ic, Event &event) {
        if (!enabled || restoring || ic->focusGroup() != group) return;
        if (event.type() == EventType::InputContextFocusOut) {
            adopt = false;
            return;
        }
        if (event.type() == EventType::InputContextSwitchInputMethod) {
            auto reason = static_cast<InputContextSwitchInputMethodEvent &>(event).reason();
            if (reason == InputMethodSwitchedReason::CapabilityChanged ||
                reason == InputMethodSwitchedReason::GroupChange || !usable(ic)) return;
            memory.save(instance->inputMethod(ic));
        } else if (usable(ic)) {
            schedule();
        }
    }
};

// Expose readiness, never window identifiers or input content, through
// Fcitx's own GetConfig endpoint for the migration and DAM status page.
FCITX_CONFIGURATION(MemoryStatus,
    HiddenOption<bool> ready{this, "Ready", "COSMIC window events received", false};
    Option<bool> enabled{this, "Enabled", "Remember input method by application", true};
);

class Addon final : public AddonInstance {
    std::map<wl_display *, std::unique_ptr<Display>> displays;
    std::unique_ptr<HandlerTableEntry<WaylandConnectionCreated>> opened;
    std::unique_ptr<HandlerTableEntry<WaylandConnectionClosed>> closed;
    std::vector<std::unique_ptr<HandlerTableEntry<EventHandler>>> watchers;
public:
    mutable MemoryStatus status;
    const Configuration *getConfig() const override {
        status.ready.setValue(std::any_of(displays.begin(), displays.end(),
            [](const auto &item) { return item.second->ready(); }));
        return &status;
    }
    void reloadConfig() override {
        RawConfig config;
        readAsIni(config, "conf/cosmicmemory.conf");
        auto *value = config.valueByPath("Enabled");
        status.enabled.setValue(!value || *value == "True");
        for (auto &item : displays) item.second->enable(*status.enabled);
    }
    void setConfig(const RawConfig &data) override {
        if (auto *value = data.valueByPath("Enabled"); value && (*value == "True" || *value == "False")) {
            RawConfig config;
            config["Enabled"] = *value;
            if (safeSaveAsIni(config, "conf/cosmicmemory.conf")) reloadConfig();
        }
    }
    explicit Addon(AddonManager *manager) {
        auto *instance = manager->instance();
        auto *wayland = manager->addon("wayland", true);
        if (!wayland || manager->version().toString() != DAM_FCITX_VERSION) return;
        reloadConfig();
        opened = wayland->call<IWaylandModule::addConnectionCreatedCallback>(
            [this, instance](const std::string &, wl_display *display, FocusGroup *group) {
                if (group) displays[display] = std::make_unique<Display>(instance, display, group, *status.enabled);
            });
        closed = wayland->call<IWaylandModule::addConnectionClosedCallback>(
            [this](const std::string &, wl_display *display) { displays.erase(display); });
        for (auto type : { EventType::InputContextFocusIn, EventType::InputContextFocusOut,
                           EventType::InputContextCapabilityChanged,
                           EventType::InputContextSwitchInputMethod }) {
            watchers.push_back(instance->watchEvent(type, EventWatcherPhase::PostInputMethod,
                [this](Event &event) {
                    auto *ic = static_cast<InputContextEvent &>(event).inputContext();
                    for (auto &item : displays) item.second->input(ic, event);
                }));
        }
    }
};

class Factory final : public AddonFactory {
    AddonInstance *create(AddonManager *manager) override { return new Addon(manager); }
};
}
FCITX_ADDON_FACTORY_V2(cosmicmemory, Factory);
