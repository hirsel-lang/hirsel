#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>

static FILE *out;
static uint32_t seed;
static void emit(float v) {
    if (fwrite(&v, sizeof v, 1, out) != 1) abort();
}
static void draw(int n, double radius) {
    for (int i = 0; i < n; i++) {
        seed = 1664525u * seed + 1013904223u;
        emit(-radius + (seed >> 16) * (2 * radius / 65536.0));
    }
}
static void begin(const char *row, const char *size) {
    char path[128];
    snprintf(path, sizeof path, "%s-%s.f32", row, size);
    out = fopen(path, "wb");
    if (!out) abort();
    seed = 20261229;
}
static void finish(void) {
    if (fclose(out)) abort();
}
static void vector(const char *path) {
    out = fopen(path, "wb");
    if (!out) abort();
}
static void skip(int n) {
    while (n-- > 0) seed = 1664525u * seed + 1013904223u;
}
static void vectors(void) {
    seed = 20261229;
    skip(7*33*(130+65+65+40+40) + 65*17 + 17 + 7*33*17);
    vector("dyadic_small_exact.bin");
    for (int i = 0; i < 44; i++) {
        skip(1);
        emit(((int)((seed >> 16) % 9) - 4) / 8.0f);
    }
    finish();
    vector("view_chain_noncontig.bin");
    draw(24+5, 1);
    finish();
    vector("view_expand_bwd.bin");
    draw(6+3*24, 1);
    finish();
    skip(8*12 + 24+12+8+6 + 8+6+14+16+9+6);
    vector("bmm_4d_partial_bcast.bin");
    draw(24+24+36, .8);
    finish();
    vector("reduce_max_tie.bin");
    const float tie[] = {1.5,3,3,2, -2,-2,-5,-2, 0,0,0,0, 2,3,5};
    for (int i = 0; i < 15; i++) emit(tie[i]);
    finish();
    vector("defect_max_neginf.bin");
    emit(1); emit(2); emit(-INFINITY); emit(-INFINITY);
    finish();
}
// Independent scalar definitions of the three smooth, irregular vector cases.
static void inputs(const char *path, float *x, size_t count) {
    FILE *f = fopen(path, "rb");
    if (!f || fread(x, sizeof *x, count, f) != count || fclose(f)) abort();
}
static void answers(const char *path, const double *y, size_t count) {
    vector(path);
    for (size_t i = 0; i < count; ++i) emit((float)y[i]);
    finish();
}
static void oracle(void) {
    float x[84];
    double chain[30] = {0}, expand[31] = {0}, product[85] = {0};
    inputs("view_chain_noncontig.bin", x, 29);
    for (int i = 0; i < 5; ++i) {
        int col = 1+2*i, j = 12 + col%3*4 + col/3;
        chain[1+i] = x[j];
        chain[0] += chain[1+i] * x[24+i];
        chain[6+j] = x[24+i];
    }
    answers("view_chain_noncontig.ref", chain, 30);
    inputs("view_expand_bwd.bin", x, 78);
    for (int i = 0; i < 24; ++i) {
        int j = i/12*3 + i%3;
        expand[1+i] = (double)x[j]*x[6+i] + x[30+i];
        expand[0] += expand[1+i]*x[54+i];
        expand[25+j] += (double)x[6+i]*x[54+i];
    }
    answers("view_expand_bwd.ref", expand, 31);
    inputs("bmm_4d_partial_bcast.bin", x, 84);
    for (int i = 0; i < 36; ++i) {
        double dy = x[48+i];
        for (int k = 0; k < 4; ++k) {
            int a = i/18*12 + k*3 + i/2%3, b = i/6%3*8 + k*2 + i%2;
            product[1+i] += (double)x[a]*x[24+b];
            product[37+a] += dy*x[24+b];
            product[61+b] += dy*x[a];
        }
        product[0] += product[1+i]*dy;
    }
    answers("bmm_4d_partial_bcast.ref", product, 85);
}
int main(void) {
    vectors();
    oracle();
    for (int large = 0; large <= 1; large++) {
        const char *size = large ? "large" : "cand";
        int b = large ? 16 : 7, m = large ? 128 : 33, k = large ? 128 : 65;
        int n = large ? 64 : 17, ov = large ? 80 : 40;
        begin("strided_view_bwd", size);
        draw(b*m*(3*k+2*ov), .5);
        finish();
        begin("broadcast_bwd", size);
        draw((b+1)*m*k, .5);
        draw(k, .3);
        finish();
        const char *names[] = {"bmm_contig", "bmm_strided", "bmm_bcast"};
        for (int i = 0; i < 3; i++) {
            begin(names[i], size);
            draw(b*m*k*(i ? 2 : 1), .5);
            draw((i == 2 ? 1 : b)*k*n, .4);
            draw(b*m*n, .5);
            finish();
        }
        begin("reduce", size);
        draw(b*m*k*2, .5);
        finish();
    }
    begin("train", "weights");
    seed = 77777;
    draw(72, .3); draw(8, .1); draw(13530, .05);
    finish();
    FILE *img = fopen("train-images-idx3-ubyte", "rb");
    FILE *lbl = fopen("train-labels-idx1-ubyte", "rb");
    if (!img || !lbl || fseek(img, 16, SEEK_SET) || fseek(lbl, 8, SEEK_SET)) abort();
    begin("train", "digits");
    for (int i = 0; i < 320*784; i++) {
        int pixel = fgetc(img);
        if (pixel < 0) abort();
        emit(pixel / 255.0f);
    }
    for (int i = 0; i < 320; i++) {
        int y = fgetc(lbl);
        if (y < 0 || y > 9) abort();
        for (int j = 0; j < 10; j++) emit(y == j);
    }
    finish();
    fclose(img);
    fclose(lbl);
}
