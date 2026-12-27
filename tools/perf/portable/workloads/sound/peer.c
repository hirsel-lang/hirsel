#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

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
#include <openssl/sha.h>
#include <math.h>
#include <immintrin.h>

#define MA_NO_DEVICE_IO
#define MA_NO_DECODING
#define MA_NO_ENCODING
#define MA_NO_RESOURCE_MANAGER
#define MA_NO_ENGINE
#define MA_NO_GENERATION
#define MINIAUDIO_IMPLEMENTATION
#include "third_party/miniaudio/miniaudio.h"

#if !defined(SCALAR) && (!defined(MA_SUPPORT_AVX2) || !defined(MA_SUPPORT_SSE2))
#error Enable miniaudio SSE2 and AVX2
#endif

enum { N = 240, T = 128, V = 64 };
typedef float Block[2*N];
static struct {
    float mono[V][N];
    Block stereo[V], bus[3];
    float ir[T][2];
} corpus;

static void check(int ok) {
    if (!ok) { fprintf(stderr, "invalid sound fixture or peer operation\n"); exit(1); }
}

static void file(const char *path, void *data, size_t size, int write) {
    FILE *f = fopen(path, write ? "wb" : "rb");
    check(f != NULL);
    if (write) check(fwrite(data, 1, size, f) == size);
    else check(fread(data, 1, size, f) == size && fgetc(f) == EOF);
    check(fclose(f) == 0);
}

static void generate(const char *ir) {
    int16_t taps[T][2];
    file(ir, taps, sizeof taps, 0);
    for (int k=0; k<T; ++k)
        for (int c=0; c<2; ++c) corpus.ir[k][c] = taps[k][c] / 32768.f;
    for (int v=0; v<V; ++v) {
        for (int i=0; i<N; ++i) {
            int a = (i*i*13 + i*(57+v) + v*113 + 1) % 4096;
            int b = (i*i*3 + i*(31+v) + v*79 + 9) % 2048;
            corpus.mono[v][i] = (2*a-4095) / 32768.f;
            corpus.stereo[v][2*i] = corpus.mono[v][i];
            corpus.stereo[v][2*i+1] = (2*b-2047) / 16384.f;
        }
        for (int bus=0; bus<3; ++bus)
            if (v < (int[]){1,16,64}[bus])
                for (int j=0; j<2*N; ++j) corpus.bus[bus][j] += corpus.stereo[v][j];
    }
    file("corpus", &corpus, sizeof corpus, 1);
}

static float history[V][N+T];
static void spatial(int v, float *dst) {
    float *x = history[v]+T;
    memcpy(x, corpus.mono[v], N*sizeof(float));
    const int side = v & 1;
#ifdef SCALAR
    for (int i=0; i<N; ++i) {
        float l=0, r=0;
        for (int k=0; k<T; ++k) {
            l += x[i-k]*corpus.ir[k][side];
            r += x[i-k]*corpus.ir[k][!side];
        }
        dst[2*i] += l*0.375f;
        dst[2*i+1] += r*0.375f;
    }
#else
    const __m256 gain = _mm256_set1_ps(0.375f);
    for (int i=0; i<N; i+=16) {
        __m256 l0=_mm256_setzero_ps(), r0=l0, l1=l0, r1=l0;
        for (int k=0; k<T; ++k) {
            __m256 a=_mm256_loadu_ps(x+i-k), b=_mm256_loadu_ps(x+i+8-k);
            __m256 l=_mm256_set1_ps(corpus.ir[k][side]), r=_mm256_set1_ps(corpus.ir[k][!side]);
            l0=_mm256_add_ps(l0,_mm256_mul_ps(a,l));
            r0=_mm256_add_ps(r0,_mm256_mul_ps(a,r));
            l1=_mm256_add_ps(l1,_mm256_mul_ps(b,l));
            r1=_mm256_add_ps(r1,_mm256_mul_ps(b,r));
        }
        for (int j=0; j<2; ++j) {
            __m256 l=_mm256_mul_ps(j?l1:l0,gain), r=_mm256_mul_ps(j?r1:r0,gain);
            __m256 lo=_mm256_unpacklo_ps(l,r), hi=_mm256_unpackhi_ps(l,r);
            float *p=dst+2*i+16*j;
            _mm256_storeu_ps(p,_mm256_add_ps(_mm256_loadu_ps(p),_mm256_permute2f128_ps(lo,hi,0x20)));
            _mm256_storeu_ps(p+8,_mm256_add_ps(_mm256_loadu_ps(p+8),_mm256_permute2f128_ps(lo,hi,0x31)));
        }
    }
#endif
    memcpy(history[v], x+N-T, T*sizeof(float));
}

static const unsigned lengths[12] = {1116,1188,1277,1356,1139,1211,1300,1379,556,441,579,464};
static float delay[12][2048], damp[8];
static unsigned tick;
static void reverb(float *dst) {
    for (int i=0; i<N; ++i,++tick) {
        float input=(dst[2*i]+dst[2*i+1])*0.25f, old[8];
        unsigned t=tick&2047;
        for (int j=0; j<8; ++j) old[j]=delay[j][(tick-lengths[j])&2047];
#ifdef SCALAR
        for (int j=0; j<8; ++j) {
            damp[j]=old[j]*0.8f+damp[j]*0.2f;
            delay[j][t]=input+damp[j]*0.96f;
        }
#else
        __m256 d=_mm256_add_ps(_mm256_mul_ps(_mm256_loadu_ps(old),_mm256_set1_ps(0.8f)),
                               _mm256_mul_ps(_mm256_loadu_ps(damp),_mm256_set1_ps(0.2f)));
        _mm256_storeu_ps(damp,d);
        float next[8];
        _mm256_storeu_ps(next,_mm256_add_ps(_mm256_set1_ps(input),_mm256_mul_ps(d,_mm256_set1_ps(0.96f))));
        for (int j=0; j<8; ++j) delay[j][t]=next[j];
#endif
        for (int c=0; c<2; ++c) {
            float wet=0;
            for (int j=0; j<4; ++j) wet+=old[c*4+j];
            for (int j=8+2*c; j<10+2*c; ++j) {
                float prev=delay[j][(tick-lengths[j])&2047];
                delay[j][t]=wet+prev*0.5f;
                wet=prev-wet;
            }
            dst[2*i+c]+=wet*0.375f;
        }
    }
}

enum Kernel { VOICE, MIX, FILTER, HRTF, REVERB, GRAPH, PITCH };
static ma_biquad filters[V];
static ma_channel_converter stereo;
static ma_panner pans[2];
static ma_linear_resampler pitch;

static void setup(int voices) {
    ma_channel_converter_config cc=ma_channel_converter_config_init(ma_format_f32,1,NULL,2,NULL,ma_channel_mix_mode_simple);
    check(ma_channel_converter_init(&cc,NULL,&stereo)==MA_SUCCESS);
    float angle=2.f*3.14159265358979323846f*300.f/48000.f;
    float scale=1.f/(1.f+sinf(angle)*0.7071067811865475244f);
    float b=(1.f-cosf(angle))*0.5f*scale;
    ma_biquad_config low=ma_biquad_config_init(ma_format_f32,1,b,b*2,b,1,-2*cosf(angle)*scale,
                                              (1.f-sinf(angle)*0.7071067811865475244f)*scale);
    for (int v=0; v<voices; ++v) check(ma_biquad_init(&low,NULL,filters+v)==MA_SUCCESS);
    for (int c=0;c<2;++c) {
        ma_panner_config cfg=ma_panner_config_init(ma_format_f32,2);
        cfg.mode=ma_pan_mode_balance;
        cfg.pan=c ? -0.25f : 0.25f;
        check(ma_panner_init(&cfg,pans+c)==MA_SUCCESS);
    }
    ma_linear_resampler_config cfg=ma_linear_resampler_config_init(ma_format_f32,2,48000,96000);
    cfg.lpfOrder=0;
    check(ma_linear_resampler_init(&cfg,NULL,&pitch)==MA_SUCCESS);
    float zero[2]={0}, out[2];
    ma_uint64 in=1, n=1;
    check(ma_linear_resampler_process_pcm_frames(&pitch,zero,&in,out,&n)==MA_SUCCESS && n==1 && in==1);
}

static void render(enum Kernel k, Block *blocks, int rounds, int voices) {
    Block tmp, mix;
    for (int i=0; i<rounds; ++i) {
        float *dst=blocks[i];
        if (k==REVERB) { reverb(dst); continue; }
        if (k==GRAPH || k==PITCH) {
            int frames=k==GRAPH ? N : N/2;
            float *bus=k==GRAPH ? dst : mix;
            for (int v=0; v<voices; ++v) {
                float *out=v ? tmp : bus;
                const float *src=corpus.stereo[v]+(k==PITCH ? (i%2)*N : 0);
                check(ma_panner_process_pcm_frames(&pans[v%2],out,src,frames)==MA_SUCCESS);
                if (v) check(ma_mix_pcm_frames_f32(bus,out,frames,2,0.75f)==MA_SUCCESS);
                else ma_apply_volume_factor_pcm_frames_f32(bus,frames,2,0.75f);
            }
            if (k==PITCH) {
                ma_uint64 in=N/2, n=N;
                check(ma_linear_resampler_process_pcm_frames(&pitch,mix,&in,dst,&n)==MA_SUCCESS && in==N/2 && n==N);
            }
            continue;
        }
        for (int v=0; v<voices; ++v) {
            if (k==HRTF) { spatial(v,dst); continue; }
            const float *src=corpus.mono[v];
            float filtered[N];
            if (k==FILTER) {
                check(ma_biquad_process_pcm_frames(filters+v,filtered,src,N)==MA_SUCCESS);
                src=filtered;
            }
            float *out=k==MIX ? tmp : blocks[i*voices+v];
            check(ma_channel_converter_process_pcm_frames(&stereo,out,src,N)==MA_SUCCESS);
            if (k==MIX) check(ma_mix_pcm_frames_f32(dst,out,N,2,0.1875f)==MA_SUCCESS);
            else ma_apply_volume_factor_pcm_frames_f32(out,N,2,0.1875f);
        }
    }
}

static uint64_t now(void) {
    struct timespec t;
    check(clock_gettime(CLOCK_MONOTONIC,&t)==0);
    return t.tv_sec*1000000000ull+t.tv_nsec;
}
static void digest(const void *p, size_t n, char *out) {
    unsigned char hash[32];
    SHA256(p,n,hash);
    for (int i=0; i<32; ++i) sprintf(out+2*i,"%02x",hash[i]);
}

int main(int argc, char **argv) {
    if (argc==3 && !strcmp(argv[1],"generate")) { generate(argv[2]); return 0; }
    check(argc>=4 && argc<=7);
    const char *names[]={"voice","mix","filter","hrtf","reverb","graph","pitch"};
    int k=0;
    while (k<=PITCH && strcmp(argv[1],names[k])) ++k;
    check(k<=PITCH);
    int voices=atoi(argv[2]), rounds=atoi(argv[3]);
    check((voices==1 || voices==16 || voices==64) && rounds>0 && rounds<=8192);
    int count=rounds*((k==VOICE || k==FILTER) ? voices : 1);
    check(count<=8192);
    if (argc==7) check(chdir(argv[6])==0);
    file("corpus",&corpus,sizeof corpus,0);
    setup(voices);
    size_t bytes=count*sizeof(Block);
    Block *blocks=calloc(count,sizeof(Block));
    check(blocks!=NULL);
    if (k==REVERB) for (int i=0;i<rounds;++i)
        memcpy(blocks[i],corpus.bus[voices==1 ? 0 : voices==16 ? 1 : 2],sizeof(Block));
    else for (size_t j=0; j<bytes; j+=4096) ((volatile unsigned char *)blocks)[j]=0;
    char path[80], hash[65], input[65];
    snprintf(path,sizeof path,"%s-%d.gold",names[k],voices);
    int fifo=argc>=6 && perf_fifo_ready(argv[4],argv[5]);
    if (fifo) check(perf_toggle(argv[4],argv[5],"enable\n")==0);
    uint64_t start=now();
    render(k,blocks,rounds,voices);
    uint64_t ns=now()-start;
    if (fifo) check(perf_toggle(argv[4],argv[5],"disable\n")==0);
    if (argc==5 && !strcmp(argv[4],"gold")) { file(path,blocks,bytes,1); return 0; }
    Block *gold=malloc(bytes);
    check(gold!=NULL);
    file(path,gold,bytes,0);
    check(memcmp(blocks,gold,bytes)==0);
    digest(blocks,bytes,hash);
    digest(&corpus,sizeof corpus,input);
    printf("{\"units\":%d,\"bytes\":%zu,\"input\":\"%s\",\"sha256\":\"%s\",\"kernel_ns\":%llu}\n",
           rounds*N*(k==REVERB ? 1 : voices),bytes,input,hash,(unsigned long long)ns);
    return 0;
}
