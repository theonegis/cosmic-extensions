// No real desktop or capture permission needed. Reuse the production selector.
#define main capture_main
#include "../../switch/shot.c"
#undef main
#include <assert.h>

int main(void) {
    struct space current={.active=1}, background={.next=&current};
    current.handle=(void *)&current;
    background.handle=(void *)&background;
    spaces=&background;
    struct window video={.active=1,.received=1};
    struct window utility={.active=1,.received=1,.next=&video};
    windows=&utility;
    membership(&video,background.handle,1);
    membership(&utility,current.handle,1);

    // An activated fullscreen video is still reported after switching away.
    assert(!focused());
    workspace_ready=1;
    assert(focused()==&utility);
    windows=&video;
    video.next=&utility;
    utility.next=NULL;
    assert(focused()==&utility);
    current.active=0;
    background.active=1;
    assert(focused()==&video);
    current.active=1; // ambiguous focus across two outputs
    assert(!focused());
    background.active=0;
    utility.minimized=1;
    assert(!focused());
    utility.minimized=0;
    video.received=0;
    assert(!focused());
    video.received=1;
    membership(&utility,current.handle,0);
    assert(!focused());
    utility.sticky=1;
    assert(focused()==&utility);
    utility.sticky=0;
    membership(&utility,background.handle,1);
    membership(&utility,current.handle,1);
    membership(&utility,current.handle,1);
    assert(focused()==&utility);
    char *ids[]={"selected",NULL};
    wanted=ids;
    video.app_id=utility.app_id=ids[0];
    utility.active=0;
    assert(selected()==&utility);
    membership(&video,current.handle,1);
    assert(!selected() && matches==2);
    video.minimized=1;
    assert(selected()==&utility);
    utility.app_id=NULL;
    assert(!selected());
    wanted=NULL;
    utility.active=1;
    utility.closed=1;
    assert(!focused());
    membership(&utility,current.handle,0);
    membership(&utility,background.handle,0);
    membership(&video,background.handle,0);
    return 0;
}
