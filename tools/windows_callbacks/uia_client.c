#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <uiautomationclient.h>
#include <stdio.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { printf("FAIL %d %s\n",__LINE__,#x); return 1; } } while(0)
#define OK(x) do { HRESULT hr_=(x); if (hr_!=S_OK) { printf("FAIL %d %s hr=%08lx\n",__LINE__,#x,(ULONG)hr_); return 2; } } while(0)
static const GUID cls={0xff48dba4,0x60ef,0x4201,{0xaa,0x87,0x54,0x10,0x3e,0xef,0x59,0x4e}};
static const GUID automation={0x30cbe57d,0xd9d0,0x452a,{0xab,0x13,0x7a,0xc5,0xac,0x48,0x25,0xee}};
static const GUID value_id={0xa94cd8b1,0x0844,0x4cd6,{0x9d,0x2d,0x64,0x05,0x37,0xab,0x39,0xe9}};
static const GUID invoke_id={0xfb377fbe,0x8ea6,0x46d5,{0x9c,0x73,0x64,0x99,0x64,0x2d,0x30,0x59}};

// What the handlers saw, in order. The app names the node, and UI Automation carries the report here.
enum { Seen=16 };
static struct { int kind,id,ids[8],count; WCHAR text[32]; } seen[Seen];
static volatile LONG taken;
static HANDLE arrived;
static ULONG STDMETHODCALLTYPE keep(void *self) { return 2; }
static void record(int kind,int id,SAFEARRAY *ids,const WCHAR *text) {
    LONG at=taken;
    if(at==Seen) return;
    seen[at].kind=kind;
    seen[at].id=id;
    if(ids) {
        int n=ids->rgsabound[0].cElements;
        seen[at].count=n;
        memcpy(seen[at].ids,ids->pvData,(n<8?n:8)*sizeof(int));
    }
    if(text) wcsncpy(seen[at].text,text,31);
    printf("event kind=%d id=%d ids=%d last=%d text=%ls\n",kind,id,seen[at].count,
        seen[at].count?seen[at].ids[seen[at].count-1]:0,seen[at].text);
    InterlockedIncrement(&taken);
    SetEvent(arrived);
}
static HRESULT take(REFIID id,const GUID *own,void *self,void **out) {
    *out=NULL;
    if(!IsEqualIID(id,&IID_IUnknown) && !IsEqualIID(id,own)) return E_NOINTERFACE;
    *out=self;
    return S_OK;
}
static const GUID on_structure={0xe81d1b4e,0x11c5,0x42f8,{0x97,0x54,0xe7,0x03,0x6c,0x79,0xf0,0x54}};
static const GUID on_property={0x40cd37d4,0xc756,0x4b0c,{0x8c,0x6f,0xbd,0xdf,0xee,0xb1,0x3b,0x50}};
static const GUID on_focus={0xc270f6b5,0x5c69,0x4290,{0x97,0x45,0x7a,0x7f,0x97,0x16,0x94,0x68}};
static HRESULT STDMETHODCALLTYPE structure_qi(IUIAutomationStructureChangedEventHandler *p,REFIID i,void **o) { return take(i,&on_structure,p,o); }
static HRESULT STDMETHODCALLTYPE property_qi(IUIAutomationPropertyChangedEventHandler *p,REFIID i,void **o) { return take(i,&on_property,p,o); }
static HRESULT STDMETHODCALLTYPE focus_qi(IUIAutomationFocusChangedEventHandler *p,REFIID i,void **o) { return take(i,&on_focus,p,o); }
static IUIAutomation *watching;
static IUIAutomationElement *watched;
static HRESULT STDMETHODCALLTYPE structure(IUIAutomationStructureChangedEventHandler *p,IUIAutomationElement *e,enum StructureChangeType t,SAFEARRAY *ids) {
    SAFEARRAY *own=NULL;
    BOOL root=FALSE;
    IUIAutomation_CompareElements(watching,e,watched,&root);
    if(!ids || !ids->rgsabound[0].cElements) { ids=0; IUIAutomationElement_GetRuntimeId(e,&own); }
    record(1,t,ids?ids:own,root?L"root":L"");
    SafeArrayDestroy(own);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE property(IUIAutomationPropertyChangedEventHandler *p,IUIAutomationElement *e,PROPERTYID id,VARIANT v) {
    record(2,id,NULL,V_VT(&v)==VT_BSTR?V_BSTR(&v):L"?");
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE focus(IUIAutomationFocusChangedEventHandler *p,IUIAutomationElement *e) {
    BSTR name=NULL;
    HRESULT hr=IUIAutomationElement_get_CachedName(e,&name);
    // Other windows on the desktop may take the focus while this runs.
    if(hr==S_OK && name && !wcscmp(name,L"Added")) record(3,0,NULL,name);
    SysFreeString(name);
    return S_OK;
}
static int await(LONG count) {
    ULONGLONG until=GetTickCount64()+10000;
    while(taken<count && GetTickCount64()<until) WaitForSingleObject(arrived,200);
    return taken>=count;
}
static int saw(int kind,int id,int a,int b,const WCHAR *text) {
    for(LONG i=0;i<taken;i++) {
        int n=seen[i].count;
        if(seen[i].kind==kind && seen[i].id==id && (!a || (n>=2 && seen[i].ids[n-2]==a && seen[i].ids[n-1]==b))
            && !wcscmp(seen[i].text,text)) return 1;
    }
    return 0;
}
static int events(IUIAutomation *client,IUIAutomationElement *root,IUIAutomationElement *child) {
    static IUIAutomationStructureChangedEventHandlerVtbl sv={structure_qi,(void *)keep,(void *)keep,structure};
    static IUIAutomationPropertyChangedEventHandlerVtbl pv={property_qi,(void *)keep,(void *)keep,property};
    static IUIAutomationFocusChangedEventHandlerVtbl fv={focus_qi,(void *)keep,(void *)keep,focus};
    static IUIAutomationStructureChangedEventHandler s={&sv};
    static IUIAutomationPropertyChangedEventHandler p={&pv};
    static IUIAutomationFocusChangedEventHandler f={&fv};
    PROPERTYID name=UIA_NamePropertyId;
    watching=client;
    watched=root;
    IUIAutomationCacheRequest *cache;
    IUIAutomationInvokePattern *button=NULL;
    arrived=CreateEventW(NULL,FALSE,FALSE,NULL);
    CHECK(arrived);
    OK(IUIAutomation_CreateCacheRequest(client,&cache));
    OK(IUIAutomationCacheRequest_AddProperty(cache,UIA_NamePropertyId));
    OK(IUIAutomation_AddStructureChangedEventHandler(client,root,TreeScope_Subtree,NULL,&s));
    OK(IUIAutomation_AddPropertyChangedEventHandlerNativeArray(client,root,TreeScope_Subtree,NULL,&p,&name,1));
    OK(IUIAutomation_AddFocusChangedEventHandler(client,cache,&f));
    OK(IUIAutomationElement_GetCurrentPatternAs(child,UIA_InvokePatternId,&invoke_id,(void**)&button));
    CHECK(button);
    OK(IUIAutomationInvokePattern_Invoke(button));
    int first=await(3);
    CHECK(first);
    CHECK(saw(1,StructureChangeType_ChildAdded,2,1,L""));
    CHECK(saw(2,UIA_NamePropertyId,0,0,L"Renamed"));
    CHECK(saw(3,0,0,0,L"Added"));
    OK(IUIAutomationInvokePattern_Invoke(button));
    int second=await(5);
    CHECK(second);
    CHECK(saw(1,StructureChangeType_ChildrenReordered,0,0,L"root"));
    CHECK(saw(1,StructureChangeType_ChildRemoved,2,1,L"root"));
    CHECK(taken==5);
    OK(IUIAutomation_RemoveAllEventHandlers(client));
    OK(IUIAutomationInvokePattern_Invoke(button));
    IUIAutomationInvokePattern_Release(button);
    IUIAutomationCacheRequest_Release(cache);
    puts("PASS added, renamed, focused, reordered and removed each arrive once");
    return 0;
}

int main(int argc,char **argv) {
    setvbuf(stdout,NULL,_IONBF,0);
    OK(CoInitializeEx(NULL,COINIT_MULTITHREADED));
    IUIAutomation *client;
    OK(CoCreateInstance(&cls,NULL,CLSCTX_INPROC_SERVER,&automation,(void **)&client));
    HWND hwnd=NULL;
    for(int i=0;i<100 && !hwnd;i++) {
        hwnd=FindWindowW(L"hirsel.window",NULL);
        if(!hwnd) Sleep(20);
    }
    CHECK(hwnd);
    DWORD pid;
    GetWindowThreadProcessId(hwnd,&pid);
    CHECK(pid!=GetCurrentProcessId());
    printf("client=%lu provider=%lu\n",GetCurrentProcessId(),pid);
    IUIAutomationElement *root=NULL,*child=NULL,*parent=NULL;
    IUIAutomationTreeWalker *walker;
    BSTR name=NULL;
    // The window exists a moment before the program attaches its tree.
    for(int i=0;i<100;i++) {
        OK(IUIAutomation_ElementFromHandle(client,hwnd,&root));
        CHECK(root);
        OK(IUIAutomationElement_get_CurrentName(root,&name));
        printf("root=%ls\n",name);
        if(name && !wcscmp(name,L"Notes")) break;
        SysFreeString(name);
        name=NULL;
        IUIAutomationElement_Release(root);
        root=NULL;
        Sleep(20);
    }
    CHECK(name && !wcscmp(name,L"Notes"));
    SysFreeString(name);
    OK(IUIAutomation_get_RawViewWalker(client,&walker));
    OK(IUIAutomationTreeWalker_GetFirstChildElement(walker,root,&child));
    // The host window can also contribute a title bar and scrollbars.
    for(unsigned seen=0;child && seen<16;seen++) {
        name=NULL;
        OK(IUIAutomationElement_get_CurrentName(child,&name));
        printf("child %u name=%ls\n",seen,name?name:L"(none)");
        BOOL found=name && !wcscmp(name,L"Title");
        SysFreeString(name);
        if(found) break;
        IUIAutomationElement *next=NULL;
        OK(IUIAutomationTreeWalker_GetNextSiblingElement(walker,child,&next));
        IUIAutomationElement_Release(child);
        child=next;
    }
    CHECK(child);
    OK(IUIAutomationElement_get_CurrentName(child,&name));
    CHECK(name && !wcscmp(name,L"Title"));
    SysFreeString(name);
    if(argc>1 && !strcmp(argv[1],"events")) return events(client,root,child);
    CONTROLTYPEID role;
    OK(IUIAutomationElement_get_CurrentControlType(child,&role));
    CHECK(role==UIA_EditControlTypeId);
    RECT r;
    OK(IUIAutomationElement_get_CurrentBoundingRectangle(child,&r));
    printf("role=%d bounds=%ld,%ld,%ld,%ld\n",role,r.left,r.top,r.right,r.bottom);
    CHECK(r.left==100 && r.top==120 && r.right==300 && r.bottom==160);
    IUIAutomationValuePattern *value=NULL;
    OK(IUIAutomationElement_GetCurrentPatternAs(child,UIA_ValuePatternId,&value_id,(void**)&value));
    CHECK(value);
    BSTR text=NULL;
    OK(IUIAutomationValuePattern_get_CurrentValue(value,&text));
    CHECK(text && !wcscmp(text,L"Ink"));
    SysFreeString(text);
    IUIAutomationValuePattern_Release(value);
    OK(IUIAutomationTreeWalker_GetParentElement(walker,child,&parent));
    CHECK(parent);
    BOOL same=FALSE;
    OK(IUIAutomation_CompareElements(client,parent,root,&same));
    CHECK(same);
    puts("PASS Notes -> Title edit Ink -> Notes");
    IUIAutomationInvokePattern *button=NULL;
    OK(IUIAutomationElement_GetCurrentPatternAs(child,UIA_InvokePatternId,&invoke_id,(void**)&button));
    CHECK(button);
    OK(IUIAutomationInvokePattern_Invoke(button));
    IUIAutomationInvokePattern_Release(button);
    IUIAutomationElement_Release(child);
    IUIAutomationElement_Release(parent);
    IUIAutomationElement_Release(root);
    IUIAutomationTreeWalker_Release(walker);
    IUIAutomation_Release(client);
    CoUninitialize();
    return 0;
}
