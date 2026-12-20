/* Linux x86-64. From the repository root in bash:
   tmp=$(mktemp -d)
   hirsel build tools/tests/live-metadata --frozen -o target/metadata
   cc -std=c11 -Wall -Wextra -Werror -O2 -Wl,--wrap=checker_stat tools/tests/git-credential.c \
      tools/self-hosting/{git-credential,checker-files,checker-stat}-x86_64.s -o "$tmp/law"
   image=$PWD/target/metadata
   (cd "$tmp" && ./law "$image" </dev/null)
*/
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
#include <sys/wait.h>
#include <unistd.h>

#define READ (1UL << 32)
enum { UNAVAILABLE, LIVE, RECORD, REPLAY };
struct bytes { const char *data; long len; };
struct metadata { uint64_t owned_by_caller, mode; };
struct facts { uint64_t owned_by_caller, mode, device, inode; };
struct buffer { unsigned char *data; uint64_t len, cap; };
extern long generation_open(long, const struct bytes *);
extern long git_credential_metadata(uint64_t, struct metadata *, uint64_t);
extern long live_metadata(uint64_t, struct facts *, uint64_t, struct buffer *);
extern long __real_checker_stat(int, uint64_t *);

static unsigned calls;
static int other_owner;
static enum { MATCH, WRONG_DEVICE, WRONG_INODE, STAT_ERROR } second;
static int temporary;

long __wrap_checker_stat(int fd, uint64_t *facts) {
    ++calls;
    long rc = __real_checker_stat(fd, facts);
    if (!rc && other_owner) {
        facts[4] ^= 0x80000000u;
    }
    if (!rc && calls == 2) {
        temporary = fd;
        if (second == STAT_ERROR) return -EIO;
        if (second == WRONG_DEVICE) facts[0]++;
        if (second == WRONG_INODE) facts[1]++;
    }
    return rc;
}

static void refused(uint64_t file, uint64_t run, long error, unsigned issues) {
    struct metadata out = {UINT64_MAX, UINT64_MAX};
    calls = 0;
    assert(git_credential_metadata(file, &out, run) == error);
    assert(calls == issues);
    assert(out.owned_by_caller == UINT64_MAX && out.mode == UINT64_MAX);
}

static void inspect(uint64_t file, unsigned mode, unsigned owner) {
    struct metadata out = {UINT64_MAX, UINT64_MAX};
    calls = 0;
    assert(!git_credential_metadata(file, &out, LIVE));
    assert(calls == 1 && out.owned_by_caller == owner && out.mode == mode);
    struct facts full;
    struct stat s;
    assert(!fstat((int)file, &s));
    calls = 0;
    assert(!live_metadata(file, &full, LIVE, NULL));
    assert(calls == 1 && full.owned_by_caller == owner && full.mode == mode);
    assert(full.device == s.st_dev && full.inode == s.st_ino);
    assert(fcntl((int)file, F_GETFD) == FD_CLOEXEC);
    assert(lseek((int)file, 0, SEEK_CUR) == 0);
}

static void directory(uint64_t handle, uint64_t run, unsigned len, unsigned cap,
                      long expected, unsigned issues, const char *path) {
    unsigned char data[4096];
    memset(data, 0xa5, sizeof(data));
    struct buffer buf = {data, len, cap};
    struct facts out = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
    calls = 0;
    temporary = -1;
    assert(live_metadata(handle, &out, run, &buf) == expected);
    assert(calls == issues && buf.data == data && buf.cap == cap);
    if (temporary >= 0) {
        assert(fcntl(temporary, F_GETFD) == -1 && errno == EBADF);
    }
    if (expected) {
        assert(out.owned_by_caller == UINT64_MAX && out.mode == UINT64_MAX);
        assert(out.device == UINT64_MAX && out.inode == UINT64_MAX && buf.len == len);
    } else {
        struct stat s;
        assert(!fstat((int)handle, &s) && S_ISDIR(s.st_mode));
        assert(out.device == s.st_dev && out.inode == s.st_ino);
        assert(out.mode == (s.st_mode & 07777));
        assert(out.owned_by_caller == ((s.st_uid == geteuid()) != other_owner));
        char canonical[4096];
        assert(realpath(path, canonical));
        assert(buf.len == strlen(canonical) && !memcmp(data, canonical, buf.len));
    }
    // Neither a NUL nor any partial path may escape.
    for (size_t i = expected ? 0 : buf.len; i < sizeof(data); ++i) assert(data[i] == 0xa5);
}

static void long_path(int root) {
    char name[251];
    memset(name, 'x', sizeof(name) - 1);
    name[sizeof(name) - 1] = 0;
    int dirs[18] = {root};
    for (int i = 1; i < 18; ++i) {
        assert(!mkdirat(dirs[i - 1], name, 0700));
        dirs[i] = openat(dirs[i - 1], name, O_PATH | O_DIRECTORY | O_CLOEXEC);
        assert(dirs[i] >= 0);
    }
    directory(READ | dirs[17], LIVE, 0, 4096, -ENAMETOOLONG, 1, NULL);
    for (int i = 17; i; --i) {
        assert(!close(dirs[i]) && !unlinkat(dirs[i - 1], name, AT_REMOVEDIR));
    }
}

static void directories(int root, long file) {
    directory(file, LIVE, 0, 4096, -EACCES, 1, NULL);
    directory(root, LIVE, 0, 4096, -EACCES, 0, NULL);
    uint64_t dir = READ | root;
    directory(dir, RECORD, 0, 4096, -EACCES, 0, NULL);
    directory(dir, REPLAY, 0, 4096, -EACCES, 0, NULL);
    directory(dir, UNAVAILABLE, 0, 4096, -EACCES, 0, NULL);
    directory(dir, LIVE, 1, 4096, -EACCES, 0, NULL);
    directory(dir, LIVE, 0, 4095, -ERANGE, 0, NULL);
    directory(dir, LIVE, 0, 4096, 0, 2, ".");
    other_owner = 1;
    directory(dir, LIVE, 0, 4096, 0, 2, ".");
    other_owner = 0;
    second = WRONG_DEVICE;
    directory(dir, LIVE, 0, 4096, -ESTALE, 2, NULL);
    second = WRONG_INODE;
    directory(dir, LIVE, 0, 4096, -ESTALE, 2, NULL);
    second = STAT_ERROR;
    directory(dir, LIVE, 0, 4096, -EIO, 2, NULL);
    second = MATCH;
    int slash = open("/", O_PATH | O_DIRECTORY | O_CLOEXEC);
    assert(slash >= 0);
    directory(READ | slash, LIVE, 0, 4096, 0, 2, "/");
    assert(!close(slash));

    assert(!mkdir("project", 0700) && !symlink("project", "alias"));
    int fd = open("alias", O_PATH | O_DIRECTORY | O_CLOEXEC);
    assert(fd >= 0);
    int alias = fcntl(fd, F_DUPFD_CLOEXEC, 100);
    assert(alias >= 100 && !close(fd));
    dir = READ | alias;
    directory(dir, LIVE, 0, 4096, 0, 2, "alias");
    // A real name may end like the kernel's deletion marker and need not be UTF-8.
    const char *moved = "moved-\xff (deleted)";
    assert(!rename("project", moved) && !mkdir("project", 0700));
    directory(dir, LIVE, 0, 4096, 0, 2, moved);
    assert(!rmdir(moved));
    directory(dir, LIVE, 0, 4096, -ESTALE, 1, NULL);
    assert(!close(alias) && !unlink("alias") && !rmdir("project"));
    long_path(root);
}

static void oracle(const char *path, const struct facts *actual) {
    struct stat s;
    assert(!stat(path, &s));
    assert(actual->owned_by_caller == (s.st_uid == geteuid()));
    assert(actual->mode == (s.st_mode & 07777));
    assert(actual->device == s.st_dev && actual->inode == s.st_ino);
}

static void standalone(const char *program) {
    int channel[2];
    assert(!pipe2(channel, O_CLOEXEC));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        assert(dup2(channel[1], STDOUT_FILENO) == STDOUT_FILENO);
        execl(program, program, (char *)NULL);
        _exit(127);
    }
    assert(!close(channel[1]));
    struct { struct facts dir, file; char path[4096]; } reply;
    size_t used = 0;
    for (;;) {
        assert(used < sizeof(reply));
        ssize_t n = read(channel[0], (char *)&reply + used, sizeof(reply) - used);
        assert(n >= 0);
        if (!n) break;
        used += n;
    }
    int status;
    assert(!close(channel[0]) && waitpid(child, &status, 0) == child);
    if (status) fprintf(stderr, "empty shell wait status %d\n", status);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    char path[4096];
    assert(realpath(".hirsel-dev", path));
    assert(used == 2 * sizeof(struct facts) + strlen(path));
    oracle(".hirsel-dev", &reply.dir);
    oracle(".hirsel-dev/telemetry.json", &reply.file);
    assert(!memcmp(reply.path, path, strlen(path)));
}

static void standalone_cases(const char *program) {
    const char *leaf = ".hirsel-dev/telemetry.json";
    assert(*program == '/' && !mkdir(".hirsel-dev", 0700));
    int fd = open(leaf, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    assert(fd >= 0 && write(fd, "x", 1) == 1 && !close(fd));
    standalone(program);
    assert(!chmod(".hirsel-dev", 0750) && !chmod(leaf, 0644));
    standalone(program);
    assert(!unlink(leaf) && !rmdir(".hirsel-dev"));
}

int main(int argc, char **argv) {
    char scratch[] = "metadata.XXXXXX";
    assert(mkdtemp(scratch) && !chdir(scratch));
    assert(argc == 1 || argc == 2);
    if (argc == 2) standalone_cases(argv[1]);
    int root = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(root > 0);
    int made = open("held", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(made > 0 && !fchmod(made, 0600) && !close(made));
    // Exercise the real no-follow regular-file open, including descriptor zero.
    assert(!close(0));
    const struct bytes name = {"held", 4};
    long held = generation_open(READ | root, &name);
    assert(held == READ);
    directories(root, held);
    inspect(held, 0600, 1);
    refused(held, RECORD, -EACCES, 0);
    refused(held, REPLAY, -EACCES, 0);
    refused(held, UNAVAILABLE, -EACCES, 0);
    refused(held, READ | LIVE, -EACCES, 0);
    refused(0, LIVE, -EACCES, 0);
    refused(2 * READ, LIVE, -EACCES, 0);
    refused(3 * READ, LIVE, -EACCES, 0);
    refused(READ | root, LIVE, -EACCES, 1);

    assert(!rename("held", "original"));
    made = open("held", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(made > 0 && !fchmod(made, 0644) && !close(made));
    long replacement = generation_open(READ | root, &name);
    assert(replacement > (long)READ);
    inspect(replacement, 0644, 1);
    inspect(held, 0600, 1);
    other_owner = 1;
    inspect(held, 0600, 0);
    other_owner = 0;
    for (unsigned bit = 1; bit <= 04000; bit <<= 1) {
        assert(!fchmod((int)held, bit));
        inspect(held, bit, 1);
    }
    assert(!fchmod((int)held, 07777));
    inspect(held, 07777, 1);
    assert(!close((int)held));
    refused(held, LIVE, -EBADF, 1);
    inspect(replacement, 0644, 1);
    assert(!close((int)replacement));
    assert(!close(root) && !unlink("original") && !unlink("held"));
    assert(!chdir("..") && !rmdir(scratch));
    return 0;
}
