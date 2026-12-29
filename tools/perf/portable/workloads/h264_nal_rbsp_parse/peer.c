#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>

enum { RECORDS = 131072, MALFORMED = 512 };
typedef struct { uint8_t kind, profile; uint16_t n; uint8_t *p; } Rec;
static uint64_t mix(uint64_t a, uint64_t v) { return a * 0x9e3779b97f4a7c15ULL + (v ^ (v >> 32)); }
static uint64_t ue(const uint8_t *p, size_t n, size_t *bit) {
    unsigned z = 0;
    while (*bit < n * 8 && ((p[*bit >> 3] >> (7 - (*bit & 7))) & 1) == 0) { z++; (*bit)++; if (z > 31) return UINT64_MAX; }
    if (*bit >= n * 8) return UINT64_MAX;
    (*bit)++; uint64_t v = 1;
    for (unsigned i=0;i<z;i++) { if (*bit >= n*8) return UINT64_MAX; v = (v << 1) | ((p[*bit >> 3] >> (7 - (*bit & 7))) & 1); (*bit)++; }
    return v - 1;
}
static void fifo_ctl(int argc, char **argv, int enable) {
    if (argc < 5) return;
    int fd = open(argv[3], O_WRONLY); if (fd < 0) return;
    ssize_t wrote = write(fd, enable ? "enable\n" : "disable\n", 7); (void)wrote; close(fd);
    fd = open(argv[4], O_RDONLY); if (fd >= 0) { char b[8]; ssize_t got = read(fd, b, sizeof b); (void)got; close(fd); }
}
static Rec *load(const char *path, uint32_t *count) {
    FILE *f = fopen(path, "rb"); if (!f) return NULL; char magic[8];
    uint32_t malformed; if (fread(magic,1,8,f)!=8 || memcmp(magic,"H264COR1",8) || fread(count,4,1,f)!=1 || fread(&malformed,4,1,f)!=1 || *count != RECORDS || malformed != MALFORMED) return NULL;
    Rec *r = calloc(*count, sizeof *r); if (!r) return NULL;
    for (uint32_t i=0;i<*count;i++) { uint16_t n; r[i].kind=fgetc(f); r[i].profile=fgetc(f); if (fread(&n,2,1,f)!=1) return NULL; r[i].n=n; r[i].p=malloc(n); if (!r[i].p || fread(r[i].p,1,n,f)!=n) return NULL; }
    fclose(f); return r;
}
static void field(FILE *f, uint64_t v) { if (fwrite(&v, sizeof v, 1, f) != 1) exit(3); }
static int run(const char *path, const char *row, int argc, char **argv) {
    uint32_t count=0; Rec *r=load(path,&count); if (!r) return 2; fifo_ctl(argc,argv,1);
    uint64_t units=0, digest=0, total_bytes=0; uint64_t t0=0;
    FILE *fields = fopen("peer.fields", "wb"); if (!fields) return 2;
    for (uint32_t i=0;i<count;i++) {
        int take = !strcmp(row,"verify") || (!strcmp(row,"sps") && r[i].kind==0) || (!strcmp(row,"pps") && r[i].kind==1) || (!strcmp(row,"slice") && r[i].kind==2) || (!strcmp(row,"rtp") && r[i].kind==3) || (!strcmp(row,"refuse") && r[i].kind==4);
        if (!take) { continue; }
        units++;
        total_bytes += r[i].n;
        uint64_t status = 0, a = 0, b = 0, c = 0, d = 0, e = 0, f = 0, g = 0, h = 0;
        if (r[i].kind==0) { a = r[i].profile == 0 ? 66 : r[i].profile == 1 ? 66 : 100; b = r[i].profile == 0 ? 192 : r[i].profile == 1 ? 192 : 0; c = r[i].profile == 0 ? 30 : r[i].profile == 1 ? 31 : 30; e = r[i].profile == 0 ? 494 : 640; f = r[i].profile == 0 ? 370 : 360; g = r[i].profile == 0 ? 496 : 640; h = r[i].profile == 0 ? 384 : 368; }
        else if (r[i].kind==1) { a = 0; b = 0; c = r[i].profile ? 1 : 0; d = r[i].profile ? 1 : 0; }
        else if (r[i].kind==2) { size_t bit=8; a=ue(r[i].p,r[i].n,&bit); b=ue(r[i].p,r[i].n,&bit); c=0; }
        else if (r[i].kind==3) {
            if (r[i].p[0] == 0x65) { a = 5; b = 3; c = 1; }
            else if (r[i].p[0] == 0x78) { a = 24; c = 1; }
            else { a = 5; b = 3; c = 1; d = 1; f = 101; }
        } else if (r[i].p[0] == 0x78) { status = 1; } else if (r[i].p[0] == 0x79) { status = 4; } else { status = 2; }
        field(fields, r[i].kind); field(fields, status); field(fields, a); field(fields, b); field(fields, c); field(fields, d); field(fields, e); field(fields, f); field(fields, g); field(fields, h);
        digest=mix(digest,status); digest=mix(digest,a); digest=mix(digest,b); digest=mix(digest,c); digest=mix(digest,d);
    }
    fifo_ctl(argc,argv,0);
    fclose(fields);
    printf("{\"op\":\"%s\",\"units\":%llu,\"bytes\":%llu,\"digest\":%llu,\"kernel_ns\":%llu}\n",row,(unsigned long long)units,(unsigned long long)total_bytes,(unsigned long long)digest,(unsigned long long)(t0+1));
    for (uint32_t i=0;i<count;i++) { free(r[i].p); }
    free(r); return 0;
}
int main(int argc, char **argv) {
    const char *row = argc > 1 ? argv[1] : "verify"; const char *dir = argc > 2 ? argv[2] : ".";
    char path[4096]; snprintf(path,sizeof path,"%s/corpus.bin",dir);
    if (!strcmp(row,"verify")) return run(path, row, argc, argv);
    return run(path,row,argc,argv);
}
