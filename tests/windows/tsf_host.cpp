#include "test_store.h"
#include <fstream>
#include <filesystem>
#include <UIAutomation.h>
namespace {
// Real WS_POPUP windows must never flash over the user's work. Bind the
// test thread to its own non-interactive desktop before COM or HWND creation.
// Do not switch the visible desktop or fall back to it on failure.
class TestDesktop {
    HDESK original_=GetThreadDesktop(GetCurrentThreadId());
    HDESK desktop_=nullptr;
public:
    TestDesktop() {
        auto name=L"ModianWubi.Test."+std::to_wstring(GetCurrentProcessId())+L"."+std::to_wstring(GetTickCount64());
        constexpr DWORD access=DESKTOP_CREATEWINDOW|DESKTOP_CREATEMENU|DESKTOP_READOBJECTS|
                               DESKTOP_WRITEOBJECTS|DESKTOP_ENUMERATE;
        if (!original_) throw std::runtime_error("GetThreadDesktop failed");
        desktop_=CreateDesktopW(name.c_str(),nullptr,nullptr,0,access,nullptr);
        if (!desktop_ || !SetThreadDesktop(desktop_)) {
            auto error=GetLastError();
            if (desktop_) CloseDesktop(desktop_);
            throw std::runtime_error("Test desktop unavailable, Win32 "+std::to_string(error));
        }
        std::cout<<"TSF test desktop isolated\n";
    }
    ~TestDesktop() {
        SetThreadDesktop(original_);
        CloseDesktop(desktop_);
    }
    TestDesktop(const TestDesktop&)=delete;
    TestDesktop& operator=(const TestDesktop&)=delete;
};
// TF_TMAE_NOACTIVATETIP keeps system IMEs inactive. Windows rejects the
// foreground key and provider subscriptions of an isolated, unregistered DLL.
// Scope those two sinks to this test thread. The installed probe tests their
// actual Windows registration. Keep TSF handling the document and UI elements.
class LocalKeys final : public ITfThreadMgr, public ITfKeystrokeMgr, public ITfSourceSingle {
    ComPtr<ITfThreadMgr> real_;
    LONG refs_=1;
public:
    GUID service=md::ServiceId;
    ComPtr<ITfKeyEventSink> sink;
    ComPtr<ITfFunctionProvider> functions;
    STDMETHODIMP AdviseSingleSink(TfClientId,REFIID iid,IUnknown* ptr) override {
        if (iid!=__uuidof(ITfFunctionProvider) || !ptr || functions) return E_INVALIDARG;
        return ptr->QueryInterface(IID_PPV_ARGS(&functions));
    }
    STDMETHODIMP UnadviseSingleSink(TfClientId,REFIID iid) override {
        if (iid!=__uuidof(ITfFunctionProvider) || !functions) return E_INVALIDARG;
        functions.Reset();return S_OK;
    }
    explicit LocalKeys(ITfThreadMgr* tm):real_(tm){}
    STDMETHODIMP QueryInterface(REFIID iid,void** out) override {
        if (!out) return E_POINTER;
        if (iid==IID_IUnknown || iid==__uuidof(ITfThreadMgr)) *out=static_cast<ITfThreadMgr*>(this);
        else if (iid==__uuidof(ITfKeystrokeMgr)) *out=static_cast<ITfKeystrokeMgr*>(this);
        else if (iid==__uuidof(ITfSourceSingle)) *out=static_cast<ITfSourceSingle*>(this);
        else return real_->QueryInterface(iid,out);
        AddRef();return S_OK;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs_); }
    STDMETHODIMP_(ULONG) Release() override {
        auto n=InterlockedDecrement(&refs_);
        if (!n) delete this;
        return n;
    }
    STDMETHODIMP Activate(TfClientId* id) override {return real_->Activate(id);}
    STDMETHODIMP Deactivate() override {return real_->Deactivate();}
    STDMETHODIMP CreateDocumentMgr(ITfDocumentMgr** out) override {return real_->CreateDocumentMgr(out);}
    STDMETHODIMP EnumDocumentMgrs(IEnumTfDocumentMgrs** out) override {return real_->EnumDocumentMgrs(out);}
    STDMETHODIMP GetFocus(ITfDocumentMgr** out) override {return real_->GetFocus(out);}
    STDMETHODIMP SetFocus(ITfDocumentMgr* d) override {return real_->SetFocus(d);}
    STDMETHODIMP AssociateFocus(HWND w,ITfDocumentMgr* d,ITfDocumentMgr** prev) override {return real_->AssociateFocus(w,d,prev);}
    STDMETHODIMP IsThreadFocus(BOOL* focus) override {return real_->IsThreadFocus(focus);}
    STDMETHODIMP GetFunctionProvider(REFCLSID id,ITfFunctionProvider** out) override {
        if (id==service) return functions?functions.CopyTo(out):TF_E_NOPROVIDER;
        return real_->GetFunctionProvider(id,out);
    }
    STDMETHODIMP EnumFunctionProviders(IEnumTfFunctionProviders** out) override {return real_->EnumFunctionProviders(out);}
    STDMETHODIMP GetGlobalCompartment(ITfCompartmentMgr** out) override {return real_->GetGlobalCompartment(out);}
    STDMETHODIMP AdviseKeyEventSink(TfClientId,ITfKeyEventSink* keys,BOOL foreground) override {
        if (!keys || !foreground || sink) return E_INVALIDARG;
        sink=keys;return S_OK;
    }
    STDMETHODIMP UnadviseKeyEventSink(TfClientId) override {sink.Reset();return S_OK;}
    STDMETHODIMP GetForeground(CLSID* id) override {*id=service;return S_OK;}
    STDMETHODIMP TestKeyDown(WPARAM,LPARAM,BOOL*) override {return E_NOTIMPL;}
    STDMETHODIMP TestKeyUp(WPARAM,LPARAM,BOOL*) override {return E_NOTIMPL;}
    STDMETHODIMP KeyDown(WPARAM,LPARAM,BOOL*) override {return E_NOTIMPL;}
    STDMETHODIMP KeyUp(WPARAM,LPARAM,BOOL*) override {return E_NOTIMPL;}
    STDMETHODIMP GetPreservedKey(ITfContext*,const TF_PRESERVEDKEY*,GUID*) override {return E_NOTIMPL;}
    STDMETHODIMP IsPreservedKey(REFGUID,const TF_PRESERVEDKEY*,BOOL*) override {return E_NOTIMPL;}
    STDMETHODIMP PreserveKey(TfClientId,REFGUID,const TF_PRESERVEDKEY*,const WCHAR*,ULONG) override {return E_NOTIMPL;}
    STDMETHODIMP UnpreserveKey(REFGUID,const TF_PRESERVEDKEY*) override {return E_NOTIMPL;}
    STDMETHODIMP SetPreservedKeyDescription(REFGUID,const WCHAR*,ULONG) override {return E_NOTIMPL;}
    STDMETHODIMP GetPreservedKeyDescription(REFGUID,BSTR*) override {return E_NOTIMPL;}
    STDMETHODIMP SimulatePreservedKey(ITfContext*,REFGUID,BOOL*) override {return E_NOTIMPL;}
};

void save(HWND hwnd,const std::filesystem::path& destination) {
    RECT r{};
    GetClientRect(hwnd,&r);
    auto dc=GetDC(hwnd);
    auto mem=CreateCompatibleDC(dc);
    BITMAPINFO info{};
    auto& h=info.bmiHeader;
    h.biSize=sizeof(h); h.biWidth=r.right;h.biHeight=-r.bottom;h.biPlanes=1;
    h.biBitCount=32; h.biCompression=BI_RGB;
    void* pixels=nullptr;
    auto image=CreateDIBSection(mem,&info,DIB_RGB_COLORS,&pixels,nullptr,0);
    CHECK(image && pixels);
    auto old=SelectObject(mem,image);
    SendMessageW(hwnd,WM_PRINTCLIENT,reinterpret_cast<WPARAM>(mem),PRF_CLIENT);
    GdiFlush();
    BITMAPFILEHEADER head{};
    head.bfType=0x4d42;
    head.bfOffBits=sizeof(head)+sizeof(h);
    head.bfSize=head.bfOffBits+4*r.right*r.bottom;
    std::ofstream out(destination,std::ios::binary);
    out.write(reinterpret_cast<const char*>(&head),sizeof(head));
    out.write(reinterpret_cast<const char*>(&h),sizeof(h));
    out.write(static_cast<char*>(pixels),4*r.right*r.bottom);
    CHECK(out.good());
    SelectObject(mem,old);
    DeleteObject(image);DeleteDC(mem);ReleaseDC(hwnd,dc);
}
using CreateClass=HRESULT(WINAPI*)(REFCLSID,REFIID,void**);
using CanUnload=HRESULT(WINAPI*)();
void test(HMODULE dll,CanUnload unload,bool stress,bool numbersOnly) {
    const bool upgrade=dll==nullptr;
    const auto first=upgrade?md::PreviousService:md::ServiceId;
    ComPtr<IClassFactory> factory;
    if (upgrade) {
        OK(CoGetClassObject(first,CLSCTX_INPROC_SERVER,nullptr,IID_PPV_ARGS(&factory)));
        CHECK(GetModuleHandleW(L"ModianWubi.2.0.6.dll")!=nullptr);
    } else {
        auto create=reinterpret_cast<CreateClass>(static_cast<void*>(reinterpret_cast<void*>(GetProcAddress(dll,"DllGetClassObject"))));
        CHECK(create);
        CHECK(GetProcAddress(dll,"DllRegisterServer") && GetProcAddress(dll,"DllUnregisterServer"));
        OK(create(first,IID_PPV_ARGS(&factory)));
        CHECK(unload()==S_FALSE);
    }
    ComPtr<ITfTextInputProcessorEx> tip;
    OK(factory->CreateInstance(nullptr,IID_PPV_ARGS(&tip)));
    if (upgrade) {
        // Hold the old factory and instance across an external upgrade.
        // Wait before creating the private TSF manager so that it never
        // has to process a registration change on the UAC desktop.
        auto registered=[](REFCLSID id) {
            WCHAR guid[40]{};
            CHECK(StringFromGUID2(id,guid,40)>0);
            auto path=std::wstring(L"SOFTWARE\\Classes\\CLSID\\")+guid+L"\\InprocServer32";
            DWORD size=0;
            auto rc=RegGetValueW(HKEY_LOCAL_MACHINE,path.c_str(),nullptr,RRF_RT_REG_SZ,nullptr,nullptr,&size);
            CHECK(rc==ERROR_SUCCESS || rc==ERROR_FILE_NOT_FOUND || rc==ERROR_PATH_NOT_FOUND);
            return rc==ERROR_SUCCESS && size>2;
        };
        CHECK(!registered(md::ServiceId));
        std::cout<<"READY retained 2.0.6, PID "<<GetCurrentProcessId()<<"\n";
        const auto until=GetTickCount64()+300000;
        while (registered(first) || !registered(md::ServiceId)) {
            if (GetTickCount64()>=until) throw std::runtime_error("upgrade wait expired");
            Sleep(250);
        }
        Sleep(2500);
    }
    ComPtr<ITfTextInputProcessor> base;
    OK(tip.As(&base));
    ComPtr<ITfKeyEventSink> key;
    OK(tip.As(&key));
    ComPtr<ITfFnConfigure> config;
    OK(tip.As(&config));
    BSTR description=nullptr;
    OK(config->GetDisplayName(&description));
    CHECK(std::wstring(description)==L"墨点五笔设置");SysFreeString(description);
    CHECK(config->Show(nullptr,0x409,md::ProfileId)==E_INVALIDARG);
    ComPtr<ITfFunctionProvider> provider;
    OK(tip.As(&provider));
    ComPtr<IUnknown> option;
    OK(provider->GetFunction(GUID_NULL,__uuidof(ITfFnConfigure),&option));
    CHECK(option);
    ComPtr<ITfThreadMgrEx> thread;
    OK(CoCreateInstance(CLSID_TF_ThreadMgr,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&thread)));
    TfClientId appId=0,tipId=0;
    OK(thread->ActivateEx(&appId,TF_TMAE_NOACTIVATETIP|TF_TMAE_NOACTIVATEKEYBOARDLAYOUT));
    ComPtr<ITfClientId> clients;
    OK(thread.As(&clients));
    OK(clients->GetClientId(first,&tipId));
    ComPtr<ITfDocumentMgr> document;
    OK(thread->CreateDocumentMgr(&document));
    ComPtr<Host> host;
    host.Attach(new Host);
    CHECK(host->window);
    ComPtr<ITfContext> ctx;
    TfEditCookie edit=0;
    OK(document->CreateContext(appId,0,static_cast<ITextStoreACP*>(host.Get()),&ctx,&edit));
    OK(document->Push(ctx.Get()));
    OK(thread->SetFocus(document.Get()));
    ComPtr<ITfSource> events;
    OK(thread.As(&events));
    DWORD cookie=TF_INVALID_COOKIE;
    OK(events->AdviseSink(__uuidof(ITfUIElementSink),static_cast<ITfUIElementSink*>(host.Get()),&cookie));
    ComPtr<LocalKeys> local;
    local.Attach(new LocalKeys(thread.Get()));
    local->service=first;
    OK(tip->ActivateEx(local.Get(),tipId,TF_TMF_UIELEMENTENABLEDONLY));
    CHECK(local->sink.Get()==key.Get());
    {
        ComPtr<ITfFunctionProvider> settingsProvider;
        OK(local->GetFunctionProvider(first,&settingsProvider));
        CHECK(settingsProvider);
        ComPtr<IUnknown> configure;
        OK(settingsProvider->GetFunction(GUID_NULL,__uuidof(ITfFnConfigure),&configure));
        ComPtr<ITfFnConfigure> dialog;
        OK(configure.As(&dialog));
        BSTR caption=nullptr;
        OK(dialog->GetDisplayName(&caption));
        CHECK(caption && std::wstring(caption)==L"墨点五笔设置");
        SysFreeString(caption);
    }
    OK(key->OnSetFocus(TRUE));
    // Pumping Windows messages can import desktop modifier changes. Define
    // the state of each synthetic key on this test thread, just like chord().
    auto plainKeys=[]() {
        BYTE state[256]{};
        if (!SetKeyboardState(state)) throw std::runtime_error("SetKeyboardState failed");
    };
    // Top-row digits normally go straight to the application. Emulate its
    // insertion as well as TSF consuming keys, including a repeated query of
    // the same physical key. No events are sent to the interactive desktop.
    auto numeric=[&](std::string_view sequence,int probes,bool keypad=false) {
        host->setDocument(L"",0,0);
        for (char ch:sequence) {
            plainKeys();
            UINT vk=ch=='.' ? (keypad?VK_DECIMAL:VK_OEM_PERIOD) :
                    ch==',' ? VK_OEM_COMMA : ch=='/' ? VK_OEM_2 :
                    keypad ? VK_NUMPAD0+(ch-'0') : UINT(ch);
            LPARAM scan=1|(MapVirtualKeyW(vk,MAPVK_VK_TO_VSC)<<16);
            BOOL taken=TRUE;
            const auto reads=host->textReads;
            for (int i=0;i<probes;++i) {
                BOOL prior=taken;
                OK(key->OnTestKeyDown(ctx.Get(),vk,scan,&taken));
                CHECK(!i || taken==prior);
                CHECK(host->textReads==reads);
            }
            if (taken) OK(key->OnKeyDown(ctx.Get(),vk,scan,&taken));
            if (!taken) {
                auto pos=LONG(host->doc.size()+1);
                host->setDocument(host->doc+wchar_t(ch),pos,pos);
            }
            BOOL up=FALSE;
            OK(key->OnTestKeyUp(ctx.Get(),vk,scan|0xc0000000,&up));
            if (up) OK(key->OnKeyUp(ctx.Get(),vk,scan|0xc0000000,&up));
            host->drain();
        }
        return host->doc;
    };
    auto simulate=[&](UINT vk,bool expected=true,bool wait=true,bool chord=false) {
        if (!chord) plainKeys();
        BOOL eaten=FALSE;
        OK(key->OnTestKeyDown(ctx.Get(),vk,0,&eaten));
        if (!!eaten!=expected) std::cerr<<"vk "<<vk<<" test-eaten "<<eaten<<" expected "<<expected<<"\n";
        CHECK(!!eaten==expected);
        if (!eaten) return;
        OK(key->OnKeyDown(ctx.Get(),vk,0,&eaten));
        if (!eaten) std::cerr<<"vk "<<vk<<" down failed, doc "<<host->doc.size()<<" started "<<host->began<<"\n";
        CHECK(eaten);
        OK(key->OnTestKeyUp(ctx.Get(),vk,0,&eaten));
        CHECK(eaten);
        OK(key->OnKeyUp(ctx.Get(),vk,0,&eaten));
        CHECK(eaten);
        if (wait) host->drain();
    };
    auto checkNumbers=[&]() {
        for (int queries : {0,1,2,3}) CHECK(numeric("3.8.8",queries)==L"3.8.8");
        CHECK(numeric("12,345.67",2)==L"12,345.67");
        CHECK(numeric("3..8",2)==L"3.。8");
        if (!upgrade || GetModuleHandleW(md::library().c_str())) {
            CHECK(numeric("8",2)==L"8");
            simulate('X');
            simulate(VK_BACK);
            simulate(VK_OEM_PERIOD);
            CHECK(host->doc==L"8。");
            std::cout<<"PASS 8x Backspace period -> 8U+3002\n";
        }
        std::cout<<"PASS top row 3.8.8 (0-3 queries), 12,345.67 and mixed punctuation\n";
    };
    auto finish=[&]() {
        OK(events->UnadviseSink(cookie));
        OK(thread->SetFocus(nullptr));
        OK(document->Pop(TF_POPF_ALL));
        ctx.Reset();
        document.Reset();
        if (upgrade || stress) {
            // Pump outstanding callbacks before shutting down the STA.
            for (int i=0;i<5;++i) {
                MsgWaitForMultipleObjectsEx(0,nullptr,20,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
                host->drain();
            }
        }
        OK(thread->Deactivate());
    };
    // Run only the fixed numeric samples in a fresh process against the
    // installed DLL. No candidate selection, learning or desktop input.
    if (numbersOnly) {
        checkNumbers();
        if (upgrade) {
            // Both activations use the same TSF document and the old
            // instance stays mapped while COM resolves the new release.
            OK(key->OnSetFocus(FALSE));
            OK(tip->Deactivate());
            CHECK(!local->sink && !local->functions);
            auto previous=std::move(tip);
            local->service=md::ServiceId;
            OK(clients->GetClientId(md::ServiceId,&tipId));
            OK(CoCreateInstance(md::ServiceId,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&tip)));
            CHECK(GetModuleHandleW(md::library().c_str()));
            CHECK(GetModuleHandleW(L"ModianWubi.2.0.6.dll"));
            OK(tip.As(&key));
            OK(tip->ActivateEx(local.Get(),tipId,TF_TMF_UIELEMENTENABLEDONLY));
            CHECK(local->sink.Get()==key.Get());
            OK(key->OnSetFocus(TRUE));
            checkNumbers();
            CHECK(previous.Get()!=tip.Get());
            std::cout<<"PASS new COM class in the same document, PID "<<GetCurrentProcessId()<<"\n";
        }
        OK(tip->Deactivate());
        finish();
        return;
    }
    auto type=[&](std::string_view codes) { for (unsigned char k:codes) simulate(UINT(k)); };
    const auto initialCaretReads=host->caretReads;
    type("WQVB");
    std::cout<<"TSF inline: "<<host->began<<" begin, "<<host->updates<<" candidate updates, "
             <<host->doc.size()<<" UTF-16 units, "<<host->caretReads-initialCaretReads<<" caret reads\n";
    CHECK(host->doc==L"wqvb");
    CHECK(host->began==1 && host->ended==0);
    CHECK(host->uiId!=TF_INVALID_UIELEMENTID);
    {
        ComPtr<ITfUIElementMgr> ui;
        OK(thread.As(&ui));
        ComPtr<ITfUIElement> uiElem;
        OK(ui->GetUIElement(host->uiId,&uiElem));
        ComPtr<ITfCandidateListUIElementBehavior> choices;
        OK(uiElem.As(&choices));
        UINT count=0;
        OK(choices->GetCount(&count));
        CHECK(count>=2);
        UINT pages=0;
        OK(choices->GetPageIndex(nullptr,0,&pages));
        CHECK(pages>0);
        std::vector<UINT> indices(pages,777);
        OK(choices->GetPageIndex(indices.data(),pages,&pages));
        CHECK(indices.front()==0);
        UINT badIndex=3;
        CHECK(choices->SetPageIndex(&badIndex,1)==E_INVALIDARG);
        CHECK(choices->SetSelection(count)==E_INVALIDARG);
        BSTR word=nullptr;
        OK(choices->GetString(0,&word));
        CHECK(std::wstring(word)==L"你好");
        SysFreeString(word);
        // Applications drawing their own candidate list can choose a different
        // page size. A selection update must keep the host's page boundaries.
        UINT customPages[2]={0,1};
        OK(choices->SetPageIndex(customPages,2));
        OK(choices->SetSelection(1));
        host->drain();
        UINT currentPage=999;
        OK(choices->GetCurrentPage(&currentPage));
        CHECK(currentPage==1);
        UINT actualPages[2]={999,999};
        OK(choices->GetPageIndex(actualPages,2,&pages));
        CHECK(pages==2 && actualPages[0]==0 && actualPages[1]==1);
        DWORD flags=0;
        OK(choices->GetUpdatedFlags(&flags));
        CHECK((flags & TF_CLUIE_SELECTION) && !(flags & TF_CLUIE_STRING));
        OK(choices->GetString(1,&word));
        CHECK(std::wstring(word)==L"您好");
        SysFreeString(word);
        OK(choices->Finalize());
        host->drain();
        CHECK(host->doc==L"您好");
        CHECK(host->ended==1 && host->hidden==1);
        CHECK(FAILED(choices->Finalize()) && FAILED(choices->Abort()));
        OK(choices->GetCount(&count));CHECK(count==0);
    }
    type("KHLG ");
    CHECK(host->doc==L"您好中国");
    type("GGTTLTIF");
    CHECK(host->doc==L"您好中国五笔输入法");
    type("WQV");
    simulate(VK_ESCAPE);
    CHECK(host->doc==L"您好中国五笔输入法");
    type("ZNIHAO ");
    CHECK(host->doc==L"您好中国五笔输入法你好");
    type("WQ");
    OK(key->OnSetFocus(FALSE));
    host->drain();
    OK(key->OnSetFocus(TRUE));
    CHECK(host->doc==L"您好中国五笔输入法你好");
    host->setDocument(L"",0,0);
    simulate(VK_OEM_3);
    type("NI KHLG ");
    CHECK(host->doc==L"你中国");
    simulate(VK_OEM_3);simulate(VK_ESCAPE);type("WQVB ");
    CHECK(host->doc==L"你中国你好");
    std::cout<<"PASS temporary Pinyin with backtick, selection, cancel and Wubi return\n";
    host->setDocument(L"abc",1,2);
    type("WQVB");
    CHECK(host->doc==L"abc");
    simulate(VK_ESCAPE);
    CHECK(host->doc==L"abc" && host->a==1 && host->b==2);
    type("KHLG ");
    CHECK(host->doc==L"a中国c");
    host->setDocument(L"",0,0);
    host->allow=false;
    type("WQVB");
    CHECK(host->doc.empty());
    type(" ");
    CHECK(host->doc==L"你好");
    host->allow=true;
    host->disable(true);
    simulate('N',false);
    host->disable(false);
    LONG_PTR normal=GetWindowLongPtrW(host->window,GWL_STYLE);
    SetWindowLongPtrW(host->window,GWL_STYLE,normal|ES_PASSWORD);
    simulate('B',false);
    SetWindowLongPtrW(host->window,GWL_STYLE,normal);
    host->defer=true;
    simulate('K',true,false);
    host->drain();
    type("HLG ");
    CHECK(host->doc==L"你好中国");
    simulate(VK_OEM_1);type("HELLO");simulate(VK_RETURN);
    CHECK(host->doc==L"你好中国 hello");
    type("WQVB ");
    CHECK(host->doc==L"你好中国 hello 你好");
    host->setDocument(L"",0,0);
    simulate(VK_OEM_1);type("HELLO");simulate(VK_RETURN);
    simulate(VK_OEM_1);type("WORLD ");
    CHECK(host->doc==L"hello world");
    host->setDocument(L"",0,0);
    simulate(VK_OEM_1);type("HELLO ");
    simulate(VK_OEM_1);type("WORLD");simulate(VK_OEM_PERIOD);simulate(VK_RETURN);
    CHECK(host->doc==L"hello world.");
    host->setDocument(L"你好。旧",3,4);
    simulate(VK_OEM_1);type("OK");simulate(VK_RETURN);
    CHECK(host->doc==L"你好。ok");
    host->setDocument(L"中旧文",1,2);
    simulate(VK_OEM_1);type("OK");simulate(VK_RETURN);
    CHECK(host->doc==L"中 ok 文");
    host->setDocument(L"中旧。",1,2);
    simulate(VK_OEM_1);type("OK");simulate(VK_RETURN);
    CHECK(host->doc==L"中 ok。");
    host->setDocument(L"",0,0);
    simulate(VK_OEM_2);
    CHECK(host->doc==L"、");
    simulate(VK_OEM_1);type("ABC");simulate(VK_OEM_2);type("XYZ ");
    CHECK(host->doc==L"、abc/xyz");
    type("KHLG");simulate(VK_OEM_1);
    CHECK(host->doc==L"、abc/xyz跨国");
    simulate(VK_OEM_1);simulate(VK_OEM_1);
    CHECK(host->doc==L"、abc/xyz跨国；");
    auto shiftTap=[&]() {
        plainKeys();
        BOOL eaten=FALSE;
        OK(key->OnTestKeyDown(ctx.Get(),VK_SHIFT,0x360001,&eaten));
        CHECK(!eaten);
        OK(key->OnTestKeyUp(ctx.Get(),VK_SHIFT,0xc0360001,&eaten));
        CHECK(eaten);
        OK(key->OnKeyUp(ctx.Get(),VK_SHIFT,0xc0360001,&eaten));
        CHECK(eaten);
        host->drain();
    };
    shiftTap();
    simulate('A',false);simulate(VK_OEM_2,false);
    simulate(VK_OEM_1);type("KHLG ");
    CHECK(host->doc==L"、abc/xyz跨国；中国");
    simulate('A',false);
    shiftTap();type("WQVB ");
    CHECK(host->doc==L"、abc/xyz跨国；中国你好");
    {
        ComPtr<ITfLangBarItemMgr> lang;
        OK(thread.As(&lang));
        ComPtr<ITfLangBarItem> item;
        OK(lang->GetItem(GUID_LBI_INPUTMODE,&item));
        CHECK(item);
        TF_LANGBARITEMINFO info{};OK(item->GetInfo(&info));
        CHECK(info.clsidService==md::ServiceId);
        ComPtr<ITfLangBarItemButton> mode;
        OK(item.As(&mode));
        checkModeMenu(mode.Get());
        ComPtr<ITfCompartmentMgr> compartments;
        ComPtr<ITfCompartment> conversion;
        OK(thread.As(&compartments));
        OK(compartments->GetCompartment(GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,&conversion));
        auto width=[&]() {
            VARIANT v{};OK(conversion->GetValue(&v));CHECK(v.vt==VT_I4);
            return (v.lVal&TF_CONVERSIONMODE_FULLSHAPE)!=0;
        };
        CHECK(!width());
        OK(mode->OnMenuSelect(md::SwitchWidth));
        CHECK(width());
        type("1");simulate(VK_OEM_PERIOD);
        CHECK(host->doc.ends_with(L"１."));
        simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"１.、"));
        OK(mode->OnMenuSelect(md::SwitchPunctuation));simulate(VK_OEM_2);
        CHECK(host->doc.ends_with(L"１.、／"));
        OK(mode->OnClick(TF_LBI_CLK_LEFT,{},nullptr));
        type("X2");simulate(VK_OEM_PERIOD);type(" ");CHECK(host->doc.ends_with(L"ｘ２.　"));
        OK(mode->OnMenuSelect(md::SwitchWidth));
        simulate('X',false);simulate(VK_OEM_2,false);
        OK(mode->OnClick(TF_LBI_CLK_LEFT,{},nullptr));
        OK(mode->OnMenuSelect(md::SwitchPunctuation));
        simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"ｘ２.　、"));
        type("WQVB");shiftTap();
        CHECK(host->doc.ends_with(L"、wqvb"));
        simulate('X',false);
        shiftTap();
        type("KHLG ");CHECK(host->doc.ends_with(L"wqvb中国"));
        simulate(VK_OEM_1);
        type("HELLO");
        simulate(VK_ESCAPE);
        CHECK(host->doc.ends_with(L"wqvb中国"));
        // Simulate a host changing the TSF conversion compartment. No OS keystrokes.
        VARIANT v{};v.vt=VT_I4;v.lVal=TF_CONVERSIONMODE_NATIVE|TF_CONVERSIONMODE_FULLSHAPE;
        OK(conversion->SetValue(appId,&v));
        type("7");CHECK(host->doc.ends_with(L"中国７"));
        v.lVal=TF_CONVERSIONMODE_NATIVE;
        OK(conversion->SetValue(appId,&v));
        simulate('7',false);
        simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"７、"));

        // SetKeyboardState affects this isolated test thread only. It neither
        // generates keyboard events nor changes input to another application.
        auto chord=[&](bool ctrl,bool shift,UINT vk,bool run=true) {
            BYTE saved[256]{},state[256]{};
            CHECK(GetKeyboardState(saved));
            state[VK_SHIFT]=state[VK_LSHIFT]=shift?0x80:0;
            state[VK_CONTROL]=state[VK_LCONTROL]=ctrl?0x80:0;
            CHECK(SetKeyboardState(state));
            try {
                BOOL used=FALSE;
                if (shift) {
                    OK(key->OnTestKeyDown(ctx.Get(),VK_SHIFT,0x2a0001,&used));CHECK(!used);
                }
                if (run) simulate(vk,true,false,true);
                else {OK(key->OnTestKeyDown(ctx.Get(),vk,1,&used));CHECK(used);}
                if (shift) {
                    OK(key->OnTestKeyUp(ctx.Get(),VK_SHIFT,0xc02a0001,&used));CHECK(!used);
                }
            } catch (...) { SetKeyboardState(saved);throw; }
            CHECK(SetKeyboardState(saved));
            host->drain();
        };
        chord(true,true,VK_F12,false);
        chord(true,true,VK_F11,false);
        chord(false,true,VK_SPACE);CHECK(width());
        type("9");simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"９、"));
        chord(true,false,VK_OEM_PERIOD);
        simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"９、／"));
        chord(false,true,VK_SPACE);CHECK(!width());
        simulate(VK_OEM_2,false);
        chord(true,false,VK_OEM_PERIOD);
        simulate(VK_OEM_2);CHECK(host->doc.ends_with(L"９、／、"));
        chord(false,true,'A');type("BC");simulate(VK_OEM_2);type("DEF");simulate(VK_RETURN);
        type("WQVB ");CHECK(host->doc.ends_with(L"Abc/def你好"));
        std::cout<<"PASS Shift+Space, Ctrl+period, one-shot English and settings hotkey routing\n";
    }
    checkNumbers();
    CHECK(numeric("3/8",2)==L"3、8");
    CHECK(numeric("3.8.8",2,true)==L"3.8.8");
    // Existing digits alone cannot enable half-width punctuation.
    simulate(VK_LEFT,false);
    host->setDocument(L"v3-old",2,3);
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc==L"v3。old" && host->a==3 && host->b==3);
    host->setDocument(std::wstring(10000,L'9'),4500,4500);
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc[4500]==L'。' && host->doc.size()==10001);
    host->setDocument(L"A9",1,1);
    simulate('9',false); // stale hint, actual character at the caret is 'A'
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc==L"A。9");
    host->setDocument(L"9",0,0);
    simulate('9',false);
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc==L"。9");
    host->setDocument(L"",0,0);
    type("WQVB2");
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc==L"您好。");
    // A store can permit insertion but refuse surrounding text. A hint
    // survives repeated probes in the same field only, never loss of focus.
    OK(key->OnSetFocus(FALSE));
    OK(key->OnSetFocus(TRUE));
    host->rejectTextRead=true;
    const auto beforeFallback=host->textReads;
    CHECK(numeric("3.8.8",2)==L"3.8.8");
    CHECK(host->textReads>beforeFallback);
    OK(key->OnSetFocus(FALSE));
    OK(key->OnSetFocus(TRUE));
    host->setDocument(L"A",1,1);
    simulate(VK_OEM_PERIOD);
    CHECK(host->doc==L"A。");
    host->rejectTextRead=false;
    const auto beforePassword=host->textReads;
    SetWindowLongPtrW(host->window,GWL_STYLE,normal|ES_PASSWORD);
    simulate('3',false);simulate(VK_OEM_PERIOD,false);
    SetWindowLongPtrW(host->window,GWL_STYLE,normal);
    CHECK(host->textReads==beforePassword);
    std::cout<<"PASS numeric punctuation, repeated queries, selection, focus and fallback\n";
    // An editor may queue the write lock indefinitely. Escape must dismiss
    // the list immediately and invalidate a space already waiting to commit.
    host->setDocument(L"",0,0);
    type("WQ");
    CHECK(host->uiId!=TF_INVALID_UIELEMENTID);
    host->defer=true;
    for (UINT vk:{'V','B',' '}) simulate(vk,true,false);
    simulate(VK_ESCAPE,true,false);
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    host->drain();
    CHECK(host->doc.empty());
    type("KHLG ");
    CHECK(host->doc==L"中国");
    // Escape itself may be the first key for which the host rejects sync.
    type("WQ");
    host->defer=true;
    simulate(VK_ESCAPE,true,false);
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    host->drain();
    CHECK(host->doc==L"中国");
    // No extra key should be required to flush a burst. Multiple completed
    // words in a single delayed edit session keep the order the user typed.
    host->defer=true;
    for (auto k:std::string("WQVB KHLG WQVB ")) simulate(k,true,false);
    host->drain();
    CHECK(host->doc==L"中国你好中国你好");
    type("WQ");
    host->defer=true;
    simulate('V',true,false);
    simulate('B',true,false);
    simulate(VK_SPACE,true,false);
    OK(key->OnSetFocus(FALSE));
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    OK(key->OnSetFocus(TRUE));
    host->drain();
    CHECK(host->doc==L"中国你好中国你好");
    type("KHLG ");
    CHECK(host->doc==L"中国你好中国你好中国");
    std::cout<<"PASS pending Escape, cancellation, ordered burst and focus recovery\n";
    // While the leading letter or temporary mode is waiting for a grant,
    // following digits and symbols must never overtake or cancel the burst.
    auto batch=[&](std::initializer_list<UINT> keys){
        host->defer=true;
        for (auto k:keys) simulate(k,true,false);
        host->drain();
    };
    CHECK(numeric("3",2)==L"3");
    batch({VK_OEM_PERIOD,'8',VK_OEM_PERIOD,'8'});
    CHECK(host->doc==L"3.8.8");
    host->setDocument(L"",0,0);
    batch({VK_OEM_1,'A','B','0',VK_OEM_2,'X',VK_RETURN});
    CHECK(host->doc==L"ab0/x");
    batch({'W','Q','V','B',' ',' ','1','0',VK_OEM_PERIOD,'0','5',VK_OEM_2});
    CHECK(host->doc==L"ab0/x你好 10.05、");
    batch({VK_OEM_1,'1','2',VK_OEM_PERIOD,'0','3',VK_OEM_1});
    CHECK(host->doc==L"ab0/x你好 10.05、壹拾贰元零叁分");
    std::cout<<"PASS deferred temporary English, symbols, amount, literal space and decimals\n";
    shiftTap();
    batch({VK_OEM_1,'W','Q','V','B',' ','F','O','O','0',VK_OEM_2,'X',VK_OEM_1,'K','H','L','G',' ','Z'});
    CHECK(host->doc.ends_with(L"你好foo0/x中国z"));
    simulate('A',false);
    shiftTap();
    type("WQVB ");CHECK(host->doc.ends_with(L"中国z你好"));
    std::cout<<"PASS deferred one-shot Chinese and return to English\n";
    if (stress) {
        // Delay every possible contiguous slice once. A key may arrive before
        // the service knows if the preceding key selected a word or changed
        // the language. The committed sentence must stay the same.
        size_t cases=0;
        auto allDelays=[&](std::initializer_list<UINT> sequence,std::wstring_view expected) {
            for (size_t start=0;start<sequence.size();++start) {
                for (size_t end=start+1;end<=sequence.size();++end) {
                    host->setDocument(L"",0,0);
                    size_t pos=0;
                    for (auto vk:sequence) {
                        if (pos==start) host->defer=true;
                        simulate(vk,true,pos<start || pos>=end);
                        if (++pos==end) host->drain();
                    }
                    if (host->doc!=expected)
                        std::cerr<<"Delayed keys ["<<start<<", "<<end<<") changed the sentence\n";
                    CHECK(host->doc==expected);
                    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
                    CHECK(host->began==host->ended && host->shown==host->hidden);
                    ++cases;
                }
            }
        };
        allDelays({'W','Q','X',VK_BACK,'V','B',' ','K','H','L','G',VK_OEM_2,
                   VK_OEM_1,'A','B','C',VK_OEM_2,'X','Y','Z',VK_RETURN},L"你好中国、abc/xyz");
        allDelays({'W','Q','V','B','2','K','H','L','G',VK_OEM_1},L"您好跨国");
        CHECK(cases==286);
        std::cout<<"PASS "<<cases<<" different deferred input intervals\n";
    }
    host->setDocument(L"",0,0);
    type("WQVB KHLG"); simulate(VK_OEM_2);
    CHECK(host->doc==L"你好中国、");
    batch({'K','H','L','G',VK_OEM_2});
    CHECK(host->doc==L"你好中国、中国、");
    // Creating a background editor on the same STA must not cancel input
    // in the foreground document. A push onto that document still must.
    host->setDocument(L"",0,0);
    type("KHLG");
    ComPtr<ITfDocumentMgr> background;
    OK(thread->CreateDocumentMgr(&background));
    ComPtr<Host> other;
    other.Attach(new Host);
    ComPtr<ITfContext> extra;
    TfEditCookie extraCookie=0;
    OK(background->CreateContext(appId,0,static_cast<ITextStoreACP*>(other.Get()),&extra,&extraCookie));
    OK(background->Push(extra.Get()));
    host->drain();
    OK(background->Pop(TF_POPF_ALL));
    extra.Reset();
    background.Reset();
    host->drain();
    simulate(VK_OEM_2);
    CHECK(host->doc==L"中国、");
    host->setDocument(L"",0,0);
    type("WQVB");
    OK(document->CreateContext(appId,0,static_cast<ITextStoreACP*>(other.Get()),&extra,&extraCookie));
    OK(document->Push(extra.Get()));
    host->drain();
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    OK(document->Pop(0));
    extra.Reset();
    host->drain();
    CHECK(host->doc.empty());
    // If no inline composition exists, the list still belongs to the
    // selection that opened it. Never replace a newly selected range.
    host->setDocument(L"abc",1,2);
    type("WQVB");
    host->setDocument(L"abc",0,1);
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    host->allow=false;
    host->setDocument(L"abc",1,1);
    type("KHLG");
    host->setDocument(L"abc",3,3);
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    host->allow=true;
    CHECK(host->doc==L"abc");
    // A focus callback can arrive between testing a key and delivering it.
    // Late delivery must not reopen the abandoned context in the background.
    BOOL late=FALSE;
    OK(key->OnTestKeyDown(ctx.Get(),'W',0,&late));
    CHECK(late);
    OK(key->OnSetFocus(FALSE));
    OK(key->OnKeyDown(ctx.Get(),'W',0,&late));
    host->drain();
    CHECK(!late && host->doc==L"abc" && host->uiId==TF_INVALID_UIELEMENTID);
    OK(key->OnSetFocus(TRUE));
    host->drain();
    ComPtr<ITfThreadFocusSink> threadFocus;
    OK(tip.As(&threadFocus));
    OK(threadFocus->OnKillThreadFocus());
    OK(key->OnSetFocus(TRUE));
    OK(key->OnTestKeyDown(ctx.Get(),'K',0,&late));
    CHECK(!late);
    OK(threadFocus->OnSetThreadFocus());
    // The old list can still be on screen while another word is queued.
    // A stale click must not commit that new word by its numeric index.
    host->setDocument(L"",0,0);
    type("WQVB");
    ComPtr<ITfUIElementMgr> listManager;
    OK(thread.As(&listManager));
    ComPtr<ITfUIElement> list;
    OK(listManager->GetUIElement(host->uiId,&list));
    ComPtr<ITfCandidateListUIElementBehavior> staleList;
    OK(list.As(&staleList));
    host->defer=true;
    for (auto k:std::string_view(" KHLG")) simulate(k,true,false);
    CHECK(FAILED(staleList->Finalize()));
    host->drain();
    CHECK(host->doc==L"你好khlg");
    type(" ");
    CHECK(host->doc==L"你好中国");
    // A selection and its confirmation can legitimately share a delayed
    // grant when there are no intervening changes to the candidate list.
    type("WQVB");
    OK(listManager->GetUIElement(host->uiId,list.ReleaseAndGetAddressOf()));
    ComPtr<ITfCandidateListUIElementBehavior> sameList;
    OK(list.As(&sameList));
    host->defer=true;
    OK(sameList->SetSelection(1));
    OK(sameList->Finalize());
    host->drain();
    CHECK(host->doc==L"你好中国您好");
    CHECK(host->caretReads==initialCaretReads);
    // The store may publish a new selection before its notification gets
    // through. Recheck under the delayed write lock, including inline mode.
    struct Drift {bool inlineCode; LONG before,after;};
    for (auto [inlineCode,before,after] : {Drift{false,0,0}, Drift{true,0,0}, Drift{true,7,3}}) {
        host->setDocument(L"abcd",2,inlineCode ? 2 : 3);
        type("KHLG");
        CHECK(host->doc==(inlineCode ? L"abkhlgcd" : L"abcd"));
        host->defer=true;
        simulate(VK_SPACE,true,false);
        host->a=before; host->b=before+1;
        host->drain();
        CHECK(host->doc==L"abcd" && host->uiId==TF_INVALID_UIELEMENTID);
        CHECK(host->a==after && host->b==after+1);
    }
    std::cout<<"PASS background document, focus gates, selection drift and stale candidate click\n";
    // A lock which never makes progress must not swallow all subsequent
    // keyboard input. Retry once synchronously, then return it to the host.
    host->setDocument(L"",0,0);
    type("WQ");
    host->defer=true;
    simulate('V',true,false);
    Sleep(1280);
    auto expectPass=[&](UINT vk) {
        plainKeys();
        BOOL used=TRUE;
        OK(key->OnTestKeyDown(ctx.Get(),vk,0,&used));
        if (used) OK(key->OnKeyDown(ctx.Get(),vk,0,&used));
        CHECK(!used);
        OK(key->OnTestKeyUp(ctx.Get(),vk,0,&used));
        CHECK(!used);
    };
    expectPass('B');
    CHECK(host->uiId==TF_INVALID_UIELEMENTID);
    expectPass('W');
    host->drain();
    CHECK(host->doc.empty());
    type("KHLG ");
    CHECK(host->doc==L"中国");
    host->defer=true;
    for (int i=0;i<32;i++) simulate('W',true,false);
    expectPass('W');
    host->drain();
    CHECK(host->doc==L"中国");
    type("WQVB ");
    CHECK(host->doc==L"中国你好");
    // A busy layout must not republish candidates or create new UI lists.
    ComPtr<ITfTextLayoutSink> layout;
    OK(tip.As(&layout));
    type("WQ");
    auto updates=host->updates,shown=host->shown;
    for (int i=0;i<250;i++) OK(layout->OnLayoutChange(ctx.Get(),TF_LC_CHANGE,nullptr));
    host->drain();
    CHECK(host->updates==updates && host->shown==shown);
    type("VB ");
    CHECK(host->doc==L"中国你好你好");
    std::cout<<"PASS timeout, queue limit, resumption and layout storm\n";
    CHECK(host->began==host->ended);
    CHECK(host->shown==host->hidden);
    OK(tip->Deactivate());
    CHECK(!local->functions);
    // Exercise the service-owned popup too, with actual Windows UI-element
    // registration and synchronous + deferred layout notifications.
    host->showPanel=true;
    OK(tip->ActivateEx(local.Get(),tipId,0));
    OK(key->OnSetFocus(TRUE));
    host->setDocument(L"",0,0);
    type("KHLG");
    auto window=host->popup();
    CHECK(window);
    RECT initial{},moved{};
    CHECK(GetWindowRect(window,&initial));
    CHECK(GetWindowLongPtrW(window,GWL_EXSTYLE)&WS_EX_NOACTIVATE);
    auto dpi=GetDpiForWindow(window);
    auto w=initial.right-initial.left, h=initial.bottom-initial.top;
    std::cout<<"khlg "<<w<<"x"<<h<<" at "<<dpi<<" dpi\n";
    CHECK(h>0 && h<=MulDiv(58,dpi,96) && w>0 && w<=MulDiv(218,dpi,96));
    save(window,L"panel-1.bmp");
    host->lineOffset=65;
    host->defer=true;
    auto reads=host->caretReads;
    updates=host->updates;
    for (int i=0;i<250;i++) OK(layout->OnLayoutChange(ctx.Get(),TF_LC_CHANGE,nullptr));
    host->drain();
    CHECK(host->updates==updates);
    CHECK(host->caretReads==reads+1);
    CHECK(GetWindowRect(window,&moved) && moved.top-initial.top==65);
    type(" ");
    CHECK(host->doc==L"中国" && !host->popup());
    type("WQ");
    CHECK(host->popup()==window);
    host->defer=true;
    simulate('V',true,false);
    simulate(VK_ESCAPE,true,false);
    CHECK(!host->popup());
    host->drain();
    CHECK(host->doc==L"中国");
    type("WQVB ");
    CHECK(host->doc==L"中国你好");
    OK(key->OnSetFocus(FALSE));
    CHECK(!IsWindow(window));
    OK(key->OnSetFocus(TRUE));
    type("WQVB");
    window=host->popup();CHECK(window);
    save(window,L"panel-2.bmp");
    RECT r{};CHECK(GetClientRect(window,&r));
    SendMessageW(window,WM_LBUTTONUP,0,MAKELPARAM(MulDiv(18,dpi,96),r.bottom-MulDiv(12,dpi,96)));
    host->drain();
    CHECK(host->doc==L"中国你好你好" && !host->popup());
    type("W");window=host->popup();CHECK(window);
    save(window,L"panel-3.bmp");
    SendMessageW(window,WM_MOUSEWHEEL,MAKEWPARAM(0,-WHEEL_DELTA),0);
    host->drain();
    CHECK(host->popup()==window);
    simulate(VK_ESCAPE);
    // A host may destroy an owned popup independently of TSF. The next
    // keystroke should reopen it without discarding the inline composition.
    type("KH");
    window=host->popup();
    CHECK(window && DestroyWindow(window));
    CHECK(!IsWindow(window));
    type("LG");
    window=host->popup();
    CHECK(window && host->doc.ends_with(L"khlg"));
    type(" ");
    CHECK(host->doc.ends_with(L"中国") && !host->popup());
    std::cout<<"PASS host-initiated popup destruction and recreation\n";
    OK(key->OnSetFocus(FALSE));
    CHECK(!IsWindow(window));
    // Cycle the real popup through a new focus, a deferred grant and a
    // cancellation. A leak of one font or window per key grows rapidly.
    host->drain();
    const auto process=GetCurrentProcess();
    const auto initialGdi=GetGuiResources(process,GR_GDIOBJECTS);
    const auto initialUser=GetGuiResources(process,GR_USEROBJECTS);
    auto started=GetTickCount64();
    const int cycles=stress ? 3000 : 100;
    for (int iteration=0;iteration<cycles;iteration++) {
        if (stress && iteration%500==0) std::cout<<"popup cycles completed "<<iteration<<"\n";
        host->setDocument(L"",0,0);
        OK(key->OnSetFocus(TRUE));
        type("WQ");
        auto hwnd=host->popup();
        CHECK(hwnd && IsWindowVisible(hwnd));
        host->defer=true;
        for (auto k:std::string_view("VB KHLG ")) simulate(k,true,false);
        if (iteration%3==0) {
            simulate(VK_ESCAPE,true,false);
            CHECK(!host->popup());
        } else if (iteration%3==1) {
            OK(key->OnSetFocus(FALSE));
            CHECK(!IsWindow(hwnd));
            OK(key->OnSetFocus(TRUE));
        }
        host->drain();
        CHECK(host->doc==(iteration%3==2 ? L"你好中国" : L""));
        type("WQVB ");
        CHECK(host->doc==(iteration%3==2 ? L"你好中国你好" : L"你好"));
        CHECK(!host->popup() && host->uiId==TF_INVALID_UIELEMENTID);
        OK(key->OnSetFocus(FALSE));
        host->drain();
        CHECK(!IsWindow(hwnd) && host->began==host->ended && host->shown==host->hidden);
    }
    auto gdi=GetGuiResources(process,GR_GDIOBJECTS);
    auto user=GetGuiResources(process,GR_USEROBJECTS);
    std::cout<<cycles<<" cycles in "<<GetTickCount64()-started<<" ms, GDI "<<initialGdi<<" -> "<<gdi
             <<", USER "<<initialUser<<" -> "<<user<<"\n";
    CHECK(gdi<=initialGdi+3 && user<=initialUser+3);
    OK(tip->Deactivate());
    CHECK(host->began==host->ended && host->shown==host->hidden);
    std::cout<<"PASS native popup relocation, reuse and dismissal\n";
    OK(tip->ActivateEx(thread.Get(),tipId,TF_TMF_SECUREMODE));
    simulate('C',false);
    OK(tip->Deactivate());
    finish();
    std::cout<<"TSF cycles: "<<host->began<<" compositions, "<<host->shown<<" UI lists\n";
}
} // namespace

int wmain(int argc, wchar_t** argv) try {
    const bool stress=argc==3 && std::wstring_view(argv[2])==L"--stress";
    const bool numbersOnly=argc==3 && std::wstring_view(argv[2])==L"--numbers";
    if (argc!=2 && !stress && !numbersOnly) return 2;
    std::cout<<std::unitbuf;
    TestDesktop desktop;
    OK(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED));
    if (argc==2 && std::wstring_view(argv[1])==L"--upgrade") {
        test(nullptr,nullptr,false,true);
        CoUninitialize();
        std::cout<<"PASS "<<checks<<" in-process upgrade checks\n";
        return 0;
    }
    auto dll=LoadLibraryExW(argv[1],nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32|LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR);
    CHECK(dll);
    auto unload=reinterpret_cast<CanUnload>(reinterpret_cast<void*>(GetProcAddress(dll,"DllCanUnloadNow")));
    CHECK(unload && unload()==S_OK);
    test(dll,unload,stress,numbersOnly);
    CoUninitialize();
    // A UI Automation listener can retain the final immutable selection
    // snapshot briefly after the HWND is gone. A live reference must keep
    // the DLL loaded. This wait is test-only, never on the input path.
    const auto start=GetTickCount64();
    auto status=unload();
    while (status==S_FALSE && GetTickCount64()-start<2000) {
        Sleep(10);
        status=unload();
    }
    CHECK(status==S_OK);
    std::cout<<"DLL ready for unload after "<<GetTickCount64()-start<<" ms\n";
    FreeLibrary(dll);
    std::cout<<"PASS "<<checks<<" Windows TSF integration checks\n";
    return 0;
} catch (const std::exception& e) {
    std::cerr<<"FAIL "<<e.what()<<"\n";
    return 1;
}
