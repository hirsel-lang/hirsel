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
static DWORD owner;
static LONG busy,peak,done;
static unsigned rounds;

static void post_action(void) {
    IRawElementProviderFragment *root=NULL,*leaf=NULL;
    IRawElementProviderSimple *item=NULL;
    IUnknown *pattern=NULL;
    IInvokeProvider *button=NULL;
    OK(IRawElementProviderSimple_QueryInterface(provider,&frag,(void **)&root));
    OK(IRawElementProviderFragment_Navigate(root,NavigateDirection_FirstChild,&leaf));
    CHECK(leaf!=NULL);
    OK(IRawElementProviderFragment_QueryInterface(leaf,&simple,(void **)&item));
    OK(IRawElementProviderSimple_GetPatternProvider(item,10000,&pattern));
    CHECK(pattern!=NULL);
    OK(IUnknown_QueryInterface(pattern,&invoke,(void **)&button));
    OK(IInvokeProvider_Invoke(button));
    IInvokeProvider_Release(button);
    IUnknown_Release(pattern);
    IRawElementProviderSimple_Release(item);
    IRawElementProviderFragment_Release(leaf);
    IRawElementProviderFragment_Release(root);
}

static DWORD WINAPI read_versions(void *arg) {
    unsigned who=(unsigned)(UINT_PTR)arg;
    DWORD tid=GetCurrentThreadId();
    CHECK(tid!=owner);
    OK(CoInitializeEx(NULL,COINIT_MULTITHREADED));
    unsigned reads=0,versions=0;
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
        if(!reads++) {
            if(who==0) post_action();
            SetEvent(ready[who]);
        }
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

static HRESULT inspect(IUnknown *object, ULONG64 revision) {
    if(strcmp(getenv("COM_CASE"),"stress")) return S_OK;
    if(!rounds++) {
        owner=GetCurrentThreadId();
        OK(IUnknown_QueryInterface(object,&simple,(void **)&provider));
        for(unsigned j=0;j<Readers;j++){
            IRawElementProviderSimple_AddRef(provider);
            ready[j]=CreateEventW(NULL,TRUE,FALSE,NULL);
            threads[j]=CreateThread(NULL,0,read_versions,(void *)(UINT_PTR)j,0,NULL);
            CHECK(ready[j] && threads[j]);
        }
        CHECK(WaitForMultipleObjects(Readers,ready,TRUE,5000)==WAIT_OBJECT_0);
    } else CHECK(owner==GetCurrentThreadId() && revision==1);
    if(rounds==4000) {
        CHECK(done==0 && InterlockedCompareExchange(&busy,0,0)>0);
        printf("closing owner=%lu in_calls=%ld revision=%llu\n",owner,busy,revision);
    }
    return S_OK;
}

static void disconnected(void) {
    if(!provider) return;
    CHECK(rounds==4000 && GetCurrentThreadId()==owner);
    CHECK(WaitForMultipleObjects(Readers,threads,TRUE,5000)==WAIT_OBJECT_0);
    for(unsigned j=0;j<Readers;j++){ CloseHandle(threads[j]); CloseHandle(ready[j]); }
    CHECK(done==Readers && peak>=2);
    ULONG n=IRawElementProviderSimple_Release(provider);
    printf("joined=%ld peak=%ld final Release=%lu\n",done,peak,n);
    CHECK(n==0);
    puts("PASS concurrent publication, action and close");
}
#include "client.h"
