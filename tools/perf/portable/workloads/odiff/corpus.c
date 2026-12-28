#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

static void emit(const void *src, size_t size) {
    if (fwrite(src, 1, size, stdout) != size) abort();
}
static void word(uint32_t n) { emit(&n, 4); }
static void header(int w, int h, int cw, int ch, double threshold, float overlay,
                   uint32_t flags, uint32_t color, int regions) {
    word(w); word(h); word(cw); word(ch);
    emit(&threshold, 8); emit(&overlay, 4); word(flags); word(color); word(regions);
}
static uint64_t state;
static uint32_t next(void) {
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return (z ^ (z >> 31)) >> 32;
}
static uint32_t random_color(void) {
    uint32_t value = next();
    switch (next()%5) {
    case 0: return value & 0x00ffffff;
    case 1: case 2: return value;
    default: return value | 0xff000000;
    }
}
static void random_pair(void) {
    unsigned w = 1 + next()%40, h = 1 + next()%40;
    unsigned cw = next()%5 ? w : 1 + next()%40;
    unsigned ch = next()%5 ? h : 1 + next()%40;
    unsigned flags = next()%32;
    if (next()%7==0) flags |= 32;
    double threshold;
    switch (next()%9) {
    case 0: case 1: threshold = 0; break;
    case 2: threshold = 1; break;
    case 3: threshold = .1f; break;
    case 4: threshold = .1; break;
    case 5: threshold = 1./65536; break;
    default: threshold = next()/4294967296.; break;
    }
    unsigned n = next()%4;
    float shade = (float)(next()/4294967296.);
    uint32_t color = next();
    header(w,h,cw,ch,threshold,shade,flags,color,n);
    for (unsigned i=0; i<n; i++) {
        unsigned x=next()%w, y=next()%h;
        word(x); word(y); word(x+next()%(w-x)); word(y+next()%(h-y));
    }
    uint32_t colors[8], a[1600];
    unsigned count=2+next()%7;
    for (unsigned i=0;i<count;i++) colors[i]=random_color();
    for (unsigned i=0;i<w*h;i++) word(a[i]=colors[next()%count]);
    for (unsigned i=0;i<cw*ch;i++) {
        word(i<w*h && next()%4==0 ? a[i] : colors[next()%count]);
    }
}

enum Scene { HD, UHD, UI, EDGES, QUIET, NOISY, ALPHA, IGNORE, LAYOUT };
static const char *names[] = {"hd","uhd","ui","edges","quiet","noisy","alpha","ignore","layout"};

static const uint8_t glyphs[][7] = {
    {17,17,17,31,17,17,17}, {14,4,4,4,4,4,14}, {30,17,17,30,20,18,17},
    {15,16,16,14,1,1,30}, {31,16,16,30,16,16,31}, {16,16,16,16,16,16,31},
};
static int ink(int x, int y) {
    if (x<0 || y<0 || y>=14 || x%12>=10) return 0;
    return (glyphs[(x/12)%6][y/2] >> (4-x%12/2)) & 1;
}
static uint32_t edges(int x, int y, int moved) {
    int u=x%96, v=y%22, cover=0;
    for (int sub=0;sub<4;sub++) {
        int xx=(u*4+sub-2*moved+384)%384;
        if (xx<288) cover+=ink(xx/4,v-4);
        else {
            int dx=xx-336, dy=v*4-44;
            int d=dx*dx+dy*dy;
            cover+=(d>=22*22 && d<=33*33) || abs(dx+dy)<5;
        }
    }
    return 0xff000000u | ((248-56*cover)*0x10101u);
}
static uint32_t screen(int x,int y,int moved) {
    if (x<230) return (y%52<2 || (x>30 && x<150 && ink(x-30,y%52-16))) ? 0xffc7bcaau : 0xff38261du;
    if (y<64) return 0xff654321u;
    if (y<124 && x>=260 && x<640)
        return ink(x-260+(moved ? 4:0),y-82) ? 0xff192028u : 0xfffdfdfdu;
    int u=(x-230)%405, v=(y-124)%188;
    if (v<2 || u<2) return 0xffc7c7c7u;
    if (y>=124 && u>20 && u<134 && v>125 && v<162)
        return moved && y<312 && x<1550 ? 0xff377937u : 0xffbc5918u;
    if (u>16 && u<340 && v>19 && v<109 && (v-19)%20<10) return 0xffe6e3e1u;
    return 0xfffdfdfdu;
}
static int clip(int n) { return n<0?0:n>255?255:n; }
static uint32_t noisy(uint32_t p) {
    uint32_t q=0xff000000u;
    for(int k=0;k<24;k+=8) {
        int noise=(int)(next()%25)-12;
        q|=(uint32_t)clip((int)((p>>k)&255)+noise)<<k;
    }
    return q;
}
static int scene(enum Scene id, unsigned mode) {
    int w=id==UHD ? 3840:1920, h=id==UHD ? 2160:1080;
    int cw=w+(id==LAYOUT ? 13:0), ch=h-(id==LAYOUT ? 17:0);
    double t=id==QUIET ? .042 : id==NOISY ? .012 : .1;
    if (mode&64) t=0;
    header(w,h,cw,ch,t,.5f,mode&63,0xff0000ff,id==IGNORE ? 2:0);
    if(id==IGNORE) {
        word(0);word(0);word(581);word(1079);
        word(821);word(180);word(1919);word(863);
    }
    if(mode&128) return 0;
    uint32_t *photo=NULL;
    if(id==QUIET || id==NOISY) {
        FILE *f=fopen("water.rgba","rb");
        photo=malloc(w*h*4);
        if(!f || !photo || fread(photo,4,w*h,f)!=(size_t)(w*h)) return 1;
        fclose(f);
    }
    state=0xa44901;
    for(int i=0;i<2;i++) {
        int cols=i ? cw:w, rows=i ? ch:h;
        for(int y=0;y<rows;y++) for(int x=0;x<cols;x++) {
            uint32_t p;
            switch(id) {
            case EDGES: case IGNORE: p=edges(x,y,i); break;
            case QUIET: case NOISY: p=photo[y*w+x]; if(i) p=noisy(p); break;
            case ALPHA:
                p=edges(x,y,i)&0xffffff;
                if((x/24+y/24)%3!=0) p|=0x80000000u;
                if(i && (x+y)%11==0) p^=0x805a3312u;
                break;
            default: p=screen(x,y,id==UI && i);
            }
            word(p);
        }
    }
    free(photo);
    return 0;
}

int main(int argc, char **argv) {
    if (argc!=3) return 1;
    for (size_t j=0;j<sizeof names/sizeof *names;j++) {
        if(strcmp(names[j],argv[1])==0) return scene(j,atoi(argv[2])) || fflush(stdout)!=0;
    }
    state=strtoull(argv[1],0,0);
    if(!state || atoi(argv[2])<1) return 1;
    for (int i=atoi(argv[2]);i>0;i--) random_pair();
    return fflush(stdout)!=0;
}
