#define _POSIX_C_SOURCE 200809L

#include <assert.h>
#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Word hirsel_core_args_len(Word, Word);
extern Word *hirsel_core_args_get(Word, Word, Word);
extern Word __real_hirsel_core_host_write(Word, Word, Word);

static unsigned writes, refused, entered;
static const char **suffix;
static const char invalid[] = "not started: invalid private launch option\n";
static const char target[] = "linux";
static uint8_t image[32];
static Word params[32], granted, supplied;
typedef struct { void *data; Word len, cap; } Buffer;
typedef struct { Outcome outcome; Word input, output, err; } Process;
extern Process hirsel_core_exec_spawn(Word, Word, Buffer *, Buffer *, Buffer *, Buffer *, Buffer *,
                                      uint8_t, uint16_t, uint16_t, Word);
static const uint8_t revision[32] = {0x7f, [31] = 0xff};
static const uint8_t payload[] = {0xff, 0, 'a', 0x80, '\n'};

Word __wrap_hirsel_core_host_write(Word fd, Word data, Word n) {
    if (fd == 2) refused++;
    if (fd == 1) {
        if (!writes++) return (Word)-EINTR;
        if (n > 2) n = 2;
    }
    return __real_hirsel_core_host_write(fd, data, n);
}

static Word request(Word ctx, Word a, Word b, uint8_t mode) {
    Outcome o = hirsel_core_host_io(ctx, 243, a, b, mode, 0);
    assert(!o.status && !o.kind && !o.error && !o.written);
    return o.value;
}

static void emit(Word ctx) {
    int fds[2], saved = dup(1);
    assert(saved >= 0 && !pipe(fds) && dup2(fds[1], 1) == 1);
    close(fds[1]);
    assert(request(ctx, 0, 0, 2) == 1);
    assert(!request(ctx, 0, 1, 2));
    assert(!request(ctx, UINTPTR_MAX - 1, 3, 2));
    assert(!request(ctx, (Word)payload, UINTPTR_MAX, 2));
    assert(!writes && request(ctx, (Word)payload, sizeof(payload), 2) == 1);
    uint8_t bytes[sizeof(payload)];
    assert(writes == 4 && read(fds[0], bytes, sizeof(bytes)) == sizeof(bytes));
    assert(!memcmp(bytes, payload, sizeof(bytes)));
    close(fds[0]);
    assert(!request(ctx, (Word)payload, sizeof(payload), 2));
    assert(dup2(saved, 1) == 1);
    close(saved);
    Outcome bad = hirsel_core_host_io(ctx, 243, 0, 0, 3, 0);
    assert(!bad.value && bad.error == 1 && !bad.written && !bad.status);
}

enum Case { Raw, Describe, Ordinary, Defaults, Preview, Wake, Child, Prepare, Verify, Refuse };
static enum Case current;

static uint8_t entry(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    entered++;
    Word count = 0;
    for (; suffix[count]; count++) {
        Word *arg = hirsel_core_args_get(ctx, 0, count);
        assert(arg && arg[1] == strlen(suffix[count]) && !arg[2]);
        assert(!memcmp((void *)arg[0], suffix[count], arg[1]));
    }
    assert(hirsel_core_args_len(ctx, 0) == count && !hirsel_core_args_get(ctx, 0, count));
    if (current == Raw) return 0;
#define WORD(f, i) request(ctx, f, i, 1)
    assert(!WORD(35, 0) && !WORD(UINTPTR_MAX, UINTPTR_MAX));
    assert(WORD(1, 0) == 32 && !WORD(2, 32) && !WORD(27, 0) && !WORD(28, 0));
    for (Word i = 0; i < 32; i++) assert(WORD(2, i) == image[i]);
    assert(WORD(29, 0) == supplied && !WORD(30, 0) && !WORD(31, 0) && !WORD(32, 0));
    assert(WORD(5, 0) == (current == Describe || current == Preview));
    assert(WORD(16, 0) == (current == Describe || current == Ordinary || current == Preview));
    if (current == Describe || current == Preview) {
        Buffer name = {"probe", 5, 0}, empty = {0};
        Process p = hirsel_core_exec_spawn(ctx, 14, &name, &empty, &empty, &empty, &empty, 0, 0, 0, 0);
        assert(!p.outcome.status && p.outcome.error == 1 && !p.outcome.value);
    }
    if (current == Describe) {
        assert(WORD(0, 0) == 16777216);
        assert(WORD(3, 0) == 5 && WORD(4, 4) == 'x' && !WORD(4, 5));
        assert(WORD(17, 0) == 32 && WORD(18, 31) == 255 && !WORD(18, 32));
        emit(ctx);
    } else if (current == Defaults) {
        assert(WORD(0, 0) == 16777216);
        for (Word f = 3; f <= 34; f++) assert(!WORD(f, 0));
    } else if (current == Ordinary) {
        assert(WORD(0, 0) == 321);
    } else if (current == Preview) {
        assert(WORD(6, 0) && WORD(7, 0) == sizeof(payload));
        for (Word i = 0; i < sizeof(payload); i++) assert(WORD(8, i) == payload[i]);
        assert(!WORD(8, sizeof(payload)));
    } else if (current == Wake) {
        assert(WORD(12, 0) && WORD(13, 0) == 12 && WORD(19, 0) == 77);
        assert(WORD(25, 0) == 2 && WORD(26, 1) == 0xfe && !WORD(26, 2));
        assert(WORD(33, 0) == 32 && WORD(34, 31) == 0xef && !WORD(34, 32));
    } else if (current == Child) {
        assert(WORD(14, 0) && WORD(14, 1) == 0x0123456789abcdef && WORD(14, 2) == 1);
        assert(!WORD(14, 3) && WORD(15, 0) && WORD(15, 1) == 42 && !WORD(15, 2));
        assert(WORD(21, 0) == 32 && WORD(22, 31) == 0xef);
    } else if (current == Prepare) {
        assert(WORD(9, 0) && WORD(10, 15) == 1 && WORD(11, 31) == 0xef);
        assert(WORD(23, 0) == 2 && WORD(24, 0) == 255);
    } else {
        assert(current == Verify && WORD(20, 0) == 2);
    }
#undef WORD
    return 0;
}

// Each start function refuses these arguments with exactly this line.
static void refuse(Word *input, const char *line, bool sources) {
    int fds[2], saved = dup(2);
    assert(saved >= 0 && !pipe(fds) && dup2(fds[1], 2) == 2);
    close(fds[1]);
    uint8_t status = sources ? hirsel_core_os_run_with_sources(input, 0, 0, entry)
                             : hirsel_core_os_run(input, 0, entry);
    assert(dup2(saved, 2) == 2);
    close(saved);
    char text[128];
    ssize_t n = read(fds[0], text, sizeof(text));
    close(fds[0]);
    assert(status == 103 && !entered);
    assert(n == (ssize_t)strlen(line) && !memcmp(text, line, n));
}

static void launch(enum Case scenario, Word skip, const char **argv, Word *dirs, Word n) {
    Word views[24], count = 0;
    for (; argv[count]; count++) {
        assert(count < 12);
        views[2 * count] = (Word)argv[count];
        views[2 * count + 1] = strlen(argv[count]);
    }
    Word input[40] = {[0]=67108864, [1]=(Word)views, [2]=count, [3]=(Word)dirs, [4]=n,
        [5]=granted ? 1 << 17 | 1 << 18 | 1 << 21 : 0, [7]=(Word)params, [8]=granted, [28]=1};
    if (scenario == Describe) {
        input[11] = (Word)target;
        input[12] = strlen(target);
        input[27] = (Word)revision;
    }
    current = scenario;
    suffix = argv + skip;
    entered = refused = 0;
    if (scenario == Refuse) {
        refuse(input, invalid, false);
        return;
    }
    assert(!hirsel_core_os_run(input, 0, entry) && entered == 1 && !refused);
}

static void not_text(const char *line, Word n, const char **argv) {
    Word views[24], input[40] = {[0]=67108864, [1]=(Word)views, [2]=n, [28]=1};
    for (Word i = 0; i < n; i++) {
        views[2 * i] = (Word)argv[i];
        views[2 * i + 1] = strlen(argv[i]);
    }
    current = Refuse;
    entered = 0;
    refuse(input, line, false);
    refuse(input, line, true);
}

static void raw_arguments(void) {
    const char *args[] = {"--hirsel-set=host.foreign.wasm_stack=5", "\377", "x\303", "", "text", NULL};
    Word views[10], input[40] = {[0]=67108864, [1]=(Word)views, [2]=5, [5]=1UL << 56};
    for (Word i = 0; i < 5; i++) {
        views[2 * i] = (Word)args[i];
        views[2 * i + 1] = strlen(args[i]);
    }
    suffix = args + 1;
    current = Raw;
    entered = 0;
    assert(!hirsel_core_os_run(input, 0, entry) && entered == 1);
    assert(!hirsel_core_os_run_with_sources(input, 0, 0, entry) && entered == 2);
    const char *bad = "--hirsel-set=host.foreign.helper_width=\377";
    views[2] = (Word)bad;
    views[3] = strlen(bad);
    entered = 0;
    const char *line = "not started: argument 2 is not valid UTF-8\n";
    refuse(input, line, false);
    refuse(input, line, true);
}

static void run(enum Case scenario, Word skip, const char **argv) {
    Word dir[] = {(Word)"/granted", 8};
    launch(scenario, skip, argv, dir, 1);
}

#define RUN(s, skip, ...) run(s, skip, (const char *[]){__VA_ARGS__, NULL})
#define ID "0123456789abcdef0000000000000001"
#define DIGEST "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

// A marker outside the private option prefix never suppresses a live Exec approval.
static void exec_needs_approval(void) {
    const char required[] = "--hirsel-exec=policy probe", line[] = "not approved\n";
    const char *args[] = {"--", "--hirsel-describe"};
    Word views[] = {(Word)args[0], strlen(args[0]), (Word)args[1], strlen(args[1])};
    Word binding[] = {(Word)line, strlen(line), (Word)(required + 14), strlen(required + 14)};
    Word input[40] = {[0]=67108864, [1]=(Word)views, [2]=2, [5]=1 << 13,
        [22]=(Word)(binding + 2), [23]=1, [28]=1};
    entered = 0;
    refuse(input, line, false);
}

// A Place's host serves its Places calls only while it serves.
static void unserved(void) {
    params[0] = 17;
    params[2] = 18;
    params[4] = 21;
    granted = 3;
    RUN(Prepare, 0, "--hirsel-prepare", "/granted", ID, DIGEST, "ff00");
    RUN(Child, 3, "--hirsel-store-id=" ID, "--hirsel-install-predecessor=" DIGEST,
        "--hirsel-install-child=42", "--hirsel-describe");
    granted = 0;
}

static void cwd_grants(void) {
    assert(!mkdir("launch-store", 0700) && !chdir("launch-store"));
    char cwd[4096];
    assert(getcwd(cwd, sizeof cwd));
    const char *args[] = {"--hirsel-store-verify", cwd, NULL};
    Word dirs[] = {(Word)".", 1, (Word)"\0ro:web", 7, (Word)".", 1};
    launch(Verify, 0, args, dirs, 2);
    launch(Verify, 0, args, dirs + 2, 2);
    launch(Refuse, 0, args, dirs, 3);
    launch(Refuse, 0, args, dirs + 2, 1);
    args[1] = "/other";
    launch(Refuse, 0, args, dirs, 2);
    args[1] = cwd;
    dirs[2] = (Word)"\0ro:../live";
    dirs[3] = 11;
    launch(Refuse, 0, args, dirs, 2);
    dirs[2] = (Word)"web";
    dirs[3] = 3;
    launch(Refuse, 0, args, dirs, 2);
    // Prepare starts in the export, and no read-only root of the Place opens there.
    const char *prepare[] = {"--hirsel-prepare", cwd, ID, DIGEST, "ff00", NULL};
    launch(Refuse, 0, prepare, dirs, 2);
    dirs[2] = (Word)"\0ro:/srv/web";
    dirs[3] = 12;
    launch(Prepare, 0, prepare, dirs, 2);
    launch(Refuse, 0, args, dirs, 2);
    prepare[1] = "/other";
    launch(Refuse, 0, prepare, dirs, 2);
    assert(!chdir("..") && !rmdir("launch-store"));
}

// Describe binds no grant, so it starts where the Place has no asset directory.
static void described_without_assets(void) {
    const char *args[] = {"--hirsel-n-place=16777216", "--hirsel-describe", NULL};
    Word dirs[] = {(Word)"/granted", 8, (Word)"\0ro:absent", 10};
    params[0] = 0;
    params[1] = 1;
    granted = 1;
    writes = 0;
    launch(Describe, 2, args, dirs, 2);
    granted = 0;
}

// The launcher supplies the services a Place's grants need whatever the start does.
static void supply(int services[2]) {
    char fd[16];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, services));
    for (int i = 0; i < 2; i++) {
        snprintf(fd, sizeof fd, "%d", services[i]);
        assert(!setenv(i ? "HIRSEL_PLACES" : "HIRSEL_COMPILER", fd, 1));
    }
    supplied = 1;
}

static void preview(enum Case scenario, const char *limit) {
    int fds[2], saved = dup(0);
    assert(saved >= 0 && !pipe(fds) && dup2(fds[0], 0) == 0);
    close(fds[0]);
    assert(write(fds[1], payload, sizeof(payload)) == sizeof(payload));
    close(fds[1]);
    RUN(scenario, 2, limit, "--hirsel-preview");
    assert(dup2(saved, 0) == 0);
    close(saved);
}

// Another SHA-256 names the image that the launch metadata must describe.
static void read_image(const char *self) {
    char command[4200];
    assert(snprintf(command, sizeof command, "sha256sum '%s'", self) < (int)sizeof command);
    FILE *sum = popen(command, "r");
    assert(sum);
    for (int i = 0; i < 32; i++) assert(fscanf(sum, "%2hhx", &image[i]) == 1);
    while (fgetc(sum) != EOF) {}
    assert(!pclose(sum));
}

int main(int argc, char **argv) {
    assert(argc > 0);
    read_image(argv[0]);
    raw_arguments();
    RUN(Describe, 2, "--hirsel-n-place=16777216", "--hirsel-describe");
    RUN(Ordinary, 1, "--hirsel-n-place=+321", "--hirsel-install", "--hirsel-describe",
        "--hirsel-n-place=1");
    RUN(Defaults, 0, "ordinary", "--hirsel-describe", "--hirsel-n-place=bad");
    RUN(Wake, 6, "--hirsel-wake", "--hirsel-idle=12", "--hirsel-witness=77",
        "--hirsel-generation=0", "--hirsel-move-envelope=00fe", "--hirsel-asset-generation=" DIGEST);
    RUN(Child, 3, "--hirsel-store-id=" ID, "--hirsel-install-predecessor=" DIGEST,
        "--hirsel-install-child=42", "--hirsel-describe");
    RUN(Prepare, 0, "--hirsel-prepare", "/granted", ID, DIGEST, "ff00");
    unserved();
    described_without_assets();
    exec_needs_approval();
    const Word needs[] = {1, 7, 11, 13, 14, 15, 17, 18, 21, 26};
    granted = sizeof(needs) / sizeof(*needs);
    memset(params, 0, sizeof(params));
    for (Word i = 0; i < granted; ++i) params[2 * i] = needs[i];
    writes = 0;
    int services[2];
    supply(services);
    RUN(Describe, 2, "--hirsel-n-place=16777216", "--hirsel-describe");
    supply(services);
    preview(Preview, "--hirsel-n-place=5");
    granted = supplied = 0;
    RUN(Verify, 0, "--hirsel-store-verify", "/granted");
    RUN(Refuse, 0, "--hirsel-store-verify", "/other");
    cwd_grants();
    RUN(Refuse, 0, "--hirsel-n-place=");
    RUN(Refuse, 0, "--hirsel-n-place=18446744073709551616");
    RUN(Refuse, 0, "--hirsel-n-place=67108865");
    RUN(Refuse, 0, "--hirsel-n-place=2", "--hirsel-n-place=3");
    RUN(Refuse, 0, "--hirsel-describe", "--hirsel-wake");
    RUN(Refuse, 0, "--hirsel-dev-session");
#define SET "--hirsel-set=host.foreign."
    RUN(Ordinary, 4, SET "helper_width=9223372036854775807", "--hirsel-n-place=321",
        SET "helper_stack=2097152", SET "wasm_stack=1048576", "ordinary", SET "wasm_stack=0");
    RUN(Refuse, 0, SET "wasm_stack=0");
    RUN(Refuse, 0, SET "wasm_stack=1048577");
    RUN(Refuse, 0, SET "wasm_stack=");
    RUN(Refuse, 0, SET "wasm_stack=64k");
    RUN(Refuse, 0, SET "wasm_stack=18446744073709551617");
    RUN(Refuse, 0, SET "wasm_stack=1", SET "wasm_stack=1");
    RUN(Refuse, 0, SET "helper_width=0");
    RUN(Refuse, 0, SET "helper_width=9223372036854775808");
    RUN(Refuse, 0, SET "helper_stack=2097151");
    RUN(Refuse, 0, SET "wasm_stac=1");
    RUN(Refuse, 0, "--hirsel-set=host.prof.cpu_hz=1");
#define NET "--hirsel-set=host."
    RUN(Ordinary, 3, NET "tcp.kernel_bytes=0", "--hirsel-n-place=321",
        NET "udp.kernel_bytes=9223372036854775807", "ordinary");
    RUN(Refuse, 0, NET "tcp.kernel_bytes=");
    RUN(Refuse, 0, NET "tcp.kernel_bytes=+");
    RUN(Refuse, 0, NET "tcp.kernel_bytes=2g");
    RUN(Refuse, 0, NET "tcp.kernel_bytes=0", NET "tcp.kernel_bytes=0");
    RUN(Refuse, 0, NET "udp.kernel_bytes=9223372036854775808");
    not_text(invalid, 2, (const char *[]){SET "wasm_stack=0", "\xff"});
    not_text("not started: argument 2 is not valid UTF-8\n", 3,
        (const char *[]){SET "wasm_stack=5", "\xff", "\xff"});
    not_text("not started: argument 10 is not valid UTF-8\n", 10, (const char *[]){
        "a", "b", "c", "d", "e", "f", "g", "h", "\xc3\xa9", "\xed\xa0\x80"});
    preview(Preview, "--hirsel-n-place=5");
    preview(Refuse, "--hirsel-n-place=4");
    return 0;
}
