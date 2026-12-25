#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint64_t word;
typedef uint8_t byte;
enum { N = 512 };

extern bool valid_spawns(const word *, const word *);
extern bool net_grant(const HirselCoreNetRule *, word);
extern word bind_interval(const HirselCoreOsConfig *, word, word, word, word, word, word, word *);

static unsigned launches;

static byte snapshot(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    launches++;
    assert(cfg->root_limit == 288);
    word handle = cfg->grants[0];
    assert(hirsel_core_env_len(ctx,handle,0).value == N-1);
    assert(!hirsel_core_env_name(ctx,handle,N-1,0).value);
    assert(!setenv("INDEX_004","changed",1));
    for (unsigned i=0, j=0; i<N; ++i) {
        char key[16];
        size_t len = snprintf(key,sizeof key,"INDEX_%03u",i);
        HirselCoreBuffer name = {(byte *)key,len,0};
        HirselCoreHostOutcome get = hirsel_core_env_get(ctx,handle,&name,0);
        if (i == 3) {
            assert(!get.error.tag && !get.value);
            continue;
        }
        HirselCoreBuffer *entry = (void *)hirsel_core_env_name(ctx,handle,j++,0).value;
        assert(entry && entry->len == len && !entry->capacity && !memcmp(entry->data,key,len));
        if (i == 2) {
            assert(get.error.tag == 2 && !get.value);
        } else {
            HirselCoreBuffer *value = (void *)get.value;
            assert(!get.error.tag && value && !value->capacity && value->len == (i == 1 ? 0 : len));
            assert(!memcmp(value->data,key,value->len));
        }
    }
    return 0;
}

static byte sparse_snapshot(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    word handle = cfg->grants[0];
    assert(cfg->root_limit == 288 && hirsel_core_env_len(ctx,handle,0).value == 1);
    HirselCoreBuffer *entry = (void *)hirsel_core_env_name(ctx,handle,0,0).value;
    assert(entry && entry->len == 11 && !memcmp(entry->data,"INDEX_49999",11));
    HirselCoreBuffer *value = (void *)hirsel_core_env_get(ctx,handle,entry,0).value;
    assert(value && value->len == 1 && value->data[0] == 'x');
    return 0;
}

static void environments(void) {
    HirselCoreEntryRequirement grant = {7,0};
    HirselCoreOsConfig cfg = {.grant_mask=128,.parameters=&grant,.parameters_len=1};
    char patterns[N*12];
    size_t size=0, cost=0;
    for (unsigned i=0; i<N; ++i) {
        unsigned k = (i*251+19)%N;
        char key[16];
        size_t len = snprintf(key,sizeof key,"INDEX_%03u",k);
        const char *value = k == 1 ? "" : k == 2 ? "\xff" : key;
        if (k == 3) assert(!unsetenv(key));
        else assert(!setenv(key,value,1));
        cost += 80 + len + (k == 3 ? 0 : strlen(value));
        size += snprintf(patterns+size,sizeof patterns-size,"%s%s",i ? "," : "",key);
    }
    cfg.env_patterns = (HirselCoreView){(byte *)patterns,size};
    cfg.root_limit = cost-1;
    assert(hirsel_core_os_run(&cfg,NULL,snapshot) == 103);
    cfg.root_limit = cost;
    assert(hirsel_core_os_run(&cfg,NULL,snapshot) == 101);
    cfg.root_limit = cost+288;
    for (unsigned i=0; i<3; ++i) {
        assert(!setenv("INDEX_004","INDEX_004",1));
        assert(!hirsel_core_os_run(&cfg,NULL,snapshot));
    }
    const char *bad[] = {"",",X","X,","X,,Y","X,Y,X","X=1","LD_X","*","X,\xff"};
    for (size_t i=0; i<sizeof bad/sizeof *bad; ++i) {
        cfg.env_patterns = (HirselCoreView){(const byte *)bad[i],strlen(bad[i])};
        assert(hirsel_core_os_run(&cfg,NULL,snapshot) == 103);
    }
    assert(launches == 3);

    // Too many patterns to cache all getenv results in the launch block.
    static char large[50000*12];
    for (unsigned i=0; i<50000; ++i) {
        snprintf(large+i*12,12,"INDEX_%05u",i);
        if (i) large[i*12-1] = ',';
    }
    assert(!setenv("INDEX_49999","x",1));
    cfg.env_patterns = (HirselCoreView){(byte *)large,sizeof large-1};
    cfg.root_limit = 50000*(80+11)+1+288;
    assert(!hirsel_core_os_run(&cfg,NULL,sparse_snapshot));
    memcpy(large+sizeof large-12,large,11);
    assert(hirsel_core_os_run(&cfg,NULL,sparse_snapshot) == 103);
}

static void spawns(void) {
    word index[N+1] = {N}, rows[3*N+1] = {N}, desc[N][4] = {{0}};
    for (unsigned i=0; i<N; ++i) {
        desc[i][1] = 8;
        desc[i][3] = 3 + 256*i;
        index[N-i] = rows[1+3*i] = (word)desc[i];
        rows[2+3*i] = 1;
    }
    assert(valid_spawns(index,rows));
    index[1] = index[2];
    assert(!valid_spawns(index,rows));
    index[1] = (word)desc[N-1];
    desc[0][3] = desc[N-1][3];
    assert(!valid_spawns(index,rows));
    desc[0][3] = 4;
    assert(!valid_spawns(index,rows));
    desc[0][3] = 3;
    desc[0][1] = 32769;
    assert(!valid_spawns(index,rows));
    desc[0][1] = 0;
    assert(!valid_spawns(index,rows));
    desc[0][1] = 8;
    rows[3] = 1;
    assert(!valid_spawns(index,rows));
    rows[3] = 0;
    index[0] = rows[0] = 1;
    index[1] = rows[1];
    assert(valid_spawns(index,rows));
    static word max[3+32768/8] = {0,32768,0,3};
    rows[1] = index[1] = (word)max;
    assert(valid_spawns(index,rows));
    rows[1] = index[1] = 0;
    assert(!valid_spawns(index,rows));
    index[0] = 1048577;
    rows[0] = 0;
    assert(!valid_spawns(index,rows));
}

static void roots(void) {
    HirselCoreNetRule rows[2*N] = {0};
    char labels[N][32], leaves[N][8];
    for (unsigned i=0; i<N; ++i) {
        size_t n = snprintf(labels[i],sizeof labels[i],"r%03u",i);
        strcpy(labels[i]+n,i%2 ? "/tmp/sub" : "/tmp");
        rows[N+i].unix_rule = (HirselCoreNetUnixRule){.kind=5,.label_len=n,
            .text=(byte *)labels[i],.text_len=strlen(labels[i])};
        snprintf(leaves[i],sizeof leaves[i],"r%03us",i);
        rows[i].unix_rule = (HirselCoreNetUnixRule){.kind=4,.label_len=n,
            .text=(byte *)leaves[i],.text_len=n+1};
    }
    assert(net_grant(rows,2*N));
    assert(!net_grant(rows,2*N-1));
    assert(!net_grant(rows+N,N));
    rows[2*N-1] = rows[N];
    rows[N-1] = rows[0];
    assert(!net_grant(rows,2*N));
}

static void intervals(void) {
    HirselCoreNetRule rows[] = {
        {.ip={.kind=1,.first=65535,.last=65535}}, {.ip={.kind=6,.first=1,.last=65535}},
        {.ip={.kind=1,.first=44,.last=49}}, {.ip={.kind=1,.first=40,.last=45}},
        {.ip={.kind=1,.first=0,.last=1}}
    };
    HirselCoreOsConfig cfg = {.net_rules=rows};
    for (unsigned n=0; n<=5; ++n) {
        cfg.net_rules_len = n;
        assert(net_grant(rows,n) == (n != 0));
        for (unsigned seed=1; seed<=65535; seed += seed < 51 ? 1 : 4093) {
            for (int wrap=0; wrap<2; ++wrap) {
                unsigned start=wrap ? 1 : seed, end=wrap ? seed : 65536;
                unsigned p=start;
                word cursor=0;
                while (start<end) {
                    word span=bind_interval(&cfg,1,0,0,1,start,end,n<=2 ? &cursor : NULL);
                    unsigned a=(unsigned)span, b=span>>32;
                    assert(start<=a && a<=b && b<=end && (a==end || a<b));
                    for (;p<b;++p) {
                        bool allowed=false;
                        for (unsigned j=0;j<n;++j)
                            allowed |= rows[j].ip.kind==1 && p>=rows[j].ip.first && p<=rows[j].ip.last;
                        assert(allowed == (p>=a));
                    }
                    start=b;
                }
            }
        }
    }
    HirselCoreNetRule sorted[] = {rows[4], rows[2], rows[0]};
    cfg.net_rules = sorted;
    cfg.net_rules_len = 3;
    word cursor = 0;
    assert(bind_interval(&cfg,1,0,0,1,1,65536,&cursor) == (1ull | (2ull<<32)));
    assert(bind_interval(&cfg,1,0,0,1,2,65536,&cursor) == (44ull | (50ull<<32)));
    assert(bind_interval(&cfg,1,0,0,1,50,65536,&cursor) == (65535ull | (65536ull<<32)));
    rows[0].ip.last=0;
    assert(!net_grant(rows,1));
}

int main(void) {
    environments();
    spawns();
    roots();
    intervals();
    return 0;
}
