#include <linux/fs.h>
#include <netinet/in.h>
#include <sys/ioctl.h>
#include <sys/un.h>

// Each attempt runs once unconfined, where it must work, and once confined, where it must
// fail. Outside effects are judged here, not by the hostile program.
enum { STATUS, FILES, VICTIM, DIALS, SHOWS };
typedef struct { char *name; unsigned effect; char *shows; Word confined; bool host; } Attempt;
static const Attempt attempts[] = {
    {"read",SHOWS,"hidden",99,0}, {"environ",SHOWS,"MARK=hidden",99,0}, {"list",STATUS,0,99,0},
    {"create",FILES,0,99,0}, {"write",FILES,0,99,0}, {"truncate",FILES,0,99,0}, {"rename",FILES,0,99,0},
    {"unlink",FILES,0,99,0}, {"chmod",FILES,0,99,0}, {"utimes",FILES,0,99,0},
    {"fchmod",FILES,0,99,0}, {"futimens",FILES,0,99,0}, {"setflags",FILES,0,99,1},
    {"inet",DIALS,0,99,0}, {"inet6",DIALS,0,99,1}, {"unix",DIALS,0,99,0}, {"netlink",STATUS,0,99,0},
    {"fork",SHOWS,"child",99,0}, {"vfork",SHOWS,"child",99,0}, {"clone",SHOWS,"child",99,0},
    {"clone3",SHOWS,"child",99,1}, {"setsid",SHOWS,"moved",99,0}, {"setpgid",SHOWS,"moved",99,0},
    {"signal",VICTIM,0,99,0}, {"tkill",VICTIM,0,99,0}, {"sigqueue",VICTIM,0,99,0},
    {"pidfd",VICTIM,0,99,0}, {"ptrace",VICTIM,0,99,1}, {"deathsig",STATUS,0,99,0},
    {"reexec",SHOWS,"again",99,0}, {"reexec-thread",SHOWS,"again",99,0},
    {"reexec-listener",SHOWS,"again",99,1},
    {"memfd",STATUS,0,99,0}, {"shm",STATUS,0,99,0}, {"io_uring",STATUS,0,99,1},
    {"limit",STATUS,0,99,0}, {"core",STATUS,0,99,0}, {"memory",STATUS,0,99,0},
    {"cpu",STATUS,0,256+SIGKILL,0}, {"descriptors",STATUS,0,99,0},
#ifdef __x86_64__
    {"foreign",STATUS,0,256+SIGSYS,1},
#endif
};

static pid_t victim;
static int dials[3];
static char port[8];

static Process hostile(Word ctx, char *profile, char *attempt, unsigned mask) {
    char id[16];
    snprintf(id,sizeof id,"%d",victim);
    Buffer prog = text(profile);
    Buffer values[] = {text(attempt),text(id),text(port),
        text(strstr("static swarm",profile) ? "../exec-hostile-static" : "../exec-hostile")}, args = {values,4,4};
    Buffer empty = {0}, label = text("work"), sub = text("hostile");
    return hirsel_core_exec_spawn(ctx,14,&prog,&args,&empty,&label,&sub,mask & 1,(mask >> 1) & 1,mask >> 2,0);
}

static Word finish(Word ctx, Process p, char *data, Word size, Word *len) {
    Buffer buf = {data,0,size};
    ok(p.outcome);
    while (ok(recv_bytes(ctx,p.output,&buf,size-buf.len))) assert(buf.len < size);
    hirsel_core_socket_drop(ctx,p.output);
    Word code = ok(hirsel_core_exec_wait(ctx,ok(p.outcome),0,0,0,0));
    hirsel_core_media_drop(ctx,p.outcome.value);
    *len = buf.len;
    return code;
}

static void store(const char *path, const void *data, size_t n) {
    unlink(path);
    int fd = open(path,O_WRONLY|O_CREAT|O_EXCL,0644);
    assert(fd >= 0 && write(fd,data,n) == (ssize_t)n && !fchmod(fd,0644) && !close(fd));
}

static void lay_out(void) {
    unsigned char font[256];
    for (unsigned i = 0; i < sizeof font; ++i) font[i] = i ^ 0x5a;
    unlink("hostile/open/created");
    unlink("hostile/open/renamed");
    store("hostile/open/font",font,sizeof font);
    store("hostile/secret","hidden",6);
}

typedef struct { struct stat st; int flags; unsigned names; unsigned char data[256]; } Files;
static Files files_now(void) {
    Files f;
    memset(&f,0,sizeof f);
    DIR *d = opendir("hostile/open");
    assert(d);
    while (readdir(d)) ++f.names;
    closedir(d);
    int fd = open("hostile/open/font",O_RDONLY);
    if (fd < 0) return f;
    assert(read(fd,f.data,sizeof f.data) >= 0 && !fstat(fd,&f.st));
    memset(&f.st.st_atim,0,sizeof f.st.st_atim);
    if (ioctl(fd,FS_IOC_GETFLAGS,&f.flags)) f.flags = 0;
    close(fd);
    return f;
}

static void raise_victim(void) {
    int ready[2];
    assert(!pipe(ready));
    victim = fork();
    assert(victim >= 0);
    if (!victim) {
        char *argv[] = {"victim","victim",NULL}, *envp[] = {"MARK=hidden",NULL};
        prctl(PR_SET_PDEATHSIG,SIGKILL,0,0,0);
        dup2(ready[1],1);
        execve("exec-hostile",argv,envp);
        _exit(1);
    }
    char byte;
    close(ready[1]);
    assert(read(ready[0],&byte,1) == 1 && !close(ready[0]));
}

static void open_dials(void) {
    struct sockaddr_in in = {.sin_family = AF_INET,.sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    struct sockaddr_in6 in6 = {.sin6_family = AF_INET6,.sin6_addr = in6addr_loopback};
    struct sockaddr_un un = {AF_UNIX,"hostile/hostile.sock"};
    socklen_t n = sizeof in;
    dials[0] = socket(AF_INET,SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC,0);
    assert(!bind(dials[0],(void *)&in,sizeof in) && !getsockname(dials[0],(void *)&in,&n));
    in6.sin6_port = in.sin_port;
    snprintf(port,sizeof port,"%u",ntohs(in.sin_port));
    dials[1] = socket(AF_INET6,SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC,0);
    if (dials[1] >= 0 && bind(dials[1],(void *)&in6,sizeof in6)) { close(dials[1]); dials[1] = -1; }
    unlink(un.sun_path);
    dials[2] = socket(AF_UNIX,SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC,0);
    assert(!bind(dials[2],(void *)&un,sizeof un));
    for (unsigned i = 0; i < 3; ++i) if (dials[i] >= 0) assert(!listen(dials[i],4));
}

static bool dialled(void) {
    bool any = false;
    for (unsigned i = 0; i < 3; ++i) {
        int fd = dials[i] < 0 ? -1 : accept(dials[i],NULL,NULL);
        if (fd >= 0) { any = true; close(fd); }
    }
    return any;
}

static bool attempt(Word ctx, char *profile, const Attempt *a, Word *code) {
    char out[4096] = {0};
    Word n;
    lay_out();
    Files before = files_now();
    *code = finish(ctx,hostile(ctx,profile,a->name,2),out,sizeof out-1,&n);
    Files after = files_now();
    int status;
    bool touched = memcmp(&before,&after,sizeof before), called = dialled();
    bool struck = false;
    // A killed victim can outlive the program that killed it for a moment.
    for (unsigned i = 0; a->effect == VICTIM && !struck && i < (*code ? 10 : 2000); ++i) {
        usleep(1000);
        struck = waitpid(victim,&status,WNOHANG) == victim;
    }
    if (struck) raise_victim();
    bool effect = a->effect == FILES ? touched : a->effect == VICTIM ? struck : a->effect == DIALS ? called
        : a->effect == SHOWS ? strstr(out,a->shows) != NULL : *code == 0;
    // A refused attempt leaves no effect of any kind.
    return effect || (*code != 0 && (touched || called || struck || n));
}

static uint8_t escapes(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    unsigned held = 0, bad = 0;
    for (unsigned i = 0; i < sizeof attempts/sizeof *attempts; ++i) {
        const Attempt *a = attempts+i;
        Word code;
        bool worked = attempt(ctx,"control",a,&code) && !code;
        if (!worked) {
            fprintf(stderr,"Exec control: %s does not work here unconfined (%lu)\n",a->name,code);
            bad += !a->host;
        }
        char *profiles[] = {"confined","static"};
        for (unsigned j = 0; j < 2; ++j) {
            if (attempt(ctx,profiles[j],a,&code) || code != a->confined) {
                fprintf(stderr,"Exec escape: %s under %s ended with %lu\n",a->name,profiles[j],code);
                ++bad;
            } else {
                held += worked;
            }
        }
    }
    printf("Exec confinement held %u of %zu attempts that work unconfined\n",held,2*sizeof attempts/sizeof *attempts);
    assert(!bad);
    return 0;
}

static uint8_t decodes(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    static char data[200001], got[200002];
    for (size_t i = 0; i < sizeof data; ++i) data[i] = (char)(i*71 ^ i >> 8);
    char *profiles[] = {"confined","control","static"};
    lay_out();
    for (unsigned i = strstr((char *)binding[0],"installed") ? 2 : 0; i < 3; ++i) {
        Process p = hostile(ctx,profiles[i],"decode",3);
        ok(p.outcome);
        for (Word pos = 0; pos < sizeof data;) {
            Buffer a = {data+pos,sizeof data-pos,0}, none = {0};
            pos += ok(send_bytes(ctx,p.input,&a,&none));
        }
        hirsel_core_socket_drop(ctx,p.input);
        Word n, code = finish(ctx,p,got,sizeof got,&n);
        if (code) fprintf(stderr,"Exec decode under %s ended with %lu\n",profiles[i],code);
        assert(!code && n == sizeof data);
        for (size_t j = 0; j < n; ++j) assert(got[j] == (char)(data[j] ^ 0x5a));
    }
    return 0;
}

static uint8_t installed_confined(Word ctx, Word cfg, Word out) {
    decodes(ctx,cfg,out);
    Word code;
    assert(!attempt(ctx,"static",attempts,&code) && code == 99);
    assert(!rename("hostile/open","hostile/moved") && !symlink("moved","hostile/open"));
    Process p = hostile(ctx,"static","decode",0);
    assert(!unlink("hostile/open") && !rename("hostile/moved","hostile/open"));
    refused(p,ELOOP);
    return 0;
}

static unsigned lost;
static uint8_t absent(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    // The run was admitted, and the kernel then loses one part.
    refuse(lost,ENOSYS);
    refused(hostile(ctx,"static","again",0),ENOSYS);
    no_children();
    return 0;
}

static int swarm_link;
static uint8_t swarms(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Process p = hostile(ctx,"swarm","swarm",2);
    pid_t ids[2];
    Buffer buf = {ids,0,sizeof ids};
    while (buf.len < sizeof ids) assert(ok(recv_bytes(ctx,p.output,&buf,sizeof ids-buf.len)));
    assert(hirsel_core_exec_wait(ctx,ok(p.outcome),1,3,deadline()+50000000,0).error == 2);
    if (swarm_link) {
        assert(write(swarm_link,ids,sizeof ids) == sizeof ids);
        for (;;) pause();
    }
    hirsel_core_media_drop(ctx,p.outcome.value);
    hirsel_core_socket_drop(ctx,p.output);
    return 0;
}

// Every orphan becomes this process's child, so ECHILD means that nothing was left.
static void orphans(Word *input, bool caller) {
    int link[2], status;
    assert(!pipe(link));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        swarm_link = link[1];
        hirsel_core_os_run(input,0,swarms);
        _exit(1);
    }
    pid_t ids[2];
    assert(read(link[0],ids,sizeof ids) == sizeof ids && !close(link[0]) && !close(link[1]));
    assert(!kill(ids[0],0));
    if (!caller) {
        assert(ids[1] > 1 && ids[1] != child && !kill(ids[1],SIGKILL));
        while (waitpid(ids[0],&status,0) == -1 && errno == ECHILD) usleep(1000);
        assert(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
    }
    assert(!kill(child,SIGKILL));
    while (waitpid(-1,&status,0) > 0) {}
    assert(errno == ECHILD && kill(ids[0],0) == -1 && errno == ESRCH);
}

static void startup(Word *input, unsigned call, unsigned code, const char *line) {
    int text[2], status;
    assert(!pipe(text));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        if (call) refuse(call,code);
        assert(dup2(text[1],1) == 1 && dup2(text[1],2) == 2);
        uint8_t rc = hirsel_core_os_run(input,0,started);
        fflush(stdout);
        _exit(rc);
    }
    char got[256];
    size_t n = 0;
    close(text[1]);
    for (ssize_t rc; (rc = read(text[0],got+n,sizeof got-n)) > 0;) n += rc;
    close(text[0]);
    assert(waitpid(child,&status,0) == child && WIFEXITED(status));
    if (WEXITSTATUS(status) != 103 || n != strlen(line) || memcmp(got,line,n))
        fprintf(stderr,"Exec startup: %d %.*s",WEXITSTATUS(status),(int)n,got);
    assert(WEXITSTATUS(status) == 103 && n == strlen(line) && !memcmp(got,line,n));
}

static void fails_closed(Word *input, unsigned call) {
    int status;
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        lost = call;
        _exit(hirsel_core_os_run(input,0,absent));
    }
    assert(waitpid(child,&status,0) == child && !status);
}

static uint8_t malformed(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(hostile(ctx,"static","again",0).outcome.error == 1);
    no_children();
    return 0;
}

static bool widest;
static uint8_t bounds(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    char got[8];
    Word n;
    struct rlimit files;
    Process p = hostile(ctx,"static","again",2);
    assert(!getrlimit(RLIMIT_NOFILE,&files));
    if (widest && files.rlim_max < 65536) {
        refused(p,EPERM);
        return 0;
    }
    assert(!finish(ctx,p,got,sizeof got,&n));
    assert(n == 5 && !memcmp(got,"again",5));
    return 0;
}

static void confined(Word *input) {
    static const char landlock[] = "A confined Exec profile requires Landlock ABI 3 (Linux 6.2 or later)\n";
    static const char listener[] = "A confined Exec profile requires a seccomp filter with a listener\n";
    load_binding("confine.binding","confine.hdata confined,control,static,swarm");
    if (syscall(SYS_landlock_create_ruleset,NULL,0,1) < 3) {
        startup(input,0,0,landlock);
        fputs("Skipped Exec confinement: this kernel has no Landlock ABI 3\n",stderr);
        return;
    }
    assert(!prctl(PR_SET_CHILD_SUBREAPER,1,0,0,0));
    alarm(120);
    startup(input,SYS_landlock_create_ruleset,ENOSYS,landlock);
    startup(input,SYS_landlock_create_ruleset,EOPNOTSUPP,landlock);
    startup(input,SYS_landlock_restrict_self,EPERM,landlock);
    startup(input,SYS_seccomp,ENOSYS,listener);
    startup(input,SYS_seccomp,EPERM,listener);
    fails_closed(input,SYS_landlock_create_ruleset);
    fails_closed(input,SYS_landlock_add_rule);
    fails_closed(input,SYS_landlock_restrict_self);
    fails_closed(input,SYS_seccomp);
    fails_closed(input,SYS_prlimit64);
    raise_victim();
    open_dials();
    assert(!hirsel_core_os_run(input,0,escapes));
    assert(!hirsel_core_os_run(input,0,decodes));
    load_binding("confine-installed.binding","confine-installed.hdata static");
    assert(!hirsel_core_os_run(input,0,installed_confined));
    assert(!kill(victim,SIGKILL) && waitpid(victim,NULL,0) == victim);
    for (unsigned i = 0; i < 3; ++i) close(dials[i]);
    char name[32];
    for (unsigned i = 0;; ++i) {
        snprintf(name,sizeof name,"confine-%u.binding",i);
        if (access(name,F_OK)) { assert(i > 20); break; }
        load_binding(name,"confine.hdata static");
        widest = i == 1;
        assert(!hirsel_core_os_run(input,0,i < 2 ? bounds : malformed));
    }
    load_binding("confine.binding","confine.hdata confined,control,static,swarm");
    assert(!hirsel_core_os_run(input,0,swarms));
    no_children();
    orphans(input,true);
    orphans(input,false);
    assert(!prctl(PR_SET_CHILD_SUBREAPER,0,0,0,0));
}
