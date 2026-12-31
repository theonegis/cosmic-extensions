// One frame from the private blank test display. Never map or save its pixels.
#define _GNU_SOURCE
#include <assert.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include "source.h"
#include "copy.h"
static struct wl_output *out;
static struct wl_shm *shm;
static struct ext_output_image_capture_source_manager_v1 *sources;
static struct ext_image_copy_capture_manager_v1 *manager;
static int w, h, fmt=-1,done;
static void global(void *d,struct wl_registry*r,uint32_t id,const char*iface,uint32_t v) {
#define BIND(i,x) if (!strcmp(iface,i##_interface.name)) x=wl_registry_bind(r,id,&i##_interface,1)
    BIND(wl_output,out); BIND(wl_shm,shm);
    BIND(ext_output_image_capture_source_manager_v1,sources);
    BIND(ext_image_copy_capture_manager_v1,manager);
}
static void noop(void){}
static void size(void*d,struct ext_image_copy_capture_session_v1*s,uint32_t x,uint32_t y){w=x;h=y;}
static void format(void*d,struct ext_image_copy_capture_session_v1*s,uint32_t f){
    if(f==WL_SHM_FORMAT_ARGB8888||f==WL_SHM_FORMAT_XRGB8888) fmt=f;
}
static void ready(void*d,struct ext_image_copy_capture_frame_v1*f){done=1;}
static void failed(void*d,struct ext_image_copy_capture_frame_v1*f,uint32_t reason){exit(2);}
int main(void){
    const char *dir=getenv("XDG_RUNTIME_DIR");
    assert(dir&&strstr(dir,"/cosmic-privacy/build/display-"));
    const char *name=getenv("WAYLAND_DISPLAY");
    assert(name&&!strncmp(name,"wayland-",8)&&!strchr(name,'/')&&!getenv("WAYLAND_SOCKET"));
    alarm(6);
    struct wl_display *display=wl_display_connect(NULL);assert(display);
    struct wl_registry *reg=wl_display_get_registry(display);
    const struct wl_registry_listener globals={global,(void*)noop};
    wl_registry_add_listener(reg,&globals,NULL);wl_display_roundtrip(display);
    assert(out&&shm&&sources&&manager);
    struct ext_image_capture_source_v1 *source=ext_output_image_capture_source_manager_v1_create_source(sources,out);
    struct ext_image_copy_capture_session_v1 *s=ext_image_copy_capture_manager_v1_create_session(manager,source,0);
    const struct ext_image_copy_capture_session_v1_listener sl={size,format,(void*)noop,(void*)noop,(void*)noop,(void*)noop};
    ext_image_copy_capture_session_v1_add_listener(s,&sl,NULL);
    wl_display_roundtrip(display);assert(w>0&&h>0&&fmt!=-1);
    int fd=memfd_create("private-test",MFD_CLOEXEC);
    assert(!ftruncate(fd,w*h*4));
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,w*h*4);
    struct wl_buffer *buffer=wl_shm_pool_create_buffer(pool,0,w,h,w*4,fmt);
    struct ext_image_copy_capture_frame_v1*f=ext_image_copy_capture_session_v1_create_frame(s);
    const struct ext_image_copy_capture_frame_v1_listener fl={(void*)noop,(void*)noop,(void*)noop,ready,failed};
    ext_image_copy_capture_frame_v1_add_listener(f,&fl,NULL);
    ext_image_copy_capture_frame_v1_attach_buffer(f,buffer);
    ext_image_copy_capture_frame_v1_damage_buffer(f,0,0,w,h);
    ext_image_copy_capture_frame_v1_capture(f);
    while(!done)assert(wl_display_dispatch(display)>=0);
    sleep(1);
    return 0;
}
