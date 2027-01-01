#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <uiautomationclient.h>
#include <stdio.h>

#define CHECK(x) do { if (!(x)) { printf("FAIL %d %s\n",__LINE__,#x); return 1; } } while(0)
#define OK(x) do { HRESULT hr_=(x); if (hr_!=S_OK) { printf("FAIL %d %s hr=%08lx\n",__LINE__,#x,(ULONG)hr_); return 2; } } while(0)
static const GUID cls={0xff48dba4,0x60ef,0x4201,{0xaa,0x87,0x54,0x10,0x3e,0xef,0x59,0x4e}};
static const GUID automation={0x30cbe57d,0xd9d0,0x452a,{0xab,0x13,0x7a,0xc5,0xac,0x48,0x25,0xee}};
static const GUID value_id={0xa94cd8b1,0x0844,0x4cd6,{0x9d,0x2d,0x64,0x05,0x37,0xab,0x39,0xe9}};
static const GUID invoke_id={0xfb377fbe,0x8ea6,0x46d5,{0x9c,0x73,0x64,0x99,0x64,0x2d,0x30,0x59}};

int main(void) {
    setvbuf(stdout,NULL,_IONBF,0);
    OK(CoInitializeEx(NULL,COINIT_MULTITHREADED));
    IUIAutomation *client;
    OK(CoCreateInstance(&cls,NULL,CLSCTX_INPROC_SERVER,&automation,(void **)&client));
    HWND hwnd=NULL;
    for(int i=0;i<100 && !hwnd;i++) {
        hwnd=FindWindowW(L"hirsel.com",NULL);
        if(!hwnd) Sleep(20);
    }
    CHECK(hwnd);
    DWORD pid;
    GetWindowThreadProcessId(hwnd,&pid);
    CHECK(pid!=GetCurrentProcessId());
    printf("client=%lu provider=%lu\n",GetCurrentProcessId(),pid);
    IUIAutomationElement *root=NULL,*child=NULL,*parent=NULL;
    IUIAutomationTreeWalker *walker;
    OK(IUIAutomation_ElementFromHandle(client,hwnd,&root));
    CHECK(root);
    BSTR name=NULL;
    OK(IUIAutomationElement_get_CurrentName(root,&name));
    printf("root=%ls\n",name);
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
