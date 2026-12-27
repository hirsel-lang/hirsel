#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include "third_party/scipy/signal.h"
static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;

    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec*1000000000ull+t.tv_nsec;
}

static uint64_t hash(const unsigned char *p, size_t n) {
    uint64_t h = 14695981039346656037ull;
    for (size_t i=0; i<n; i++) h = (h^p[i])*1099511628211ull;
    return h;
}

static double i0(double z) {
    double term = 1, sum = 1;
    for (int k = 1; k < 32; ++k) {
        term *= z / (k*k);
        sum += term;
        if (term < sum*1e-17) break;
    }
    return sum;
}

static double *resample(const double *x, int n, int up, int down) {
    int scale = up > down ? up : down;
    int radius = 10*scale;
    int width = 2*radius/up + 1;
    int count = (n*up + down-1)/down;
    for (int i = 0; i < n; ++i) if (!isfinite(x[i])) abort();
    double *h = malloc((radius+1)*sizeof(double));
    double *phases = calloc(width*up, sizeof(double));
    double *out = malloc(count*sizeof(double));
    double sum = 0;
    for (int i = 0; i <= radius; ++i) {
        double a = (double)i/radius, w = M_PI*((double)i/scale);
        h[i] = (i ? sin(w)/w : 1)*i0(6.25*(1-a*a));
        sum += i ? 2*h[i] : h[i];
    }
    for (int i = 0; i <= 2*radius; ++i)
        phases[i%up*width + width-1-i/up] = h[abs(radius-i)]*(up/sum);
    upfirdn(x, n, phases, width, up, down, radius, out, count);
    free(phases);
    free(h);
    return out;
}

static void decode(const int16_t *restrict raw, double *restrict out, int n) {
    for (int i = 0; i < n; ++i) out[i] = raw[i]*(1./32768);
}

#ifdef __AVX2__
typedef __m256d Reals;
#define REAL(op) _mm256_##op##_pd
#define CODES _mm256_cvtpd_epi32
#define PACK(c) _mm_packs_epi32(c[0], c[1])
#else
typedef __m128d Reals;
#define REAL(op) _mm_##op##_pd
#define CODES _mm_cvtpd_epi32
#define PACK(c) _mm_packs_epi32(_mm_unpacklo_epi64(c[0], c[1]), _mm_unpacklo_epi64(c[2], c[3]))
#endif

static void encode(const double *restrict x, int16_t *restrict out, int n) {
    enum { lanes = sizeof(Reals)/8 };
    const double gain = 1.125 * 32768.;
    const Reals lo = REAL(set1)(-32768.), hi = REAL(set1)(32767.), factor = REAL(set1)(gain);
    Reals invalid = REAL(setzero)();
    int i = 0;
    for (; i+8 <= n; i += 8) {
        __m128i codes[8/lanes];
        for (int j = 0; j < 8/lanes; ++j) {
            Reals v = REAL(loadu)(x + i + j*lanes);
            invalid = REAL(or)(invalid, REAL(sub)(v, v));
            v = REAL(min)(hi, REAL(max)(lo, REAL(mul)(v, factor)));
            codes[j] = CODES(v);
        }
        _mm_storeu_si128((__m128i *)(out+i), PACK(codes));
    }
    double bad[lanes];
    REAL(storeu)(bad, invalid);
    for (int j = 0; j < lanes; ++j) if (bad[j] != 0) abort();
    for (; i < n; ++i) {
        if (!isfinite(x[i])) abort();
        double v = x[i]*gain;
        out[i] = (int16_t)nearbyint(v < -32768 ? -32768 : v > 32767 ? 32767 : v);
    }
}

static int16_t raw[96000];
static double samples[96000], gold[96000], output[96000];

static int generate(int hz, int ch, int impulses) {
    uint32_t s = 0xdec2701;
    if (impulses) {
        int q = hz == 44100 ? 147 : 3;
        for (int j = 0; j < q; ++j) raw[100 + j*149] = 16384;
    } else {
        for (int i = 0; i < hz*ch; ++i) {
            s = s*1664525u + 1013904223u;
            raw[i] = (int16_t)(s >> 16);
        }
    }
    return fwrite(raw, 2, hz*ch, stdout) != (size_t)hz*ch;
}

static int load(const char *path, void *data, size_t n) {
    FILE *f = fopen(path, "rb");
    return !f || fread(data,1,n,f)!=n || fgetc(f)!=EOF || fclose(f);
}

int main(int argc, char **argv) {
    if (argc == 5 && !strcmp(argv[1], "generate"))
        return generate(atoi(argv[2]),atoi(argv[3]),atoi(argv[4]));
    if (argc!=5 && argc!=8) return 2;
    char op[16];
    int rate, channels;
    if (sscanf(argv[1], "%15[a-z]-%d-%d",op,&rate,&channels)!=3 ||
        (channels!=1 && channels!=2) || (rate!=44 && rate!=48)) return 2;
    int hz = rate==44 ? 44100 : 48000, n = hz*channels;
    int up = rate==44 ? 160 : 1, down = rate==44 ? 147 : 3;
    int fir = !strcmp(op,"fir"), enc = !strcmp(op,"encode"), dec = !strcmp(op,"decode");
    if (!fir && !enc && !dec && strcmp(op,"biquad")) return 2;
    int frames = fir ? hz*up/down : hz;
    int count = frames*channels;
    size_t size = count*(enc ? 2 : 8);
    int reps = atoi(argv[3]);
    if (reps<1 || load(argv[2],raw,n*2) || load(argv[4],gold,size)) return 2;
    decode(raw,samples,n);
    const double sos[] = {0.03125,0.0625,0.03125,1,-1.375,0.5};
    void *result[2] = {NULL,NULL};
    int window = argc==8 && perf_fifo_ready(argv[6],argv[7]);
    if (window && perf_toggle(argv[6],argv[7],"enable\n")) return 1;
    uint64_t start = now();
    for (int r = 0; r < reps; ++r) {
        if (enc || dec) {
            void *next = malloc(size);
            if (enc) encode(samples,next,n);
            else decode(raw,next,n);
            free(result[0]);
            result[0] = next;
        } else for (int c = 0; c < channels; ++c) {
            const double *x = samples + c*hz;
            double *next;
            if (fir) next = resample(x,hz,up,down);
            else {
                next = malloc(hz*sizeof(double));
                sosfilt(x,next,hz,sos);
            }
            free(result[c]);
            result[c] = next;
        }
    }
    uint64_t ns = now()-start;
    if (window && perf_toggle(argv[6],argv[7],"disable\n")) return 1;
    if (enc || dec) memcpy(output,result[0],size);
    else for (int c = 0; c < channels; ++c)
        memcpy(output+c*frames,result[c],frames*sizeof(double));
    free(result[0]);
    free(result[1]);
    double worst = 0;
    if (enc || dec) {
        if (memcmp(output,gold,size)) return 1;
    } else for (int i = 0; i < count; ++i) {
        double delta = fabs(output[i]-gold[i]);
        if (!(delta <= 2e-14)) {
            fprintf(stderr,"%s sample %d error %.17g\n",argv[1],i,delta);
            return 1;
        }
        if (delta>worst) worst = delta;
    }
    if (argc==8 && !strcmp(argv[5],"--save"))
        return fwrite(output,1,size,stdout)!=size;
    printf("{\"units\":%lld,\"bytes\":%zu,\"input\":\"%016llx\",\"oracle\":\"%016llx\","
           "\"actual\":\"%016llx\",\"max_error\":%.17g,\"kernel_ns\":%llu}\n",
           (long long)n*reps,size,(unsigned long long)hash((void*)raw,n*2),
           (unsigned long long)hash((void*)gold,size),(unsigned long long)hash((void*)output,size),
           worst,(unsigned long long)ns);
    return 0;
}
