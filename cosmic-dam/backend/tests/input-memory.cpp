#include "memory.hpp"
#include <cassert>
int main() {
    Memory m;
    int a,b,c,one,two;
    m.workspace(&one,true);
    m.membership(&a,&one,true);
    m.membership(&b,&one,true);
    m.membership(&c,&one,true);
    m.focus(&b,false);
    m.focus(&c,false);
    m.done();
    assert(!m.wanted());
    m.identify(&a, "chat"); m.focus(&a, true);
    assert(m.wanted()=="keyboard-us");
    assert(!m.save("other"));
    assert(m.save("wowtype"));
    m.identify(&b,"editor"); m.focus(&b,true);
    assert(!m.wanted() && !m.save("keyboard-us")); // ambiguous, never pick last
    m.focus(&a,false);
    assert(m.wanted()=="keyboard-us");
    m.identify(&c,"chat"); m.close(&a);
    m.focus(&b,false);
    m.focus(&c,true);
    assert(m.wanted()=="wowtype");
    m.focus(&b,false);
    assert(m.wanted()=="wowtype");
    m.close(&c);
    assert(!m.wanted());
    m.membership(&a,&one,true);
    m.focus(&a,true);
    assert(!m.wanted());
    m.identify(&a,"chat"); assert(m.wanted()=="keyboard-us");
    m.save("wowtype");
    m.identify(&a,"editor"); assert(m.wanted()=="keyboard-us");
    m.identify(&a,"chat"); assert(m.wanted()=="keyboard-us");
    m.focus(&a,false); assert(!m.save("wowtype"));
    // An activated fullscreen window survives a workspace switch. Resolve
    // the target from membership, even if the last event came from behind.
    m.membership(&b,&one,false);
    m.membership(&b,&two,true);
    m.focus(&a,true);
    m.focus(&b,true);
    assert(m.save("wowtype"));
    m.workspace(&one,false);
    m.workspace(&two,true);
    assert(!m.wanted() && !m.save("wowtype"));
    m.done();
    assert(m.wanted()=="keyboard-us");
    m.workspace(&one,true);
    m.done();
    assert(!m.wanted() && !m.save("keyboard-us"));
    m.focus(&b,true,true);
    assert(m.wanted()=="wowtype");
    m.removeSpace(&one);
    m.done();
    assert(!m.wanted() && !m.save("keyboard-us"));
    m.focus(&a,true,false,true);
    assert(m.wanted()=="wowtype");
    m.identify(&c,"pending");
    assert(!m.wanted());
    m.close(&c);
    assert(m.wanted()=="wowtype");
    assert(eligible("wayland_v2","",true,false));
    assert(!eligible("wayland_v2","",false,false));
    assert(!eligible("wayland_v2","qt",true,false));
    assert(!eligible("wayland_v2","",true,true));
    assert(!eligible("xim","",true,false));
}
