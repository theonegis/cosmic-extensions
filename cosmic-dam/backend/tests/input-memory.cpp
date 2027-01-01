#include "memory.hpp"
#include <cassert>
int main() {
    Memory m;
    int a,b,c;
    assert(!m.wanted());
    m.identify(&a, "chat"); m.focus(&a, true);
    assert(m.wanted()=="keyboard-us");
    assert(!m.save("other"));
    assert(m.save("wowtype"));
    m.identify(&b,"editor"); m.focus(&b,true); m.focus(&a,false);
    assert(m.wanted()=="keyboard-us");
    m.identify(&c,"chat"); m.close(&a);
    m.focus(&c,true);
    assert(m.wanted()=="wowtype");
    m.focus(&b,false);
    assert(m.wanted()=="wowtype");
    m.close(&c);
    assert(!m.wanted());
    m.focus(&a,true);
    assert(!m.wanted());
    m.identify(&a,"chat"); assert(m.wanted()=="keyboard-us");
    m.save("wowtype");
    m.identify(&a,"editor"); assert(m.wanted()=="keyboard-us");
    m.identify(&a,"chat"); assert(m.wanted()=="keyboard-us");
    m.focus(&a,false); assert(!m.save("wowtype"));
    assert(eligible("wayland_v2","",true,false));
    assert(!eligible("wayland_v2","",false,false));
    assert(!eligible("wayland_v2","qt",true,false));
    assert(!eligible("wayland_v2","",true,true));
    assert(!eligible("xim","",true,false));
}
