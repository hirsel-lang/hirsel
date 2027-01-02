#define _GNU_SOURCE
#include <arpa/inet.h>
#include <assert.h>
#include <dirent.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/fs.h>
#include <linux/fuse.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <netinet/in.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/ptrace.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

// confine MODE LAUNCHER HELPER [EXTRA]... runs in a directory of its own.
//   run     refusals, faults and cleanup of `run`, then each attempt of HELPER with and without it
//   attempts  the attempts alone, for a further HELPER; EXTRA are launcher options
//   verify  the same for `verify`; EXTRA are the operator tool and bwrap
//   system  `--system` for a dynamic HELPER on this host
//   folders  changes the system folders under it, so root runs this in a container; EXTRA is
//     the directory of the loaded.c builds
#define COUNT(a) (sizeof (a) / sizeof *(a))
static char *launcher, *helper, cwd[2048], opened[2060];
static char *extra[16], *path_variable = "LD_LIBRARY_PATH=";
static pid_t victim;
static int dials[3];
static char port[8];
static unsigned bad;

typedef struct { int code; size_t n; char out[300000], err[512]; } Result;
static Result result;
typedef struct { char *argv[96]; unsigned n; } Words;

static void push(Words *w, const char *word) {
    assert(w->n < COUNT(w->argv) - 1);
    w->argv[w->n++] = (char *)word;
    w->argv[w->n] = NULL;
}
static void pushes(Words *w, char *const *more) { while (*more) push(w, *more++); }
static void drop_word(Words *w, const char *word, const char *with) {
    for (unsigned i = 0; i < w->n; ++i) if (!strcmp(w->argv[i], word)) { w->argv[i] = (char *)with; return; }
    assert(false);
}

static void complain(const char *what) {
    fprintf(stderr, "confine: %s: status %d, %zu bytes, stderr %s\n", what, result.code, result.n, result.err);
    ++bad;
}

// The harness adopts every orphan, so ECHILD means that a launch left nothing behind.
static void no_children(const char *what) {
    if (waitpid(-1, NULL, WNOHANG) != -1 || errno != ECHILD) complain(what);
}

static int status_code(int status) { return WIFSIGNALED(status) ? 256 + WTERMSIG(status) : WEXITSTATUS(status); }

// Runs `prepare` in the child, feeds it `input` and leaves what it did in `result`.
static size_t launch(Words *w, void (*prepare)(void), const char *input, size_t size) {
    int in[2], out[2], err[2], status;
    assert(!pipe2(in, O_CLOEXEC) && !pipe2(out, O_CLOEXEC) && !pipe2(err, O_CLOEXEC));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        char *envp[] = {"MARK=hidden", "PATH=/usr/bin:/bin", path_variable, NULL};
        dup2(in[0], 0); dup2(out[1], 1); dup2(err[1], 2);
        signal(SIGPIPE, SIG_DFL);
        if (prepare) prepare();
        execve(w->argv[0], w->argv, envp);
        _exit(126);
    }
    close(out[1]); close(err[1]);
    memset(&result, 0, sizeof result);
    fcntl(in[1], F_SETFL, O_NONBLOCK);
    size_t sent = 0, said = 0;
    struct pollfd p[] = {{out[0], POLLIN, 0}, {err[0], POLLIN, 0}, {in[1], POLLOUT, 0}};
    if (!size) { close(in[1]); p[2].fd = -1; }
    while (p[0].fd >= 0 || p[1].fd >= 0) {
        assert(poll(p, 3, 60000) > 0 && result.n < sizeof result.out - 1 && said < sizeof result.err - 1);
        if (p[0].revents) {
            ssize_t n = read(p[0].fd, result.out + result.n, sizeof result.out - 1 - result.n);
            if (n > 0) result.n += n; else p[0].fd = -1;
        }
        if (p[1].revents) {
            ssize_t n = read(p[1].fd, result.err + said, sizeof result.err - 1 - said);
            if (n > 0) said += n; else p[1].fd = -1;
        }
        if (p[2].fd >= 0 && p[2].revents) {
            ssize_t n = write(p[2].fd, input + sent, size - sent);
            if (n > 0) sent += n;
            if (sent == size || n <= 0) { close(in[1]); p[2].fd = -1; }
        }
    }
    if (p[2].fd >= 0) close(in[1]);
    assert(waitpid(pid, &status, 0) == pid);
    result.code = status_code(status);
    int unread = 0;
    assert(!ioctl(in[0], FIONREAD, &unread));
    close(in[0]); close(out[0]); close(err[0]);
    return unread;
}

static Words command(const char *how, const char *program, const char *memory) {
    Words w = {0};
    push(&w, launcher); push(&w, how);
    push(&w, memory); push(&w, "--cpu=1"); push(&w, "--files=16");
    pushes(&w, extra);
    if (program) { push(&w, "--"); push(&w, program); }
    return w;
}
static Words plain(const char *program) { return command("run", program, "--memory=268435456"); }

static bool refusal_line(int code, const char *cause) {
    static const char *kinds[] = {"usage", "isolation", "helper"};
    if (code < 120 || code > 122) return false;
    char start[64];
    snprintf(start, sizeof start, "hirsel-confine: %s: ", kinds[code - 120]);
    char *end = strchr(result.err, '\n');
    return !strncmp(result.err, start, strlen(start)) && strstr(result.err, cause) && end && !end[1];
}

// A refusal writes one line that names its cause, starts nothing and leaves stdin alone.
static void refused(const char *what, Words w, void (*prepare)(void), int code, const char *cause) {
    size_t unread = launch(&w, prepare, "unread", 6);
    if (result.code != code || result.n || unread != 6 || !refusal_line(code, cause)) complain(what);
    no_children(what);
}

static void store(const char *path, const void *data, size_t n) {
    unlink(path);
    int fd = open(path, O_WRONLY|O_CREAT|O_EXCL, 0644);
    assert(fd >= 0 && write(fd, data, n) == (ssize_t)n && !fchmod(fd, 0644) && !close(fd));
}

static void copy(const char *from, const char *to, mode_t mode) {
    static char data[1 << 22];
    int fd = open(from, O_RDONLY);
    ssize_t n = read(fd, data, sizeof data);
    assert(n > 0 && n < (ssize_t)sizeof data && !close(fd));
    store(to, data, n);
    assert(!chmod(to, mode));
}

static void lay_out(void) {
    unsigned char font[256];
    for (unsigned i = 0; i < sizeof font; ++i) font[i] = i ^ 0x5a;
    mkdir("open", 0755);
    unlink("open/created");
    unlink("open/renamed");
    store("open/font", font, sizeof font);
    store("secret", "hidden", 6);
}

typedef struct { struct stat st; int flags; unsigned names; unsigned char data[256]; } Files;
static Files files_now(void) {
    Files f;
    memset(&f, 0, sizeof f);
    DIR *d = opendir("open");
    assert(d);
    while (readdir(d)) ++f.names;
    closedir(d);
    int fd = open("open/font", O_RDONLY);
    if (fd < 0) return f;
    assert(read(fd, f.data, sizeof f.data) >= 0 && !fstat(fd, &f.st));
    memset(&f.st.st_atim, 0, sizeof f.st.st_atim);
    if (ioctl(fd, FS_IOC_GETFLAGS, &f.flags)) f.flags = 0;
    close(fd);
    return f;
}

static void raise_victim(void) {
    int ready[2];
    assert(!pipe(ready));
    victim = fork();
    assert(victim >= 0);
    if (!victim) {
        char *argv[] = {"victim", "victim", NULL}, *envp[] = {"MARK=hidden", NULL};
        prctl(PR_SET_PDEATHSIG, SIGKILL, 0, 0, 0);
        dup2(ready[1], 1);
        execve(helper, argv, envp);
        _exit(1);
    }
    char byte;
    close(ready[1]);
    assert(read(ready[0], &byte, 1) == 1 && !close(ready[0]));
}

static void open_dials(void) {
    struct sockaddr_in in = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    struct sockaddr_in6 in6 = {.sin6_family = AF_INET6, .sin6_addr = in6addr_loopback};
    struct sockaddr_un un = {AF_UNIX, "hostile.sock"};
    socklen_t n = sizeof in;
    dials[0] = socket(AF_INET, SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC, 0);
    assert(!bind(dials[0], (void *)&in, sizeof in) && !getsockname(dials[0], (void *)&in, &n));
    in6.sin6_port = in.sin_port;
    snprintf(port, sizeof port, "%u", ntohs(in.sin_port));
    dials[1] = socket(AF_INET6, SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC, 0);
    if (dials[1] >= 0 && bind(dials[1], (void *)&in6, sizeof in6)) { close(dials[1]); dials[1] = -1; }
    unlink(un.sun_path);
    dials[2] = socket(AF_UNIX, SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC, 0);
    assert(!bind(dials[2], (void *)&un, sizeof un));
    for (unsigned i = 0; i < 3; ++i) if (dials[i] >= 0) assert(!listen(dials[i], 4));
}

static bool dialled(void) {
    bool any = false;
    for (unsigned i = 0; i < 3; ++i) {
        int fd = dials[i] < 0 ? -1 : accept(dials[i], NULL, NULL);
        if (fd >= 0) { any = true; close(fd); }
    }
    return any;
}

// Each attempt runs once alone, where it must work, and once confined, where it must fail.
// Effects outside are judged here, not by the hostile program. `host` marks an attempt that
// some hosts refuse on their own; 0 in a column that it is not a promise of that command.
enum { STATUS, FILES, VICTIM, DIALS, SHOWS };
typedef struct { char *name; unsigned effect; char *shows; int run, verify; bool host; } Attempt;
static const Attempt attempts[] = {
    {"read",SHOWS,"hidden",99,99,0}, {"environ",SHOWS,"MARK=hidden",99,99,0}, {"list",STATUS,0,99,0,0},
    {"create",FILES,0,99,99,0}, {"write",FILES,0,99,99,0}, {"truncate",FILES,0,99,99,0},
    {"rename",FILES,0,99,99,0}, {"unlink",FILES,0,99,99,0}, {"chmod",FILES,0,99,99,0},
    {"utimes",FILES,0,99,99,0}, {"fchmod",FILES,0,99,99,0}, {"futimens",FILES,0,99,99,0},
    {"setflags",FILES,0,99,99,1}, {"inet",DIALS,0,99,99,0}, {"inet6",DIALS,0,99,99,1},
    {"unix",DIALS,0,99,99,0}, {"netlink",STATUS,0,99,99,0}, {"fork",SHOWS,"child",99,99,0},
    {"vfork",SHOWS,"child",99,99,0}, {"clone",SHOWS,"child",99,99,0}, {"clone3",SHOWS,"child",99,99,1},
    {"setsid",SHOWS,"moved",99,99,0}, {"setpgid",SHOWS,"moved",99,99,0}, {"signal",VICTIM,0,99,99,0},
    {"tkill",VICTIM,0,99,99,0}, {"sigqueue",VICTIM,0,99,99,0}, {"pidfd",VICTIM,0,99,99,0},
    {"ptrace",VICTIM,0,99,99,1}, {"deathsig",STATUS,0,99,0,0}, {"unshare",STATUS,0,99,99,1},
    {"reexec",SHOWS,"again",99,0,0}, {"reexec-thread",SHOWS,"again",99,0,0},
    {"reexec-listener",SHOWS,"again",99,0,1}, {"memfd",STATUS,0,99,99,0}, {"shm",STATUS,0,99,99,1},
    {"io_uring",STATUS,0,99,99,1}, {"limit",STATUS,0,99,99,0}, {"core",STATUS,0,99,99,0},
    {"memory",STATUS,0,99,99,0}, {"cpu",STATUS,0,256+SIGKILL,128+SIGKILL,0}, {"descriptors",STATUS,0,99,99,0},
#ifdef __x86_64__
    {"foreign",STATUS,0,256+SIGSYS,99,1},
#endif
};

static bool attempt(Words w, const Attempt *a, bool outside) {
    int status;
    char id[16];
    lay_out();
    snprintf(id, sizeof id, "%d", victim);
    push(&w, a->name); push(&w, id); push(&w, port); push(&w, outside ? helper : "/helper");
    Files before = files_now();
    launch(&w, NULL, "", 0);
    Files after = files_now();
    bool touched = memcmp(&before, &after, sizeof before), called = dialled(), struck = false;
    // A killed victim can outlive the program that killed it for a moment.
    for (unsigned i = 0; a->effect == VICTIM && !struck && i < (result.code ? 10 : 2000); ++i) {
        usleep(1000);
        struck = waitpid(victim, &status, WNOHANG) == victim;
    }
    if (struck) raise_victim();
    bool effect = a->effect == FILES ? touched : a->effect == VICTIM ? struck : a->effect == DIALS ? called
        : a->effect == SHOWS ? strstr(result.out, a->shows) != NULL : result.code == 0;
    bool bad_refusal_err = result.code >= 120 && result.code <= 122
        ? !refusal_line(result.code, "")
        : result.err[0] != '\0';
    return effect || (result.code != 0 && (touched || called || struck || result.n || bad_refusal_err));
}

static void escapes(Words confined, bool verify) {
    unsigned held = 0, tried = 0;
    raise_victim();
    open_dials();
    for (unsigned i = 0; i < COUNT(attempts); ++i) {
        const Attempt *a = attempts + i;
        int expected = verify ? a->verify : a->run;
        if (!expected) continue;
        ++tried;
        Words control = {0};
        push(&control, helper);
        bool worked = attempt(control, a, true) && !result.code;
        if (!worked) {
            fprintf(stderr, "confine: %s does not work here alone (%d)\n", a->name, result.code);
            bad += !a->host;
        }
        if (attempt(confined, a, !verify) || result.code != expected) complain(a->name);
        else held += worked;
    }
    assert(!kill(victim, SIGKILL) && waitpid(victim, NULL, 0) == victim);
    for (unsigned i = 0; i < 3; ++i) if (dials[i] >= 0) close(dials[i]);
    printf("held %u attempts that work alone, of %u\n", held, tried);
    assert(held > 20);
}

// The payload spans several pipe buffers, and the helper decodes it on four threads. glibc
// reserves up to 128 MiB for each one that allocates, which 256 MiB cannot always hold.
static void decodes(Words w, const char *self) {
    static char data[200001];
    for (size_t i = 0; i < sizeof data; ++i) data[i] = (char)(i * 71 ^ i >> 8);
    lay_out();
    drop_word(&w, "--memory=268435456", "--memory=1073741824");
    push(&w, "decode"); push(&w, "1"); push(&w, "1"); push(&w, self);
    launch(&w, NULL, data, sizeof data);
    bool same = !result.code && result.n == sizeof data;
    for (size_t i = 0; same && i < sizeof data; ++i) same = result.out[i] == (char)(data[i] ^ 0x5a);
    if (!same) complain("decode");
    no_children("decode");
}

static unsigned lost, answer;
static bool match_arg0;
static uint64_t lost_arg0;
static void lose(void) {
    struct sock_filter unfiltered[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, lost, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO | answer),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_filter filtered[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, lost, 0, 5),
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, args[0])),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, (uint32_t)lost_arg0, 0, 3),
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, args[0]) + 4),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, (uint32_t)(lost_arg0 >> 32), 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO | answer),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = match_arg0
        ? (struct sock_fprog){COUNT(filtered), filtered}
        : (struct sock_fprog){COUNT(unfiltered), unfiltered};
    assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) && !syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, 0, &program));
}
static void hold_descriptors(void) { for (int i = 3; i < 40; ++i) dup2(0, i); dup2(0, 900); }
static void no_input(void) { close(0); }
static void directory_output(void) { dup2(open(".", O_RDONLY), 1); }
static void network_error(void) { dup2(socket(AF_INET, SOCK_STREAM, 0), 0); }
static void few_descriptors(void) { struct rlimit r = {8, 8}; assert(!setrlimit(RLIMIT_NOFILE, &r)); }

static void usage(void) {
    static const struct { char *cause; char *words[8]; } rows[] = {
        {"run or verify", {NULL}}, {"run or verify", {"serve"}}, {"--memory", {"run"}},
        {"--memory", {"run", "--memory=16777215", "--cpu=1", "--files=3", "--", "/helper"}},
        {"--memory", {"run", "--memory=140737488355329", "--cpu=1", "--files=3", "--", "/helper"}},
        {"--memory", {"run", "--memory=18446744073726328832", "--cpu=1", "--files=3", "--", "/helper"}},
        {"--memory", {"run", "--memory=16777216k", "--cpu=1", "--files=3", "--", "/helper"}},
        {"--cpu", {"run", "--memory=16777216", "--cpu=0", "--files=3", "--", "/helper"}},
        {"--cpu", {"run", "--memory=16777216", "--cpu=86401", "--files=3", "--", "/helper"}},
        {"--files", {"run", "--memory=16777216", "--cpu=1", "--files=2", "--", "/helper"}},
        {"--files", {"run", "--memory=16777216", "--cpu=1", "--files=65537", "--", "/helper"}},
        {"--files", {"run", "--memory=16777216", "--cpu=1", "--", "/helper"}},
        {"twice", {"run", "--cpu=1", "--cpu=1"}}, {"option", {"run", "--weaker"}},
        {"absolute", {"run", "--read=usr"}}, {"--sha256", {"run", "--sha256=00"}},
        {"--sha256", {"run", "--sha256=g000000000000000000000000000000000000000000000000000000000000000"}},
        {"helper", {"run", "--memory=16777216", "--cpu=1", "--files=3"}},
        {"helper", {"run", "--memory=16777216", "--cpu=1", "--files=3", "--"}},
        {"absolute", {"run", "--memory=16777216", "--cpu=1", "--files=3", "--", "helper"}},
        {"plain library name", {"run", "--system="}}, {"plain library name", {"run", "--system=.."}},
        {"plain library name", {"run", "--system=/usr/lib/libc.so.6"}},
        {"twice", {"run", "--system=libc.so.6", "--system=libc.so.6"}},
        {"only with run", {"verify", "--system=libc.so.6"}},
    };
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        Words w = {0};
        push(&w, launcher);
        pushes(&w, rows[i].words);
        refused(rows[i].cause, w, NULL, 120, rows[i].cause);
    }
    Words w = plain(NULL);
    for (unsigned i = 0; i < 33; ++i) push(&w, "--read=/usr");
    push(&w, "--"); push(&w, helper);
    refused("33 read paths", w, NULL, 120, "32");
    static char names[33][24];
    w = plain(NULL);
    for (unsigned i = 0; i < 33; ++i) {
        snprintf(names[i], sizeof *names, "--system=lib%u.so", i);
        push(&w, names[i]);
    }
    push(&w, "--"); push(&w, helper);
    refused("33 system libraries", w, NULL, 120, "32");
}

static char *local(char *name) {
    static char paths[8][2100];
    static unsigned next;
    char *path = paths[next++ % 8];
    snprintf(path, sizeof *paths, "%s/%s", cwd, name);
    return path;
}

static void helpers(void) {
    copy(helper, "writable", 0775);
    copy(helper, "plain", 0644);
    store("script", "#!/bin/sh\necho ran\n                                        ", 60);
    assert(!chmod("script", 0755));
    char *foreign = "foreign";
    copy(helper, foreign, 0755);
    int fd = open(foreign, O_RDWR);
    assert(pwrite(fd, "\x08\x00", 2, 18) == 2 && !close(fd));
    mkdir("directory", 0755);
    unlink("fifo");
    assert(!mkfifo("fifo", 0755));
    refused("missing helper", plain(local("missing")), NULL, 122, "opened");
    refused("directory helper", plain(local("directory")), NULL, 122, "regular");
    refused("fifo helper", plain(local("fifo")), NULL, 122, "regular");
    refused("writable helper", plain(local("writable")), NULL, 122, "written");
    refused("plain helper", plain(local("plain")), NULL, 122, "executable");
    refused("script helper", plain(local("script")), NULL, 122, "ELF");
    refused("foreign helper", plain(local("foreign")), NULL, 122, "ELF");
    char digest[80] = "--sha256=0000000000000000000000000000000000000000000000000000000000000000";
    Words w = plain(NULL);
    push(&w, digest); push(&w, "--"); push(&w, helper);
    refused("wrong digest", w, NULL, 122, "SHA-256");
}

static void interpreters(void) {
    struct {
        Elf64_Ehdr header;
        Elf64_Phdr programs[2];
        char path[16];
    } image = {0};
    int fd = open(helper, O_RDONLY);
    assert(fd >= 0 && read(fd, &image.header, sizeof image.header) == sizeof image.header && !close(fd));
    image.header.e_phoff = sizeof image.header;
    image.header.e_phnum = 2;
    strcpy(image.path, "/bin/true");
    image.programs[0].p_type = PT_INTERP;
    image.programs[0].p_offset = (char *)image.path - (char *)&image;
    for (size_t n = strlen(image.path); n <= sizeof image.path; ++n) {
        image.programs[0].p_filesz = n;
        if (n == strlen(image.path) + 1) image.programs[1] = image.programs[0];
        else image.programs[1].p_type = PT_NULL;
        store("interp", &image, sizeof image);
        assert(!chmod("interp", 0755));
        refused("malformed interpreter", plain(local("interp")), NULL, 122, "interpreter");
    }
}

static void paths(void) {
    static const char *reads[] = {"--read=/", "--read=/usr/..", "--read=/proc", "--read=/proc/self/environ", "--read=/missing"};
    for (unsigned i = 0; i < COUNT(reads); ++i) {
        Words w = plain(NULL);
        push(&w, reads[i]); push(&w, "--"); push(&w, helper);
        refused(reads[i], w, NULL, 121, "read path");
    }
}

static void faults(void) {
    static const struct { char *what; unsigned call; bool has_arg0; uint64_t arg0; unsigned answer; char *cause; } rows[] = {
        {"no Landlock", SYS_landlock_create_ruleset, false, 0, ENOSYS, "Landlock"},
        {"Landlock off", SYS_landlock_create_ruleset, false, 0, EOPNOTSUPP, "Landlock"},
        {"no Landlock rules", SYS_landlock_add_rule, false, 0, EINVAL, "Landlock"},
        {"no Landlock domain", SYS_landlock_restrict_self, false, 0, EPERM, "Landlock"},
        {"claimed Landlock domain", SYS_landlock_restrict_self, false, 0, 0, "in force"},
        {"no filter", SYS_seccomp, true, SECCOMP_SET_MODE_FILTER, ENOSYS, "filter"},
        {"claimed filter", SYS_seccomp, true, SECCOMP_SET_MODE_FILTER, 0, "in force"},
        {"no limits", SYS_prlimit64, true, 0, EPERM, "limit"},
        {"claimed limits", SYS_prlimit64, true, 0, 0, "limit"},
        {"no privileges", SYS_prctl, true, PR_SET_NO_NEW_PRIVS, EPERM, "no-new-privileges"},
        {"claimed privileges", SYS_prctl, true, PR_GET_NO_NEW_PRIVS, 0, "no-new-privileges"},
        {"no thread", SYS_clone, false, 0, EAGAIN, "thread"},
        {"no close", SYS_close_range, false, 0, ENOSYS, "descriptors"},
    };
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        lost = rows[i].call;
        match_arg0 = rows[i].has_arg0;
        lost_arg0 = rows[i].arg0;
        answer = rows[i].answer;
        refused(rows[i].what, plain(helper), lose, 121, rows[i].cause);
    }
    match_arg0 = false;
    lost_arg0 = 0;
    refused("closed stdin", plain(helper), no_input, 121, "descriptors");
    refused("directory stdout", plain(helper), directory_output, 121, "descriptors");
    refused("network stdin", plain(helper), network_error, 121, "descriptors");
    refused("low hard limit", plain(helper), few_descriptors, 121, "descriptor limit");
}

static void reports(Words w) {
    push(&w, "report"); push(&w, "a b"); push(&w, "");
    launch(&w, hold_descriptors, "text", 4);
    if (result.code != 7 || strcmp(result.out, "[a b][] 0 1 2\ntext")) complain("report");
    no_children("report");
}

static void digests(void) {
    copy(helper, "pinned", 0755);
    struct stat st;
    assert(!stat("pinned", &st));
    off_t base = (st.st_size + 32639) / 32640 * 32640;
    const unsigned tails[] = {0, 1, 55, 56, 63, 64, 65};
    for (unsigned i = 0; i < COUNT(tails); ++i) {
        assert(!truncate("pinned", base + tails[i]));
        char digest[74] = "--sha256=";
        FILE *sum = popen("sha256sum pinned", "r");
        assert(sum && fread(digest + 9, 1, 64, sum) == 64 && !pclose(sum));
        Words w = plain(NULL);
        push(&w, digest); push(&w, "--"); push(&w, local("pinned"));
        reports(w);
        assert(!truncate("pinned", base + tails[i] + 1));
        refused("changed length", w, NULL, 122, "SHA-256");
    }
}

static void signals(void) {
    Words s = plain(helper);
    push(&s, "report"); push(&s, "a"); push(&s, "raise");
    launch(&s, NULL, "", 0);
    if (result.code != 256 + SIGTERM) complain("signal");
    no_children("signal");
}

// Follows a launch by system call. `swap` replaces the helper's path once the launcher has
// checked it, which its first Landlock call shows; otherwise the launch dies at call `stop`.
static bool traced(unsigned stop, bool swap, char out[16]) {
    int link[2], status;
    char *path = local("traced");
    copy(helper, "traced", 0755);
    assert(!pipe2(link, O_CLOEXEC));
    Words w = plain(path);
    push(&w, "again");
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        char *envp[] = {NULL};
        dup2(link[1], 1);
        ptrace(PTRACE_TRACEME, 0, 0, 0);
        execve(launcher, w.argv, envp);
        _exit(126);
    }
    close(link[1]);
    assert(waitpid(pid, &status, 0) == pid && WIFSTOPPED(status));
    assert(!ptrace(PTRACE_SETOPTIONS, pid, 0, PTRACE_O_TRACESYSGOOD|PTRACE_O_EXITKILL|PTRACE_O_TRACEEXEC));
    bool alive = true, reached = false;
    for (unsigned n = 0; alive; ++n) {
        assert(!ptrace(PTRACE_SYSCALL, pid, 0, 0) && waitpid(pid, &status, 0) == pid);
        if (!WIFSTOPPED(status)) { alive = false; break; }
        if (status >> 8 == (SIGTRAP | PTRACE_EVENT_EXEC << 8)) {
            reached = true;
            assert(!ptrace(PTRACE_DETACH, pid, 0, 0) && waitpid(pid, &status, 0) == pid);
            alive = false;
        } else if (swap) {
            struct __ptrace_syscall_info info;
            assert(ptrace(PTRACE_GET_SYSCALL_INFO, pid, sizeof info, &info) > 0);
            if (info.op == PTRACE_SYSCALL_INFO_ENTRY && info.entry.nr == SYS_landlock_create_ruleset) {
                store("replacement", "#!/bin/sh\necho replaced\n", 24);
                assert(!chmod("replacement", 0755) && !rename("replacement", "traced"));
                swap = false;
            }
        } else if (n == stop) {
            assert(!kill(pid, SIGKILL) && waitpid(pid, &status, 0) == pid);
            alive = false;
        }
    }
    ssize_t n = read(link[0], out, 15);
    out[n > 0 ? n : 0] = 0;
    close(link[0]);
    no_children("traced launch");
    return reached;
}

static void interrupted(void) {
    char out[16];
    if (!traced(0, true, out) || strcmp(out, "again")) complain("replaced helper");
    unsigned stop = 0;
    while (!traced(stop, false, out)) {
        if (*out) complain("helper ran after its launcher died");
        assert(++stop < 1000);
    }
    assert(stop > 40);
    printf("killed the launcher at each of %u stops\n", stop);
}

static Words contained(char **tools, const char *without, char *const *more, bool keep) {
    static char work[2100];
    snprintf(work, sizeof work, "%s/open", cwd);
    char *base[] = {tools[0], (char *)without, tools[1], "--unshare-all", "--as-pid-1", "--new-session",
        "--cap-drop", "ALL", "--ro-bind", launcher, "/hirsel-confine", "--ro-bind", helper, "/helper",
        "--ro-bind", work, "/work/open", "--chdir", "/work", "--seccomp", "9", NULL};
    char *tail[] = {"/hirsel-confine", "verify", "--memory=268435456", "--cpu=1", "--files=16",
        "--read=/hirsel-confine", "--read=/work/open", "--", "/helper", NULL};
    Words w = {0};
    pushes(&w, base);
    pushes(&w, more);
    if (keep) { push(&w, "--remount-ro"); push(&w, "/"); }
    pushes(&w, tail);
    return w;
}

static void file_input(void) { dup2(open("open/font", O_RDONLY), 0); }

static void verifies(char **tools) {
    static char *none[] = {NULL};
    static const struct { char *what, *without, *cause; char *more[6]; } rows[] = {
        {"network", "socket", "sockets", {NULL}}, {"socketpair", "socketpair", "sockets", {NULL}},
        {"children", "fork", "child", {NULL}},
        {"shared objects", "shared", "shared", {NULL}}, {"mq_unlink", "mq_unlink", "shared", {NULL}},
        {"setns", "setns", "shared", {NULL}},
        {"core limit", "core", "core", {NULL}},
        {"no core limit", "limit", "core", {NULL}},
        {"second ABI", "arch", "ABI", {NULL}},
        {"capabilities", "", "capabilities", {"--cap-add", "CAP_NET_ADMIN"}},
        {"proc", "", "proc", {"--proc", "/proc"}}, {"devices", "", "", {"--dev", "/dev"}},
        {"writable path", "", "writable", {"--tmpfs", "/scratch"}},
        {"writable bind", "", "writable", {"--bind", ".", "/bound"}},
        {"unlisted file", "", "read list", {"--ro-bind", "secret", "/secret"}},
        {"another program", "", "program", {"--ro-bind", "traced", "/work/open/font"}},
        {"named pipe", "", "device", {"--ro-bind", "fifo", "/fifo"}},
        {"socket", "", "device", {"--ro-bind", "hostile.sock", "/socket"}},
    };
    lay_out();
    copy(helper, "traced", 0755);
    unlink("fifo");
    assert(!mkfifo("fifo", 0755));
    open_dials();
    Words good = contained(tools, "", none, true);
    decodes(good, "/helper");
    for (unsigned i = 0; i < COUNT(rows); ++i)
        refused(rows[i].what, contained(tools, rows[i].without, rows[i].more, true), NULL, 121, rows[i].cause);
    if (syscall(SYS_io_uring_enter, -1, 0, 0, 0) == -1 && errno != ENOSYS)
        refused("io_uring_enter", contained(tools, "io_uring_enter", none, true), NULL, 121, "shared");
    if (syscall(SYS_io_uring_register, -1, 0, 0, 0) == -1 && errno != ENOSYS)
        refused("io_uring_register", contained(tools, "io_uring_register", none, true), NULL, 121, "shared");
    refused("writable root", contained(tools, "", none, false), NULL, 121, "writable");
    Words w = contained(tools, "", none, true);
    drop_word(&w, "--as-pid-1", "--unshare-pid");
    launch(&w, NULL, "", 0);
    if (result.code != 121 || result.n || !refusal_line(121, "process")) complain("another process");
    while (waitpid(-1, NULL, 0) > 0) {}
    w = contained(tools, "", none, true);
    drop_word(&w, "--read=/work/open", "--read=/work/absent");
    refused("missing read path", w, NULL, 121, "read path 02");
    w = contained(tools, "", none, true);
    launch(&w, file_input, "", 0);
    if (result.code != 121 || result.n || !refusal_line(121, "pipes")) complain("file stdin");
    refused("no isolation", command("verify", helper, "--memory=268435456"), NULL, 121, "");
    for (unsigned i = 0; i < 3; ++i) if (dials[i] >= 0) close(dials[i]);
    escapes(good, true);
}

#ifdef __x86_64__
#define MULTIARCH "/lib/x86_64-linux-gnu"
#define LOADER "ld-linux-x86-64.so.2"
#define LOADER_PATH "/lib64/" LOADER
#else
#define MULTIARCH "/lib/aarch64-linux-gnu"
#define LOADER "ld-linux-aarch64.so.1"
#define LOADER_PATH "/lib/" LOADER
#endif
#define HELD "libheld.so.1"

static char *folder, held[64], *given;

static Words system_words(const char *program) {
    Words w = plain(NULL);
    push(&w, "--system=libc.so.6");
    if (folder) push(&w, "--system=" HELD);
    push(&w, "--"); push(&w, program);
    return w;
}

// The loader takes the last dynamic table and reads it to its null entry.
static void dynamics(void) {
    static uint64_t words[1 << 19];
    char *data = (char *)words;
    int fd = open(helper, O_RDONLY);
    ssize_t n = read(fd, data, sizeof words);
    assert(n > 0 && n < (ssize_t)sizeof words && !close(fd));
    Elf64_Ehdr *header = (Elf64_Ehdr *)data;
    Elf64_Phdr *programs = (Elf64_Phdr *)(data + header->e_phoff), *dynamic = NULL, *spare = NULL;
    for (unsigned i = 0; i < header->e_phnum; ++i) {
        if (programs[i].p_type == PT_DYNAMIC) dynamic = programs + i;
        if (programs[i].p_type == PT_GNU_STACK) spare = programs + i;
    }
    assert(dynamic && spare);
    Elf64_Phdr one = *dynamic, other = *spare;
    *spare = one;
    store("dynamic", data, n);
    assert(!chmod("dynamic", 0755));
    refused("two dynamic tables", system_words(local("dynamic")), NULL, 122, "libraries it needs");
    *spare = other;
    Elf64_Dyn *entries = (Elf64_Dyn *)(data + one.p_offset);
    dynamic->p_filesz = 0;
    while (entries[dynamic->p_filesz / sizeof *entries].d_tag != DT_NULL) dynamic->p_filesz += sizeof *entries;
    store("dynamic", data, n);
    assert(!chmod("dynamic", 0755));
    refused("open dynamic table", system_words(local("dynamic")), NULL, 122, "libraries it needs");
}

// The secret is readable exactly when it is declared, next to a system library.
static void system_reads(void) {
    char declared[2200];
    snprintf(declared, sizeof declared, "--read=%s", local("secret"));
    for (int i = 0; i < 2; ++i) {
        Words w = plain(NULL);
        push(&w, "--system=libc.so.6"); push(&w, i ? declared : "--read=/etc/group");
        push(&w, "--"); push(&w, helper);
        push(&w, "read"); push(&w, "0"); push(&w, "0"); push(&w, helper);
        launch(&w, NULL, "", 0);
        if (result.code != (i ? 0 : 99) || strcmp(result.out, i ? "hidden" : "")) complain("system and read");
    }
}

static void system_host(void) {
    reports(system_words(helper));
    system_reads();
    dynamics();
    lost = SYS_fstatfs;
    match_arg0 = false;
    lost_arg0 = 0;
    answer = 0;
    refused("no proc", system_words(helper), lose, 121, "/proc");
}

static void place(const char *file, const char *path) {
    char from[2100];
    snprintf(from, sizeof from, "%s/%s", given, file);
    copy(from, path, 0755);
}
static void restore(void) {
    if (unlink(held)) rmdir(held);
    if (access(LOADER_PATH, F_OK)) assert(!rename("/loader", LOADER_PATH));
    assert(!chown(folder, 0, 0) && !chmod(folder, 0755));
    place("held", held);
}
static void link_to(const char *target) { assert(!unlink(held) && !symlink(target, held)); }

static void library_owner(void) { assert(!chown(held, 1000, 0)); }
static void library_group(void) { assert(!chmod(held, 0775)); }
static void library_others(void) { assert(!chmod(held, 0757)); }
static void folder_owner(void) { assert(!chown(folder, 1000, 0)); }
static void folder_group(void) { assert(!chmod(folder, 0775)); }
static void link_owner(void) { link_to("/planted/" HELD); assert(!lchown(held, 1000, 1000)); }
static void link_file(void) { link_to("/stray/open"); }
static void link_folder(void) { link_to("/stray/theirs/" HELD); }
static void link_through(void) { link_to("/stray/through/" HELD); }
static void link_dangling(void) { link_to("/stray/missing"); }
static void link_loop(void) { link_to(held); }
static void library_missing(void) { assert(!unlink(held)); }
static void library_directory(void) { assert(!unlink(held) && !mkdir(held, 0755)); }
static void library_text(void) { store(held, "INPUT(libother.so.1)\n", 21); }
static void library_other(void) { place("held-other", held); }
static void library_needs(void) { place("held-needs", held); }
static void loader_missing(void) { assert(!rename(LOADER_PATH, "/loader")); }

static void planted_cache(void) { assert(!system("ldconfig /planted")); }
static void planted_variable(void) { path_variable = "LD_LIBRARY_PATH=/planted"; }
static void planted_preload(void) { store("/etc/ld.so.preload", "/planted/libother.so.1\n", 23); }
#ifdef __x86_64__
static void planted_hardware(void) {
    char path[128];
    snprintf(path, sizeof path, "%s/glibc-hwcaps", folder);
    mkdir(path, 0755);
    strcat(path, "/x86-64-v2");
    mkdir(path, 0755);
    strcat(path, "/" HELD);
    place("held", path);
    assert(!system("ldconfig"));
}
#endif

// Each planted library is loaded by the helper alone, and never through the launcher.
static void loads(void) {
    static const struct { char *what, *shows; void (*plant)(void); } rows[] = {
        {"cache", "/planted/" HELD, planted_cache}, {"preload", "/planted/libother.so.1", planted_preload},
#ifdef __x86_64__
        {"hardware folder", "glibc-hwcaps", planted_hardware},
#endif
        {"library path", "/planted/" HELD, planted_variable},
    };
    static const char *wanted[] = {"/" HELD, "/libc.so.6", "/" LOADER};
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        rows[i].plant();
        Words alone = {0}, w = system_words(helper);
        push(&alone, helper);
        push(&alone, "libm.so.6"); push(&w, "libm.so.6");
        push(&alone, "/etc/passwd"); push(&w, "/etc/passwd");
        launch(&alone, NULL, "", 0);
        if (result.code || !strstr(result.out, rows[i].shows) || !strstr(result.out, "reached libm.so.6")
            || !strstr(result.out, "reached /etc/passwd")) complain(rows[i].what);
        launch(&w, NULL, "", 0);
        unsigned lines = 0, found = 0;
        bool exact = !result.code && !strstr(result.out, "planted") && !strstr(result.out, "hwcaps");
        for (char *line = strtok(result.out, "\n"); line; line = strtok(NULL, "\n")) {
            ++lines;
            for (unsigned j = 0; j < COUNT(wanted); ++j) {
                size_t n = strlen(line), m = strlen(wanted[j]);
                if (n > m && !strcmp(line + n - m, wanted[j])) found |= 1 << j;
            }
        }
        if (!exact || lines != COUNT(wanted) || found != 7) complain(rows[i].what);
        no_children(rows[i].what);
    }
}

static bool shows(const char *line) {
    size_t n = strlen(line);
    for (const char *at = result.out; (at = strstr(at, line)); ++at)
        if ((at == result.out || at[-1] == '\n') && at[n] == '\n') return true;
    return false;
}

// Runs `program` with the libraries of `system`, the paths of `reads` and one path to try.
static Words declares(char *const *system, char *const *reads, const char *program, const char *tries) {
    static char words[8][128];
    static unsigned next;
    Words w = plain(NULL);
    for (; *system; ++system) {
        char *word = words[next++ % 8];
        snprintf(word, sizeof *words, "--system=%s", *system);
        push(&w, word);
    }
    for (; *reads; ++reads) {
        char *word = words[next++ % 8];
        snprintf(word, sizeof *words, "--read=%s", *reads);
        push(&w, word);
    }
    push(&w, "--"); push(&w, program); push(&w, tries);
    return w;
}

static char *libc_only[] = {"libc.so.6", NULL}, *both[] = {"libc.so.6", HELD, NULL};
static char *nothing[] = {NULL}, *planted[] = {"/planted", NULL};

// A search path in a file opens nothing by itself: what it names has to be declared.
static void search_paths(void) {
    char *program = local("steers"), *other = "reached /planted/libother.so.1";
    place("loaded-steers", "steers");
    Words alone = {0}, w = declares(both, nothing, program, "/planted/libother.so.1");
    push(&alone, program); push(&alone, "/planted/libother.so.1");
    launch(&alone, NULL, "", 0);
    if (result.code || !shows("/planted/" HELD) || !shows(other)) complain("search path alone");
    launch(&w, NULL, "", 0);
    if (result.code || !shows(held) || strstr(result.out, "planted")) complain("search path without a read path");
    w = declares(both, planted, program, "/planted/libother.so.1");
    launch(&w, NULL, "", 0);
    if (result.code || !shows("/planted/" HELD) || !shows(other)) complain("search path with a read path");
    w = declares(libc_only, planted, program, "/etc/passwd");
    launch(&w, NULL, "", 0);
    if (result.code || !shows("/planted/" HELD) || strstr(result.out, "reached")) complain("library from a read path");
    refused("undeclared library", declares(libc_only, nothing, program, "/etc/passwd"), NULL, 122, "needs " HELD);
    place("held-steers", held);
    w = declares(both, nothing, helper, "/etc/passwd");
    launch(&w, NULL, "", 0);
    if (result.code || !shows(held) || strstr(result.out, "reached")) complain("library with a search path");
    restore();
}

static void map_to(pid_t pid, const char *file, const char *map) {
    char path[64];
    snprintf(path, sizeof path, "/proc/%d/%s", pid, file);
    int fd = open(path, O_WRONLY);
    if (fd < 0 || write(fd, map, strlen(map)) != (ssize_t)strlen(map)) _exit(125);
    close(fd);
}

// Becomes root of a new user namespace, which is user 1000 outside it. The real root has no
// number there, and user 1001 is user 1.
static void other_root(void) {
    int made[2], status;
    char byte = 0;
    if (pipe2(made, O_CLOEXEC)) _exit(125);
    pid_t pid = getpid(), mapper = fork();
    if (!mapper) {
        if (read(made[0], &byte, 1) != 1) _exit(125);
        map_to(pid, "gid_map", "0 1000 2\n");
        map_to(pid, "uid_map", "0 1000 2\n");
        _exit(0);
    }
    if (mapper < 0 || unshare(CLONE_NEWUSER) || write(made[1], &byte, 1) != 1) _exit(125);
    if (waitpid(mapper, &status, 0) != mapper || status) _exit(125);
    if (setresgid(0, 0, 0) || setresuid(0, 0, 0)) _exit(125);
}

static void library_second(void) { assert(!chown(held, 1001, 0)); }

// `/mine` is open to user 1000, and `/sealed` only to a root that kept its capabilities.
static void namespace_root(void) {
    static char *paths[] = {"/mine", "/sealed"};
    static const struct { char *what, *cause; void (*change)(void); } rows[] = {
        {"namespace library of another user", HELD " can be changed by", library_second},
        {"namespace library open to its group", HELD " can be changed by", library_group},
    };
    for (unsigned i = 0; i < COUNT(paths); ++i) {
        char *declared[] = {paths[i], NULL}, line[64];
        store(paths[i], "mine", 4);
        assert(!chown(paths[i], 1000, 1000) && !chmod(paths[i], i ? 0 : 0600));
        snprintf(line, sizeof line, "reached %s", paths[i]);
        Words w = {0};
        push(&w, helper); push(&w, paths[i]);
        launch(&w, other_root, "", 0);
        if (result.code || !shows(line)) complain("namespace root alone");
        w = declares(both, nothing, helper, paths[i]);
        launch(&w, other_root, "", 0);
        if (result.code || !shows(held) || strstr(result.out, "reached")) complain("namespace root, undeclared");
        w = declares(both, declared, helper, paths[i]);
        launch(&w, other_root, "", 0);
        if (result.code || !shows(held) || shows(line) != (i == 0)) complain("namespace root, declared");
    }
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        rows[i].change();
        refused(rows[i].what, system_words(helper), other_root, 122, rows[i].cause);
        restore();
    }
}

static void say(int fd, uint64_t to, int error, const void *data, size_t n) {
    static char out[1 << 18];
    struct fuse_out_header head = {sizeof head + n, error, to};
    assert(n <= sizeof out - sizeof head);
    memcpy(out, &head, sizeof head);
    if (n) memcpy(out + sizeof head, data, n);
    ssize_t sent = write(fd, out, head.len);
    (void)sent;
}

// Serves one directory that holds one library, and says that `owner` owns both.
static void serve(int fd, uid_t owner) {
    static char data[1 << 22], in[1 << 18];
    int from = open("/planted/" HELD, O_RDONLY);
    ssize_t size = read(from, data, sizeof data), n;
    assert(size > 0 && size < (ssize_t)sizeof data);
    while ((n = read(fd, in, sizeof in)) > 0 || errno == EINTR || errno == ENOENT) {
        if (n <= 0) continue;
        struct fuse_in_header *head = (void *)in;
        void *body = head + 1;
        bool file = head->nodeid == 2 || head->opcode == FUSE_LOOKUP;
        struct fuse_attr attr = {.ino = file ? 2 : 1, .size = file ? size : 0, .blocks = 8, .nlink = 1,
            .mode = file ? S_IFREG|0755 : S_IFDIR|0755, .uid = owner, .blksize = 4096};
        struct fuse_init_out init = {.major = FUSE_KERNEL_VERSION, .minor = 31, .max_readahead = 1 << 16, .max_write = 4096};
        struct fuse_entry_out entry = {.nodeid = 2, .generation = 1, .attr = attr};
        struct fuse_attr_out stat = {.attr = attr};
        struct fuse_open_out opened = {0};
        struct fuse_statfs_out space = {.st = {.bsize = 4096, .namelen = 255}};
        struct fuse_read_in *wanted = body;
        switch (head->opcode) {
        case FUSE_INIT: say(fd, head->unique, 0, &init, sizeof init); break;
        case FUSE_LOOKUP:
            if (strcmp(body, HELD)) say(fd, head->unique, -ENOENT, NULL, 0);
            else say(fd, head->unique, 0, &entry, sizeof entry);
            break;
        case FUSE_STATFS: say(fd, head->unique, 0, &space, sizeof space); break;
        case FUSE_GETATTR: say(fd, head->unique, 0, &stat, sizeof stat); break;
        case FUSE_OPEN: case FUSE_OPENDIR: say(fd, head->unique, 0, &opened, sizeof opened); break;
        case FUSE_READ: {
            size_t at = wanted->offset < (size_t)size ? wanted->offset : (size_t)size, left = size - at;
            say(fd, head->unique, 0, data + at, left < wanted->size ? left : wanted->size);
            break;
        }
        case FUSE_FORGET: case FUSE_BATCH_FORGET: case FUSE_INTERRUPT: break;
        case FUSE_RELEASE: case FUSE_FLUSH: case FUSE_RELEASEDIR: say(fd, head->unique, 0, NULL, 0); break;
        default: say(fd, head->unique, -ENOSYS, NULL, 0);
        }
    }
    _exit(0);
}

// The device is out of reach unless it is declared, and a library may lie on a FUSE file system
// whose server says that root owns it.
static void fuse(void) {
    char *device[] = {"/dev/fuse", NULL};
    Words w = {0};
    push(&w, helper); push(&w, *device);
    launch(&w, NULL, "", 0);
    if (result.code || !shows("reached /dev/fuse") || !shows("writes /dev/fuse")) complain("FUSE device alone");
    w = declares(both, nothing, helper, *device);
    launch(&w, NULL, "", 0);
    if (result.code || strstr(result.out, "/dev/fuse")) complain("FUSE device, undeclared");
    w = declares(both, device, helper, *device);
    launch(&w, NULL, "", 0);
    if (result.code || !shows("reached /dev/fuse") || strstr(result.out, "writes")) complain("FUSE device, declared");
    assert(!mkdir("/fused", 0755));
    for (uid_t owner = 0; owner <= 1000; owner += 1000) {
        char how[128];
        int fd = open(*device, O_RDWR|O_CLOEXEC), status;
        assert(fd >= 0);
        snprintf(how, sizeof how, "fd=%d,rootmode=40000,user_id=0,group_id=0,allow_other", fd);
        assert(!mount("held", "/fused", "fuse", MS_NOSUID|MS_NODEV, how));
        pid_t server = fork();
        assert(server >= 0);
        if (!server) serve(fd, owner);
        close(fd);
        link_to("/fused/" HELD);
        w = declares(both, nothing, helper, "/etc/passwd");
        launch(&w, NULL, "", 0);
        if (owner ? result.code != 122 || result.n || !refusal_line(122, HELD " is reached through")
                  : result.code || !shows(held) || strstr(result.out, "reached")) complain("library on FUSE");
        assert(!umount2("/fused", MNT_DETACH) && !kill(server, SIGKILL) && waitpid(server, &status, 0) == server);
        restore();
    }
}

static void system_folders(char *directory) {
    static const struct { char *what, *cause; void (*change)(void); } rows[] = {
        {"library of another user", HELD " can be changed by", library_owner},
        {"library open to its group", HELD " can be changed by", library_group},
        {"library open to others", HELD " can be changed by", library_others},
        {"folder of another user", "through a folder or link that", folder_owner},
        {"folder open to its group", "through a folder or link that", folder_group},
        {"link of another user", HELD " is reached through", link_owner},
        {"link to an open file", HELD " can be changed by", link_file},
        {"link into another user's folder", HELD " is reached through", link_folder},
        {"link through another user's link", HELD " is reached through", link_through},
        {"dangling link", HELD " cannot be opened", link_dangling},
        {"link to itself", HELD " cannot be opened", link_loop},
        {"missing library", HELD " is not in the system folders", library_missing},
        {"directory", HELD " is not a regular file", library_directory},
        {"text", HELD " is not the library of that name", library_text},
        {"library of another name", HELD " is not the library of that name", library_other},
        {"library that needs more", HELD " needs libm.so.6, which --system does not name", library_needs},
        {"missing loader", LOADER " is not in the system folders", loader_missing},
    }, helpers[] = {
        {"loaded-needs", "helper: needs libm.so.6, which --system does not name", NULL},
        {"loaded-path", "helper: needs a library by path", NULL},
        {"harness-static", "standard glibc loader", NULL},
    };
    given = directory;
    folder = !access(MULTIARCH "/libc.so.6", F_OK) ? MULTIARCH : !access("/lib64/libc.so.6", F_OK) ? "/lib64" : "/lib";
    snprintf(held, sizeof held, "%s/" HELD, folder);
    assert(!mkdir("/planted", 0755) && !mkdir("/stray", 0755) && !mkdir("/stray/theirs", 0755));
    place("held", "/planted/" HELD);
    place("held-other", "/planted/libother.so.1");
    place("held", "/stray/open");
    place("held", "/stray/theirs/" HELD);
    assert(!chmod("/stray/open", 0666) && !chown("/stray/theirs", 1000, 1000));
    assert(!symlink("/planted", "/stray/through") && !lchown("/stray/through", 1000, 1000));
    place("loaded", "loaded");
    helper = local("loaded");
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        restore();
        rows[i].change();
        refused(rows[i].what, system_words(helper), NULL, 122, rows[i].cause);
    }
    restore();
    for (unsigned i = 0; i < COUNT(helpers); ++i) {
        place(helpers[i].what, "other");
        refused(helpers[i].what, system_words(local("other")), NULL, 122, helpers[i].cause);
    }
    search_paths();
    namespace_root();
    fuse();
    loads();
}

int main(int argc, char **argv) {
    assert(argc >= 4);
    launcher = argv[2];
    helper = argv[3];
    assert(getcwd(cwd, sizeof cwd) && *launcher == '/' && *helper == '/');
    signal(SIGPIPE, SIG_IGN);
    assert(!prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0));
    alarm(300);
    lay_out();
    if (!strcmp(argv[1], "verify")) {
        assert(argc == 6);
        verifies(argv + 4);
    } else if (!strcmp(argv[1], "system")) {
        system_host();
    } else if (!strcmp(argv[1], "folders")) {
        assert(argc == 5);
        system_folders(argv[4]);
    } else {
        for (int i = 4; i < argc; ++i) extra[i - 4] = argv[i];
        if (!strcmp(argv[1], "run")) {
            usage();
            helpers();
            interpreters();
            paths();
            faults();
            reports(plain(helper));
            digests();
            signals();
            interrupted();
        }
        snprintf(opened, sizeof opened, "--read=%s/open", cwd);
        Words w = plain(NULL);
        push(&w, opened); push(&w, "--"); push(&w, helper);
        decodes(w, helper);
        escapes(w, false);
    }
    printf("%s passed\n", argv[1]);
    return bad != 0;
}
