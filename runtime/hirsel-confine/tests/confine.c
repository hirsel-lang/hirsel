#define _GNU_SOURCE
#include <arpa/inet.h>
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/fs.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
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
//   absent  `run` on a kernel without Landlock ABI 3
//   verify  the same for `verify`; EXTRA are the operator tool and bwrap
#define COUNT(a) (sizeof (a) / sizeof *(a))
static char *launcher, *helper, cwd[2048], opened[2060];
static char *extra[16];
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
        char *envp[] = {"MARK=hidden", "HIRSEL_CONFINED=0", "PATH=/usr/bin:/bin", NULL};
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

// A refusal writes one line that names its cause, starts nothing and leaves stdin alone.
static void refused(const char *what, Words w, void (*prepare)(void), int code, const char *cause) {
    static const char *kinds[] = {"usage", "isolation", "helper"};
    char start[64];
    snprintf(start, sizeof start, "hirsel-confine: %s: ", kinds[code - 120]);
    size_t unread = launch(&w, prepare, "unread", 6);
    char *end = strchr(result.err, '\n');
    if (result.code != code || result.n || unread != 6 || strncmp(result.err, start, strlen(start))
        || !strstr(result.err, cause) || !end || end[1]) complain(what);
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
    // A refused attempt leaves no effect of any kind.
    return effect || (result.code != 0 && (touched || called || struck || result.n));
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

// The payload spans several pipe buffers, and the helper decodes it on four threads.
static void decodes(Words w, const char *self) {
    static char data[200001];
    for (size_t i = 0; i < sizeof data; ++i) data[i] = (char)(i * 71 ^ i >> 8);
    lay_out();
    push(&w, "decode"); push(&w, "1"); push(&w, "1"); push(&w, self);
    launch(&w, NULL, data, sizeof data);
    bool same = !result.code && result.n == sizeof data;
    for (size_t i = 0; same && i < sizeof data; ++i) same = result.out[i] == (char)(data[i] ^ 0x5a);
    if (!same) complain("decode");
    no_children("decode");
}

// `answer` is an errno, or 0 to pretend that the call worked.
static unsigned lost, answer;
static void lose(void) {
    struct sock_filter rules[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, lost, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO | answer),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = {COUNT(rules), rules};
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

static void paths(void) {
    static const char *reads[] = {"--read=/", "--read=/usr/..", "--read=/proc", "--read=/proc/self/environ", "--read=/missing"};
    for (unsigned i = 0; i < COUNT(reads); ++i) {
        Words w = plain(NULL);
        push(&w, reads[i]); push(&w, "--"); push(&w, helper);
        refused(reads[i], w, NULL, 121, "read path");
    }
}

// The kernel loses one part, or claims to have done it. Neither may start the helper.
static void faults(void) {
    static const struct { char *what; unsigned call, answer; char *cause; } rows[] = {
        {"no Landlock", SYS_landlock_create_ruleset, ENOSYS, "Landlock"},
        {"Landlock off", SYS_landlock_create_ruleset, EOPNOTSUPP, "Landlock"},
        {"no Landlock rules", SYS_landlock_add_rule, EINVAL, "Landlock"},
        {"no Landlock domain", SYS_landlock_restrict_self, EPERM, "Landlock"},
        {"claimed Landlock domain", SYS_landlock_restrict_self, 0, "in force"},
        {"no filter", SYS_seccomp, ENOSYS, "filter"},
        {"claimed filter", SYS_seccomp, 0, "in force"},
        {"no limits", SYS_prlimit64, EPERM, "limit"},
        {"claimed limits", SYS_prlimit64, 0, "limit"},
        {"claimed privileges", SYS_prctl, 0, "no-new-privileges"},
        {"no thread", SYS_clone, EAGAIN, "thread"},
        {"no close", SYS_close_range, ENOSYS, "descriptors"},
    };
    for (unsigned i = 0; i < COUNT(rows); ++i) {
        lost = rows[i].call;
        answer = rows[i].answer;
        refused(rows[i].what, plain(helper), lose, 121, rows[i].cause);
    }
    refused("closed stdin", plain(helper), no_input, 121, "descriptors");
    refused("directory stdout", plain(helper), directory_output, 121, "descriptors");
    refused("network stdin", plain(helper), network_error, 121, "descriptors");
    refused("low hard limit", plain(helper), few_descriptors, 121, "descriptor limit");
}

static void reports(void) {
    Words w = plain(helper);
    push(&w, "report"); push(&w, "a b"); push(&w, "");
    launch(&w, hold_descriptors, "text", 4);
    if (result.code != 7 || strcmp(result.out, "HIRSEL_CONFINED=1\n[a b][] 0 1 2\ntext")) complain("report");
    Words s = plain(helper);
    push(&s, "report"); push(&s, "a"); push(&s, "raise");
    launch(&s, NULL, "", 0);
    if (result.code != 256 + SIGTERM) complain("signal");
    no_children("report");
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

static void drop_word(Words *w, const char *word, const char *with) {
    for (unsigned i = 0; i < w->n; ++i) if (!strcmp(w->argv[i], word)) { w->argv[i] = (char *)with; return; }
    assert(false);
}
static void file_input(void) { dup2(open("open/font", O_RDONLY), 0); }

static void verifies(char **tools) {
    static char *none[] = {NULL};
    static const struct { char *what, *without, *cause; char *more[6]; } rows[] = {
        {"network", "socket", "sockets", {NULL}}, {"children", "fork", "child", {NULL}},
        {"shared objects", "shared", "shared", {NULL}}, {"core limit", "core", "core", {NULL}},
        {"no core limit", "limit", "core", {NULL}},
#ifdef __x86_64__
        {"second ABI", "arch", "ABI", {NULL}},
#endif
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
    refused("writable root", contained(tools, "", none, false), NULL, 121, "writable");
    Words w = contained(tools, "", none, true);
    drop_word(&w, "--as-pid-1", "--unshare-pid");
    launch(&w, NULL, "", 0);
    if (result.code != 121 || result.n || !strstr(result.err, "process")) complain("another process");
    while (waitpid(-1, NULL, 0) > 0) {}
    w = contained(tools, "", none, true);
    drop_word(&w, "--read=/work/open", "--read=/work/absent");
    refused("missing read path", w, NULL, 121, "read path 02");
    w = contained(tools, "", none, true);
    launch(&w, file_input, "", 0);
    if (result.code != 121 || result.n || !strstr(result.err, "pipes")) complain("file stdin");
    refused("no isolation", command("verify", helper, "--memory=268435456"), NULL, 121, "");
    for (unsigned i = 0; i < 3; ++i) if (dials[i] >= 0) close(dials[i]);
    escapes(good, true);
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
    } else if (!strcmp(argv[1], "absent")) {
        assert(syscall(SYS_landlock_create_ruleset, NULL, 0, 1) < 3);
        refused("old kernel", plain(helper), NULL, 121, "Landlock ABI 3");
    } else {
        for (int i = 4; i < argc; ++i) extra[i - 4] = argv[i];
        if (!strcmp(argv[1], "run")) {
            usage();
            helpers();
            paths();
            faults();
            reports();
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
