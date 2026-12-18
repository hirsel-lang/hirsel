#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

struct directory {
    long fd;
    uint64_t dev, ino;
};

extern long checker_mkdir(const struct directory *, const char *);
extern long checker_directory(const struct directory *, const char *);
extern long checker_create(const struct directory *, const char *);
extern long checker_open(const struct directory *, const char *);
extern long checker_publish(const struct directory *, const char *, const char *, int);

static struct directory held(int fd, mode_t mode) {
    struct stat s;
    assert(!fstat(fd, &s));
    assert(s.st_mode == mode && s.st_uid == geteuid());
    assert(fcntl(fd, F_GETFD) == FD_CLOEXEC);
    return (struct directory){fd, s.st_dev, s.st_ino};
}

int main(void) {
    int fd = open("/fixture", O_RDONLY | O_CLOEXEC | O_DIRECTORY);
    struct directory root = held(fd, S_IFDIR | 0700);
    struct stat mount;
    assert(!fstatat(fd, "mounted", &mount, 0) && mount.st_dev == root.dev);
    assert(checker_directory(&root, "mounted") == -EXDEV);
    assert(checker_mkdir(&root, "mounted/escape") < 0);
    assert(checker_directory(&root, "..") < 0);
    assert(checker_create(&root, "a/b") < 0);
    assert(checker_open(&root, "/fixture/data") < 0);
    struct directory stale = root;
    stale.ino++;
    assert(checker_mkdir(&stale, "denied") < 0);
    assert(faccessat(fd, "denied", F_OK, 0) < 0 && errno == ENOENT);
    int d = checker_mkdir(&root, "packs");
    struct directory packs = held(d, S_IFDIR | 0700);
    assert(checker_mkdir(&root, "packs") == -EEXIST);
    assert(!symlinkat("packs", fd, "alias"));
    assert(checker_directory(&root, "alias") < 0);
    int original = checker_create(&packs, "record");
    struct directory id = held(original, S_IFREG | 0600);
    assert(write(original, "original", 8) == 8);
    assert(checker_create(&packs, "record") == -EEXIST);
    assert(!symlinkat("record", d, "alias"));
    assert(checker_open(&packs, "alias") < 0);
    assert(!linkat(d, "record", fd, "linked", 0));
    assert(checker_open(&packs, "record") < 0);
    assert(checker_publish(&packs, "record", "copy", original) < 0);
    assert(!unlinkat(fd, "linked", 0));
    assert(!mkfifoat(d, "fifo", 0600));
    assert(checker_open(&packs, "fifo") < 0);
    assert(!fchmod(original, 0640));
    assert(checker_open(&packs, "record") < 0);
    assert(!fchmod(original, 0600));
    int staging = checker_create(&packs, "stage");
    assert(write(staging, "new", 3) == 3);
    assert(checker_publish(&packs, "stage", "result", original) < 0);
    assert(checker_publish(&packs, "stage", "record", staging) == -EEXIST);
    int readback = checker_open(&packs, "record");
    assert(held(readback, S_IFREG | 0600).ino == id.ino);
    char bytes[8];
    assert(read(readback, bytes, 8) == 8 && !memcmp(bytes, "original", 8));
    assert(checker_publish(&packs, "stage", "result", staging) == 0);
    int result = checker_open(&packs, "result");
    assert(held(result, S_IFREG | 0600).ino == held(staging, S_IFREG | 0600).ino);
    assert(read(result, bytes, 8) == 3 && !memcmp(bytes, "new", 3));
    assert(checker_open(&packs, "stage") == -ENOENT);
    assert(!fchmod(d, 0755));
    assert(checker_open(&packs, "record") < 0);
    assert(checker_directory(&root, "packs") < 0);
    return 0;
}
