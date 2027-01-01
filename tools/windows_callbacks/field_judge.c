#define COBJMACROS
#include <windows.h>
#include <msctf.h>
#include <textstor.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define REQUIRE(expr) do { if (!(expr)) { printf("FAIL line %d: %s\n", __LINE__, #expr); exit(1); } } while (0)
#define EXPECT(expr,want) do { HRESULT got_ = (expr); if (got_ != (want)) { \
    printf("FAIL line %d: %s got %08lx expected %08lx\n", __LINE__, #expr, (ULONG)got_, (ULONG)(want)); exit(1); } } while (0)
#define OK(expr) EXPECT(expr,S_OK)

static ITextStoreACP *store;
static int grants, echoes, in_callback;
static ULONG sink_refs = 1;
static enum { MAIN_SCRIPT, REFUSALS, METHODS, BENCH } scenario;

static ULONG STDMETHODCALLTYPE retain(ITextStoreACPSink *self) { return ++sink_refs; }
static ULONG STDMETHODCALLTYPE release(ITextStoreACPSink *self) { return --sink_refs; }
static HRESULT STDMETHODCALLTYPE query(ITextStoreACPSink *self, REFIID id, void **out) {
    *out = NULL;
    if (!IsEqualIID(id,&IID_IUnknown) && !IsEqualIID(id,&IID_ITextStoreACPSink)) return E_NOINTERFACE;
    *out = self;
    retain(self);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE echo(ITextStoreACPSink *self, DWORD flags, const TS_TEXTCHANGE *c) {
    ++echoes;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE selection(ITextStoreACPSink *s) { ++echoes; return S_OK; }
static HRESULT STDMETHODCALLTYPE noop(ITextStoreACPSink *s) { return S_OK; }
static HRESULT STDMETHODCALLTYPE layout(ITextStoreACPSink *s, TsLayoutCode c, TsViewCookie v) { return S_OK; }
static HRESULT STDMETHODCALLTYPE status(ITextStoreACPSink *s, DWORD f) { return S_OK; }
static HRESULT STDMETHODCALLTYPE attrs(ITextStoreACPSink *s, LONG a, LONG b, ULONG n, const TS_ATTRID *i) { return S_OK; }

static void check_text(const WCHAR *expected, ULONG n, int after) {
    WCHAR text[32] = {0};
    TS_RUNINFO run = {0};
    ULONG got = 99, runs = 99;
    LONG next = -1;
    OK(ITextStoreACP_GetText(store,0,-1,text,32,&got,&run,1,&runs,&next));
    if (after && got == 0) {
        puts("REJECT post-grant expected A got empty");
        exit(53);
    }
    REQUIRE(got == n && next == (LONG)n && !memcmp(text, expected, n * sizeof(WCHAR)));
    REQUIRE(runs == !!n && (!n || (run.uCount == n && run.type == TS_RT_PLAIN)));
}

static void request(DWORD flags, HRESULT expected) {
    HRESULT session = E_UNEXPECTED;
    OK(ITextStoreACP_RequestLock(store,flags,&session));
    EXPECT(session,expected);
}

static void exercise_methods(void) {
    LONG a, b;
    TS_TEXTCHANGE c;
    TS_SELECTION_ACP s = {0,2,{TS_AE_END,FALSE}};
    ULONG got;
    RECT rect;
    BOOL clipped;
    const WCHAR pair[] = {0xd834,0xdd1e,0};
    OK(ITextStoreACP_InsertTextAtSelection(store,TS_IAS_QUERYONLY,pair,2,&a,&b,NULL));
    REQUIRE(a == 0 && b == 2);
    check_text(L"",0,0);
    OK(ITextStoreACP_InsertTextAtSelection(store,TS_IAS_NOQUERY,pair,2,NULL,NULL,&c));
    REQUIRE(c.acpStart == 0 && c.acpOldEnd == 0 && c.acpNewEnd == 2);
    check_text(pair,2,0);
    OK(ITextStoreACP_SetSelection(store,1,&s));
    memset(&s,0,sizeof s);
    OK(ITextStoreACP_GetSelection(store,TS_DEFAULT_SELECTION,1,&s,&got));
    REQUIRE(got == 1 && s.acpStart == 0 && s.acpEnd == 2 && s.style.ase == TS_AE_END);
    EXPECT(ITextStoreACP_GetTextExt(store,1,0,2,&rect,&clipped),TS_E_NOLAYOUT);
    OK(ITextStoreACP_SetText(store,0,0,2,L"Z",1,&c));
    REQUIRE(c.acpStart == 0 && c.acpOldEnd == 2 && c.acpNewEnd == 1);
    check_text(L"Z",1,0);
}

static HRESULT STDMETHODCALLTYPE grant(ITextStoreACPSink *self, DWORD flags) {
    REQUIRE(!in_callback);
    in_callback = 1;
    ++grants;
    HRESULT answer = S_OK;
    TS_TEXTCHANGE change;
    if (scenario == BENCH) {
        WCHAR *buffer = malloc(32768);
        REQUIRE(buffer);
        LARGE_INTEGER freq,before,after,read_end;
        QueryPerformanceFrequency(&freq);
        TS_STATUS status;
        QueryPerformanceCounter(&before);
        for(unsigned i=0;i<200;i++) OK(ITextStoreACP_GetStatus(store,&status));
        QueryPerformanceCounter(&after);
        for(unsigned i=0;i<200;i++){
            ULONG got, runs; LONG next;
            OK(ITextStoreACP_GetText(store,0,-1,buffer,16384,&got,NULL,0,&runs,&next));
            REQUIRE(got==16384 && runs==0 && next==16384);
        }
        QueryPerformanceCounter(&read_end);
        for(unsigned i=0;i<16384;i++) REQUIRE(buffer[i]==65+i%26);
        printf("PASS 200 calls per case n=16384 status_us=%.2f read_us=%.2f\n",
            (after.QuadPart-before.QuadPart)*5000./freq.QuadPart,
            (read_end.QuadPart-after.QuadPart)*5000./freq.QuadPart);
        free(buffer);
    } else if (scenario == REFUSALS) {
        REQUIRE(grants == 1 && flags == TS_LF_READ);
        check_text(L"",0,0);
        request(TS_LF_SYNC|TS_LF_READWRITE,TS_E_SYNCHRONOUS);
        EXPECT(ITextStoreACP_SetText(store,0,0,0,L"X",1,&change),TS_E_NOLOCK);
        check_text(L"",0,0);
    } else if (scenario == METHODS) {
        REQUIRE(grants == 1 && flags == TS_LF_READWRITE);
        exercise_methods();
    } else if (grants == 1) {
        REQUIRE(flags == TS_LF_READ);
        check_text(L"",0,0);
        request(TS_LF_READWRITE,TS_S_ASYNC);
        REQUIRE(grants == 1);
    } else if (grants == 2) {
        REQUIRE(flags == TS_LF_READWRITE);
        LONG start = -1, end = -1;
        OK(ITextStoreACP_InsertTextAtSelection(store,0,L"A",1,&start,&end,&change));
        REQUIRE(start == 0 && end == 1 && change.acpStart == 0 && change.acpOldEnd == 0 && change.acpNewEnd == 1);
        check_text(L"A",1,0);
        EXPECT(ITextStoreACP_InsertTextAtSelection(store,0,L"B",1,&start,&end,&change),E_OUTOFMEMORY);
        check_text(L"A",1,0);
        answer = E_UNEXPECTED;
    } else {
        REQUIRE(grants == 3 && flags == TS_LF_READ);
        check_text(L"A",1,1);
    }
    in_callback = 0;
    return answer;
}
static ITextStoreACPSinkVtbl scripted = {query,retain,release,echo,selection,layout,status,attrs,grant,noop,noop};
static ITextStoreACPSink sink = {&scripted};

static void script(void) {
    OK(ITextStoreACP_AdviseSink(store,&IID_ITextStoreACPSink,(IUnknown *)&sink,TS_AS_ALL_SINKS));
    TS_STATUS s;
    OK(ITextStoreACP_GetStatus(store,&s));
    REQUIRE(s.dwDynamicFlags == 0 && (s.dwStaticFlags & TS_SS_NOHIDDENTEXT));
    MSG marker;
    PeekMessageW(&marker,NULL,WM_USER,WM_USER,PM_NOREMOVE);
    REQUIRE(PostThreadMessageW(GetCurrentThreadId(),WM_APP+17,123,456));
    request(TS_LF_SYNC | (scenario == METHODS ? TS_LF_READWRITE : TS_LF_READ),S_OK);
    REQUIRE(grants == (scenario == MAIN_SCRIPT ? 2 : 1));
    REQUIRE(PeekMessageW(&marker,NULL,WM_APP+17,WM_APP+17,PM_REMOVE) && marker.wParam == 123 && marker.lParam == 456);
    LONG end;
    EXPECT(ITextStoreACP_GetEndACP(store,&end),TS_E_NOLOCK);
    REQUIRE(!echoes);
}
static void reread(void) {
    LONG end;
    EXPECT(ITextStoreACP_GetEndACP(store,&end),TS_E_NOLOCK);
    if (scenario == MAIN_SCRIPT) {
        request(TS_LF_SYNC|TS_LF_READ,S_OK);
        REQUIRE(grants == 3 && !echoes);
        EXPECT(ITextStoreACP_GetEndACP(store,&end),TS_E_NOLOCK);
        puts("PASS read async write A read=A B=E_OUTOFMEMORY sink=E_UNEXPECTED reread=A upgrades=1 edits=1 echo=0 lock=0 marker=pending");
    } else if (scenario == REFUSALS) {
        REQUIRE(!echoes);
        puts("PASS nested=S_OK/TS_E_SYNCHRONOUS SetText=TS_E_NOLOCK empty");
    } else if (scenario == METHODS) puts("PASS status query insert UTF16 selection extent=TS_E_NOLAYOUT replace");
    OK(ITextStoreACP_UnadviseSink(store,(IUnknown *)&sink));
    REQUIRE(sink_refs == 1);

}

static ITextStoreACP *held;
static void retained(void) {
    OK(ITextStoreACP_QueryInterface(store,&IID_ITextStoreACP,(void **)&held));
    OK(ITextStoreACP_AdviseSink(store,&IID_ITextStoreACPSink,(IUnknown *)&sink,TS_AS_ALL_SINKS));
}
static void detached(void) {
    REQUIRE(sink_refs == 1);
    HRESULT session;
    TS_STATUS s;
    LONG end;
    EXPECT(ITextStoreACP_RequestLock(held,TS_LF_READ,&session),E_FAIL);
    EXPECT(ITextStoreACP_GetStatus(held,&s),E_FAIL);
    EXPECT(ITextStoreACP_GetEndACP(held,&end),E_FAIL);
    REQUIRE(ITextStoreACP_AddRef(held) == 2);
    REQUIRE(ITextStoreACP_Release(held) == 1);
    REQUIRE(ITextStoreACP_Release(held) == 0);
    puts("PASS detached RequestLock/GetStatus/GetEndACP=E_FAIL Release=0");
}

static ULONG edit_refs = 1;
static unsigned sessions;
static ITfContext *context;
static ULONG STDMETHODCALLTYPE edit_add(ITfEditSession *self) { return ++edit_refs; }
static ULONG STDMETHODCALLTYPE edit_drop(ITfEditSession *self) { return --edit_refs; }
static HRESULT STDMETHODCALLTYPE edit_qi(ITfEditSession *self, REFIID id, void **out) {
    *out = NULL;
    if (!IsEqualIID(id,&IID_IUnknown) && !IsEqualIID(id,&IID_ITfEditSession)) return E_NOINTERFACE;
    *out = self;
    edit_add(self);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE do_edit(ITfEditSession *self, TfEditCookie cookie) {
    const WCHAR pair[] = {0xd834, 0xdd1e, 0};
    ITfInsertAtSelection *insert;
    ITfRange *range = NULL;
    OK(ITfContext_QueryInterface(context,&IID_ITfInsertAtSelection,(void **)&insert));
    OK(ITfInsertAtSelection_InsertTextAtSelection(insert,cookie,0,L"AB",2,&range));
    REQUIRE(range);
    ITfInsertAtSelection_Release(insert);
    OK(ITfRange_SetText(range,cookie,0,pair,2));
    TF_SELECTION chosen={range,{TF_AE_END,FALSE}};
    OK(ITfContext_SetSelection(context,cookie,1,&chosen));
    ITfRange_Release(range);
    TF_SELECTION s;
    ULONG n;
    OK(ITfContext_GetSelection(context,cookie,TF_DEFAULT_SELECTION,1,&s,&n));
    REQUIRE(n == 1 && s.range);
    WCHAR check[4]={0};
    OK(ITfRange_GetText(s.range,cookie,0,check,4,&n));
    REQUIRE(n == 2 && !memcmp(check,pair,4));
    ITfRange_Release(s.range);
    ++sessions;
    return S_OK;
}
static ITfEditSessionVtbl edit_table = {edit_qi,edit_add,edit_drop,do_edit};
static ITfEditSession edit = {&edit_table};

static void manager(void) {
    ITfThreadMgr *tm;
    ITfDocumentMgr *doc;
    TfClientId owner, client;
    TfEditCookie cookie;
    ITfClientId *ids;
    CLSID cls;

    OK(CoCreateInstance(&CLSID_TF_ThreadMgr,NULL,CLSCTX_INPROC_SERVER,&IID_ITfThreadMgr,(void **)&tm));
    OK(ITfThreadMgr_Activate(tm,&owner));
    OK(ITfThreadMgr_CreateDocumentMgr(tm,&doc));
    OK(ITfDocumentMgr_CreateContext(doc,owner,0,(IUnknown *)store,&context,&cookie));
    OK(ITfDocumentMgr_Push(doc,context));
    OK(ITfThreadMgr_SetFocus(tm,doc));
    OK(ITfThreadMgr_QueryInterface(tm,&IID_ITfClientId,(void **)&ids));
    OK(CoCreateGuid(&cls));
    OK(ITfClientId_GetClientId(ids,&cls,&client));
    ITfClientId_Release(ids);
    HRESULT session = E_UNEXPECTED;
    OK(ITfContext_RequestEditSession(context,client,&edit,TF_ES_READWRITE|TF_ES_ASYNCDONTCARE,&session));
    printf("RequestEditSession session=%08lx\n",(ULONG)session);
    REQUIRE(SUCCEEDED(session));
    ULONGLONG until = GetTickCount64() + 3000;
    while (!sessions && GetTickCount64() < until) {
        MSG m;
        if (PeekMessageW(&m,NULL,0,0,PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        } else MsgWaitForMultipleObjectsEx(0,NULL,100,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
    }
    REQUIRE(sessions == 1);
    OK(ITfDocumentMgr_Pop(doc,TF_POPF_ALL));
    ITfContext_Release(context);
    ITfDocumentMgr_Release(doc);
    OK(ITfThreadMgr_Deactivate(tm));
    ITfThreadMgr_Release(tm);

    puts("PASS manager insert AB replace U+1D11E select and read");
}
static unsigned round_number;
static HRESULT inspect(IUnknown *object, ULONG64 revision) {
    store=(ITextStoreACP *)object;
    const char *mode=getenv("COM_CASE");
    REQUIRE(mode && object);
    if (!round_number++) {
        if (!strcmp(mode,"close")) retained();
        else if (!strcmp(mode,"manager")) manager();
        else {
            if (!strcmp(mode,"refusals")) scenario=REFUSALS;
            if (!strcmp(mode,"methods")) scenario=METHODS;
            if (!strcmp(mode,"bench")) scenario=BENCH;
            script();
        }
    } else if (!strcmp(mode,"manager")) {
        REQUIRE(sessions==1 && revision==3);
    } else if (strcmp(mode,"close")) {
        REQUIRE(revision==(scenario==MAIN_SCRIPT?1:scenario==METHODS?3:0));
        reread();
    }
    return S_OK;
}
static void disconnected(void) { if (held) detached(); }
#include "client.h"
