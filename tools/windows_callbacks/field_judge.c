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
static enum { MAIN_SCRIPT, REFUSALS, METHODS, BENCH, LAYOUT } scenario;
static int layouts;
static TS_TEXTCHANGE told;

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
    told = *c;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE selection(ITextStoreACPSink *s) { ++echoes; return S_OK; }
static HRESULT STDMETHODCALLTYPE noop(ITextStoreACPSink *s) { return S_OK; }
static HRESULT STDMETHODCALLTYPE layout(ITextStoreACPSink *s, TsLayoutCode c, TsViewCookie v) { ++layouts; return S_OK; }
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

// The `leak` build of the policy writes MARK + k * STEP for k from 1, then stops in the way its
// argument names. STEP is odd, so its inverse finds any one surviving word.
static unsigned marks_left(void) {
    const ULONG64 step = 0x9e3779b97f4a7c15, mark = 0x6a09e667f3bcc908;
    ULONG64 inverse = step;
    for (int i = 0; i < 6; i++) inverse *= 2 - step * inverse;
    REQUIRE(step * inverse == 1);
    unsigned found = 0;
    MEMORY_BASIC_INFORMATION m;
    for (char *p = NULL; VirtualQuery(p,&m,sizeof m); p = (char *)m.BaseAddress + m.RegionSize) {
        if (m.State != MEM_COMMIT || m.Type != MEM_PRIVATE || (m.Protect & 0xff) != PAGE_READWRITE || (m.Protect & PAGE_GUARD)) continue;
        for (volatile ULONG64 *w = m.BaseAddress, *end = (void *)((char *)m.BaseAddress + m.RegionSize); w < end; w++) {
            ULONG64 k = (*w - mark) * inverse;
            if (k && k <= 1 << 20) ++found;
        }
    }
    return found;
}
static void isolation(void) {
    static const char *stops[] = {"steps","memory","none"};
    for (unsigned i = 0; i < 3; i++) {
        HRESULT session = 0;
        LONG end;
        EXPECT(ITextStoreACP_RequestLock(store,256 + i,&session),i == 2 ? 0x8007000e : E_FAIL);
        unsigned left = marks_left();
        if (left) {
            printf("REJECT %u words of a stopped call survive, stop=%s\n",left,stops[i]);
            exit(54);
        }
        EXPECT(ITextStoreACP_GetEndACP(store,&end),TS_E_NOLOCK);
        printf("PASS nothing survives stop=%s\n",stops[i]);
    }
}
enum { SAMPLES = 2000 };
static int by_time(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void report(const char *name, LONG units, double *us) {
    qsort(us,SAMPLES,sizeof *us,by_time);
    printf("PASS %s units=%ld median_us=%.2f p99_us=%.2f\n",name,units,us[SAMPLES/2],us[SAMPLES*99/100]);
}
static void measure(void) {
    static double status_us[SAMPLES], text_us[SAMPLES];
    LARGE_INTEGER freq, before, after;
    LONG length;
    TS_STATUS status;
    WCHAR text[100];
    QueryPerformanceFrequency(&freq);
    OK(ITextStoreACP_GetEndACP(store,&length));
    for (unsigned i = 0; i < SAMPLES; i++) {
        QueryPerformanceCounter(&before);
        OK(ITextStoreACP_GetStatus(store,&status));
        QueryPerformanceCounter(&after);
        status_us[i] = (after.QuadPart - before.QuadPart) * 1e6 / freq.QuadPart;
    }
    for (unsigned i = 0; i < SAMPLES; i++) {
        ULONG got, runs;
        LONG next, start = (LONG)((ULONG64)i * 7919 % (length - 99));
        QueryPerformanceCounter(&before);
        OK(ITextStoreACP_GetText(store,start,start + 100,text,100,&got,NULL,0,&runs,&next));
        QueryPerformanceCounter(&after);
        text_us[i] = (after.QuadPart - before.QuadPart) * 1e6 / freq.QuadPart;
        REQUIRE(got == 100 && runs == 0 && next == start + 100);
        for (unsigned j = 0; j < 100; j++) REQUIRE(text[j] == 65 + (start + j) % 26);
    }
    report("status",length,status_us);
    report("text100",length,text_us);
}

// The app's text is "Will\nfill it\nabc\nlast" in lines 17 high, with `i` and `l` 4 wide and the rest 9, in a
// view of 300 by 40, all in units of 1/96 inch. Screen pixels are the origin plus the units times the
// scale, rounded outward. GetTextExt answers zeros for text that is not visible.
static void extent(LONG a, LONG b, LONG left, LONG top, LONG right, LONG bottom, BOOL cut) {
    RECT r = {-1,-1,-1,-1};
    BOOL clipped = 9;
    OK(ITextStoreACP_GetTextExt(store,1,a,b,&r,&clipped));
    if (r.left != left || r.top != top || r.right != right || r.bottom != bottom || clipped != cut) {
        printf("FAIL extent %ld-%ld got %ld,%ld,%ld,%ld cut=%d expected %ld,%ld,%ld,%ld cut=%d\n",a,b,
            r.left,r.top,r.right,r.bottom,clipped,left,top,right,bottom,cut);
        exit(1);
    }
}
static void point(LONG x, LONG y, DWORD flags, HRESULT want, LONG at) {
    POINT p = {x,y};
    LONG got = -1;
    HRESULT hr = ITextStoreACP_GetACPFromPoint(store,1,&p,flags,&got);
    if (hr != want || (want == S_OK && got != at)) {
        printf("FAIL point %ld,%ld flags=%lu got %08lx %ld expected %08lx %ld\n",x,y,flags,(ULONG)hr,got,(ULONG)want,at);
        exit(1);
    }
}
static void positions(unsigned step) {
    RECT r;
    BOOL clipped;
    LONG at;
    TS_TEXTCHANGE change;
    POINT p = {110,205};
    if (step == 0) {
        EXPECT(ITextStoreACP_GetTextExt(store,1,0,4,&r,&clipped),TS_E_NOLAYOUT);
        EXPECT(ITextStoreACP_GetACPFromPoint(store,1,&p,0,&at),TS_E_NOLAYOUT);
    } else if (step == 1) {
        extent(1,3,109,200,117,217,FALSE);
        extent(6,9,109,217,121,234,FALSE);
        extent(2,7,100,200,121,234,FALSE);
        extent(14,16,109,234,127,240,TRUE);
        extent(17,19,0,0,0,0,TRUE);
        OK(ITextStoreACP_GetScreenExt(store,1,&r));
        REQUIRE(r.left == 100 && r.top == 200 && r.right == 400 && r.bottom == 240);
        point(110,205,0,S_OK,1);
        point(110,205,GXFPF_ROUND_NEAREST,S_OK,1);
        point(112,205,0,S_OK,1);
        point(112,205,GXFPF_ROUND_NEAREST,S_OK,2);
        point(115,230,0,S_OK,7);
        point(390,205,0,TS_E_INVALIDPOINT,0);
        point(390,205,GXFPF_NEAREST,S_OK,4);
        point(90,190,0,TS_E_INVALIDPOINT,0);
        point(90,190,GXFPF_NEAREST,S_OK,0);
    } else if (step == 2) {
        extent(1,3,164,303,177,329,FALSE);
        extent(6,9,164,328,183,354,FALSE);
        extent(2,7,151,303,183,354,FALSE);
        extent(14,16,164,354,192,363,TRUE);
        OK(ITextStoreACP_GetScreenExt(store,1,&r));
        REQUIRE(r.left == 151 && r.top == 303 && r.right == 601 && r.bottom == 363);
        point(170,310,0,S_OK,1);
        point(172,310,0,S_OK,2);
        point(590,310,GXFPF_NEAREST,S_OK,4);
    } else if (step == 3) {
        REQUIRE(echoes == 1 && told.acpStart == 0 && told.acpOldEnd == 4 && told.acpNewEnd == 2);
        extent(0,2,151,303,178,329,FALSE);
        OK(ITextStoreACP_SetText(store,0,0,0,L"x",1,&change));
        EXPECT(ITextStoreACP_GetTextExt(store,1,0,1,&r,&clipped),TS_E_NOLAYOUT);
    } else {
        REQUIRE(echoes == 1);
        extent(0,1,151,303,165,329,FALSE);
        extent(1,3,164,303,192,329,FALSE);
    }
    REQUIRE(layouts == (int)step);
}
static HRESULT STDMETHODCALLTYPE grant(ITextStoreACPSink *self, DWORD flags) {
    REQUIRE(!in_callback);
    in_callback = 1;
    ++grants;
    HRESULT answer = S_OK;
    TS_TEXTCHANGE change;
    if (scenario == BENCH) {
        measure();
    } else if (scenario == REFUSALS) {
        REQUIRE(grants == 1 && flags == TS_LF_READ);
        check_text(L"",0,0);
        request(TS_LF_SYNC|TS_LF_READWRITE,TS_E_SYNCHRONOUS);
        EXPECT(ITextStoreACP_SetText(store,0,0,0,L"X",1,&change),TS_E_NOLOCK);
        check_text(L"",0,0);
    } else if (scenario == LAYOUT) {
        positions(grants - 1);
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
static void placed(void) {
    if (!grants) {
        scenario = LAYOUT;
        OK(ITextStoreACP_AdviseSink(store,&IID_ITextStoreACPSink,(IUnknown *)&sink,TS_AS_ALL_SINKS));
    }
    request(TS_LF_SYNC|TS_LF_READWRITE,S_OK);
    if (grants < 5) return;
    OK(ITextStoreACP_UnadviseSink(store,(IUnknown *)&sink));
    puts("PASS positions at 100% and 150%, points back to text, one report for each app change and none for its own");
}
// An installed Japanese input method types into the field. Romaji n-i-h-o-n-g-o reads as the kana of
// "nihongo", the space bar converts it to the word's usual spelling, and Enter commits it.
#ifndef TF_IPPMF_FORPROCESS
#define TF_IPPMF_FORPROCESS 0x10000000
#define TF_IPPMF_ENABLEPROFILE 1
#define TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE 4
#endif
#ifndef TF_CONVERSIONMODE_NATIVE
#define TF_CONVERSIONMODE_NATIVE 1
#define TF_CONVERSIONMODE_FULLSHAPE 8
#define TF_CONVERSIONMODE_ROMAN 16
#endif
static const GUID conversion = {0xccf05dd8,0x4a87,0x11d7,{0xa6,0xe2,0x00,0x06,0x5b,0x84,0x43,0x5c}};
static ITfThreadMgr *typing;
static ITfDocumentMgr *typed;
static TfClientId typist;
static ITfKeystrokeMgr *keys;
static WCHAR seen[32];
static ULONG seen_size, compositions;

static HRESULT STDMETHODCALLTYPE look(ITfEditSession *self, TfEditCookie cookie) {
    ITfRange *range, *end;
    ITfContextComposition *active;
    IEnumITfCompositionView *views;
    ITfCompositionView *view;
    OK(ITfContext_GetStart(context,cookie,&range));
    OK(ITfContext_GetEnd(context,cookie,&end));
    OK(ITfRange_ShiftEndToRange(range,cookie,end,TF_ANCHOR_END));
    OK(ITfRange_GetText(range,cookie,0,seen,32,&seen_size));
    ITfRange_Release(range);
    ITfRange_Release(end);
    OK(ITfContext_QueryInterface(context,&IID_ITfContextComposition,(void **)&active));
    OK(ITfContextComposition_EnumCompositions(active,&views));
    compositions = 0;
    ULONG n;
    while (IEnumITfCompositionView_Next(views,1,&view,&n) == S_OK && n) {
        ++compositions;
        ITfCompositionView_Release(view);
    }
    IEnumITfCompositionView_Release(views);
    ITfContextComposition_Release(active);
    return S_OK;
}
static ITfEditSessionVtbl look_table = {edit_qi,edit_add,edit_drop,look};
static ITfEditSession looker = {&look_table};

static void settle(DWORD ms) {
    ULONGLONG until = GetTickCount64() + ms;
    while (GetTickCount64() < until) {
        MSG m;
        while (PeekMessageW(&m,NULL,0,0,PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        MsgWaitForMultipleObjectsEx(0,NULL,20,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
    }
}
static void shown(void) {
    HRESULT session = E_UNEXPECTED;
    OK(ITfContext_RequestEditSession(context,typist,&looker,TF_ES_READ|TF_ES_SYNC,&session));
    OK(session);
    printf("text");
    for (ULONG i = 0; i < seen_size; ++i) printf(" %04x",seen[i]);
    printf(" compositions %lu\n",compositions);
}
static void press(WORD key) {
    BOOL eaten = FALSE;
    LPARAM at = 1 | (LPARAM)MapVirtualKeyW(key,MAPVK_VK_TO_VSC) << 16;
    OK(ITfKeystrokeMgr_TestKeyDown(keys,key,at,&eaten));
    if (!eaten) { printf("FAIL the input method refused key %02x\n",key); exit(1); }
    OK(ITfKeystrokeMgr_KeyDown(keys,key,at,&eaten));
    at |= (LPARAM)3 << 30;
    OK(ITfKeystrokeMgr_TestKeyUp(keys,key,at,&eaten));
    if (eaten) OK(ITfKeystrokeMgr_KeyUp(keys,key,at,&eaten));
    settle(200);
}
static void mode_word(REFGUID which, LONG value) {
    ITfCompartmentMgr *all;
    ITfCompartment *one;
    VARIANT v = {0};
    OK(ITfThreadMgr_QueryInterface(typing,&IID_ITfCompartmentMgr,(void **)&all));
    OK(ITfCompartmentMgr_GetCompartment(all,which,&one));
    v.vt = VT_I4;
    v.lVal = value;
    OK(ITfCompartment_SetValue(one,typist,&v));
    ITfCompartment_Release(one);
    ITfCompartmentMgr_Release(all);
}
static TF_INPUTPROCESSORPROFILE japanese(ITfInputProcessorProfileMgr *profiles) {
    IEnumTfInputProcessorProfiles *list;
    TF_INPUTPROCESSORPROFILE p;
    WCHAR text[40];
    ULONG n;
    OK(ITfInputProcessorProfileMgr_EnumProfiles(profiles,0x0411,&list));
    do {
        if (IEnumTfInputProcessorProfiles_Next(list,1,&p,&n) != S_OK || !n) {
            puts("FAIL no Japanese input method is installed");
            exit(1);
        }
    } while (p.dwProfileType != TF_PROFILETYPE_INPUTPROCESSOR || !IsEqualGUID(&p.catid,&GUID_TFCAT_TIP_KEYBOARD));
    IEnumTfInputProcessorProfiles_Release(list);
    StringFromGUID2(&p.clsid,text,40);
    printf("input method %ls\n",text);
    return p;
}
static void sit_down(void) {
    ITfInputProcessorProfileMgr *profiles;
    TfEditCookie cookie;
    CLSID holder;
    int waited = 0;
    OK(CoCreateInstance(&CLSID_TF_InputProcessorProfiles,NULL,CLSCTX_INPROC_SERVER,&IID_ITfInputProcessorProfileMgr,(void **)&profiles));
    TF_INPUTPROCESSORPROFILE p = japanese(profiles);
    HWND window = CreateWindowW(L"STATIC",L"field",WS_OVERLAPPEDWINDOW|WS_VISIBLE,80,80,400,200,NULL,NULL,NULL,NULL);
    REQUIRE(window);
    SetForegroundWindow(window);
    SetFocus(window);
    OK(CoCreateInstance(&CLSID_TF_ThreadMgr,NULL,CLSCTX_INPROC_SERVER,&IID_ITfThreadMgr,(void **)&typing));
    OK(ITfThreadMgr_Activate(typing,&typist));
    OK(ITfThreadMgr_CreateDocumentMgr(typing,&typed));
    OK(ITfDocumentMgr_CreateContext(typed,typist,0,(IUnknown *)store,&context,&cookie));
    OK(ITfDocumentMgr_Push(typed,context));
    OK(ITfThreadMgr_SetFocus(typing,typed));
    OK(ITfThreadMgr_QueryInterface(typing,&IID_ITfKeystrokeMgr,(void **)&keys));
    // The first activation on a machine only starts the broker of the input methods.
    while (ITfKeystrokeMgr_GetForeground(keys,&holder) != S_OK) {
        if (waited == 100) { puts("FAIL the input method does not take the keyboard"); exit(1); }
        if (waited++ % 10 == 0) {
            OK(ITfThreadMgr_SetFocus(typing,NULL));
            OK(ITfInputProcessorProfileMgr_ActivateProfile(profiles,TF_PROFILETYPE_INPUTPROCESSOR,p.langid,&p.clsid,&p.guidProfile,NULL,
                TF_IPPMF_FORPROCESS|TF_IPPMF_ENABLEPROFILE|TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE));
            OK(ITfThreadMgr_SetFocus(typing,typed));
        }
        settle(200);
    }
    ITfInputProcessorProfileMgr_Release(profiles);
    REQUIRE(IsEqualGUID(&holder,&p.clsid));
    mode_word(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,1);
    mode_word(&conversion,TF_CONVERSIONMODE_NATIVE|TF_CONVERSIONMODE_FULLSHAPE|TF_CONVERSIONMODE_ROMAN);
    settle(1000);
}
static void stand_up(void) {
    ITfKeystrokeMgr_Release(keys);
    OK(ITfDocumentMgr_Pop(typed,TF_POPF_ALL));
    ITfContext_Release(context);
    ITfDocumentMgr_Release(typed);
    OK(ITfThreadMgr_Deactivate(typing));
    ITfThreadMgr_Release(typing);
}
static void compose(unsigned round) {
    static const WORD order[] = {'N','I','H','O','N','G','O',VK_SPACE,VK_RETURN};
    static const WCHAR kana[] = {0x306b,0x307b,0x3093,0x3054}, word[] = {0x65e5,0x672c,0x8a9e};
    if (!round) { sit_down(); return; }
    if (round > 9) return;
    press(order[round-1]);
    shown();
    if (round == 7) REQUIRE(seen_size == 4 && !memcmp(seen,kana,8) && compositions == 1);
    if (round == 8) REQUIRE(seen_size == 3 && !memcmp(seen,word,6) && compositions == 1);
    if (round == 9) {
        REQUIRE(seen_size == 3 && !memcmp(seen,word,6) && compositions == 0);
        stand_up();
        puts("PASS an installed Japanese input method composes, converts and commits");
    }
}
static unsigned round_number;
static HRESULT inspect(IUnknown *object, ULONG64 revision) {
    store=(ITextStoreACP *)object;
    const char *mode=getenv("COM_CASE");
    REQUIRE(mode && object);
    if (!strcmp(mode,"layout")) placed();
    else if (!strcmp(mode,"compose")) compose(round_number++);
    else if (!round_number++) {
        if (!strcmp(mode,"isolation")) isolation();
        else if (!strcmp(mode,"close")) retained();
        else if (!strcmp(mode,"manager")) manager();
        else {
            if (!strcmp(mode,"refusals")) scenario=REFUSALS;
            if (!strcmp(mode,"methods")) scenario=METHODS;
            if (!strcmp(mode,"bench")) scenario=BENCH;
            script();
        }
    } else if (!strcmp(mode,"manager")) {
        REQUIRE(sessions==1 && revision==3);
    } else if (strcmp(mode,"close") && strcmp(mode,"isolation")) {
        REQUIRE(revision==(scenario==MAIN_SCRIPT?1:scenario==METHODS?3:0));
        reread();
    }
    return S_OK;
}
static void disconnected(void) { if (held) detached(); }
#include "client.h"
