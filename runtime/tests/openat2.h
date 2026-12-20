#include <errno.h>
#include <fcntl.h>
#include <sys/syscall.h>
#include <unistd.h>

static int missing_openat2(void) {
    uint64_t how[3] = {O_RDONLY | O_DIRECTORY, 0, 8};
    int fd = syscall(SYS_openat2,AT_FDCWD,".",how,sizeof how);
    if (fd < 0) {
        assert(errno == ENOSYS);
        return 1;
    }
    assert(!close(fd));
    return 0;
}
