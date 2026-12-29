#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <openssl/sha.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

_Static_assert(sizeof(double) == 8 && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__,
               "expected little-endian binary64");

enum routine { EXP, EXP2, LN, LOG2, POW, ROWS };
enum { COUNT = 1048576, SPECIALS = 46 };
static const char *names[] = {"exp", "exp2", "ln", "log2", "pow"};

double shared_log(double x, int base_two);
double shared_exp2(double x);

static void require(int ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "failed: %s\n", what);
        exit(1);
    }
}

static uint64_t bits(double x)
{
    uint64_t u;
    memcpy(&u, &x, sizeof u);
    return u;
}

static void digest(const double *values, size_t n, char hex[65])
{
    unsigned char hash[SHA256_DIGEST_LENGTH];
    require(SHA256((const unsigned char *)values, n * sizeof(double), hash) != NULL, "SHA256");
    for (size_t i = 0; i < sizeof hash; i++)
        sprintf(hex + i * 2, "%02x", hash[i]);
}

static double *load(const char *stem, const char *suffix, size_t n)
{
    char path[80];
    snprintf(path, sizeof path, "%s.%s", stem, suffix);
    FILE *f = fopen(path, "rb");
    require(f != NULL, path);
    double *v = malloc(n * sizeof *v);
    require(v && fread(v, sizeof *v, n, f) == n && fgetc(f) == EOF && !ferror(f), path);
    require(fclose(f) == 0, path);
    return v;
}

static void sweep(enum routine op, const double *xs, double *out, size_t n)
{
    switch (op) {
    case EXP:
        for (size_t i = 0; i < n; i++) out[i] = exp(xs[i]);
        break;
    case EXP2:
        for (size_t i = 0; i < n; i++) out[i] = exp2(xs[i]);
        break;
    case LN:
        for (size_t i = 0; i < n; i++) out[i] = log(xs[i]);
        break;
    case LOG2:
        for (size_t i = 0; i < n; i++) out[i] = log2(xs[i]);
        break;
    case POW:
        for (size_t i = 0; i < n; i++) out[i] = pow(xs[2*i], xs[2*i+1]);
        break;
    default:
        abort();
    }
}

static uint64_t distance(double a, double b)
{
    if (bits(a) == bits(b) || (isnan(a) && isnan(b))) return 0;
    if (!isfinite(a) || !isfinite(b) || a == 0 || b == 0 || signbit(a) != signbit(b))
        return UINT64_MAX;
    uint64_t x = bits(a), y = bits(b);
    return x > y ? x - y : y - x;
}

static void check(enum routine op, int special)
{
    const char *name = names[op];
    size_t n = special ? SPECIALS : COUNT;
    double *xs = special ? load("special", "inputs", 2*n)
                         : load(name, "inputs", op == POW ? 2*n : n);
    if (special && op != POW)
        for (size_t i = 0; i < n; i++) xs[i] = xs[2*i];
    double *actual = load(name, special ? "special" : "bits", n);
    double *arm = malloc(n * sizeof *arm);
    require(arm != NULL, "allocate output");
    sweep(op, xs, arm, n);
    size_t different = 0;
    uint64_t worst = 0;
    for (size_t i = 0; i < n; i++) {
        uint64_t ulp = distance(actual[i], arm[i]);
        if (ulp > worst) worst = ulp;
        if (ulp) different++;
        double shared = arm[i];
        if (!special) {
            if (op == EXP2) shared = shared_exp2(xs[i]);
            if (op == LN || op == LOG2) shared = shared_log(xs[i], op == LOG2);
        }
        if (ulp > 1 || (!special && bits(actual[i]) != bits(shared))) {
            fprintf(stderr, "%s %s[%zu] x=%a y=%a hirsel=%a arm=%a shared=%a\n",
                    name, special ? "edge" : "main", i, xs[op == POW ? 2*i : i],
                    op == POW ? xs[2*i+1] : 0.0, actual[i], arm[i], shared);
            exit(1);
        }
    }
    char a[65], b[65];
    digest(actual, n, a);
    digest(arm, n, b);
    printf("%s %s %zu hirsel=%s arm=%s max_ulp=%" PRIu64 " one_ulp=%zu\n",
           name, special ? "edge" : "shared_exact", n, a, b, worst, different);
    free(xs);
    free(actual);
    free(arm);
}

static uint64_t now(void)
{
    struct timespec t;
    require(clock_gettime(CLOCK_MONOTONIC, &t) == 0, "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void toggle(const char *ctl, const char *ack, const char *message)
{
    if (!ctl) return;
    FILE *stream = fopen(ctl, "w");
    require(stream && fputs(message, stream) >= 0 && fclose(stream) == 0, ctl);
    stream = fopen(ack, "r");
    char response[5];
    require(stream && fread(response, 1, sizeof response, stream) == sizeof response &&
            !memcmp(response, "ack\n", sizeof response) && fclose(stream) == 0, ack);
}

int main(int argc, char **argv)
{
    if (argc == 2 && !strcmp(argv[1], "check")) {
        require(distance(0.0, -0.0) > 1 && distance(0.0, 0x1p-1074) > 1 &&
                distance(INFINITY, 0x1.fffffffffffffp1023) > 1 &&
                distance(NAN, INFINITY) > 1 && distance(NAN, -NAN) == 0 &&
                distance(-1.0, -0x1.0000000000001p0) == 1 &&
                distance(1.0, 0x1.0000000000002p0) == 2, "ULP checks");
        for (int op = 0; op < ROWS; op++) {
            check(op, 0);
            check(op, 1);
        }
        return 0;
    }
    require((argc == 5 || argc == 7) && !strcmp(argv[1], "run"),
            "run ROUTINE PASSES SETUP [CTL ACK]");
    int op = 0;
    while (op < ROWS && strcmp(names[op], argv[2])) op++;
    require(op < ROWS, "unknown routine");
    char *end;
    unsigned long passes = strtoul(argv[3], &end, 10);
    require(!*end && passes > 0 && passes <= 10000, "invalid pass count");
    require(chdir(argv[4]) == 0, "setup directory");
    const char *ctl = argc == 7 ? argv[5] : NULL;
    const char *ack = argc == 7 ? argv[6] : NULL;
    if (ctl && access(ctl, F_OK) != 0 && errno == ENOENT) ctl = NULL;
    double *xs = load(names[op], "inputs", op == POW ? 2*COUNT : COUNT);
    double *out = malloc(COUNT * sizeof *out);
    require(out != NULL, "allocate output");
    memset(out, 0xff, COUNT * sizeof *out);
    __asm__ volatile("" : : "r"(out) : "memory");
    uint64_t guard = 0;
    toggle(ctl, ack, "enable\n");
    uint64_t start = now();
    for (unsigned long p = 0; p < passes; p++) {
        sweep(op, xs, out, COUNT);
        guard ^= bits(out[p]);
    }
    uint64_t ns = now() - start;
    toggle(ctl, ack, "disable\n");
    char hash[65];
    digest(out, COUNT, hash);
    printf("{\"routine\":\"%s\",\"elements\":%lu,\"passes\":%lu,\"digest\":\"%s\","
           "\"guard\":\"%" PRIu64 "\",\"kernel_ns\":%" PRIu64 "}\n",
           names[op], passes * COUNT, passes, hash, guard, ns);
    free(xs);
    free(out);
    return 0;
}
