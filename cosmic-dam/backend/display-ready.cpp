// A stale socket can survive the compositor. Probe once, without a round trip.
#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

int main() {
    const char *display = std::getenv("WAYLAND_DISPLAY");
    if (!display || !*display) return 1;
    const char *runtime = std::getenv("XDG_RUNTIME_DIR");
    const bool absolute = *display == '/';
    if (!absolute && (!runtime || *runtime != '/')) return 1;

    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    int len = std::snprintf(addr.sun_path, sizeof(addr.sun_path), "%s%s%s",
                            absolute ? "" : runtime, absolute ? "" : "/", display);
    if (len < 0 || static_cast<size_t>(len) >= sizeof(addr.sun_path)) return 1;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return 0; // Leave transient resource errors to the service's restart policy.
    int error = connect(fd, reinterpret_cast<sockaddr *>(&addr), sizeof(addr)) == 0 ? 0 : errno;
    close(fd);
    // EAGAIN means a full listen queue, not a dead compositor.
    return error == ENOENT || error == ECONNREFUSED || error == ENOTDIR;
}
