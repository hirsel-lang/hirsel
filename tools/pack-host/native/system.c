#define _GNU_SOURCE
#include "hirsel_core_rt.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include "platform.h"
#ifndef __APPLE__
#include <linux/openat2.h>
#else
#define st_mtim st_mtimespec
#endif
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/stat.h>
#include <unistd.h>

typedef HirselCoreHostOutcome Result;
typedef HirselCoreBuffer Buffer;
typedef HirselCoreContext Context;
typedef HirselCoreOsConfig Config;
typedef HirselCoreView View;
typedef struct File {
    struct File *next;
    int fd;
    bool dir;
    DIR *listing;
} File;
typedef struct {
    const Config *input;
    File *files;
    Buffer *env;
} Launch;
static _Thread_local Launch *current;
static volatile sig_atomic_t stopped;
static void terminate(int sig) { stopped = sig; }
uint64_t hpr_terminated(void) { return stopped; }
extern uint8_t hirsel_core_pack_stopped(Context *, uint64_t);
extern uint8_t hirsel_core_pack_sourced(HirselCoreProcessConfig *, HirselCoreEntry, const HirselCoreSourceTable *);
extern Result hpr_core_host_op(Context *, uint8_t, uint64_t, Buffer *, uint8_t, uint64_t);
extern void hpr_core_hostfile_drop(Context *, uint64_t);
extern uint64_t hirsel_pack_open_pool(View);

static Result failure(int e) {
    return (Result){.error={e == ENOENT ? 1 : e == EACCES || e == EPERM || e == ELOOP || e == EXDEV
                         ? 2 : e == EEXIST ? 3 : e == EBADF ? 4 : 5, e}};
}

static Result adopt(int fd, bool dir, bool listing) {
    if (fd < 0) return failure(errno);
    File *file = calloc(1, sizeof *file);
    if (!file || (listing && !(file->listing = fdopendir(fd)))) {
        int e = errno;
        free(file);
        close(fd);
        return failure(e);
    }
    file->fd = fd;
    file->dir = dir;
    file->next = current->files;
    current->files = file;
    return (Result){.value=(uintptr_t)file};
}

static File *lookup(uint64_t h) {
    for (File *f = current ? current->files : NULL; f; f = f->next)
        if ((uintptr_t)f == h) return f;
    return NULL;
}

static Result dispose(File *file) {
    File **at = &current->files;
    while (*at != file) at = &(*at)->next;
    *at = file->next;
    int rc = file->listing ? closedir(file->listing) : close(file->fd);
    free(file);
    return rc ? failure(errno) : (Result){0};
}

void hirsel_core_hostfile_drop(Context *ctx, uint64_t h) {
    File *file = lookup(h);
    if (file) dispose(file);
    else hpr_core_hostfile_drop(ctx, h);
}

static int confined(int dir, const char *path, int flags) {
#ifdef __APPLE__
    if (!*path || *path == '/') { errno = EACCES; return -1; }
    char name[PATH_MAX];
    if (strlcpy(name, path, sizeof name) >= sizeof name) { errno = ENAMETOOLONG; return -1; }
    int parent = fcntl(dir, F_DUPFD_CLOEXEC, 3);
    if (parent < 0) return -1;
    char *part = name;
    for (;;) {
        char *end = strchr(part, '/');
        if (end) *end = 0;
        if (!*part || !strcmp(part, "..")) { close(parent); errno = EACCES; return -1; }
        int fd = openat(parent, part, O_CLOEXEC | O_NOFOLLOW | (end ? O_DIRECTORY : flags), 0600);
        int error = errno;
        close(parent);
        if (!end || fd < 0) { errno = error; return fd; }
        parent = fd;
        part = end + 1;
    }
#else
    struct open_how how = {.flags=flags | O_CLOEXEC, .mode=flags & O_CREAT ? 0600 : 0,
        .resolve=RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS};
    return syscall(SYS_openat2, dir, path, &how, sizeof how);
#endif
}

static int parent(int dir, const Buffer *path, char *buf, char **leaf) {
    if (!path || !path->len || path->len >= PATH_MAX || memchr(path->data, 0, path->len)
        || *path->data == '/') { errno = EACCES; return -1; }
    memcpy(buf, path->data, path->len);
    buf[path->len] = 0;
    char *slash = strrchr(buf, '/');
    *leaf = slash ? slash + 1 : buf;
    if (!**leaf || !strcmp(*leaf, ".") || !strcmp(*leaf, "..")) { errno = EACCES; return -1; }
    if (slash) *slash = 0;
    return confined(dir, slash ? buf : ".", O_DIRECTORY | O_RDONLY);
}

static int remove_tree(int dir, const char *leaf) {
    int fd = confined(dir, leaf, O_DIRECTORY | O_RDONLY);
    if (fd < 0) return errno == ENOTDIR || errno == ELOOP ? unlinkat(dir, leaf, 0) : -1;
    DIR *d = fdopendir(fd);
    if (!d) { close(fd); return -1; }
    int error = 0;
    for (;;) {
        errno = 0;
        struct dirent *e = readdir(d);
        if (!e) { error = errno; break; }
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        if (remove_tree(fd, e->d_name)) { error = errno; break; }
    }
    closedir(d);
    if (error) { errno = error; return -1; }
    return unlinkat(dir, leaf, AT_REMOVEDIR);
}

static Result listing(DIR *d, Buffer *b) {
    size_t start = b->len, count = 0;
    while (b->capacity - b->len >= 258) {
        errno = 0;
        struct dirent *e = readdir(d);
        if (!e) { if (errno) return failure(errno); break; }
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        size_t n = strlen(e->d_name);
        uint8_t *p = b->data + b->len;
        p[0] = e->d_type == DT_REG ? 0 : e->d_type == DT_DIR ? 1 : e->d_type == DT_LNK ? 2 : 3;
        p[1] = n;
        p[2] = n >> 8;
        memcpy(p + 3, e->d_name, n);
        b->len += 3 + n;
        count++;
    }
    return (Result){.value=count, .written=b->len-start};
}

static Result directory(int dir, uint8_t op, Buffer *b, uint8_t mode) {
    if (op == 17) return fsync(dir) ? failure(errno) : (Result){0};
    if (op == 44 && (!b || !b->len)) return adopt(confined(dir, ".", O_DIRECTORY), false, true);
    if (op == 7 || op == 119) {
        uint8_t random[16];
        char name[NAME_MAX + 1];
        if (b->len > NAME_MAX - 32 || b->len + 32 > b->capacity ||
            (b->len && (memchr(b->data, '/', b->len) || memchr(b->data, 0, b->len)))) return failure(EINVAL);
        if (random_bytes(random, sizeof random)) return failure(EIO);
        if (b->len) memcpy(name, b->data, b->len);
        for (size_t j = 0; j < 32; ++j)
            name[b->len+j] = "0123456789abcdef"[(random[j/2] >> (4*(j%2))) & 15];
        name[b->len+32] = 0;
        if (op == 7 && mkdirat(dir, name, 0700)) return failure(errno);
        Result r = adopt(confined(dir, name, op == 7 ? O_DIRECTORY : O_CREAT | O_EXCL | O_RDWR), op == 7, false);
        if (!r.error.tag) {
            memcpy(b->data + b->len, name + b->len, 32);
            b->len += 32;
            r.written = 32;
        }
        return r;
    }
    char path[PATH_MAX], *name;
    int fd = parent(dir, b, path, &name);
    if (fd < 0) return failure(errno);
    Result r = {0};
    static const int flags[] = {O_RDONLY, O_CREAT|O_WRONLY|O_TRUNC, O_CREAT|O_WRONLY|O_APPEND,
                                O_CREAT|O_WRONLY|O_EXCL, O_RDWR};
    if (op == 0 && mode < 5) r = adopt(confined(fd, name, flags[mode]), false, false);
    else if (op == 43 || op == 44) r = adopt(confined(fd, name, O_DIRECTORY), op == 43, op == 44);
    else if (op == 6) { if (mkdirat(fd, name, 0700)) r = failure(errno); }
    else if (op == 8) { if (unlinkat(fd, name, 0)) r = failure(errno); }
    else if (op == 9) { if (remove_tree(fd, name)) r = failure(errno); }
    else r = failure(EACCES);
    close(fd);
    return r;
}

Result hirsel_core_host_op(Context *ctx, uint8_t op, uint64_t h, Buffer *b, uint8_t mode, uint64_t site) {
    if (op == 28 && h == 9) return (Result){.status=hirsel_core_pack_stopped(ctx, site)};
    File *f = lookup(h);
    if (!f) return hpr_core_host_op(ctx, op, h, b, mode, site);
    if (f->dir) return directory(f->fd, op, b, mode);
    if (op == 3 || op == 48) return dispose(f);
    if (op == 45 && f->listing) return listing(f->listing, b);
    if (op == 16) return fsync(f->fd) ? failure(errno) : (Result){0};
    if (op == 1 && b->capacity > b->len) {
        ssize_t n;
        do n = read(f->fd, b->data + b->len, b->capacity - b->len); while (n < 0 && errno == EINTR);
        if (n < 0) return failure(errno);
        b->len += n;
        return (Result){.value=n, .written=n};
    }
    if (op == 2) {
        size_t at = 0;
        while (at < b->len) {
            ssize_t n = write(f->fd, b->data + at, b->len-at);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) { Result r = failure(errno); r.written = at; return r; }
            at += n;
        }
        return (Result){.value=at, .written=at};
    }
    return failure(EACCES);
}

Result hirsel_core_host_io(Context *ctx, uint8_t op, uint64_t h, Buffer *b, uint8_t mode, uint64_t site) {
    return hirsel_core_host_op(ctx, op, h, b, mode, site);
}

HirselCoreStatOutcome hirsel_core_host_stat(Context *ctx, uint8_t op, uint64_t h, Buffer *b, uint8_t mode, uint64_t site) {
    (void)ctx; (void)mode; (void)site;
    File *file = lookup(h);
    struct stat s;
    int error = EBADF;
    if (file && op == 47) error = fstat(file->fd, &s) ? errno : 0;
    if (file && file->dir && op == 46) {
        char path[PATH_MAX], *leaf;
        int fd = parent(file->fd, b, path, &leaf);
        error = fd < 0 || fstatat(fd, leaf, &s, AT_SYMLINK_NOFOLLOW) ? errno : 0;
        if (fd >= 0) close(fd);
    }
    if (error) return (HirselCoreStatOutcome){failure(error), 0};
    return (HirselCoreStatOutcome){{.value=s.st_size, .written=(uint64_t)s.st_mtim.tv_sec*1000000000+s.st_mtim.tv_nsec,
        .kind=S_ISREG(s.st_mode)?0:S_ISDIR(s.st_mode)?1:S_ISLNK(s.st_mode)?2:3},s.st_ino};
}

static Result move(uint64_t h, Buffer *from, Buffer *to, unsigned flags) {
    File *f = lookup(h);
    if (!f || !f->dir) return failure(EBADF);
    char a[PATH_MAX], b[PATH_MAX], *src, *dst;
    int x = parent(f->fd, from, a, &src);
    if (x < 0) return failure(errno);
    int y = parent(f->fd, to, b, &dst);
#ifdef __APPLE__
    int error = y < 0 || renameatx_np(x, src, y, dst, flags ? RENAME_EXCL : 0) ? errno : 0;
#else
    int error = y < 0 || syscall(SYS_renameat2, x, src, y, dst, flags) ? errno : 0;
#endif
    if (y >= 0) close(y);
    close(x);
    return error ? failure(error) : (Result){0};
}
Result hirsel_core_host_rename(Context *ctx, uint64_t h, Buffer *a, Buffer *b, uint64_t site) {
    (void)ctx; (void)site;
    return move(h,a,b,0);
}
Result hirsel_core_host_rename_dir(Context *ctx, uint64_t h, Buffer *a, Buffer *b, uint64_t site) {
    (void)ctx; (void)site;
    return move(h,a,b,1);
}

Result hirsel_core_env_get(Context *ctx, uint64_t h, const Buffer *key, uint64_t site) {
    (void)ctx; (void)site;
    if (!current || h != 8) return failure(EACCES);
    View names = current->input->env_patterns;
    for (size_t at = 0; at < names.len;) {
        size_t end = at;
        while (end < names.len && names.data[end] != ',') end++;
        if (end-at == key->len && !memcmp(names.data + at, key->data, key->len)) {
            char *k = strndup((const char *)key->data, key->len);
            if (!k) return failure(ENOMEM);
            char *v = getenv(k);
            free(k);
            if (!v) return (Result){0};
            Buffer *view = &current->env[at];
            *view = (Buffer){(uint8_t *)v, strlen(v), 0};
            return (Result){.value=(uintptr_t)view};
        }
        at = end+1;
    }
    return (Result){.error.tag=1};
}

struct HirselCoreDirectoryOperations { Result (*operation)(int, uint8_t, Buffer *, uint8_t); };
struct HirselCoreProcessOperations { void (*stop)(int); };
struct HirselCoreEnvOperations { __typeof__(hirsel_core_env_get) *get; };
const HirselCoreDirectoryOperations hirsel_core_os_directory_ops = {directory};
const HirselCoreProcessOperations hirsel_core_os_process_ops = {terminate};
const HirselCoreEnvOperations hirsel_core_os_env_ops = {hirsel_core_env_get};

uint8_t hirsel_core_os_run_with_sources(const Config *in, const View *names, const HirselCoreSourceTable *sources, HirselCoreEntry entry) {
    (void)names;
    Launch launch = {.input=in};
    size_t n = in->parameters_len;
    Buffer *args = calloc(in->args_len + 1, sizeof *args);
    uint64_t *grants = calloc(n+1, sizeof *grants);
    launch.env = calloc(in->env_patterns.len+1, sizeof *launch.env);
    uint8_t status = 103;
    if (!args || !grants || !launch.env) goto done;
    current = &launch;
    for (size_t i = 0; i < in->args_len; i++)
        args[i] = (Buffer){(uint8_t *)in->args[i].data,in->args[i].len,0};
    for (size_t i = 0; i < n; i++) {
        unsigned k = in->parameters[i].kind;
        size_t index = in->parameters[i].index;
        grants[i] = k+1;
        if (k == 0) {
            if (index >= in->directories_len || !in->directory_ops) goto done;
            View v = in->directories[index];
            char *path = strndup((const char *)v.data,v.len);
            if (!path) goto done;
            grants[i] = adopt(open(path,O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW),true,false).value;
            free(path);
            if (!grants[i]) goto done;
        } else if (k == 16) {
            if (!in->loaders || index >= in->loaders->len) goto done;
            grants[i] = hirsel_pack_open_pool(in->loaders->names[index]);
            if (!grants[i]) goto done;
        } else if (k != 10 && k != 12 && (k > 9 || !(in->grant_mask & (1ul<<k)))) goto done;
        if (k == 8) {
            struct sigaction action = {.sa_handler=terminate};
            if (sigaction(SIGTERM, &action, NULL)) goto done;
        }
    }
    HirselCoreProcessConfig cfg = {.root_limit=in->root_limit,.args=args,.args_len=in->args_len,
        .grants=grants,.grants_len=n,.state=(void *)in};
    status = hirsel_core_pack_sourced(&cfg,entry,sources);
done:
    while (launch.files) dispose(launch.files);
    current = NULL;
    free(args);
    free(grants);
    free(launch.env);
    return status;
}
uint8_t hirsel_core_os_run_without_digest(const Config *in, const View *names, const HirselCoreSourceTable *sources, HirselCoreEntry entry) {
    return hirsel_core_os_run_with_sources(in, names, sources, entry);
}
uint8_t hirsel_core_os_run_with_units(const Config *in, const View *names, const HirselCoreSourceTable *sources, HirselCoreEntry entry, bool omit) {
    (void)omit;
    return hirsel_core_os_run_with_sources(in,names,sources,entry);
}
uint8_t hirsel_core_os_run_foreign_with_sources(const Config *in, const View *names, const HirselCoreSourceTable *sources, HirselCoreEntry entry, bool omit) {
    return hirsel_core_os_run_with_units(in, names, sources, entry, omit);
}
uint8_t hirsel_core_os_run_foreign_with_units(const Config *in, const View *names, const HirselCoreSourceTable *sources, HirselCoreEntry entry, bool omit) {
    return hirsel_core_os_run_with_units(in, names, sources, entry, omit);
}

typedef uintptr_t Word;
extern Word hirsel_core_pack_bind(Word), hpr_pool_share(Word);
extern void hpr_pool_drop(Word);
extern uint8_t hpr_pool_load(Word, Word, Word, Word, uint8_t, Word, Word, Word);
extern bool hirsel_core_pool_admitted(Word), hirsel_core_pool_belongs(Word, Word);
extern bool hirsel_core_code_install(const Word *);
__attribute__((constructor)) static void install_loader(void) {
    static const Word provider[] = {
        (Word)hirsel_core_pack_bind, (Word)hpr_pool_load, (Word)hpr_pool_share, (Word)hpr_pool_drop,
        (Word)hirsel_core_pool_admitted, (Word)hirsel_core_pool_belongs
    };
    if (!hirsel_core_code_install(provider)) abort();
}

static const Word *pack_hooks;
void hirsel_core_pack_connect(const Word *hooks) { pack_hooks = hooks; }
const Word *hirsel_core_pack_hooks(void) { return pack_hooks; }

uint64_t hs_ct_barrier(uint64_t value) {
    __asm__ volatile("" : "+r"(value));
    return value;
}

#ifdef __APPLE__
#include <mach/mach.h>
uint64_t hirsel_core_pack_resident_kib(void) {
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t n = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &n) != KERN_SUCCESS)
        return 0;
    return info.resident_size / 1024;
}
#else
uint64_t hirsel_core_pack_resident_kib(void) {
    FILE *status = fopen("/proc/self/status", "re");
    if (!status) return 0;
    char line[256];
    unsigned long kib = 0;
    while (fgets(line, sizeof line, status))
        if (sscanf(line, "VmRSS: %lu kB", &kib) == 1) break;
    fclose(status);
    return kib;
}
#endif
