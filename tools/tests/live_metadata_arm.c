// Exercise the exact Direct leaf ABI in the Linux arm64 guest. The caller
// supplies neither a path nor a run selector, only its own borrowed handle.
#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

struct buffer { unsigned char *data; uint64_t len, cap; };
struct result { int64_t rc; uint64_t status; };
extern struct result live_metadata(uint64_t, uint64_t *, struct buffer *);
#define READ_ONLY (UINT64_C(1) << 32)

static void check(uint64_t handle, int directory, unsigned len, unsigned cap, int error) {
    unsigned char data[4096];
    memset(data, 0x55, sizeof(data));
    struct buffer buf = {data, len, cap};
    uint64_t row[4] = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
    struct result result = live_metadata(handle, row, directory ? &buf : NULL);
    assert(result.status == 0 && result.rc == -error);
    assert(buf.data == data && buf.cap == cap);
    size_t written = 0;
    if (error) {
        for (size_t i = 0; i < 4; i++) assert(row[i] == UINT64_MAX);
        assert(buf.len == len);
    } else {
        struct stat st;
        assert(!fstat((int)handle, &st));
        assert(row[0] == (st.st_uid == geteuid()));
        assert(row[1] == (st.st_mode & 07777));
        assert(row[2] == st.st_dev && row[3] == st.st_ino);
        if (directory) {
            char canonical[4096];
            assert(realpath("alias", canonical));
            written = strlen(canonical);
            assert(buf.len == written && !memcmp(data, canonical, written));
        }
    }
    for (size_t i = written; i < sizeof(data); i++) assert(data[i] == 0x55);
}

int main(void) {
    assert(!mkdir("project", 0700));
    assert(!symlink("project", "alias"));
    int dir = open("alias", O_PATH | O_DIRECTORY | O_CLOEXEC);
    int file = open("plain", O_CREAT | O_EXCL | O_RDONLY | O_CLOEXEC, 0600);
    assert(dir >= 0 && file >= 0);
    uint64_t d = READ_ONLY | dir, f = READ_ONLY | file;
    check(dir, 1, 0, 4096, EACCES);
    check(d | (2 * READ_ONLY), 1, 0, 4096, EACCES);
    check(d, 1, 1, 4096, EACCES);
    check(d, 1, 0, 4095, ERANGE);
    check(d, 0, 0, 0, EACCES);
    check(f, 1, 0, 4096, EACCES);
    check(f, 0, 0, 0, 0);
    assert(lseek(file, 0, SEEK_CUR) == 0);
    check(d, 1, 0, 4096, 0);
    assert(!chmod("project", 0751));
    check(d, 1, 0, 4096, 0);
    if (!geteuid()) {
        assert(!chown("project", 123, 123));
        check(d, 1, 0, 4096, 0);
    }
    assert(!rmdir("project"));
    check(d, 1, 0, 4096, ESTALE);
    assert(!close(dir) && !close(file));
    check(d, 1, 0, 4096, EBADF);
    puts("arm64 held metadata and refusals passed");
}
