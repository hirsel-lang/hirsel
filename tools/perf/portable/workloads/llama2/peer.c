#include <math.h>
#define cosf(x) ((float)cos((double)(float)(x)))
#define sinf(x) ((float)sin((double)(float)(x)))
#define powf(x, y) ((float)pow((double)(float)(x), (double)(float)(y)))
#define expf(x) ((float)exp((double)(float)(x)))
#include <stdint.h>
#define TESTING
#ifdef Q8
#include "upstream/runq.c"
#else
#include "upstream/run.c"
#endif

static uint64_t nanos(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1000000000ull + ts.tv_nsec;
}

static void perf_toggle(const char *ctl, const char *ack, const char *command) {
    char got[5];
    int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    ssize_t n = strlen(command);
    if (out < 0 || in < 0 || write(out, command, n) != n) abort();
    for (size_t at = 0; at < sizeof got; at += n)
        if ((n = read(in, got + at, sizeof got - at)) <= 0) abort();
    if (memcmp(got, "ack\n", sizeof got)) abort();
    close(out);
    close(in);
}

static void infer(Transformer *t, const int *prompt, int count, int steps, int *tokens, float *scores) {
    int token = prompt[0], n = t->config.vocab_size;
    for (int pos = 0; pos < steps; ++pos) {
        float *logits = forward(t, token, pos);
        int best = sample_argmax(logits, n);
        token = pos + 1 < count ? prompt[pos + 1] : best;
        tokens[pos] = token;
        memcpy(scores + (size_t)pos * n, logits, n * sizeof(float));
    }
}

static uint64_t digest(uint64_t h, const void *words, size_t n) {
    const uint32_t *w = words;
    for (size_t i = 0; i < n; ++i) h = (h ^ w[i]) * 1099511628211ull;
    return h;
}

int main(int argc, char **argv) {
    int trace = argc == 7 && !strcmp(argv[1], "trace");
    if (!trace && (argc < 7 || argc > 9 || argc == 8 || strcmp(argv[1], "time"))) return 2;
    Transformer model;
    build_transformer(&model, argv[2]);
    int n = model.config.vocab_size, steps = atoi(argv[5]), count = 0;
    Tokenizer t;
    build_tokenizer(&t, argv[3], n);
    int *prompt = calloc(strlen(argv[4]) + 3, sizeof(int));
    encode(&t, argv[4], 1, 0, prompt, &count);
    if (steps < count || steps > model.config.seq_len) return 2;
    size_t cells = (size_t)steps * n;
    int *tokens = calloc(steps, sizeof(int));
    float *scores = calloc(cells, sizeof(float));
    if (trace) {
        infer(&model, prompt, count, steps, tokens, scores);
        FILE *f = fopen(argv[6], "wb");
        if (!f || fwrite(&count, 4, 1, f) != 1 || fwrite(prompt, 4, count, f) != (size_t)count ||
            fwrite(tokens, 4, steps, f) != (size_t)steps || fwrite(scores, 4, cells, f) != cells ||
            fclose(f))
            return 1;
        return 0;
    }
    int passes = atoi(argv[6]);
    if (argc == 9) perf_toggle(argv[7], argv[8], "enable\n");
    uint64_t start = nanos(), h = 14695981039346656037ull;
    for (int i = 0; i < passes; ++i) {
        infer(&model, prompt, count, steps, tokens, scores);
        h = digest(digest(h, tokens, steps), scores, cells);
    }
    uint64_t ns = nanos() - start;
    if (argc == 9) perf_toggle(argv[7], argv[8], "disable\n");
    printf("{\"tokens\":%lld,\"digest\":\"%llu\",\"kernel_ns\":%llu}\n", (long long)steps * passes,
           (unsigned long long)h, (unsigned long long)ns);
    return 0;
}
