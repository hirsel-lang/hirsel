#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Parallel all-element sums may reassociate. The source values are multiples
// of 2^-16, so this independent double sum is exact even at the largest size.
static double full_sum(const char *row, int large) {
    FILE *f = fopen(large ? "reduce-large.f32" : "reduce-cand.f32", "rb");
    if (!f) abort();
    int n = large ? 16 : 7, count = (large ? 128*256 : 33*130);
    int repeat = strstr(row, "_broadcast_") ? n : 1;
    int stride = strstr(row, "_strided_") ? 2 : 1;
    double sum = 0;
    for (int i = 0; i < count*n/repeat; ++i) {
        float v;
        if (fread(&v, sizeof v, 1, f) != 1) abort();
        if (i % stride == 0) sum += v;
    }
    fclose(f);
    return sum * repeat;
}

static int compare(const char *row, int large, FILE *ref, FILE *got, int fast) {
    double atol = 0, rtol = 0, loss = 0;
    int reduction = !strncmp(row, "reduce_", 7);
    int trace = !strcmp(row, "trace");
    int vector = !strcmp(row, "view_chain_noncontig") || !strcmp(row, "view_expand_bwd") ||
                 !strcmp(row, "bmm_4d_partial_bcast");
    if (!strcmp(row, "strided_view_bwd")) {
        atol = rtol = 2e-6;
        loss = large ? 2e-3 : 2e-4;
    } else if (!strcmp(row, "broadcast_bwd")) {
        atol = large ? 3e-3 : 1e-4;
        rtol = large ? 1.3e-4 : 2e-5;
        loss = large ? 2e-3 : 2e-4;
    } else if (vector) {
        atol = 1e-6;
    } else if (!strncmp(row, "bmm_", 4)) {
        atol = rtol = large ? 5e-5 : 2e-5;
        if (!strcmp(row, "bmm_bcast")) {
            atol = large ? 2e-4 : 5e-5;
            rtol = large ? 1.3e-4 : 2e-5;
        }
        loss = large ? 1e-3 : 2e-4;
    } else if (!strcmp(row, "train_step")) {
        atol = rtol = loss = large ? 1e-3 : 5e-4;
    } else if (!reduction && !trace) return 2;
    int batch = large ? 16 : 7, m = large ? 128 : 33, k = large ? 128 : 65, n = large ? 64 : 17;
    size_t expected = 0;
    if (reduction) {
        int base = strstr(row, "_broadcast_") ? 1 : batch;
        int first = strstr(row, "_transposed_") ? k*2 : batch;
        int last = first == batch ? (strstr(row, "_strided_") ? k : k*2) : batch;
        expected = strstr(row, "_first_") ? m*last : (strstr(row, "_last_") ? m*first : 1);
        if (strstr(row, "_bwd")) expected += 1 + base*m*k*2;
    } else if (trace) expected = 547610;
    else if (!strcmp(row, "train_step")) expected = 1 + 54440 + (large ? 1280 : 320);
    else if (!strcmp(row, "strided_view_bwd")) expected = 1 + batch*m*2*k;
    else if (!strcmp(row, "broadcast_bwd")) expected = 1 + (batch+1)*m*k + k;
    else if (vector) expected = !strcmp(row, "view_chain_noncontig") ? 30 :
                                !strcmp(row, "view_expand_bwd") ? 31 : 85;
    else expected = 1 + batch*m*k*(!strcmp(row, "bmm_contig") ? 1 : 2)
                      + (!strcmp(row, "bmm_bcast") ? 1 : batch)*k*n;
    size_t i = 0;
    double worst = 0;
    for (;;) {
        float a, b;
        size_t na = fread(&a, 1, 4, ref), nb = fread(&b, 1, 4, got);
        if (!na && !nb && i && feof(ref) && feof(got)) break;
        if (na != 4 || nb != 4 || !isfinite(a) || !isfinite(b)) {
            fprintf(stderr, "%s[%zu] length mismatch or nonfinite\n", row, i);
            return 1;
        }
        double delta = fabs((double)a-b);
        double limit = atol + rtol*fabs(a);
        if (!i && loss) limit = 1e-4 + loss*fabs(a);
        if (trace) limit = i % 54761 < 321 ? 1e-4 : 1e-3;
        if (!strcmp(row, "view_chain_noncontig") && i > 0) limit = 0;
        if (vector && !strcmp(row,"bmm_4d_partial_bcast")) limit = i < 37 ? 2e-6 : 5e-6;
        if (reduction && fast) {
            int backward = strstr(row, "_bwd") != NULL;
            if ((backward && !i) || (strstr(row, "_all_") && i == (size_t)backward)) {
                int terms = batch*m*k*(strstr(row, "_strided_") ? 1 : 2);
                a = (float)full_sum(row, large);
                delta = fabs((double)a-b);
                limit = 0x1p-16 * ceil(terms / 512.0);
            }
        }
        if (delta > limit || (reduction && !fast && memcmp(&a, &b, 4))) {
            fprintf(stderr, "%s[%zu] expected %.9g got %.9g tolerance %.6g\n", row, i, a, b, limit);
            return 1;
        }
        if (delta > worst) worst = delta;
        i++;
    }
    if (i != expected) {
        fprintf(stderr, "%s expected %zu values, got %zu\n", row, expected, i);
        return 1;
    }
    printf("%s %zu values max_abs %.9g\n", row, i, worst);
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    FILE *ref = fopen(argv[3], "rb"), *got = fopen(argv[4], "rb");
    if (!ref || !got) { perror("open result"); return 2; }
    int rc = compare(argv[1], !strcmp(argv[2], "large"), ref, got, argc == 6 && !strcmp(argv[5],"fast"));
    fclose(ref);
    fclose(got);
    return rc;
}
