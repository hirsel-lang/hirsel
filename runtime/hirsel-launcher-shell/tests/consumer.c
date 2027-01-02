#define _GNU_SOURCE
#include <assert.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/ptrace.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uint64_t W;
typedef struct { W value, fault; } Reply;
typedef struct { void *p; W n, capacity; } List;
typedef struct { W tag, a, b, c; } Result;
typedef Reply (*Slot)();
extern struct {
    char magic[16];
    W version, count, pool, code, id;
    Slot slot[37];
} hirsel_launcher_abi;
extern void hirsel_core_boot(char **, void *, void *);
extern W hirsel_core_slot_laws(void);
extern void launcher_unit_laws(Slot *, W, W, W);
extern void launcher_vault_laws(Slot *);
extern void launcher_session_laws(Slot *, W);

#define CALL(i, ...) invoke(i, (W[]){0, ##__VA_ARGS__, 0, 0, 0, 0, 0, 0} + 1)
#define ARG(x) ((W)&(x))
#define TEXT(x) ((List){x, sizeof(x)-1, sizeof(x)})
#define Z(x) ((List){x, sizeof(x), sizeof(x)})
static W used;
static Result r;
static W invoke(int i, W *v) {
    Slot fn = hirsel_launcher_abi.slot[i];
    memset(&r, 0xa5, sizeof r);
    used |= 1UL << i;
    Reply ret;
    switch (i) {
    case 18: case 20: ret = fn(v[0],v[1],v[2],v[3],v[4]); break;
    case 19: ret = fn(v[0],v[1],v[2],v[3],v[4],v[5]); break;
    case 21: ret = fn(v[0],v[1],v[2]); break;
    case 3: case 11: ret = fn(); break;
    case 28: case 29: ret = fn(v[0]); break;
    case 4: case 15: ret = fn(ARG(r)); break;
    case 0: case 5: case 13: case 26: case 27: case 30: case 34: case 36:
        ret = fn(ARG(r),v[0]); break;
    case 12: case 14: case 22: case 23: case 24: case 31: case 32: case 33:
        ret = fn(ARG(r),v[0],v[1]); break;
    case 7: case 25: ret = fn(ARG(r),v[0],v[1],v[2]); break;
    case 8: case 17: ret = fn(ARG(r),v[0],v[1],v[2],v[3]); break;
    default: ret = fn(ARG(r),v[0],v[1],v[2],v[3],v[4]); break;
    }
    assert(!ret.fault);
    return ret.value;
}

static W ok(void) {
    assert(!r.tag);
    return r.a;
}

static void reap(int capture, const char *expected) {
    W proc = ok();
    Result child = r;
    List procs = {&proc,1,1};
    CALL(12, ARG(procs), 5000);
    assert(ok() == 0);
    int status;
    assert(waitpid((int)proc, &status, 0) == (int)proc);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    close(proc >> 32);
    if (capture) {
        char buf[64] = {0};
        assert(child.b >> 32 == 1 && child.c >> 32 == 1);
        assert(pread((int)child.b, buf, sizeof buf, 0) == (ssize_t)strlen(expected));
        assert(!strcmp(buf, expected));
        assert(pread((int)child.c, buf, sizeof buf, 0) == 0);
        close((int)child.b);
        close((int)child.c);
    }
}

// Answer as Linux before 5.11 does: no CLOSE_RANGE_CLOEXEC, and none of the
// executable memory-file flags and seal that 6.3 added.
static void old_kernel(void) {
#define ARGUMENT(i) BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data,args[i]))
    struct sock_filter code[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data,nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_memfd_create, 0, 2),
        ARGUMENT(1),
        BPF_JUMP(BPF_JMP|BPF_JSET|BPF_K, 0x18, 8, 9),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_fcntl, 0, 4),
        ARGUMENT(1),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, F_ADD_SEALS, 0, 6),
        ARGUMENT(2),
        BPF_JUMP(BPF_JMP|BPF_JSET|BPF_K, 32, 3, 4),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_close_range, 0, 3),
        ARGUMENT(2),
        BPF_JUMP(BPF_JMP|BPF_JSET|BPF_K, 4, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO|EINVAL),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
#undef ARGUMENT
    struct sock_fprog filter = {sizeof code / sizeof *code, code};
    assert(!prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0));
    assert(!prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&filter));
}

#ifdef __x86_64__
// Container filters answer ENOSYS to clone3.
static void refuse_clone3(void) {
    struct sock_filter code[] = {
        BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data,nr)),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, 435, 0, 1),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO|ENOSYS),
        BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog filter = {sizeof code / sizeof *code, code};
    assert(!prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0));
    assert(!prctl(PR_SET_SECCOMP,SECCOMP_MODE_FILTER,&filter));
    assert(syscall(435,NULL,0) == -1 && errno == ENOSYS);
}

// Hold the launcher inside its clone until the program has written, then signal it.
static void early_signal(W dir, Result exe, int sig) {
    int in[2], out[2], status;
    assert(!pipe2(in,O_CLOEXEC) && !pipe2(out,O_CLOEXEC));
    pid_t launcher = fork();
    assert(launcher >= 0);
    if (!launcher) {
        assert(dup2(in[0],0) == 0 && dup2(out[1],1) == 1);
        assert(signal(sig,SIG_DFL) != SIG_ERR);
        assert(!ptrace(PTRACE_TRACEME,0,0,0) && !raise(SIGSTOP));
        List session = TEXT("\001"), shell = Z("dash"), flag = Z("-c");
        List script = Z("printf 1; read -r x");
        List *items[] = {&session,&shell,&flag,&script};
        List args = {items,4,4};
        CALL(1, exe.a, exe.b, exe.c, dir, ARG(args));
        pid_t program = (int)ok();
        assert(waitpid(program,&status,0) == program);
        assert(WIFSIGNALED(status) && WTERMSIG(status) == sig);
        raise(sig);
        _exit(0);
    }
    close(in[0]);
    close(out[1]);
    assert(waitpid(launcher,&status,0) == launcher && WIFSTOPPED(status));
    assert(!ptrace(PTRACE_SETOPTIONS,launcher,0,PTRACE_O_TRACEVFORK|PTRACE_O_EXITKILL));
    assert(!ptrace(PTRACE_CONT,launcher,0,0));
    assert(waitpid(launcher,&status,0) == launcher);
    assert(status >> 8 == (SIGTRAP | PTRACE_EVENT_VFORK << 8));
    unsigned long program;
    assert(!ptrace(PTRACE_GETEVENTMSG,launcher,0,&program));
    assert(waitpid(program,&status,__WALL) == (pid_t)program && WIFSTOPPED(status));
    assert(!ptrace(PTRACE_DETACH,program,0,0));
    char byte;
    assert(read(out[0],&byte,1) == 1 && byte == '1');
    assert(!kill(launcher,sig) && !ptrace(PTRACE_DETACH,launcher,0,0));
    assert(waitpid(launcher,&status,0) == launcher);
    if (WIFSIGNALED(status)) fprintf(stderr,"early signal %d killed the launcher\n",sig);
    assert(WIFEXITED(status) && !WEXITSTATUS(status));
    close(in[1]);
    close(out[0]);
}
#endif

// A terminal signals the launcher's whole process group. Each signal reaches the profiler
// once, and the third ends it with everything it started.
static void profiler_signals(W dir) {
    int in[2], out[2], status;
    char byte;
    assert(!rename("libexec/hirsel/helper","libexec/hirsel/prof"));
    assert(!pipe2(in,O_CLOEXEC) && !pipe2(out,O_CLOEXEC));
    pid_t launcher = fork();
    assert(launcher >= 0);
    if (!launcher) {
        assert(!setpgid(0,0) && dup2(in[0],0) == 0 && dup2(out[1],1) == 1);
        assert(signal(SIGINT,SIG_DFL) != SIG_ERR);
        List name = TEXT("libexec/hirsel/prof");
        CALL(7,dir,ARG(name),0500);
        W file = ok();
        struct stat s;
        assert(!fstat((int)file,&s));
        W info[] = {r.b,r.c,s.st_size,0};
        List meta = {info,4,4};
        name = Z("libexec/hirsel/prof");
        List empty = Z(""), prof = Z("prof"), flag = Z("-c");
        List script = Z("exec 3<&0; trap 'printf i' INT; { read -r x <&3; } & printf 1; while :; do wait; done");
        List *spec[] = {&name,&empty,&prof,&flag,&script};
        List specs = {spec,5,5};
        CALL(10,file,dir,dir,ARG(specs),ARG(meta));
        pid_t program = (int)ok();
        while (waitpid(program,&status,0) != program) assert(errno == EINTR);
        _exit(WIFSIGNALED(status) ? WTERMSIG(status) : 0);
    }
    close(in[0]);
    close(out[1]);
    assert(read(out[0],&byte,1) == 1 && byte == '1');
    for (int i=0;i<2;i++) {
        assert(!kill(-launcher,SIGINT));
        assert(read(out[0],&byte,1) == 1 && byte == 'i');
    }
    assert(!kill(-launcher,SIGINT));
    assert(waitpid(launcher,&status,0) == launcher);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == SIGKILL);
    // A signal that arrived twice would have printed again.
    assert(!read(out[0],&byte,1));
    close(in[1]);
    close(out[0]);
    assert(!rename("libexec/hirsel/prof","libexec/hirsel/helper"));
}

static void processes(W dir, Result fixture) {
#ifdef __x86_64__
    refuse_clone3();
#endif
    int fd = open("/bin/dash", O_RDONLY);
    struct stat s;
    assert(!fstat(fd, &s));
    List image = {mmap(NULL,s.st_size,PROT_READ,MAP_PRIVATE,fd,0),s.st_size,s.st_size};
    close(fd);
    CALL(0, ARG(image));
    Result exe = r;
    // Linux before 6.3 knows neither MFD_EXEC nor F_SEAL_EXEC.
    int loose = memfd_create("image", 0x13);
    int old = loose < 0 && errno == EINVAL;
    if (old) loose = memfd_create("image", 3);
    int seals = fcntl(ok(), F_GET_SEALS);
    assert(seals >= 0 && (seals & 47) == (old ? 15 : 47));
    List shell = Z("dash"), flag = Z("-c"), script = Z("exit 0");
    List *items[] = {&shell,&flag,&script};
    List args = {items,3,3};
    CALL(1, exe.a, exe.b, exe.c+1, dir, ARG(args));
    assert(r.tag == 1 && !r.a && !r.b);
    CALL(1, exe.a, exe.b, exe.c, dir, ARG(args));
    reap(0, "");
    // An image without F_SEAL_EXEC runs only where the kernel has no such seal.
    assert(write(loose,image.p,image.n) == (ssize_t)image.n);
    assert(!fcntl(loose,F_ADD_SEALS,15) && !fstat(loose,&s));
    CALL(1, loose, s.st_dev, s.st_ino, dir, ARG(args));
    if (old) reap(0, "");
    else assert(r.tag == 1 && !r.a && !r.b);
    close(loose);
#ifdef __x86_64__
    int stops[] = {SIGHUP,SIGINT,SIGQUIT,SIGTERM};
    for (int i=0;i<4;i++) early_signal(dir,exe,stops[i]);
#endif
    script = Z("printf tested");
    CALL(2, exe.a, exe.b, exe.c, dir, ARG(args));
    reap(1, "tested");
    W ids[] = {exe.b,exe.c,fixture.b,fixture.c};
    List identity = {ids,4,4};
    script = Z("test -d /proc/self/fd/8 && printf fixture");
    CALL(6, exe.a, dir, ARG(args), fixture.a, ARG(identity));
    reap(1, "fixture");
    identity.n = 2;
    List input = TEXT("piped\n");
    script = Z("read x; printf %s \"$x\"");
    CALL(16, exe.a, dir, ARG(args), ARG(input), ARG(identity));
    reap(1, "piped");
    // A sealed rights descriptor reaches only fd 7, named by the launcher's
    // own pid, and ends there. A descriptor of another version never spawns.
    List rights = TEXT("\001sealed-rights-law\n");
    script = Z("test \"$HIRSEL_SECRET_RIGHTS\" = \"$PPID:7\" && read -r x <&7 && ! read -r y <&7 && printf %s \"$x\"");
    CALL(35, exe.a, dir, ARG(args), ARG(rights), ARG(identity));
    reap(1, "\001sealed-rights-law");
    List stale = TEXT("\002sealed-rights-law\n");
    CALL(35, exe.a, dir, ARG(args), ARG(stale), ARG(identity));
    assert(r.tag == 1 && !r.a && !r.b);
    close(exe.a);
    List truncated = {image.p,64,64};
    CALL(0, ARG(truncated));
    exe = r;
    assert(!exe.tag);
    CALL(1, exe.a, exe.b, exe.c, dir, ARG(args));
    assert(r.tag == 1 && r.a == 3 && r.b == ENOEXEC);
    close(exe.a);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    // binfmt_misc runs the other Linux target's images. No other machine seals.
    unsigned short machines[] = {EM_X86_64,EM_AARCH64,EM_ARM};
    Elf64_Ehdr head;
    memcpy(&head,image.p,sizeof head);
    head.e_type = ET_DYN;
    for (int i=0;i<3;i++) {
        head.e_machine = machines[i];
        List other = {&head,64,64};
        CALL(0, ARG(other));
        assert(r.tag == (i == 2));
        if (!r.tag) close(r.a);
    }
    munmap(image.p,image.n);
    List name = TEXT("lsp/hirsel-lsp");
    CALL(7,dir,ARG(name),0500);
    W file = ok();
    assert(!fstat((int)file, &s));
    W info[] = {r.b,r.c,s.st_size,0,0,0};
    List meta = {info,5,6};
    char path[4096];
    List dest = {path,sizeof path,sizeof path}, *dst = &dest;
    List facts = {info+3,2,2}, *values = &facts;
    List src = TEXT("lsp/std@1/src");
    assert(!chmod("lsp/std@1/src",0775));
    CALL(8,ARG(dst),ARG(values),dir,ARG(src));
    assert(r.tag == 1 && r.a == 1);
    assert(!chmod("lsp/std@1/src",0755));
    CALL(8,ARG(dst),ARG(values),dir,ARG(src));
    dest.n = ok();
    path[dest.n++] = 0;
    List serve = Z("serve"), release = Z("1.2.3");
    List *lsp[] = {&name,&dest,&serve,&release};
    name = Z("hirsel-lsp");
    List argv = {lsp,4,4};
    CALL(9,file,dir,dir,ARG(argv),ARG(meta));
    reap(0,"");
    close((int)file);
    name = TEXT("libexec/hirsel/helper");
    CALL(7,dir,ARG(name),0500);
    file = ok();
    info[0] = r.b;
    info[1] = r.c;
    assert(!fstat((int)file, &s));
    info[2] = s.st_size;
    info[3] = 2;
    meta.n = 4;
    List empty = Z(""), helper = Z("helper");
    name = Z("libexec/hirsel/helper");
    List *spec[] = {&name,&empty,&helper,&flag,&script};
    List specs = {spec,5,5};
    script = Z("printf discarded");
    CALL(10,file,dir,dir,ARG(specs),ARG(meta));
    reap(0,"");
    empty = Z("std@1/src");
    info[3] = 0;
    CALL(10,file,dir,fixture.a,ARG(specs),ARG(meta));
    assert(r.tag == 1 && !r.a);
    info[3] = 1;
    script = Z("test -d /proc/self/fd/8 && test -f ../../hirsel-lsp");
    CALL(10,file,dir,fixture.a,ARG(specs),ARG(meta));
    reap(0,"");
    // Installed Fleet replies are captured only in private, link-free state.
    List no_input = TEXT("");
    info[3] = 5;
    empty = Z("fleet-state");
    script = Z("printf launched >effect; printf result");
    assert(!mkdir("fleet-state",0700));
    assert(!stat("fleet-state",&s));
    meta.n = 6;
    info[4] = s.st_dev;
    info[5] = s.st_ino;
    assert(!chmod("fleet-state",0750));
    CALL(16,file,dir,ARG(specs),ARG(no_input),ARG(meta));
    assert(r.tag == 1 && !r.a && access("fleet-state/effect",F_OK) && errno == ENOENT);
    assert(!chmod("fleet-state",0700));
    info[5]++;
    CALL(16,file,dir,ARG(specs),ARG(no_input),ARG(meta));
    assert(r.tag == 1 && !r.a && access("fleet-state/effect",F_OK) && errno == ENOENT);
    info[5]--;
    assert(!symlink("fleet-state","fleet-link"));
    empty = Z("fleet-link");
    CALL(16,file,dir,ARG(specs),ARG(no_input),ARG(meta));
    assert(r.tag == 1 && r.a == 3 && r.b == ELOOP);
    assert(access("fleet-state/effect",F_OK) && errno == ENOENT);
    empty = Z("fleet-state");
    CALL(16,file,dir,ARG(specs),ARG(no_input),ARG(meta));
    reap(1,"result");
    assert(!stat("fleet-state/effect",&s) && s.st_size == 8);
    close((int)file);
    profiler_signals(dir);
    launcher_session_laws(hirsel_launcher_abi.slot, dir);
}

static W startup_report(W status) {
    W pages[12288 / sizeof(W)] = {0};
    List buf = {pages,sizeof pages,sizeof pages}, *b = &buf;
    CALL(26,ARG(b));
    W n = ok();
    assert(n > 0 && n < 4096 && *(char *)pages == '/');
    List path = {pages,n,n};
    CALL(27,ARG(path));
    assert(ok() == 1);
    char *cache = (char *)pages + 4096;
    assert(cache[0] == 1 && !strcmp(cache+1,"/test-cache"));
    W *report = pages + 8192 / sizeof(W);
    assert(report[0] == (W)getpid() && report[1] == status);
    assert((report[2] != 0) == (status == 1));
    return report[2];
}

static void report_cases(char *stamp, char *digest) {
    char *env[] = {"HIRSEL_CACHE_DIR=/test-cache",NULL,NULL};
    char request[] = "HIRSEL_LAW_REPORT_WRITE\0{\"phase\":\"test\"}\n";
    List line = TEXT(request), *b = &line;
    hirsel_core_boot(env,stamp,digest);
    startup_report(0);
    CALL(26,ARG(b));
    assert(r.tag == 1 && r.a == 3);

    assert(!symlink("missing","report-link") && !mkfifo("report-pipe",0600));
    int shared = open("shared",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(shared >= 0 && !close(shared) && !link("shared","other"));
    char *bad[] = {"HIRSEL_LAW_REPORT=missing/child","HIRSEL_LAW_REPORT=.",
                   "HIRSEL_LAW_REPORT=shared","HIRSEL_LAW_REPORT=/dev/null",
                   "HIRSEL_LAW_REPORT=report-link","HIRSEL_LAW_REPORT=report-pipe"};
    for (size_t i=0; i<sizeof bad/sizeof *bad; i++) {
        env[1] = bad[i];
        hirsel_core_boot(env,stamp,digest);
        startup_report(2);
        CALL(26,ARG(b));
        assert(r.tag == 1 && r.a == 3);
    }
    assert(access("missing",F_OK) && errno == ENOENT);
    env[1] = "HIRSEL_LAW_REPORT=report";
    hirsel_core_boot(env,stamp,digest);
    char legacy[8192] = {0};
    List buf = {legacy,sizeof legacy,sizeof legacy}, *old = &buf;
    CALL(26,ARG(old));
    assert(ok() && legacy[4096] == 1 && !strcmp(legacy+4097,"/test-cache"));
    assert(access("report",F_OK) && errno == ENOENT);
    startup_report(2);
    CALL(26,ARG(b));
    assert(r.tag == 1 && r.a == 3);
    assert(access("report",F_OK) && errno == ENOENT);
    int sink = open("report",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(sink >= 0 && !close(sink));
    startup_report(2);
    hirsel_core_boot(env,stamp,digest);
    W token = startup_report(1);
    struct stat s, held;
    assert(!stat("report",&s) && (s.st_mode & 0777) == 0600);
    int fd = 3;
    while (fd < 64 && (fstat(fd,&held) || held.st_dev != s.st_dev || held.st_ino != s.st_ino)) fd++;
    assert(fd < 64 && fcntl(fd,F_GETFD) == FD_CLOEXEC);
    assert((fcntl(fd,F_GETFL) & (O_APPEND|O_ACCMODE)) == (O_APPEND|O_WRONLY));
    assert(!rename("report","held"));
    assert(startup_report(1) == token && access("report",F_OK));
    CALL(26,ARG(b));
    assert(ok() == line.n - 24);
    line.n--;
    CALL(26,ARG(b));
    assert(r.tag == 1 && r.a == 4 && r.b == EINVAL);
    line = TEXT("HIRSEL_LAW_REPORT_WRITE\0{}\n{}\n");
    CALL(26,ARG(b));
    assert(r.tag == 1 && r.a == 4 && r.b == EINVAL);
    env[1] = "HIRSEL_LAW_REPORT=held";
    hirsel_core_boot(env,stamp,digest);
    assert(fcntl(fd,F_GETFD) == -1 && errno == EBADF);
    startup_report(1);
    line = TEXT("HIRSEL_LAW_REPORT_WRITE\0{}\n");
    CALL(26,ARG(b));
    assert(ok() == 3);
    char contents[64] = {0};
    int readback = open("held",O_RDONLY);
    const char expected[] = "{\"phase\":\"test\"}\n{}\n";
    assert(readback >= 0 && read(readback,contents,sizeof contents) == sizeof expected - 1);
    assert(!strcmp(contents,expected));
    close(readback);
    puts("startup report pages, refusal, retained append and cleanup passed");
}

static int home_case(char *prefix, int accepted) {
    List at = {prefix,strlen(prefix),strlen(prefix)};
    CALL(30,ARG(at));
    if (!accepted) {
        assert(r.tag == 1 && r.a == 1);
        return 0;
    }
    W home = ok();
    struct stat held, named;
    assert(home >> 32 == 1 && !fstat((int)home,&held) && !stat(prefix,&named));
    assert(held.st_dev == named.st_dev && held.st_ino == named.st_ino);
    return close((int)home);
}

// Runs where /tests holds one proper space and its near misses. Only the space opens, for writing;
// the read-only operation still opens the same directory without that right.
static int space_case(void) {
    List space = TEXT("/tests/0"), leaf = TEXT("data"), data = TEXT("payload");
    CALL(13,ARG(space));
    W reads = ok();
    assert(reads >> 32 == 1);
    CALL(17,reads,ARG(leaf),ARG(data),0400);
    assert(r.tag == 1 && r.a == 1 && access("/tests/0/data",F_OK));
    CALL(36,ARG(space));
    W writes = ok();
    assert(!(writes >> 32) && fcntl((int)writes,F_GETFD) == FD_CLOEXEC);
    CALL(17,writes,ARG(leaf),ARG(data),0400);
    assert(!ok() && !access("/tests/0/data",F_OK));
    close((int)reads);
    close((int)writes);
    // Mode 0755, a link to the space, another user's 0700 directory, and names that are not a space.
    char *near[] = {"/tests/1","/tests/2","/tests/3","/tests/","/tests/0/","/tests/0/x","/tests/0x",
                    "/tests/0/../0","/tests/x","/tests","tests/0"};
    for (size_t i = 0; i < sizeof near / sizeof *near; ++i) {
        struct stat st;
        assert(!stat(near[i],&st) && S_ISDIR(st.st_mode));
        List path = {near[i],strlen(near[i]),strlen(near[i])+1};
        CALL(36,ARG(path));
        if (r.tag != 1 || r.a != 1) fprintf(stderr,"opened or misreported %s\n",near[i]);
        assert(r.tag == 1 && r.a == 1);
    }
    List absent = TEXT("/tests/9");
    CALL(36,ARG(absent));
    assert(r.tag == 1 && !r.a);
    // A regular file owned by neither the caller nor root cannot be inherited as a lease.
    struct stat other;
    if (!lstat("/usr/bin/true",&other) && other.st_uid != 0 && other.st_uid != geteuid()
        && other.st_nlink == 1 && (other.st_mode & 0xf012) == 0x8000) {
        List udir = TEXT("/usr/bin"), uleaf = TEXT("true");
        W fields[3];
        List meta = {fields,3,3}, *m = &meta;
        CALL(13,ARG(udir));
        W dir = ok();
        CALL(31,dir,ARG(uleaf));
        W ofile = ok();
        assert(fcntl((int)ofile,F_GETFD) == FD_CLOEXEC);
        CALL(33,ARG(ofile),ARG(m));
        assert(!ok() && fields[0] == 0 && (fields[1] & 0xf012) == 0x8000 && fields[2] == 1);
        CALL(34,ARG(ofile));
        assert(r.tag == 1 && r.a == 1 && fcntl((int)ofile,F_GETFD) == FD_CLOEXEC);
        close((int)ofile);
        close((int)dir);
    }
    puts("test spaces passed");
    return 0;
}

int main(int argc, char **argv, char **envp) {
    assert(!memcmp(hirsel_launcher_abi.magic,"HIRSEL_LSH_ABI03",16));
    assert(hirsel_launcher_abi.count == 37 && hirsel_launcher_abi.version == 1);
    for (int i=0;i<37;i++) assert(hirsel_launcher_abi.slot[i]);
    char stamp[128] = {7}, digest[32] = {42};
    W failures = hirsel_core_slot_laws();
    if (failures) fprintf(stderr,"Hirsel slot law failures %#lx\n",failures);
    assert(!failures);
    puts("35/35 bare Hirsel slot checks passed");
    if (argc == 4 && !strcmp(argv[1],"--home")) {
        hirsel_core_boot(envp,stamp,digest);
        return home_case(argv[2],!strcmp(argv[3],"accept"));
    }
    if (argc == 2 && !strcmp(argv[1],"--spaces")) {
        hirsel_core_boot(envp,stamp,digest);
        return space_case();
    }
    if (argc == 2 && !strcmp(argv[1],"--old-kernel")) old_kernel();
    report_cases(stamp,digest);
    hirsel_core_boot(envp,stamp,digest);
    if (argc == 2 && !strcmp(argv[1],"--report-only")) return 0;
    W first = CALL(3);
    assert(first && CALL(3) >= first);
    W cpus = CALL(11);
    assert(cpus >= 1 && cpus <= 32);
    List empty = {0};
    List *dst = &empty;
    assert(!CALL(18,ARG(dst),2,0,ARG(empty),0));
    assert(!CALL(19,ARG(dst),0,ARG(empty),1,ARG(empty),0));
    assert(!CALL(20,ARG(dst),-1,0,ARG(empty),0));
    assert(!CALL(21,ARG(dst),ARG(dst),ARG(empty)));
    CALL(12,ARG(empty),1);
    assert(!ok());
    char bytes[4096];
    List buf = {bytes,4096,4096}, *b = &buf;
    assert(CALL(28,ARG(b)) == 128 && !memcmp(bytes,stamp,128));
    assert(CALL(29,ARG(b)) == 32 && !memcmp(bytes,digest,32));
    CALL(26,ARG(b));
    buf.n = ok();
    CALL(27,ARG(buf));
    assert(ok() == 1);
    bytes[buf.n] = 0;
    buf.n = strrchr(bytes,'/')-bytes;
    CALL(30,ARG(buf));
    if (r.tag && r.a == 4 && r.b == 38) {
        fprintf(stderr,"startup_home: openat2 ENOSYS, table mask %#lx\n",used);
        return 77;
    }
    W home = ok();
    close((int)home);
    List dot = TEXT(".");
    CALL(13,ARG(dot));
    W root = ok();
    assert(root >> 32 == 1);
    CALL(14,root,ARG(dot));
    struct stat st;
    assert(!stat(".", &st) && ok() == st.st_dev && r.b == st.st_ino);
    CALL(15);
    close((int)ok());
    List near = TEXT("/tests/0x");
    CALL(36,ARG(near));
    assert(r.tag == 1 && r.a == 1);
    List leaf = TEXT("data"), data = TEXT("payload");
    CALL(17,root,ARG(leaf),ARG(data),0400);
    assert(r.tag == 1 && r.a == 1 && access("data",F_OK));
    CALL(17,(int)root,ARG(leaf),ARG(data),0400);
    assert(!ok());
    CALL(31,root,ARG(leaf));
    W file = ok(), fields[3];
    assert(pread((int)file,bytes,7,0) == 7 && !memcmp(bytes,"payload",7));
    List meta = {fields,3,3}, *m = &meta;
    CALL(32,ARG(m),root);
    assert(!ok() && fields[0] && S_ISDIR(fields[1]));
    CALL(33,ARG(file),ARG(m));
    assert(!ok() && !fchmod((int)file, 0600));
    CALL(34,ARG(file));
    assert(r.tag == 1 && r.a == 1 && fcntl((int)file,F_GETFD) == FD_CLOEXEC);
    assert(!fchmod((int)file, 0620));
    CALL(33,ARG(file),ARG(m));
    assert(!ok() && fields[0] == 1 && fields[1] == (S_IFREG | 0620) && fields[2] == 1);
    CALL(34,ARG(file));
    assert(r.tag == 1 && r.a == 1 && fcntl((int)file,F_GETFD) == FD_CLOEXEC);
    assert(!fchmod((int)file, 0602));
    CALL(33,ARG(file),ARG(m));
    assert(!ok() && fields[0] == 1 && fields[1] == (S_IFREG | 0602) && fields[2] == 1);
    CALL(34,ARG(file));
    assert(r.tag == 1 && r.a == 1 && fcntl((int)file,F_GETFD) == FD_CLOEXEC);
    assert(!fchmod((int)file, 0400));
    CALL(33,ARG(file),ARG(m));
    assert(!ok() && fields[0] == 1 && fields[1] == (S_IFREG | 0400) && fields[2] == 1);
    CALL(4);
    W live_view = ok();
    launcher_unit_laws(hirsel_launcher_abi.slot, cpus, live_view, file);
    launcher_vault_laws(hirsel_launcher_abi.slot);
    assert(fcntl((int)file,F_GETFD) == FD_CLOEXEC);
    CALL(23,live_view,0);
    assert(ok());
    CALL(34,ARG(file));
    assert(!ok() && !fcntl((int)file,F_GETFD));
    CALL(34,ARG(file));
    assert(r.tag == 1 && r.a == 1);
    close((int)file);
    if (geteuid() != 0) {
        // A system-wide install is owned by root while services run as their own user.
        char *roots[][2] = {{"/usr/bin","true"},{"/etc","passwd"},{"/bin","true"}};
        int tested = 0;
        for (size_t i = 0; i < sizeof roots / sizeof *roots; ++i) {
            char full[64];
            struct stat rst;
            snprintf(full,sizeof full,"%s/%s",roots[i][0],roots[i][1]);
            if (lstat(full,&rst) || rst.st_uid != 0 || rst.st_nlink != 1
                || (rst.st_mode & 0xf012) != 0x8000) continue;
            List rdir = {roots[i][0],strlen(roots[i][0]),strlen(roots[i][0])};
            List rleaf = {roots[i][1],strlen(roots[i][1]),strlen(roots[i][1])};
            CALL(13,ARG(rdir));
            W dir = ok();
            CALL(31,dir,ARG(rleaf));
            W rfile = ok();
            assert(fcntl((int)rfile,F_GETFD) == FD_CLOEXEC);
            CALL(33,ARG(rfile),ARG(m));
            assert(!ok() && fields[0] == 2 && (fields[1] & 0xf012) == 0x8000 && fields[2] == 1);
            CALL(34,ARG(rfile));
            assert(!ok() && !fcntl((int)rfile,F_GETFD));
            CALL(34,ARG(rfile));
            assert(r.tag == 1 && r.a == 1);
            close((int)rfile);
            close((int)dir);
            tested = 1;
            break;
        }
        assert(tested);
    }
    CALL(4);
    W view = ok();
    List sub = TEXT("lsp");
    List link = TEXT("link");
    assert(!symlink("lsp","link"));
    CALL(24,view,ARG(link));
    assert(r.tag == 1 && r.a == 1);
    CALL(5,ARG(link));
    assert(r.tag == 1 && r.a == 1);
    CALL(24,view,ARG(sub));
    W child = ok();
    CALL(23,child,0);
    W limited = ok();
    List from = TEXT("new"), to = TEXT("published");
    CALL(22,limited,ARG(from));
    assert(r.tag == 1 && !r.a && r.b == 4 && r.c == 13 && access("lsp/new",F_OK));
    CALL(22,child,ARG(from));
    close((int)ok());
    CALL(22,child,ARG(from));
    assert(r.tag == 1 && !r.a && r.b == 2);
    CALL(25,child,ARG(from),ARG(to));
    assert(!ok() && !stat("lsp/published",&st));
    mode_t mask = umask(0);
    umask(mask);
    assert(st.st_mode == (S_IFREG|(0777 & ~mask)));
    CALL(5,ARG(sub));
    Result fixture = r;
    assert(ok() >= 3);
    processes(root,fixture);
    assert(used == 0x1fffffffffUL);
    puts("37/37 table entries exercised");
}
