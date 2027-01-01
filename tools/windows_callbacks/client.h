#ifdef _MSC_VER
#pragma comment(linker, "/EXPORT:DllGetClassObject")
#pragma comment(linker, "/EXPORT:DllCanUnloadNow")
#endif
static const IID client_id={0x987583a1,0xb56c,0x47b3,{0xbe,0x3f,0xe5,0x69,0x6c,0xba,0x14,0x06}};
static const CLSID client_class={0x18b4017a,0x4ec9,0x4efc,{0x90,0x30,0xca,0x12,0x4c,0x5f,0x19,0x31}};
static LONG client_refs;
static HRESULT STDMETHODCALLTYPE client_qi(IUnknown *p, REFIID iid, void **out) {
    *out=NULL;
    if (!IsEqualIID(iid,&IID_IUnknown) && !IsEqualIID(iid,&client_id)) return E_NOINTERFACE;
    *out=p;
    InterlockedIncrement(&client_refs);
    return S_OK;
}
static ULONG STDMETHODCALLTYPE client_retain(IUnknown *p) { return InterlockedIncrement(&client_refs); }
static ULONG STDMETHODCALLTYPE client_drop(IUnknown *p) {
    LONG n=InterlockedDecrement(&client_refs);
    if(n==0) disconnected();
    return n;
}
static HRESULT STDMETHODCALLTYPE check_object(IUnknown *p,IUnknown *object,ULONG64 revision) {
    setvbuf(stdout,NULL,_IONBF,0);
    return inspect(object,revision);
}
static struct {
    IUnknownVtbl base;
    HRESULT (STDMETHODCALLTYPE *inspect)(IUnknown *,IUnknown *,ULONG64);
} observer={{client_qi,client_retain,client_drop},check_object};
static IUnknown peer={&observer.base};
static HRESULT STDMETHODCALLTYPE class_qi(IClassFactory *p, REFIID i, void **out) {
    *out=NULL;
    if(!IsEqualIID(i,&IID_IClassFactory) && !IsEqualIID(i,&IID_IUnknown))return E_NOINTERFACE;
    *out=p;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE class_ref(IClassFactory *p){return 1;}
static HRESULT STDMETHODCALLTYPE make(IClassFactory *p,IUnknown *outer,REFIID i,void **out) {
    if (outer) return CLASS_E_NOAGGREGATION;
    return client_qi(&peer,i,out);
}
static HRESULT STDMETHODCALLTYPE lock_server(IClassFactory *p,BOOL flag){return S_OK;}
static IClassFactoryVtbl factory_ops={class_qi,class_ref,class_ref,make,lock_server};
static IClassFactory factory={&factory_ops};
STDAPI DllGetClassObject(REFCLSID r, REFIID i, void **out) {
    if(!IsEqualCLSID(r,&client_class)) return CLASS_E_CLASSNOTAVAILABLE;
    return class_qi(&factory,i,out);
}
STDAPI DllCanUnloadNow(void){return S_FALSE;}
