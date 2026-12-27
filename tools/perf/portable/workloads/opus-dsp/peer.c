#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include "modes.c"
#include "pitch.h"
#include "celt.h"
#include "celt_lpc.h"
#include "resampler_private.h"
/* Keep the private collapse-mask operation in the measured decoder. */
#include "vq.c"

enum { FRAMES = 8, BANDS = 256, WIDTH = 2048, PACKET = 1024 };
typedef struct {
    float x[WIDTH], lpc[16];
    int16_t pcm[320];
    uint8_t nk[BANDS][2];
    uint32_t size;
    unsigned char data[PACKET];
} Frame;
static Frame frames[FRAMES];

static uint32_t seed = 0x0c3117;
static uint32_t next(void) {
    seed = seed * 1664525u + 1013904223u;
    return seed >> 8;
}

static void put(FILE *f, const void *p, size_t n) {
    if (fwrite(p, 1, n, f) != n) exit(1);
}

static void generate(FILE *f) {
    static const int dims[] = {2,4,6,8,12,16,24,32};
    static const int caps[] = {32,24,16,12,9,7,6,5};
    put(f, window120, sizeof window120);
    put(f, fft_twiddles48000_960, sizeof fft_twiddles48000_960);
    put(f, mdct_twiddles960, sizeof mdct_twiddles960);
    for (int s=0; s<4; s++) {
        const kiss_fft_state *st = mode48000_960_120.mdct.kfft[s];
        put(f, &st->scale, 4);
        put(f, st->bitrev, 2*st->nfft);
    }
    put(f, silk_resampler_frac_FIR_12, sizeof silk_resampler_frac_FIR_12);
    for (int j=0; j<FRAMES; j++) {
        Frame *a = &frames[j];
        for (int i=0; i<WIDTH; i++) {
            int signal = (int)(next() & 65535) - 32768;
            if (i<320) a->pcm[i] = signal;
            a->x[i] = signal / 131072.f + (i>=91 ? .625f*a->x[i-91] : 0);
        }
        for (int i=0; i<16; i++) a->lpc[i] = ((int)(next()&255) - 128)/4096.f;
        ec_enc e;
        ec_enc_init(&e, a->data, PACKET);
        for (int i=0; i<BANDS; i++) {
            int b = next()%8;
            int n = a->nk[i][0] = dims[b];
            int k = a->nk[i][1] = 1 + next()%caps[b];
            float band[32];
            int iy[35];
            memcpy(band, a->x + next()%(WIDTH-32), n*sizeof(float));
            op_pvq_search_c(band, iy, k, n, 0);
            encode_pulses(iy, n, k, &e);
        }
        a->size = (ec_tell(&e)+7)/8;
        if (a->size>PACKET) exit(1);
        ec_enc_shrink(&e, a->size);
        ec_enc_done(&e);
        if (e.error) exit(1);
    }
    put(f, frames, sizeof frames);
}

static int *pulses(Frame *a, int *out) {
    ec_dec d;
    ec_dec_init(&d, a->data, a->size);
    for (int i=0; i<BANDS; i++) {
        int n = a->nk[i][0], k = a->nk[i][1];
        float energy = decode_pulses(out, n, k, &d);
        unsigned mask = extract_collapse_mask(out, n, n%4 ? 2 : 4);
        out += n;
        *out++ = (int)energy;
        *out++ = mask;
    }
    if (d.error) exit(1);
    uint32_t state[] = {d.storage,d.end_offs,d.end_window,d.nend_bits,d.nbits_total,
                        d.offs,d.rng,d.val,d.ext,d.rem,d.error};
    memcpy(out, state, sizeof state);
    return out + sizeof state/4;
}

enum Kernel { MDCT, PITCH, COMB, LPC, SILK, PVQ };
static const char *names[] = {"mdct","pitch","comb","lpc","silk","pvq"};
static const int units[] = {1800, 256, 960, 960, 960, BANDS};

static size_t run(enum Kernel row, void *output) {
    float *out = output;
    int *iy = output;
    int16_t *pcm = output;
    silk_resampler_state_struct silk;
    if (row==SILK && silk_resampler_init(&silk,16000,48000,0)) exit(1);
    for (int j=0; j<FRAMES; j++) {
        Frame *a = &frames[j];
        float *x = a->x+256;
        switch (row) {
        case MDCT:
            for (int s=0; s<4; s++) {
                int n = 960>>s, stride = 1<<s;
                float freq[960];
                const mdct_lookup *l = &mode48000_960_120.mdct;
                clt_mdct_forward(l, x, freq, window120, 120, s, stride, 0);
                for (int i=0; i<n; i++) *out++ = freq[i*stride];
                memcpy(out, a->x, 60*sizeof(float));
                clt_mdct_backward(l, freq, out, window120, 120, s, stride, 0);
                out += n+60;
            }
            break;
        case PITCH:
            celt_pitch_xcorr(x, a->x, out, 480, 256, 0);
            out += 256;
            break;
        case COMB:
            comb_filter(out, x, 107, 91, 960, .375f, .625f, 1, 0, window120, 120, 0);
            out += 960;
            break;
        case LPC: {
            float mem[16];
            memcpy(mem, a->x, sizeof mem);
            celt_fir(x, a->lpc, out, 960, 16, 0);
            celt_iir(out, a->lpc, out+960, 960, 16, mem, 0);
            out += 1920;
            memcpy(out, mem, sizeof mem);
            out += 16;
            break;
        }
        case SILK:
            if (silk_resampler(&silk, pcm, a->pcm, 320)) exit(1);
            pcm += 960;
            break;
        case PVQ:
            iy = pulses(a, iy);
            break;
        }
    }
    if (row==SILK) {
        memcpy(pcm, silk.sIIR, 24);
        memcpy(pcm+12, silk.sFIR.i16, 16);
        memcpy(pcm+20, silk.delayBuf, 14);
        return (pcm+27-(int16_t *)output)*2;
    }
    if (row==PVQ) return (iy-(int *)output)*4;
    return (out-(float *)output)*4;
}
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

static unsigned char input[131072];
static float gold[FRAMES*BANDS*36];

int main(int argc, char **argv) {
    if (argc==3 && !strcmp(argv[1],"generate")) {
        FILE *f = fopen(argv[2],"wb");
        if (!f) return 1;
        generate(f);
        return fclose(f)!=0;
    }
    if (argc!=5 && argc!=8) return 2;
    int row = 0;
    while (row<=PVQ && strcmp(argv[1],names[row])) row++;
    int reps = atoi(argv[3]);
    if (row>PVQ || reps<0) return 2;
    FILE *f = fopen(argv[2],"rb");
    if (!f) return 1;
    size_t len = fread(input,1,sizeof input,f);
    if (len!=13432+sizeof frames || fclose(f)) return 1;
    memcpy(frames, input+len-sizeof frames, sizeof frames);
    float *result = calloc(1,sizeof gold);
    if (!result) return 1;
    int window = argc==8 && perf_fifo_ready(argv[6],argv[7]);
    if (window && perf_toggle(argv[6],argv[7],"enable\n")) return 1;
    uint64_t start = now();
    size_t bytes = 0;
    for (int i=0; i<(reps ? reps : 1); i++) bytes = run(row,result);
    uint64_t elapsed = now()-start;
    if (window && perf_toggle(argv[6],argv[7],"disable\n")) return 1;
    if (!reps) {
        f = fopen(argv[4],"wb");
        if (!f) return 1;
        put(f,result,bytes);
        return fclose(f)!=0;
    }
    f = fopen(argv[4],"rb");
    if (!f || fread(gold,1,sizeof gold,f)!=bytes || fclose(f)) return 1;
    float worst = 0;
#ifdef NATIVE
    if (row<SILK) {
        const float bound[] = {0x1p-19f, 0x1p-16f, 0x1p-21f, 0x1p-20f};
        for (size_t i=0; i<bytes/4; i++) {
            float error = fabsf(result[i]-gold[i]);
            if (!(error <= bound[row])) {
                fprintf(stderr,"%s[%zu] %g vs %g (error %g)\n",names[row],i,result[i],gold[i],error);
                return 1;
            }
            if (error>worst) worst = error;
        }
    } else
#endif
    if (memcmp(result,gold,bytes)) return 1;
    printf("{\"units\":%lld,\"bytes\":%zu,\"input\":\"%016llx\",\"oracle\":\"%016llx\","
           "\"actual\":\"%016llx\",\"max_error\":%.9g,\"kernel_ns\":%llu}\n",
           (long long)reps*FRAMES*units[row],bytes,(unsigned long long)hash(input,len),
           (unsigned long long)hash((void *)gold,bytes),(unsigned long long)hash((void *)result,bytes),
           worst,(unsigned long long)elapsed);
}
