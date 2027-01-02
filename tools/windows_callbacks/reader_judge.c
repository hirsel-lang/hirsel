#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <uiautomationcore.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { printf("FAIL %d %s\n",__LINE__,#x); ExitProcess(32); } } while(0)
#define OK(x) do { HRESULT hr_=(x); if (hr_!=S_OK) { printf("FAIL %d %s hr=%08lx\n",__LINE__,#x,(ULONG)hr_); ExitProcess(33); } } while(0)
static const GUID frag={0xf7063da8,0x8359,0x439c,{0x92,0x97,0xbb,0xc5,0x29,0x9a,0x7d,0x87}};
static const GUID simple={0xd6dd68d1,0x86fd,0x4332,{0x86,0x66,0x9a,0xbe,0xde,0xa2,0xd2,0x4c}};
static const GUID invoke={0x54fcb24b,0xe18e,0x47a2,{0xb4,0xd3,0xec,0xcb,0xe7,0x75,0x99,0xa2}};
enum { Readers=4 };
static HANDLE threads[Readers],ready[Readers];
static IRawElementProviderSimple *provider;
static IRawElementProviderFragment *leaves[Readers];
static IInvokeProvider *buttons[Readers];
static DWORD owner;
static LONG busy,peak,done;
static unsigned rounds;

// The `stress` case. Every thread invokes its own button, and the app publishes how many actions of
// each button it has received as the left edge of that button.
enum { Post, Fill, Quiet, Room=1024 };
static LONG phase=Post,tickets,taken,refused,attempts,accepted[Readers],counted[Readers];

static void find_buttons(void) {
    IRawElementProviderFragment *at=NULL,*next=NULL;
    OK(IRawElementProviderSimple_QueryInterface(provider,&frag,(void **)&at));
    for(unsigned j=0;j<Readers;j++) {
        IRawElementProviderSimple *item=NULL;
        IUnknown *pattern=NULL;
        OK(IRawElementProviderFragment_Navigate(at,j?NavigateDirection_NextSibling:NavigateDirection_FirstChild,&next));
        CHECK(next!=NULL);
        if(!j) IRawElementProviderFragment_Release(at);
        leaves[j]=at=next;
        OK(IRawElementProviderFragment_QueryInterface(at,&simple,(void **)&item));
        OK(IRawElementProviderSimple_GetPatternProvider(item,10000,&pattern));
        CHECK(pattern!=NULL);
        OK(IUnknown_QueryInterface(pattern,&invoke,(void **)&buttons[j]));
        IUnknown_Release(pattern);
        IRawElementProviderSimple_Release(item);
    }
}

static int post_action(unsigned who) {
    HRESULT hr=IInvokeProvider_Invoke(buttons[who]);
    if(hr==(HRESULT)0x8007000e) return 0;
    OK(hr);
    InterlockedIncrement(&accepted[who]);
    return 1;
}

// A ticket keeps the actions that may be waiting below 1,000, so the queue always has room.
static void post_with_room(unsigned who) {
    for(unsigned k=0;k<8;k++) {
        if(InterlockedIncrement(&tickets)-InterlockedCompareExchange(&taken,0,0)>1000) InterlockedDecrement(&tickets);
        else {
            InterlockedIncrement(&attempts);
            if(!post_action(who)) { InterlockedIncrement(&refused); InterlockedDecrement(&tickets); }
        }
    }
}

// Returns when every thread has seen the new phase, and in `Fill` has been refused.
static void turn(LONG to) {
    for(unsigned j=0;j<Readers;j++) ResetEvent(ready[j]);
    InterlockedExchange(&phase,to);
    CHECK(WaitForMultipleObjects(Readers,ready,TRUE,5000)==WAIT_OBJECT_0);
}

static LONG total(const LONG *all) {
    LONG n=0;
    for(unsigned j=0;j<Readers;j++) n+=all[j];
    return n;
}

static DWORD WINAPI read_versions(void *arg) {
    unsigned who=(unsigned)(UINT_PTR)arg;
    DWORD tid=GetCurrentThreadId();
    CHECK(tid!=owner);
    OK(CoInitializeEx(NULL,COINIT_MULTITHREADED));
    unsigned reads=0,versions=0;
    LONG seen=-1;
    for (;;) {
        VARIANT v;
        VariantInit(&v);
        LONG n=InterlockedIncrement(&busy);
        if(n>peak) InterlockedCompareExchange(&peak,n,n-1);
        HRESULT hr=IRawElementProviderSimple_GetPropertyValue(provider,30013,&v);
        InterlockedDecrement(&busy);
        if(hr==(HRESULT)0x80040201) break;
        OK(hr);
        CHECK(V_VT(&v)==VT_BSTR && SysStringLen(V_BSTR(&v))==256);
        BSTR data=V_BSTR(&v);
        CHECK(data[0]>='A' && data[0]<='Z' && data[0]+data[1]==155);
        for(unsigned j=0;j<256;j++) CHECK(data[j]==data[j%2]);
        versions|=1u<<(data[0]-'A');
        VariantClear(&v);
        reads++;
        LONG now=InterlockedCompareExchange(&phase,0,0);
        if(now!=seen) {
            if(now==Fill) while(post_action(who));
            seen=now;
            SetEvent(ready[who]);
        }
        if(now==Post) post_with_room(who);
    }
    CHECK(versions && (versions & (versions-1)));
    for(unsigned i=0;i<32;i++) {
        VARIANT v;
        VariantInit(&v);
        CHECK(IRawElementProviderSimple_GetPropertyValue(provider,30013,&v)==(HRESULT)0x80040201);
    }
    printf("reader tid=%lu whole=%u versions=%08x unavailable=33\n",tid,reads,versions);
    IRawElementProviderSimple_Release(provider);
    InterlockedIncrement(&done);
    CoUninitialize();
    return 0;
}

// The `tree` case. COM_TREE names a seed, a node count and a version count. This model makes the same
// random changes as the app, before any reader starts, and keeps every version of every slot. A call
// that began after version `lo` and ended before version `hi + 1` must give an answer that is right
// for one of the versions between them.
enum { Parent, Next, Previous, First, Last, None=-1, Names=24 };
typedef struct { unsigned version,life,stamp; int live,link[5]; } State;
typedef struct { State now,*past; unsigned count,room; } Slot;
static Slot *slots;
static unsigned tree_seed,tree_nodes,tree_versions;
static ULONG64 random_state;
static LONG published=-1,stopping,tree_reads,tree_gone,tree_reused,tree_walks;
static LARGE_INTEGER tree_start;

static unsigned draw(unsigned n) {
    random_state=random_state*6364136223846793005ull+1442695040888963407ull;
    return (unsigned)((random_state>>33)%n);
}
static void hang(int s,int parent,int front) {
    State *me=&slots[s].now,*up=&slots[parent].now;
    int old=up->link[front?First:Last];
    me->link[Parent]=parent;
    me->link[front?Previous:Next]=None;
    me->link[front?Next:Previous]=old;
    if(old==None) up->link[First]=up->link[Last]=s;
    else {
        slots[old].now.link[front?Previous:Next]=s;
        up->link[front?First:Last]=s;
    }
}
static void unhang(int s) {
    State *me=&slots[s].now,*up=&slots[me->link[Parent]].now;
    if(me->link[Previous]==None) up->link[First]=me->link[Next];
    else slots[me->link[Previous]].now.link[Next]=me->link[Next];
    if(me->link[Next]==None) up->link[Last]=me->link[Previous];
    else slots[me->link[Next]].now.link[Previous]=me->link[Previous];
}
static void prune(int s) {
    while(slots[s].now.link[First]!=None) prune(slots[s].now.link[First]);
    unhang(s);
    slots[s].now.live=0;
}
static void note(unsigned version) {
    for(unsigned i=0;i<=tree_nodes;i++) {
        Slot *s=&slots[i];
        s->now.version=version;
        State *was=s->count?&s->past[s->count-1]:NULL;
        if(was && (was->live==s->now.live && (!was->live || !memcmp(&was->life,&s->now.life,sizeof(State)-sizeof(unsigned))))) continue;
        if(s->count==s->room) {
            s->room=s->room?2*s->room:2;
            s->past=realloc(s->past,s->room*sizeof(State));
            CHECK(s->past);
        }
        s->past[s->count++]=s->now;
    }
}
static int pick_parent(void) {
    int p=(int)draw(tree_nodes+1);
    return slots[p].now.live?p:0;
}
static void model(void) {
    slots=calloc(tree_nodes+1,sizeof *slots);
    CHECK(slots);
    random_state=tree_seed;
    for(unsigned i=0;i<=tree_nodes;i++) {
        State *n=&slots[i].now;
        n->life=1;
        n->live=1;
        for(int k=0;k<5;k++) n->link[k]=None;
        if(i) hang(i,draw(i),0);
    }
    note(0);
    for(unsigned v=1;v<=tree_versions;v++) {
        for(unsigned left=1+draw(4);left;left--) {
            unsigned what=draw(4);
            int s=1+draw(tree_nodes);
            State *n=&slots[s].now;
            if(what==0 && !n->live) {
                int p=pick_parent(),front=draw(2);
                n->link[First]=n->link[Last]=None;
                n->live=1;
                n->life++;
                n->stamp=v;
                hang(s,p,front);
            } else if(what==1 && n->live) prune(s);
            else if(what==2 && n->live) {
                int p=pick_parent(),up=p;
                while(up!=None && up!=s) up=slots[up].now.link[Parent];
                if(up!=s) { unhang(s); hang(s,p,0); }
            } else if(what==3 && n->live) n->stamp=v;
        }
        note(v);
    }
}
static const State *at_version(int s,unsigned v) {
    unsigned low=0,high=slots[s].count;
    while(high-low>1) {
        unsigned mid=(low+high)/2;
        if(slots[s].past[mid].version<=v) low=mid; else high=mid;
    }
    return &slots[s].past[low];
}
typedef struct { IRawElementProviderFragment *node; int slot; unsigned life; } Held;

// 0 when the node was removed meanwhile.
static int identify(IRawElementProviderFragment *node,Held *out) {
    SAFEARRAY *ids=NULL;
    HRESULT hr=IRawElementProviderFragment_GetRuntimeId(node,&ids);
    if(hr==(HRESULT)0x80040201) return 0;
    OK(hr);
    out->node=node;
    out->slot=0;
    out->life=1;
    if(ids) {
        int *n=ids->pvData;
        CHECK(ids->rgsabound[0].cElements==3 && n[0]==3);
        out->slot=n[1];
        out->life=n[2];
        CHECK(out->slot>0 && out->slot<=(int)tree_nodes);
        SafeArrayDestroy(ids);
    }
    return 1;
}
static void wrong(const char *what,const Held *h,unsigned lo,unsigned hi,const char *got) {
    printf("FAIL seed=%u %s slot=%d life=%u versions %u-%u got %s\n",tree_seed,what,h->slot,h->life,lo,hi,got);
    ExitProcess(36);
}
static DWORD WINAPI walk_tree(void *arg) {
    enum { Hold=16 };
    Held held[Hold]={0};
    unsigned pick=1u+(unsigned)(UINT_PTR)arg*7919u;
    OK(CoInitializeEx(NULL,COINIT_MULTITHREADED));
    while(!stopping) {
        pick=pick*1664525u+1013904223u;
        Held *h=&held[pick>>28];
        unsigned action=(pick>>20)%7;
        if(!h->node || action==6) {
            IRawElementProviderFragment *root;
            if(h->node) IRawElementProviderFragment_Release(h->node);
            OK(IRawElementProviderSimple_QueryInterface(provider,&frag,(void **)&root));
            *h=(Held){root,0,1};
            continue;
        }
        unsigned lo=InterlockedCompareExchange(&published,0,0);
        IRawElementProviderFragment *to=NULL;
        VARIANT name;
        VariantInit(&name);
        HRESULT hr;
        if(action==5) {
            IRawElementProviderSimple *item;
            OK(IRawElementProviderFragment_QueryInterface(h->node,&simple,(void **)&item));
            hr=IRawElementProviderSimple_GetPropertyValue(item,30005,&name);
            IRawElementProviderSimple_Release(item);
        } else hr=IRawElementProviderFragment_Navigate(h->node,(enum NavigateDirection)action,&to);
        unsigned hi=InterlockedCompareExchange(&published,0,0)+1;
        if(hi>tree_versions) hi=tree_versions;
        InterlockedIncrement(&tree_reads);
        int good=0;
        char got[80];
        if(hr==(HRESULT)0x80040201) {
            strcpy(got,"unavailable");
            for(unsigned v=lo;v<=hi && !good;v++) {
                const State *n=at_version(h->slot,v);
                good=!n->live || n->life!=h->life;
                if(n->life>h->life) InterlockedIncrement(&tree_reused);
            }
            InterlockedIncrement(&tree_gone);
        } else if(hr!=S_OK) sprintf(got,"hr=%08lx",(ULONG)hr);
        else if(action==5) {
            CHECK(V_VT(&name)==VT_BSTR);
            sprintf(got,"%.60ls",V_BSTR(&name));
            for(unsigned v=lo;v<=hi && !good;v++) {
                const State *n=at_version(h->slot,v);
                char want[32];
                sprintf(want,"%08x%08x%08x",h->slot,n->stamp,~n->stamp);
                good=n->live && n->life==h->life && SysStringLen(V_BSTR(&name))==Names && !strcmp(want,got);
            }
        } else {
            Held next={NULL,None,0};
            int known=!to || identify(to,&next);
            sprintf(got,"direction %u slot %d life %u",action,next.slot,next.life);
            good=!known;
            for(unsigned v=lo;v<=hi && !good;v++) {
                const State *n=at_version(h->slot,v);
                good=n->live && n->life==h->life && n->link[action]==next.slot
                    && (next.slot==None || at_version(next.slot,v)->life==next.life);
            }
            if(good && to && known) {
                Held *keep=&held[(pick>>16)&15];
                if(keep->node) IRawElementProviderFragment_Release(keep->node);
                *keep=next;
                InterlockedIncrement(&tree_walks);
            } else if(to) IRawElementProviderFragment_Release(to);
        }
        VariantClear(&name);
        if(!good) wrong(action==5?"name":"walk",h,lo,hi,got);
        if(hr!=S_OK) {
            // Hold some removed nodes until their slots have new ones.
            if(pick&0x8000) continue;
            IRawElementProviderFragment_Release(h->node);
            h->node=NULL;
        }
    }
    for(int i=0;i<Hold;i++) if(held[i].node) IRawElementProviderFragment_Release(held[i].node);
    CoUninitialize();
    return 0;
}
static HRESULT grow(IUnknown *object) {
    if(published<0) {
        CHECK(sscanf(getenv("COM_TREE"),"%u %u %u",&tree_seed,&tree_nodes,&tree_versions)==3);
        model();
        OK(IUnknown_QueryInterface(object,&simple,(void **)&provider));
        InterlockedIncrement(&published);
        for(unsigned j=0;j<Readers;j++) CHECK((threads[j]=CreateThread(NULL,0,walk_tree,(void *)(UINT_PTR)j,0,NULL)));
        QueryPerformanceCounter(&tree_start);
    } else InterlockedIncrement(&published);
    if(published==(LONG)tree_versions) {
        LARGE_INTEGER end,freq;
        QueryPerformanceCounter(&end);
        QueryPerformanceFrequency(&freq);
        InterlockedExchange(&stopping,1);
        CHECK(WaitForMultipleObjects(Readers,threads,TRUE,5000)==WAIT_OBJECT_0);
        CHECK(tree_reads>1000 && tree_walks>100);
        printf("PASS tree seed=%u nodes=%u versions=%u reads=%ld walks=%ld unavailable=%ld reused=%ld version_us=%.1f\n",
            tree_seed,tree_nodes,tree_versions,tree_reads,tree_walks,tree_gone,tree_reused,
            (end.QuadPart-tree_start.QuadPart)*1e6/freq.QuadPart/tree_versions);
        IRawElementProviderSimple_Release(provider);
        provider=NULL;
    }
    return S_OK;
}

static HRESULT inspect(IUnknown *object, ULONG64 revision) {
    if(!strcmp(getenv("COM_CASE"),"tree")) return grow(object);
    if(strcmp(getenv("COM_CASE"),"stress")) return S_OK;
    if(!rounds++) {
        owner=GetCurrentThreadId();
        OK(IUnknown_QueryInterface(object,&simple,(void **)&provider));
        find_buttons();
        for(unsigned j=0;j<Readers;j++){
            IRawElementProviderSimple_AddRef(provider);
            ready[j]=CreateEventW(NULL,TRUE,FALSE,NULL);
            threads[j]=CreateThread(NULL,0,read_versions,(void *)(UINT_PTR)j,0,NULL);
            CHECK(ready[j] && threads[j]);
        }
        CHECK(WaitForMultipleObjects(Readers,ready,TRUE,5000)==WAIT_OBJECT_0);
    } else CHECK(owner==GetCurrentThreadId());
    for(unsigned j=0;j<Readers;j++) {
        struct UiaRect box;
        OK(IRawElementProviderFragment_get_BoundingRectangle(leaves[j],&box));
        counted[j]=(LONG)box.left;
    }
    InterlockedExchange(&taken,total(counted));
    if(rounds==3000) {
        turn(Quiet);
        turn(Fill);
        LONG waiting=total(accepted)-taken;
        printf("actions with room=%ld refused=%ld, waiting when full=%ld\n",attempts,refused,waiting);
        CHECK(attempts>10000 && refused==0 && waiting==Room);
    }
    if(rounds==3001 || rounds==4000) for(unsigned j=0;j<Readers;j++) CHECK(accepted[j]==counted[j]);
    if(rounds==3001) { attempts=0; tickets=taken; turn(Post); }
    if(rounds==3990) turn(Quiet);
    if(rounds==4000) {
        CHECK(done==0 && InterlockedCompareExchange(&busy,0,0)>0);
        CHECK(attempts>1000 && refused==0 && revision==(ULONG64)taken);
        printf("closing owner=%lu in_calls=%ld actions=%ld\n",owner,busy,taken);
    }
    return S_OK;
}

static void disconnected(void) {
    if(!provider) return;
    CHECK(rounds==4000 && GetCurrentThreadId()==owner);
    CHECK(WaitForMultipleObjects(Readers,threads,TRUE,5000)==WAIT_OBJECT_0);
    for(unsigned j=0;j<Readers;j++){
        CloseHandle(threads[j]);
        CloseHandle(ready[j]);
        IInvokeProvider_Release(buttons[j]);
        IRawElementProviderFragment_Release(leaves[j]);
    }
    CHECK(done==Readers && peak>=2);
    ULONG n=IRawElementProviderSimple_Release(provider);
    printf("joined=%ld peak=%ld final Release=%lu\n",done,peak,n);
    CHECK(n==0);
    puts("PASS concurrent publication, action and close");
}
#include "client.h"
