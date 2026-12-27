#define TESTING
#include "train_gpt2.c"

static uint32_t next(uint32_t *s) { *s = 1664525u * *s + 1013904223u; return *s; }

static int gen(char **a) {
    int B = atoi(a[0]), T = atoi(a[1]), L = atoi(a[2]), H = atoi(a[3]), C = atoi(a[4]), V = atoi(a[5]), Vp = atoi(a[6]);
    GPT2Config cfg = { T, V, Vp, L, H, C };
    size_t sizes[NUM_PARAMETER_TENSORS];
    fill_in_parameter_sizes(sizes, cfg);
    FILE *ck = fopenCheck(a[7], "wb");
    int header[256] = {0};
    header[0] = 20240326; header[1] = 3; header[2] = T; header[3] = V; header[4] = L; header[5] = H; header[6] = C; header[7] = Vp;
    fwrite(header, sizeof(int), 256, ck);
    uint32_t s = 42;
    for (int n = 0; n < NUM_PARAMETER_TENSORS; n++) {
        for (size_t i = 0; i < sizes[n]; i++) {
            uint32_t r = next(&s);
            float x;
            if (n == 2 || n == 8 || n == 14) x = 1.0f;
            else if (n == 3 || n == 9 || n == 15) x = 0.0f;
            else x = (float)((int32_t)(r >> 24) - 128) / 4096.0f;
            fwrite(&x, 4, 1, ck);
        }
    }
    fcloseCheck(ck);
    FILE *tk = fopenCheck(a[8], "wb");
    for (int i = 0; i < B * T + 1; i++) { uint32_t x = (next(&s) >> 8) % (uint32_t)V; fwrite(&x, 4, 1, tk); }
    fcloseCheck(tk);
    return 0;
}

static FILE *out;
static void dump(const float *x, size_t n) { fwrite(x, sizeof(float), n, out); }

static uint32_t fold(const float *x, size_t n) {
    uint32_t sum = 0;
    for (size_t i = 0; i < n; i++) { uint32_t u; memcpy(&u, &x[i], 4); sum = sum * 31u + u; }
    return sum;
}

static double now(void) { struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts); return ts.tv_sec * 1e9 + ts.tv_nsec; }

int main(int argc, char **argv) {
    if (argc == 11 && strcmp(argv[1], "gen") == 0) return gen(argv + 2);
    if (argc < 7) { fprintf(stderr, "usage: peer gen B T L H C V Vp ckpt tokens | peer check|forward|train ckpt tokens B T steps [warmup]\n"); return 2; }
    const char *mode = argv[1];
    int B = atoi(argv[4]), T = atoi(argv[5]), steps = atoi(argv[6]), warm = argc > 7 ? atoi(argv[7]) : 0;
    GPT2 model;
    out = fdopen(dup(1), "wb");
    dup2(2, 1);
    gpt2_build_from_checkpoint(&model, argv[2]);
    int *tok = mallocCheck((size_t)(B * T + 1) * sizeof(int));
    FILE *tf = fopenCheck(argv[3], "rb");
    freadCheck(tok, sizeof(int), B * T + 1, tf);
    fcloseCheck(tf);
    int *inputs = tok, *targets = tok + 1;
    size_t P = model.num_parameters, NL = (size_t)B * T * model.config.padded_vocab_size;
    if (strcmp(mode, "check") == 0) {
        for (int step = 0; step < steps; step++) {
            gpt2_forward(&model, inputs, targets, B, T);
            dump(model.acts.logits, NL);
            dump(model.acts.losses, (size_t)B * T);
            dump(&model.mean_loss, 1);
            gpt2_zero_grad(&model);
            gpt2_backward(&model);
            dump(model.grads_memory, P);
            gpt2_update(&model, 1e-4f, 0.9f, 0.999f, 1e-8f, 0.01f, step + 1);
            dump(model.params_memory, P);
            dump(model.m_memory, P);
            dump(model.v_memory, P);
        }
        fflush(out);
        return 0;
    }
    int train = strcmp(mode, "train") == 0;
    double best = 0, total = 0;
    for (int step = 0; step < warm + steps; step++) {
        double t0 = now();
        gpt2_forward(&model, inputs, targets, B, T);
        if (train) {
            gpt2_zero_grad(&model);
            gpt2_backward(&model);
            gpt2_update(&model, 1e-4f, 0.9f, 0.999f, 1e-8f, 0.01f, step + 1);
        }
        double dt = now() - t0;
        if (step >= warm) { total += dt; if (best == 0 || dt < best) best = dt; }
    }
    uint32_t loss;
    memcpy(&loss, &model.mean_loss, 4);
    uint32_t digest = train ? fold(model.params_memory, P) : fold(model.acts.logits, NL);
    fprintf(out, "{\"mode\":\"%s\",\"steps\":%d,\"kernel_ns\":%.0f,\"min_ns\":%.0f,\"loss\":%u,\"digest\":%u}\n", mode, steps, total, best, loss, digest);
    fflush(out);
    return 0;
}
