#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

#define HOST "x86_64-unknown-linux-gnu"
#define HOME "/manager"
#define IMAGE HOME "/toolchains/v1.0.0/" HOST "/archive/hirsel"
#define READ (1L << 32)
#define NAME(s) &(struct bytes){s, sizeof(s)-1}

struct bytes { const char *data; long len; };
struct facts { unsigned long owner, mode, links, device, inode; };
struct lease { long handle; struct facts facts; };
extern const char generation_host[];
extern long generation_image(char *, long);
extern long generation_named(const struct bytes *);
extern void generation_slot(unsigned char *);
extern void generation_compiler(unsigned char *);
__attribute__((visibility("hidden"))) const unsigned char generation_compiler_identity[32] = {
    [0] = 0xfe, [15] = 0x37, [31] = 0xbc
};
extern long generation_home(const struct bytes *);
extern long generation_open(long, const struct bytes *);
extern long generation_metadata(long, struct facts *);
extern long generation_inherit(long, const struct lease *);

static struct facts inspect(long handle, int kind) {
    assert(handle >= READ && handle < 2*READ);
    int fd = (int)handle;
    struct facts facts;
    struct stat s;
    assert(fcntl(fd, F_GETFD) == FD_CLOEXEC);
    assert(!fstat(fd, &s) && (s.st_mode & S_IFMT) == kind);
    assert(generation_metadata(handle, &facts) == 0);
    assert(facts.owner == (s.st_uid == geteuid()));
    assert(facts.mode == s.st_mode && facts.links == s.st_nlink);
    assert(facts.device == s.st_dev && facts.inode == s.st_ino);
    return facts;
}

static void contention(int collector) {
    assert(flock(collector, LOCK_EX | LOCK_NB) < 0 && errno == EWOULDBLOCK);
}

static void check_root(const char *path) {
    long root = generation_home(&(struct bytes){path, strlen(path)});
    struct facts facts = inspect(root, S_IFDIR);
    struct stat expected;
    assert(!stat(path, &expected));
    assert(facts.inode == expected.st_ino && facts.device == expected.st_dev);
    assert(!close((int)root));
}

static void image_facts(const char *path, const char *prefix, const char *denied) {
    char image[4096];
    long length = generation_image(image, sizeof(image));
    assert(length == strlen(path) && !memcmp(path, image, length));
    assert(generation_named(&(struct bytes){image, length}) == 1);
    assert(generation_named(&(struct bytes){image, length - 1}) == -EACCES);
    image[1] ^= 1;
    assert(generation_named(&(struct bytes){image, length}) == -EACCES);
    assert(generation_named(NAME("/another (deleted)")) == -EACCES);
    char *parent = strndup(path, strrchr(path, '/') - path);
    check_root(*parent ? parent : "/");
    free(parent);
    if (*prefix) check_root(prefix);
    assert(generation_home(&(struct bytes){denied, strlen(denied)}) == -EACCES);
    assert(generation_home(NAME("")) == -EACCES);
    unsigned char slot[128], id[32];
    memset(slot, 0x91, sizeof(slot));
    memset(id, 0x91, sizeof(id));
    generation_slot(slot);
    generation_compiler(id);
    assert(!memcmp(id, generation_compiler_identity, sizeof(id)));
    assert(fwrite(slot, 1, sizeof(slot), stdout) == sizeof(slot));
    if (!strcmp(path, "/devroot/unlink")) {
        assert(!unlink(path));
        length = generation_image(image, sizeof(image));
        assert(length == strlen("/devroot/unlink (deleted)"));
        assert(generation_named(&(struct bytes){image, length}) == 0);
        assert(generation_named(NAME("/devroot/unlink")) == -EACCES);
        int other = open("/devroot/unlink (deleted)", O_CREAT|O_EXCL|O_RDWR, 0600);
        assert(other >= 0);
        assert(generation_named(&(struct bytes){image, length}) == 0);
        assert(!close(other));
    }
}

int main(int argc, char **argv) {
    if (argc == 5 && !strcmp(argv[1], "facts")) {
        image_facts(argv[2], argv[3], argv[4]);
        return 0;
    }
    if (argc == 5) {
        int lease = atoi(argv[1]);
        struct stat expected, actual;
        assert(!stat(HOME "/lease", &expected) && !fstat(lease, &actual));
        assert(actual.st_ino == expected.st_ino && actual.st_dev == expected.st_dev);
        assert(fcntl(lease, F_GETFD) == 0);
        for (int i = 2; i < argc; ++i)
            assert(fcntl(atoi(argv[i]), F_GETFD) == -1 && errno == EBADF);
        int collector = open(HOME "/lease", O_RDONLY | O_CLOEXEC);
        contention(collector);
        assert(!close(lease));
        assert(!flock(collector, LOCK_EX | LOCK_NB));
        return 0;
    }
    assert(argc == 1 && !strcmp(generation_host, HOST));
    char path[4096];
    assert(generation_image(path, sizeof(IMAGE)-1) == -ENAMETOOLONG);
    assert(generation_image(path, sizeof(path)) == sizeof(IMAGE)-1);
    assert(!memcmp(path, IMAGE, sizeof(IMAGE)-1));
    assert(generation_home(NAME("/another")) == -EACCES);
    long home = generation_home(NAME(HOME));
    inspect(home, S_IFDIR);
    assert(generation_open(home, NAME("")) < 0);
    assert(generation_open(home, NAME(".")) < 0);
    assert(generation_open(home, NAME("..")) < 0);
    assert(generation_open(home, NAME("toolchains")) < 0);
    assert(generation_open(home, NAME("./lease")) < 0);
    assert(generation_open(home, NAME("lease\0other")) < 0);
    assert(generation_open(home, NAME("link")) == -ELOOP);
    assert(generation_open(home, NAME("fifo")) < 0);
    assert(generation_open(home, NAME("absent")) == -ENOENT);
    assert(generation_open(0, NAME("lease")) < 0);
    long record = generation_open(home, NAME("receipt"));
    inspect(record, S_IFREG);
    long file = generation_open(home, NAME("lease"));
    struct lease held = {file, inspect(file, S_IFREG)};
    assert((fcntl((int)file, F_GETFL) & (O_ACCMODE | O_NONBLOCK)) == (O_RDONLY | O_NONBLOCK));
    int collector = open(HOME "/lease", O_RDONLY | O_CLOEXEC);
    assert(collector >= 0);
    assert(!flock((int)file, LOCK_SH | LOCK_NB));
    contention(collector);
    assert(generation_inherit(record, &held) < 0);
    assert(generation_inherit(READ | collector, &held) < 0);
    assert(generation_inherit(0, &held) < 0);
    struct lease wrong = held;
    wrong.facts.inode++;
    assert(generation_inherit(file, &wrong) < 0);
    assert(fcntl((int)file, F_GETFD) == FD_CLOEXEC);
    assert(generation_inherit(file, &held) == 0);
    assert(generation_inherit(file, &held) < 0);
    contention(collector);
    char a[16], b[16], c[16], d[16];
    snprintf(a, sizeof(a), "%d", (int)file);
    snprintf(b, sizeof(b), "%d", (int)home);
    snprintf(c, sizeof(c), "%d", (int)record);
    snprintf(d, sizeof(d), "%d", collector);
    execl(IMAGE, "child", a, b, c, d, (char *)NULL);
    abort();
}
