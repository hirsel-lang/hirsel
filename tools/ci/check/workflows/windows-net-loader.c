// Linux x86-64 consumer of the Windows Net, Exec and Tasks laws. Map the just-built PE away
// from its preferred base and bind its named imports to Microsoft ABI thunks.
#include <arpa/inet.h>
#include <iconv.h>
#include <uchar.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <ucontext.h>

#define WIN __attribute__((ms_abi))
#define CHECK(test) do { \
    if (!(test)) { fprintf(stderr, "line %d: %s\n", __LINE__, #test); exit(1); } \
    ++checks; \
} while (0)

static unsigned checks, queries, releases, created, closed, sends, waits, cleanups;
static int last_error;
static unsigned live_blocks, startup_blocks;
static uint64_t ticks = 1;

static WIN uint64_t heap(void) { return 1; }
static WIN char *command_line(void) { return "windows-probe.exe"; }
static WIN int frequency(uint64_t *v) { *v = 1000000000; return 1; }
static WIN int counter(uint64_t *v) { *v = ticks; return 1; }
static WIN void *allocate(void *h, int flags, size_t n) {
    void *p = calloc(1, n);
    if (p) ++live_blocks;
    return p;
}
static WIN void *resize(void *h, int flags, void *p, size_t n) { return realloc(p, n); }
static WIN int release(void *h, int flags, void *p) { if (p) --live_blocks; free(p); return 1; }
static WIN int startup(int v, void *data) { CHECK(v == 0x202); return 0; }
static WIN int cleanup(void) { ++cleanups; return 0; }
static WIN int error(void) { return last_error; }
static WIN int literal(int family, const char *text, void *address) {
    return inet_pton(family == 2 ? AF_INET : AF_INET6, text, address);
}

struct info {
    int flags, family, type, protocol;
    size_t length;
    char *canonical;
    unsigned char *address;
    struct info *next;
};
static unsigned char v4[16] = {2, 0, 0, 0, 192, 0, 2, 9};
static unsigned char v6[28] = {23, 0, 0, 0, 0, 0, 0, 0, 0x20, 1, 0x0d, 0xb8,
                               0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0xab, 0xcd};
static unsigned char extra[16] = {2, 0, 0, 0, 192, 0, 2, 10};
static struct info rows[] = {
    {.family = 2, .length = 16, .address = v4, .next = &rows[1]},
    {.family = 2, .length = 16, .address = v4, .next = &rows[2]},
    {.family = 99, .length = 16, .address = v4, .next = &rows[3]},
    {.family = 2, .length = 3, .address = extra, .next = &rows[4]},
    {.family = 23, .length = 28, .address = v6, .next = &rows[5]},
    {.family = 2, .length = 16, .address = extra},
};
static struct info *owned;
static WIN int lookup(const char *name, const char *service, struct info *hints, struct info **out) {
    static const char *expected[] = {"LoCaLhOsT.", "Deep.Missing.Example.Test", "empty.host",
                                     "again.host", "invalid.host", "slow.host", "late.host", "a.example.test"};
    static const int errors[] = {0, 11001, 11004, 11002, 10022, 0, 0, 0};
    CHECK(queries < sizeof(errors) / sizeof(*errors));
    CHECK(!owned && !*out && !service);
    CHECK(hints->family == 0 && hints->type == 1 && hints->flags == 0 && hints->protocol == 0);
    CHECK(!strcmp(name, expected[queries]));
    int code = errors[queries++];
    if (!code) *out = owned = rows;
    if (!strcmp(name, "slow.host")) ticks += 20000000;
    return code;
}
static WIN void free_result(struct info *head) {
    CHECK(head && head == owned);
    owned = NULL;
    ++releases;
}

// Deterministic Win32 scheduling. The first call completes too late, the
// second is still running at timeout and the third finishes inside its wait.
typedef unsigned (WIN *worker)(void *);
static worker start;
static void *job;
static unsigned threads, handles;
static WIN uint64_t create_thread(void *attr, uint64_t stack, worker fn, void *arg,
                                  unsigned flags, void *id) {
    CHECK(!attr && !stack && !flags && !id);
    if (++threads == 3) {
        CHECK(job && job != arg && releases == 2);
        start(job);
        CHECK(releases == 3);
    }
    start = fn;
    job = arg;
    return threads;
}
static WIN int wait_thread(uint64_t handle, unsigned ms) {
    CHECK(handle == threads && ms == 10);
    if (handle == 2) {
        ticks += 10000000;
        return 258;
    }
    start(job);
    return 0;
}
static WIN int close_handle(uint64_t handle) { CHECK(handle == ++handles); return 1; }

struct options {
    int recv, send, nodelay, enabled, idle, interval, count, exclusive;
};
static struct options opts[4];
static WIN uint64_t open_socket(int family, int type, int protocol) {
    CHECK(family == 2 && type == 1 && !protocol && created < 2);
    return ++created;
}
static WIN int nonblocking(uint64_t fd, unsigned mode, int *on) {
    CHECK(mode == 0x8004667e && *on == 1);
    return 0;
}
static int *option(uint64_t fd, int level, int name) {
    CHECK(fd && fd < 4);
    struct options *o = &opts[fd];
    if (level == 6) {
        switch (name) {
        case 1: return &o->nodelay;
        case 3: return &o->idle;
        case 17: return &o->interval;
        case 16: return &o->count;
        }
    }
    if (level == 0xffff) {
        switch (name) {
        case -5: return &o->exclusive;
        case 8: return &o->enabled;
        case 0x1001: return &o->send;
        case 0x1002: return &o->recv;
        }
    }
    fprintf(stderr, "unexpected setsockopt(%d, %d)\n", level, name);
    exit(1);
}
static unsigned updates, rollbacks;
static WIN int set_option(uint64_t fd, int level, int name, int *value, int size) {
    CHECK(size == 4);
    int *p = option(fd, level, name);
    if (level == 6 && name == 16 && *value == 7) {
        CHECK(opts[fd].idle == 20 && opts[fd].interval == 2 && !opts[fd].enabled);
        last_error = 10042;
        return -1;
    }
    if (level == 6 && name == 3 && *p == 20 && *value == 30) {
        CHECK(opts[fd].interval == 5 && opts[fd].count == 4);
        ++rollbacks;
    }
    if (level == 0xffff && name == 8) ++updates;
    *p = *value;
    return 0;
}
static WIN int get_option(uint64_t fd, int level, int name, int *value, int *size) {
    CHECK(*size == 4);
    *value = *option(fd, level, name);
    return 0;
}
static unsigned char bound[16] = {2, 0, 0x13, 0x89, 127, 0, 0, 1};
static WIN int bind_socket(uint64_t fd, unsigned char *addr, int size) {
    CHECK(fd == 1 && opts[1].exclusive == 1 && size == 16);
    CHECK(!addr[2] && !addr[3] && !memcmp(addr + 4, bound + 4, 4));
    return 0;
}
static WIN int socket_name(uint64_t fd, void *addr, int *size) {
    CHECK(*size >= 16 && fd == 1);
    memcpy(addr, bound, 16);
    *size = 16;
    return 0;
}
static void check_buffers(int fd) {
    CHECK(opts[fd].recv == 4096 && opts[fd].send == 8192);
}
static WIN int listen_socket(uint64_t fd, int backlog) {
    CHECK(fd == 1 && backlog == 8 && !opts[1].nodelay);
    check_buffers(1);
    return 0;
}
static WIN int connect_socket(uint64_t fd, void *addr, int size) {
    CHECK(fd == 2 && size == 16 && !memcmp(addr, bound, 16));
    CHECK(opts[2].nodelay == 1 && opts[2].enabled == 1);
    CHECK(opts[2].idle == 30 && opts[2].interval == 5 && opts[2].count == 4);
    check_buffers(2);
    return 0;
}
static WIN uint64_t accept_socket(uint64_t fd, void *addr, int *size) {
    socket_name(fd, addr, size);
    opts[3].nodelay = 1;
    return 3;
}
static WIN int close_socket(uint64_t fd) {
    CHECK(fd && fd <= 3 && !(closed & (1u << fd)));
    closed |= 1u << fd;
    return 0;
}
static WIN int send_bytes(uint64_t fd, const char *buf, int size, int flags) {
    static const int results[] = {1, 2, 1, 2, -1, -1, 2, 2, -1};
    static const char *data[] = {"ab", "ab", "cd", "ab", "cd", "ab", "ab", "cd", "cd"};
    CHECK(sends < sizeof(results) / sizeof(*results));
    CHECK(fd == 2 && size == 2 && flags == 0 && !memcmp(buf, data[sends], 2));
    last_error = 10035;
    return results[sends++];
}
static WIN int wait_socket(int n, void *r, uint64_t *w, uint64_t *ex, int *timeout) {
    CHECK(!r && w[0] == 1 && w[1] == 2 && ex[1] == 2 && timeout);
    if (++waits == 1) {
        CHECK(timeout[0] == 1 && !timeout[1]);
        return 1;
    }
    CHECK(waits == 2 && !timeout[0] && timeout[1] == 1000);
    ticks += 1000000;
    return 0;
}
static WIN void finish(unsigned status) {
    if (status) { fprintf(stderr, "Net guest exit %u\n", status); exit(1); }
    CHECK(queries == 8 && releases == 4 && !owned);
    CHECK(threads == 3 && handles == threads);
    CHECK(cleanups == 1 && created == 2 && closed == 14);
    CHECK(rollbacks == 1 && updates == 3 && !opts[2].nodelay && opts[2].enabled);
    CHECK(!opts[3].nodelay);
    check_buffers(3);
    CHECK(sends == 9 && waits == 2);
    printf("Win64 Net: %u checks, %u lookups, %u frees, %u sends, %u waits\n",
           checks, queries, releases, sends, waits);
    exit(0);
}

// Process tests share the PE mapper, heap and deterministic clock with Net.
// Handles have distinct read/write ends. Child ends stay inheritable and the
// parent ends must be cleared before CreateProcessW, even on a failed launch.
static int exec_guest, smoke;
enum kind { READ_END, WRITE_END, NUL_IN, NUL_OUT, PROCESS, THREAD };
struct handle {
    enum kind kind;
    int live, inherit;
    unsigned code;
};
static struct handle table[128];
static unsigned issued, retired, pipes, clears, attempts, kills, exits, reads, writes;
static uint64_t parent[3], process;
static char echo[4];
static unsigned written, consumed;

static uint64_t issue(enum kind kind) {
    CHECK(++issued < sizeof table / sizeof *table);
    table[issued] = (struct handle){kind, 1, 1, 0};
    return issued;
}
static struct handle *live(uint64_t h) {
    CHECK(h && h <= issued && table[h].live);
    return &table[h];
}
static WIN int exec_close(uint64_t h) {
    live(h)->live = 0;
    ++retired;
    return 1;
}
static WIN int attributes(const char *path, int level, unsigned *out) {
    CHECK(level == 0 && (!strcmp(path, ".") || !strcmp(path, ".\\sub")));
    *out = 16;
    return 1;
}
static WIN int wide(unsigned cp, unsigned flags, char *src, int len, char *dst, int room) {
    CHECK(cp == 65001 && flags == 8 && len > 0 && src[len - 1] == 0);
    iconv_t conv = iconv_open("UTF-16LE", "UTF-8");
    CHECK(conv != (iconv_t)-1);
    size_t left = len, avail = 2 * room;
    size_t rc = iconv(conv, &src, &left, &dst, &avail);
    iconv_close(conv);
    return rc == (size_t)-1 ? 0 : room - avail / 2;
}
static void security(const uint64_t *attr) {
    CHECK(attr && attr[0] == 24 && attr[1] == 0 && attr[2] == 1);
}
static WIN uint64_t nul(const char *path, unsigned access, unsigned share, uint64_t *attr,
                        unsigned disposition, unsigned flags, uint64_t tpl) {
    security(attr);
    CHECK(!strcmp(path, "NUL") && share == 3 && disposition == 3 && !flags && !tpl);
    CHECK(access == 0x80000000 || access == 0x40000000);
    return issue(access == 0x80000000 ? NUL_IN : NUL_OUT);
}
static WIN int create_pipe(uint64_t *r, uint64_t *w, uint64_t *attr, unsigned size) {
    security(attr);
    CHECK(size == 0 && r != w);
    *r = issue(READ_END);
    *w = issue(WRITE_END);
    ++pipes;
    return 1;
}
static WIN int clear_inherit(uint64_t h, int mask, int flags) {
    CHECK(mask == 1 && flags == 0 && live(h)->inherit);
    if (++clears == 2 && !smoke) { last_error = 5; return 0; }
    table[h].inherit = 0;
    return 1;
}
static WIN int launch_process(const char16_t *image, char16_t *cmd, void *pa, void *ta,
                              int inherit, int flags, const char16_t *env, const char16_t *cwd,
                              uint64_t *si, uint64_t *pi) {
    static const char16_t image_name[] = u"target/é child.exe";
    static const char16_t line[] = u"\"target/é child.exe\" \"go\" \"a b\" \"\" \"end\\\\\" \"x\\\\\\\"y\" \"é\"";
    static const char16_t block[] = u"FIXED=yes\0USER=value\0";
    CHECK(!pa && !ta && inherit == 1 && flags == 0x400 && image != cmd);
    CHECK(si[0] == 104 && si[7] == (UINT64_C(0x100) << 32));
    if (smoke) {
        CHECK(!memcmp(image, u"target/windows-smoke.exe", sizeof u"target/windows-smoke.exe"));
        CHECK(!memcmp(cmd, u"\"target/windows-smoke.exe\"", sizeof u"\"target/windows-smoke.exe\""));
        CHECK(!env[0] && !env[1] && !memcmp(cwd, u".", sizeof u"."));
    } else {
        CHECK(!memcmp(image, image_name, sizeof image_name));
        CHECK(!memcmp(cmd, line, sizeof line));
        CHECK(!memcmp(env, block, sizeof block) && !memcmp(cwd, u".\\sub", sizeof u".\\sub"));
    }
    cmd[0] = 0;  // the command line must be writable and separate from the image
    for (unsigned i = 0; i < 3; i++) {
        uint64_t h = si[10 + i];
        struct handle *child = live(h);
        CHECK(child->inherit);
        if (smoke ? i == 1 : attempts < 2) {
            CHECK(child->kind == (i ? WRITE_END : READ_END));
            parent[i] = i ? h - 1 : h + 1;
            CHECK(!live(parent[i])->inherit);
        } else {
            CHECK(child->kind == (i ? NUL_OUT : NUL_IN));
        }
    }
    if (++attempts == 1 && !smoke) { last_error = 2; return 0; }
    pi[0] = process = issue(PROCESS);
    pi[1] = issue(THREAD);
    table[process].code = smoke ? 0 : 0x12a;
    return 1;
}
static WIN int write_pipe(uint64_t h, const char *src, unsigned len, unsigned *n, void *over) {
    CHECK(!over && live(h)->kind == WRITE_END && h == parent[0]);
    CHECK(len == 2 && written + len <= sizeof echo);
    memcpy(echo + written, src, len);
    written += *n = len;
    ++writes;
    return 1;
}
static WIN int peek_pipe(uint64_t h, void *buf, unsigned len, unsigned *n, unsigned *avail, void *left) {
    CHECK((h == parent[1] || h == parent[2]) && !len && !buf && !n && !left);
    if (h == parent[1] && written == consumed) { last_error = 109; return 0; }
    *avail = h == parent[1] ? written - consumed : 3;
    return 1;
}
static WIN int read_pipe(uint64_t h, char *dst, unsigned len, unsigned *n, void *over) {
    CHECK(!over && live(h)->kind == READ_END);
    ++reads;
    if (h == parent[2]) {
        CHECK(len == 3);
        memcpy(dst, "err", *n = 3);
        return 1;
    }
    CHECK(h == parent[1] && !table[h + 1].live);
    const char *src = smoke ? "hirsel windows smoke\r\n" : echo;
    unsigned size = smoke ? strlen(src) : written;
    if (size == consumed) { last_error = 109; return 0; }
    CHECK(smoke || (!table[parent[0]].live && written == 4 && len == (consumed ? 20 : 2)));
    *n = len < size - consumed ? len : size - consumed;
    memcpy(dst, src + consumed, *n);
    consumed += *n;
    return 1;
}
static WIN int wait_process(uint64_t h, unsigned ms) {
    static const unsigned expected[] = {0, 2, 0xfffffffe};
    CHECK(h == process && live(h)->kind == PROCESS);
    if (!smoke && waits < 3) { CHECK(ms == expected[waits++]); return 258; }
    CHECK(ms == 0xffffffff);
    ++waits;
    return 0;
}
static WIN int exit_code(uint64_t h, unsigned *code) {
    CHECK(h == process && live(h)->kind == PROCESS);
    *code = table[h].code;
    ++exits;
    return 1;
}
static WIN int terminate(uint64_t h, unsigned code) {
    CHECK(h == process && live(h)->kind == PROCESS);
    CHECK(code == (kills++ ? 137 : 143));
    table[h].code = code;
    return 1;
}
static WIN void exec_finish(unsigned status) {
    if (status) { fprintf(stderr, "Exec guest exit %u (%u launches, %u handles open)\n",
                          status, attempts, issued - retired); exit(1); }
    CHECK(issued == retired && clears == pipes);
    if (smoke) {
        CHECK(attempts == 1 && pipes == 1 && waits == 1 && exits == 1 && reads == 2);
    } else {
        CHECK(attempts == 5 && pipes == 8 && kills == 3 && exits == 3);
        CHECK(writes == 2 && reads == 4 && waits == 6 && !memcmp(echo, "abcd", 4));
    }
    printf("Win64 Exec %s: %u checks, %u launches, %u waits, %u/%u handles closed\n",
           smoke ? "smoke" : "probe", checks, attempts, waits, retired, issued);
    exit(0);
}
// swapcontext saves the calling Win64 thunk's stack, including the compiler's
// nonvolatile register saves. The simulated clock advances only during Sleep.
typedef void (WIN *fiber_entry)(void *);
struct fiber {
    ucontext_t context;
    fiber_entry start;
    void *arg;
};
static struct fiber root, *current;
static int task_guest;
static unsigned fibers, deleted, switches, sleeps;

static WIN void *convert_fiber(void *arg) {
    CHECK(!current && !arg);
    current = &root;
    startup_blocks = live_blocks;
    return current;
}
static void fiber_main(void) {
    current->start(current->arg);
    CHECK(0 && "fiber returned");
}
static WIN void *create_fiber(size_t size, fiber_entry start, void *arg) {
    CHECK(current && start && arg && size >= 65536);
    struct fiber *f = calloc(1, sizeof *f);
    CHECK(f && getcontext(&f->context) == 0);
    f->context.uc_stack.ss_sp = malloc(size);
    CHECK(f->context.uc_stack.ss_sp);
    f->context.uc_stack.ss_size = size;
    f->start = start;
    f->arg = arg;
    makecontext(&f->context, fiber_main, 0);
    ++fibers;
    return f;
}
static WIN void switch_fiber(struct fiber *next) {
    struct fiber *from = current;
    CHECK(next && next != from && ++switches < 1000);
    current = next;
    CHECK(swapcontext(&from->context, &next->context) == 0);
    CHECK(current == from);
}
static WIN void delete_fiber(struct fiber *f) {
    CHECK(f && f != &root && f != current && deleted < fibers);
    ++deleted;
    free(f->context.uc_stack.ss_sp);
    free(f);
}
static WIN void task_sleep(uint32_t ms) {
    static const unsigned expected[] = {1, 2, 3, 117, 1, 1, 1};
    CHECK(sleeps < sizeof expected / sizeof *expected && ms == expected[sleeps]);
    ++sleeps;
    ticks += (uint64_t)ms * 1000000;
}
static WIN void task_finish(unsigned status) {
    if (status) fprintf(stderr, "Tasks guest exit %u (%u switches, %u sleeps)\n", status, switches, sleeps);
    CHECK(!status && current == &root);
    CHECK(fibers == 10 && deleted == fibers);
    CHECK(live_blocks == startup_blocks);
    CHECK(sleeps == 7 && ticks == 126000001);
    printf("Win64 Tasks: %u checks, %u switches, %u sleeps, %u/%u fibers deleted\n",
           checks, switches, sleeps, deleted, fibers);
    exit(0);
}

static WIN void unexpected(void) { fputs("unexpected PE import\n", stderr); exit(1); }
static void *thunk(const char *name) {
    static const struct { const char *name; void *fn; } task_imports[] = {
        {"ConvertThreadToFiber", convert_fiber}, {"CreateFiber", create_fiber},
        {"SwitchToFiber", switch_fiber}, {"DeleteFiber", delete_fiber},
        {"Sleep", task_sleep}, {"ExitProcess", task_finish},
    };
    if (task_guest)
        for (size_t i = 0; i < sizeof task_imports / sizeof *task_imports; ++i)
            if (!strcmp(name, task_imports[i].name)) return task_imports[i].fn;
    static const struct { const char *name; void *fn; } exec_imports[] = {
        {"GetFileAttributesExA", attributes}, {"MultiByteToWideChar", wide},
        {"CreateFileA", nul}, {"CreatePipe", create_pipe}, {"SetHandleInformation", clear_inherit},
        {"CreateProcessW", launch_process}, {"ReadFile", read_pipe}, {"WriteFile", write_pipe},
        {"PeekNamedPipe", peek_pipe}, {"GetLastError", error}, {"CloseHandle", exec_close},
        {"WaitForSingleObject", wait_process}, {"GetExitCodeProcess", exit_code},
        {"TerminateProcess", terminate}, {"ExitProcess", exec_finish},
    };
    if (exec_guest)
        for (size_t i = 0; i < sizeof exec_imports / sizeof *exec_imports; ++i)
            if (!strcmp(name, exec_imports[i].name)) return exec_imports[i].fn;
    static const struct { const char *name; void *fn; } imports[] = {
        {"GetProcessHeap", heap}, {"GetCommandLineA", command_line},
        {"QueryPerformanceFrequency", frequency}, {"QueryPerformanceCounter", counter},
        {"HeapAlloc", allocate}, {"HeapReAlloc", resize}, {"HeapFree", release},
        {"CreateThread", create_thread}, {"WaitForSingleObject", wait_thread},
        {"CloseHandle", close_handle}, {"WSAStartup", startup}, {"WSACleanup", cleanup}, {"WSAGetLastError", error},
        {"inet_pton", literal}, {"getaddrinfo", lookup}, {"freeaddrinfo", free_result},
        {"socket", open_socket}, {"ioctlsocket", nonblocking}, {"setsockopt", set_option},
        {"getsockopt", get_option}, {"bind", bind_socket}, {"getsockname", socket_name},
        {"listen", listen_socket}, {"connect", connect_socket}, {"accept", accept_socket},
        {"send", send_bytes}, {"select", wait_socket}, {"closesocket", close_socket},
        {"ExitProcess", finish},
    };
    for (size_t i = 0; i < sizeof(imports) / sizeof(*imports); ++i)
        if (!strcmp(name, imports[i].name)) return imports[i].fn;
    return unexpected;
}

static uint32_t word(const unsigned char *p) {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

int main(int argc, char **argv) {
    if (argc == 3 && !strcmp(argv[1], "--tasks")) {
        task_guest = 1;
        argv++;
    } else if (argc == 3 && (!strcmp(argv[1], "--exec") || !strcmp(argv[1], "--smoke"))) {
        exec_guest = 1;
        smoke = !strcmp(argv[1], "--smoke");
        argv++;
    } else if (argc != 2) return 2;
    FILE *f = fopen(argv[1], "rb");
    unsigned char header[1024];
    CHECK(f && fread(header, 1, sizeof(header), f) == sizeof(header));
    CHECK(!memcmp(header, "MZ", 2) && word(header + 60) == 128);
    CHECK(!memcmp(header + 128, "PE\0\0\x64\x86\x05\0", 8));
    unsigned char *opt = header + 0x98;
    CHECK((word(opt) & 0xffff) == 0x20b);
    size_t length = word(opt + 56);
    unsigned char *base = mmap(NULL, length, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    CHECK(base != MAP_FAILED);
    for (int i = 0; i < 5; i++) {
        unsigned char *s = header + 0x188 + i * 40;
        size_t rva = word(s + 12), bytes = word(s + 16);
        CHECK(rva + bytes <= length && !fseek(f, word(s + 20), SEEK_SET));
        CHECK(fread(base + rva, 1, bytes, f) == bytes);
    }
    fclose(f);
    unsigned char *dir = base + word(opt + 120);
    for (; word(dir); dir += 20) {
        uint64_t *names = (uint64_t *)(base + word(dir));
        void **iat = (void **)(base + word(dir + 16));
        for (; *names; names++) *iat++ = thunk((char *)base + *names + 2);
    }
    CHECK(!mprotect(base + 4096, word(header + 0x188 + 8), PROT_READ | PROT_EXEC));
    ((void (WIN *)(void))(base + word(opt + 16)))();
    return 1;
}
