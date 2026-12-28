#define _POSIX_C_SOURCE 200809L
#include <arpa/inet.h>
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Word hirsel_core_secret_share(Word, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Outcome hirsel_core_secret_derive_hmac_sha256(Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, unsigned char *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

#define TEXT(s) {(unsigned char *)(s), sizeof(s) - 1, 0}
#define SETTINGS "HIRSEL_NETWORK_SETTINGS"
#define INSTANCE "HIRSEL_RESOLVER_INSTANCE"
#define RIGHTS "HIRSEL_SECRET_RIGHTS"
#define SESSION "imds-session-0123"
#define WEB "web.identity+/=~"
#define ROLE "arn:aws:iam::123456789012:role/app"
#define PATH "/latest/meta-data/iam/security-credentials/"
#define EXPIRY "2028-02-29T12:34:56Z"
#define JSON(code, expiry) "{\n  \"Code\" : \"" code "\",\n  \"Nested\" : [{\"Token\":\"}\"}, 1],\n" \
    "  \"AccessKeyId\" : \"ID\",\n  \"SecretAccessKey\" : \"fixture-key\",\n" \
    "  \"Token\" : \"abc\",\n  \"Expiration\" : \"" expiry "\"\n}"
#define XML(expiry) "<R><Other><AccessKeyId>no</AccessKeyId></Other><Credentials>" \
    "<SessionToken>abc</SessionToken><SecretAccessKey>fixture-key</SecretAccessKey>" \
    "<Expiration>" expiry "</Expiration><AccessKeyId>ID</AccessKeyId></Credentials></R>"

static Outcome want;
static bool past, narrow, mac;
static int listener, held = -1;
static unsigned port;

static void check_key(Word ctx, Word key) {
    Buffer prefix = TEXT("AWS4"), date = TEXT("date"), use = TEXT("mac"), msg = TEXT("payload");
    unsigned char tag[32];
    // HMAC(fixture-key, payload), then HMAC(HMAC("AWS4" || fixture-key, "date"), payload)
    const char *expected = mac ? "289019103946a8d87ca069ec09cee3d26a499f8e962dc4b8539351e8a36ac675"
        : "6ba8d7a1314f9f31ced966090fb072640460a271d0745a985f4ed3272e7aa7d4";
    Outcome child = hirsel_core_secret_derive_hmac_sha256(ctx, key, &prefix, &date, &use, 0);
    Outcome direct = hirsel_core_secret_hmac_sha256(ctx, key, &msg, tag, 0);
    assert(mac ? child.error && !direct.error : direct.error && !child.error);
    if (!mac) {
        assert(!hirsel_core_secret_hmac_sha256(ctx, child.value, &msg, tag, 0).error);
        hirsel_core_secret_drop(ctx, child.value);
    }
    for (unsigned i = 0; i < 32; ++i) {
        unsigned char byte;
        assert(sscanf(expected + 2 * i, "%2hhx", &byte) == 1 && tag[i] == byte);
    }
}

static Outcome fetch(Word ctx, Word cred, Word clock) {
    unsigned char a[8] = "a", b[8] = "b";
    Buffer id = {a, 1, narrow ? 2 : 8}, token = {b, 1, 8};
    Word args[] = {(Word)&id, (Word)&token, past, past ? clock : 0, 0};
    Outcome r = hirsel_core_host_io(ctx, 223, cred, (Word)args, 0, 42);
    if (r.error || r.status) {
        assert(id.len == 1 && token.len == 1 && !a[1] && !b[1]);
    } else {
        assert(id.len == 3 && !memcmp(a, "aID", 4) && token.len == 4 && !memcmp(b, "babc", 5));
        assert(r.value && r.value != cred);
        check_key(ctx, r.value);
        hirsel_core_secret_drop(ctx, r.value);
        r.value = 0;
    }
    return r;
}

static void same(Outcome r) {
    if (r.value != want.value || r.error != want.error || r.written != want.written || r.status)
        fprintf(stderr, "fetch gave %zx %zx %zx %u\n", r.value, r.error, r.written, r.status);
    assert(!r.status && r.value == want.value && r.error == want.error && r.written == want.written);
}

static uint8_t once(Word ctx, Word cfg, Word out) {
    (void)out;
    Word cred = hirsel_core_entry_grant(cfg, 14, 0);
    assert(cred && !hirsel_core_secret_share(ctx, cred));
    same(fetch(ctx, cred, hirsel_core_entry_grant(cfg, 2, 0)));
    return 0;
}

// A describe or preview launch binds no grant.
static uint8_t unbound(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)out;
    assert(!hirsel_core_entry_grant(cfg, 14, 0));
    return 0;
}

static uint8_t task(Word ctx, Word *out, Word *input) {
    *out = 7;
    same(fetch(ctx, *input, 0));
    return 0;
}

static uint8_t cancelled(Word ctx, Word cfg, Word out) {
    (void)out;
    Word cred = hirsel_core_entry_grant(cfg, 14, 0), value = 0;
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 262144, &cred, task, (Layout){word, word}, 0);
    assert(s.task && !s.status);
    struct pollfd ready = {held, POLLIN, 0};
    while (!poll(&ready, 1, 1)) hirsel_core_direct_yield(ctx);
    hirsel_core_cancel(ctx, s.task);
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status);
    if (j.causes) hirsel_core_causes_drop(j.causes);
    return 0;
}

static uint8_t unreachable(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    abort();
}

static const char **words;
static unsigned disclosed;

static uint8_t run(const char *source, const char *policy, Entry entry) {
    Word params[][2] = {{2, 0}, {14, 0}};
    Word names[] = {(Word)"clock", 5, (Word)"aws", 3};
    Word row[] = {(Word)"aws", 3, (Word)source, strlen(source), (Word)policy, strlen(policy)};
    static const uint8_t revision[32];
    Word dir[] = {(Word)"/granted", 8}, views[12], count = 0;
    for (; words && words[count]; ++count) {
        views[2 * count] = (Word)words[count];
        views[2 * count + 1] = strlen(words[count]);
    }
    Word input[40] = {1048576, [1]=(Word)views, [2]=count, [5]=4, [7]=(Word)params, [8]=2,
        [25]=(Word)row, [26]=1};
    // One `stdout_plain` row (PROTECTED.md), whose sources are `disclosed`.
    Word use[] = {1 | (Word)disclosed << 32, 0, 0, 0}, table[] = {1, (Word)use};
    if (disclosed) {
        input[5] |= (Word)1 << 57;
        input[29] = (Word)table;
    }
    if (words) {
        input[3] = (Word)dir;
        input[4] = 1;
        input[11] = (Word)"linux";
        input[12] = 5;
        input[27] = (Word)revision;
        input[28] = 1;
    }
    mac = strstr(policy, "mac") != NULL;
    off_t start = entry == unreachable ? lseek(2, 0, SEEK_CUR) : 0;
    uint8_t status = hirsel_core_os_run(input, (Word)names, entry);
    if (entry == unreachable) {
        char line[256];
        ssize_t n = pread(2, line, sizeof line - 1, start);
        assert(n > 0 && n < (ssize_t)sizeof line - 1 && memchr(line, '\n', n) == line + n - 1);
        line[n] = 0;
        assert(strstr(line, "credential") || strstr(line, "resolver"));
        assert(!strstr(line, source));
    }
    return status;
}

// A launch closes the channel. Keep its number out of later pairs.
static void vacate(void) {
    int fd = open("/dev/null", O_RDONLY);
    assert(fd >= 0 && dup2(fd, 4) == 4);
    if (fd != 4) close(fd);
}

static void quiet(void) {
    struct pollfd p = {listener, POLLIN, 0};
    assert(!poll(&p, 1, 0));
}

static void reap(pid_t pid) {
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
}

static void put(int fd, const char *s, size_t n) {
    while (n) {
        ssize_t k = write(fd, s, n);
        assert(k > 0);
        s += k;
        n -= k;
    }
}

// A null reply holds the connection open until the client drops it.
static pid_t imds(unsigned n, const char **replies, unsigned ttl) {
    int ready[2];
    assert(!pipe(ready));
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid) {
        close(ready[1]);
        if (held >= 0) close(held);
        held = ready[0];
        return pid;
    }
    const char *starts[] = {"PUT /latest/api/token HTTP/1.1\r\n", "GET " PATH " HTTP/1.1\r\n",
                            "GET " PATH "fixture-role HTTP/1.1\r\n"};
    for (unsigned i = 0; i < n; ++i) {
        char buf[2048] = "", line[128];
        size_t used = 0;
        int fd = accept(listener, 0, 0);
        assert(fd >= 0);
        while (!strstr(buf, "\r\n\r\n")) {
            ssize_t k = read(fd, buf + used, sizeof buf - 1 - used);
            assert(k > 0);
            used += k;
        }
        assert(!strncmp(buf, starts[i], strlen(starts[i])));
        assert(strstr(buf, "\r\nConnection: close\r\n"));
        snprintf(line, sizeof line, "\r\nHost: 127.0.0.1:%u\r\n", port);
        assert(strstr(buf, line));
        if (i) snprintf(line, sizeof line, "\r\nX-aws-ec2-metadata-token: " SESSION "\r\n");
        else snprintf(line, sizeof line, "\r\nX-aws-ec2-metadata-token-ttl-seconds: %u\r\n", ttl);
        assert(strstr(buf, line));
        if (replies[i]) put(fd, replies[i], strlen(replies[i]));
        else {
            char end;
            put(ready[1], "", 1);
            assert(read(fd, &end, 1) <= 0);
        }
        close(fd);
    }
    _exit(0);
}

static void metadata(void) {
    char source[64];
    snprintf(source, sizeof source, "imds:127.0.0.1:%u", port);
    const char *token = "HTTP/1.1 200 OK\r\ncontent-length: 17\r\n\r\n" SESSION;
    const char *role = "HTTP/1.1 200 OK\r\n\r\nfixture-role\nother";
    const char *good = "HTTP/1.0 200 OK\r\nServer: fixture\r\n\r\n" JSON("Success", EXPIRY);
    char large[256];
    snprintf(large, sizeof large, "HTTP/1.1 200 OK\r\nContent-Length: 65537\r\n\r\n{}");
    Outcome ok = {.written = UINT64_C(1835440496000000000)}, bad = {.error = 5};
    struct { unsigned n; const char *replies[3]; Outcome want; } cases[] = {
        {3, {token, role, good}, ok},
        {3, {token, role, "HTTP/1.1 200 OK\r\n\r\n" JSON("Failed", EXPIRY)}, bad},
        {3, {token, role, "HTTP/1.1 200 OK\r\n\r\n" JSON("Success", "never")}, bad},
        {3, {token, role, "HTTP/1.1 200 OK\r\n\r\n" JSON("Success", "2028-02-29T12:60:00Z")}, bad},
        {3, {token, role, "HTTP/1.1 200 OK\r\n\r\n{\"Code\":\"Success\"}"}, bad},
        {3, {token, role, "HTTP/1.1 200 OK\r\nContent-Length: 900\r\n\r\n" JSON("Success", EXPIRY)}, bad},
        {3, {token, role, large}, bad},
        {2, {token, "HTTP/1.1 200 OK\r\n\r\n../user-data"}, bad},
        {2, {token, "HTTP/1.1 404 Not Found\r\n\r\n"}, {.value = 404, .error = 4}},
        {1, {"HTTP/1.1 200 OK\r\n\r\na\r\nX-Injected: b"}, bad},
        {1, {"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/other\r\n\r\n"}, {.value = 302, .error = 4}},
        {1, {"garbage\r\n\r\n"}, bad},
    };
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; ++i) {
        pid_t pid = imds(cases[i].n, cases[i].replies, 21600);
        want = cases[i].want;
        assert(!run(source, i & 1 ? "kdf" : "mac", once));
        reap(pid);
        quiet();
    }
    pid_t pid = imds(3, cases[0].replies, 21600);
    narrow = true;
    want = (Outcome){.value = 2, .error = 1, .written = 3};
    assert(!run(source, "mac", once));
    narrow = false;
    reap(pid);
    const char *classes[] = {"kdf redact(11)", "redact(11) mac", "mac redact(10)", "redact(1) kdf"};
    for (unsigned i = 0; i < 4; ++i) {
        pid = imds(3, cases[0].replies, 21600);
        want = i < 2 ? ok : (Outcome){.error = 6};
        assert(!run(source, classes[i], once));
        reap(pid);
        quiet();
    }
    const char *malformed[] = {"redact(11)", "mac kdf", "mac redact", "mac redact(011)", "mac  redact(11)",
        "mac redact(11) redact(11)", "mac redact(18446744073709551616)", "mac verify", "kdf tls_send(a.test)"};
    for (unsigned i = 0; i < sizeof malformed / sizeof *malformed; ++i)
        assert(run(source, malformed[i], unreachable) == 103);
    // SECRET-7: source 16 is a `Cred`. The other seven, and no row at all, give its key no delivery use.
    disclosed = 16;
    pid = imds(3, cases[0].replies, 21600);
    want = ok;
    assert(!run(source, "mac stdout_plain", once));
    reap(pid);
    assert(run(source, "mac host_stdin(a)", unreachable) == 103);
    disclosed = 255 - 16;
    assert(run(source, "mac stdout_plain", unreachable) == 103);
    disclosed = 0;
    assert(run(source, "mac stdout_plain", unreachable) == 103);
    quiet();
    for (unsigned at = 0; at < 3; ++at) {
        const char *replies[] = {token, role, good};
        replies[at] = 0;
        pid = imds(at + 1, replies, 21600);
        want = (Outcome){.error = 2, .written = 7};
        assert(!run(source, "mac", cancelled));
        reap(pid);
        quiet();
    }
    past = true;
    want = (Outcome){.error = 2, .written = 6};
    assert(!run(source, "mac", once));
    past = false;
    quiet();

    struct { const char *text; unsigned ttl; } settings[] = {
        {"host_v1.Network(credentials: Some(ImdsSettings(imds_ttl_s: Some(1))))", 1},
        {"// limits\nhost_v1.Network(other: Some([(\"imds_ttl_s: )\", 4)]), imds_ttl_s: Some(21_600),)\n", 21600},
        {"host_v1.Network(credentials: Some(ImdsSettings(imds_ttl_s: Some(0))))", 0},
        {"host_v1.Network(credentials: Some(ImdsSettings(imds_ttl_s: Some(21601))))", 0},
        {"host_v1.Network(imds_ttl_s: Some(60)", 0},
    };
    assert(!setenv(SETTINGS, "cred-live.settings", 1));
    for (unsigned i = 0; i < sizeof settings / sizeof *settings; ++i) {
        FILE *f = fopen("cred-live.settings", "w");
        assert(f && fputs(settings[i].text, f) >= 0 && !fclose(f));
        want = ok;
        if (settings[i].ttl) {
            pid = imds(3, cases[0].replies, settings[i].ttl);
            assert(!run(source, "mac", once));
            reap(pid);
        } else assert(run(source, "mac", unreachable) == 103);
        quiet();
    }
    assert(!unlink("cred-live.settings"));
    assert(run(source, "mac", unreachable) == 103);
    assert(!unsetenv(SETTINGS));

    int pair[2];
    char rights[64];
    assert(!pipe(pair));
    snprintf(rights, sizeof rights, "%d:%d", getppid(), pair[0]);
    assert(!setenv(RIGHTS, rights, 1) && !close(pair[1]));
    assert(run(source, "mac", unreachable) == 103);
    assert(!getenv(RIGHTS) && fcntl(pair[0], F_GETFD) == -1 && errno == EBADF);
    assert(run(source, "wrap", unreachable) == 103);
    quiet();
}

static void misspelt(void) {
    const char *sources[] = {"static", "static:ID", "imds:", "imds:127.0.0.1", "imds:127.0.0.1:0",
        "imds:127.0.0.1:080", "imds:127.0.0.1:65536", "imds:localhost:80", "imds:169.254.169.254:80",
        "imds 127.0.0.1", "sts:" ROLE, "sts:" ROLE " file:", "sts:app file:/t", "sts:" ROLE " /t",
        "sts:" ROLE " at:127.0.0.1 file:/t", "sts:" ROLE " at:LOCALHOST:1 file:/t",
        "sts:" ROLE " at:sts.amazonaws.com:443 file:/t", "sts:" ROLE " roots: file:/t",
        "sts:" ROLE " roots:/r at:127.0.0.1:1 file:/t"};
    for (unsigned i = 0; i < sizeof sources / sizeof *sources; ++i)
        assert(run(sources[i], "mac", unreachable) == 103);
}

typedef struct { pid_t server, driver; unsigned port; } Tls;

// A null reply expects the handshake to fail.
static Tls sts(const char *reply) {
    int in[2], out[2];
    assert(!pipe(in) && !pipe(out));
    Tls t = {.server = fork()};
    assert(t.server >= 0);
    if (!t.server) {
        alarm(30);
        int null = open("/dev/null", O_WRONLY);
        dup2(in[0], 0); dup2(out[1], 1); dup2(null, 2);
        for (int fd = 3; fd < 64; ++fd) close(fd);
        execlp("openssl", "openssl", "s_server", "-accept", "127.0.0.1:0", "-naccept", "1", "-tls1_3",
               "-cert", "sts.pem", "-key", "sts.key.pem", (char *)0);
        _exit(127);
    }
    close(in[0]); close(out[1]);
    char buf[16384] = "", *at;
    size_t used = 0;
    while (!(at = strstr(buf, "ACCEPT ")) || !strchr(at, '\n')) {
        ssize_t k = read(out[0], buf + used, sizeof buf - 1 - used);
        assert(k > 0);
        used += k;
    }
    assert(sscanf(at, "ACCEPT 127.0.0.1:%u", &t.port) == 1);
    t.driver = fork();
    assert(t.driver >= 0);
    if (!t.driver) {
        alarm(30);
        const char *form = "\r\n\r\nAction=AssumeRoleWithWebIdentity&Version=2011-06-15"
            "&RoleSessionName=hirsel&RoleArn=arn%3Aaws%3Aiam%3A%3A123456789012%3Arole%2Fapp"
            "&WebIdentityToken=web.identity%2B%2F%3D~";
        char head[128];
        bool replied = false;
        for (;;) {
            ssize_t k = read(out[0], buf + used, sizeof buf - 1 - used);
            if (k <= 0) break;
            used += k;
            buf[used] = 0;
            if (!replied && reply && strstr(buf, form)) {
                assert(strstr(buf, "POST / HTTP/1.1\r\n"));
                snprintf(head, sizeof head, "Content-Length: %zu\r\n", strlen(form) - 4);
                assert(strstr(buf, head));
                assert(strstr(buf, "\r\nContent-Type: application/x-www-form-urlencoded"));
                snprintf(head, sizeof head, "\r\nHost: localhost:%u\r\n", t.port);
                assert(strstr(buf, head));
                put(in[1], reply, strlen(reply));
                replied = true;
            }
        }
        assert(replied == !!reply && (reply || !strstr(buf, "WebIdentityToken")));
        _exit(0);
    }
    close(in[1]); close(out[0]);
    return t;
}

static void digest(const char *source, uint8_t out[32]) {
    uint64_t n = 20, size = strlen(source);
    FILE *f = fopen("cred-live.frame", "w");
    assert(f && fwrite(&n, 8, 1, f) == 1 && fputs("hirsel.resolver.cred", f) >= 0);
    assert(fwrite(&size, 8, 1, f) == 1 && fputs(source, f) >= 0 && !fclose(f));
    f = popen("openssl dgst -sha256 -r cred-live.frame", "r");
    assert(f);
    for (unsigned i = 0; i < 32; ++i) assert(fscanf(f, "%2hhx", out + i) == 1);
    pclose(f);
    assert(!unlink("cred-live.frame"));
}

// Answer one STS lookup on descriptor 4 as the launcher does.
static pid_t resolver(const char *source, const uint8_t *reply, size_t n) {
    int pair[2];
    uint8_t expected[32];
    char instance[33];
    digest(source, expected);
    for (unsigned i = 0; i < 16; ++i) snprintf(instance + 2 * i, 3, "%x%X", i, i);
    assert(!setenv(INSTANCE, instance, 1) && !socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    assert(pair[0] != 4 && dup2(pair[1], 4) == 4);
    if (pair[1] != 4) close(pair[1]);
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid) {
        close(pair[0]);
        return pid;
    }
    close(4);
    uint8_t tag, frame[50];
    struct iovec iov = {&tag, 1};
    union { struct cmsghdr align; char bytes[CMSG_SPACE(sizeof(int))]; } right;
    struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = right.bytes,
                         .msg_controllen = sizeof right.bytes};
    assert(recvmsg(pair[0], &msg, 0) == 1 && tag == 2);
    int fd;
    memcpy(&fd, CMSG_DATA(CMSG_FIRSTHDR(&msg)), sizeof fd);
    assert(recv(pair[0], frame, 50, MSG_WAITALL) == 50 && frame[0] == 48 && !frame[1]);
    for (unsigned i = 0; i < 16; ++i) assert(frame[2 + i] == 17 * i);
    assert(!memcmp(frame + 18, expected, 32));
    assert(write(fd, reply, n) == (ssize_t)n);
    close(fd);
    assert(read(pair[0], &tag, 1) == 0);
    _exit(0);
}

static void identity(void) {
    char source[512];
    int fd = open("cred-live.token", O_CREAT | O_TRUNC | O_WRONLY, 0600);
    assert(fd >= 0);
    put(fd, WEB, strlen(WEB));
    close(fd);
    unlink("cred live link");
    assert(!symlink("cred-live.token", "cred live link"));
    const char *form = "sts:" ROLE " at:%s:%u roots:%s file+link:%s";
    const uint8_t loopback[] = {0, 4, 127, 0, 0, 1, 0}, denied[] = {2};
    Outcome ok = {.written = UINT64_C(1835440496000000000)};
    struct { const char *reply; Outcome want; } replies[] = {
        {"HTTP/1.1 200 OK\r\n\r\n" XML(EXPIRY), ok},
        {"HTTP/1.1 200 OK\r\n\r\n" XML("never"), {.error = 5}},
        {"HTTP/1.1 200 OK\r\n\r\n<Credentials></Credentials>", {.error = 5}},
        {"HTTP/1.1 301 Moved\r\nLocation: https://localhost/\r\n\r\n", {.value = 301, .error = 4}},
    };
    for (unsigned i = 0; i < sizeof replies / sizeof *replies; ++i) {
        char text[1024];
        const char *body = strstr(replies[i].reply, "\r\n\r\n");
        snprintf(text, sizeof text, "%.*s\r\nContent-Length: %zu%s",
                 (int)(body - replies[i].reply), replies[i].reply, strlen(body + 4), body);
        Tls t = sts(text);
        int token = -1, roots = -1;
        if (i == 0) {
            token = open("cred-live.token", O_RDONLY);
            roots = open("sts-ca.pem", O_RDONLY);
            assert(token >= 3 && roots >= 3);
            snprintf(source, sizeof source, "sts:" ROLE " at:localhost:%u roots+fd:/dev/fd/%d file+fd:/dev/fd/%d",
                     t.port, roots, token);
        } else {
            snprintf(source, sizeof source, form, "localhost", t.port, "sts-ca.pem", "cred live link");
        }
        pid_t launcher = resolver(source, loopback, sizeof loopback);
        want = replies[i].want;
        assert(!run(source, "kdf", once));
        if (i == 0) {
            assert(fcntl(token, F_GETFD) == -1 && errno == EBADF);
            assert(fcntl(roots, F_GETFD) == -1 && errno == EBADF);
        }
        vacate();
        reap(launcher);
        reap(t.server);
        reap(t.driver);
    }
    snprintf(source, sizeof source, form, "localhost", port, "sts-ca.pem", "cred live link");
    pid_t launcher = resolver(source, denied, sizeof denied);
    want = (Outcome){.error = 2, .written = 1};
    assert(!run(source, "kdf", once));
    vacate();
    reap(launcher);
    assert(!unsetenv(INSTANCE));
    assert(run(source, "kdf", unreachable) == 103);
    quiet();
    // A Place's host starts these without a resolver. They run, and the source stays unreachable.
#define ID "0123456789abcdef0000000000000001"
#define DIGEST "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    const char *children[][6] = {
        {"--hirsel-prepare", "/granted", ID, DIGEST, "ff00"},
        {"--hirsel-store-id=" ID, "--hirsel-install-predecessor=" DIGEST, "--hirsel-install-child=42"},
        {"--hirsel-n-place=1048576", "--hirsel-describe"},
        {"--hirsel-n-place=1048576", "--hirsel-preview"},
    };
    want = (Outcome){.error = 2, .written = 1};
    for (unsigned i = 0; i < sizeof children / sizeof *children; ++i) {
        words = children[i];
        assert(!run(source, "kdf", i < 2 ? once : unbound));
        quiet();
    }
    words = 0;

    // The certificate names localhost only.
    struct { const char *host, *roots; Word failure; } peers[] = {
        {"127.0.0.1", "sts-ca.pem", 9 | (Word)1 << 40}, {"localhost", "unrelated-ca.pem", 9}};
    for (unsigned i = 0; i < 2; ++i) {
        Tls t = sts(0);
        snprintf(source, sizeof source, form, peers[i].host, t.port, peers[i].roots, "cred live link");
        if (i) launcher = resolver(source, loopback, sizeof loopback);
        want = (Outcome){.error = 2, .written = peers[i].failure};
        assert(!run(source, "kdf", once));
        if (i) {
            vacate();
            reap(launcher);
            assert(!unsetenv(INSTANCE));
        }
        reap(t.server);
        reap(t.driver);
    }
    snprintf(source, sizeof source, "sts:" ROLE " at:127.0.0.1:%u file:cred live link", port);
    want = (Outcome){.error = 3, .written = 5 | (Word)EINVAL << 32};
    assert(!run(source, "kdf", once));
    quiet();
    unlink("cred-live.fifo");
    assert(!mkfifo("cred-live.fifo", 0600));
    struct { const char *roots, *token; Outcome want; } files[] = {
        {"missing.pem", "cred live link", {.error = 2, .written = 9 | (Word)3 << 32}},
        {"cred-live.token", "cred live link", {.error = 2, .written = 9 | (Word)3 << 32}},
        {"sts-ca.pem", "missing", {.error = 3, .written = 1}},
        {"sts-ca.pem", "cred-live.fifo", {.error = 3, .written = 5 | (Word)EINVAL << 32}},
    };
    for (unsigned i = 0; i < sizeof files / sizeof *files; ++i) {
        snprintf(source, sizeof source, form, "127.0.0.1", port, files[i].roots, files[i].token);
        want = files[i].want;
        assert(!run(source, "kdf", once));
        quiet();
    }
    assert(!unlink("cred-live.fifo") && !unlink("cred live link") && !unlink("cred-live.token"));
}

int main(void) {
    FILE *out = tmpfile();
    assert(out);
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        dup2(fileno(out), 1); dup2(fileno(out), 2);
        fclose(out);
        int hold = open("/dev/null", O_RDONLY);
        assert(dup2(hold, 0) == 0); // A preview launch reads stdin to its end.
        while (hold < 5) hold = dup(hold);
        struct sockaddr_in at = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
        socklen_t n = sizeof at;
        listener = socket(AF_INET, SOCK_STREAM, 0);
        assert(listener >= 0 && !bind(listener, (void *)&at, n) && !listen(listener, 8));
        assert(!getsockname(listener, (void *)&at, &n));
        port = ntohs(at.sin_port);
        misspelt();
        metadata();
        identity();
        puts("Live Cred sources, IMDS and STS exchanges, refusals and cancellation passed");
        return 0;
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid);
    static char text[65536];
    rewind(out);
    assert(fread(text, 1, sizeof text - 1, out) < sizeof text - 1);
    assert(!strstr(text, "fixture-key") && !strstr(text, SESSION) && !strstr(text, "web.identity"));
    fputs(text, stdout);
    fflush(stdout);
    assert(WIFEXITED(status) && !WEXITSTATUS(status));
    assert(strstr(text, "aws"));
    return 0;
}
