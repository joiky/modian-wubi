// Live probe for an already installed build. Activation is confined to the test
// process. No global keyboard events, hooks or input in other applications.
#include "test_store.h"
#include <richedit.h>
namespace {
struct InputProfile {
    DWORD type;
    LANGID language;
    CLSID clsid;
    GUID profile,category;
    DWORD substitute,flags;
    WCHAR id[MAX_PATH];
};
using EnumTips=UINT (WINAPI*)(LPCWSTR,LPCWSTR,LPCWSTR,InputProfile*,UINT);
void guid(const GUID& id) {
    WCHAR v[42]={}; StringFromGUID2(id,v,42);
    for (auto ch:v) if (ch) std::cout<<char(ch);
}
void checkProfile(ITfInputProcessorProfileMgr* profiles,bool required) {
    TF_INPUTPROCESSORPROFILE p{};
    auto hr=profiles->GetProfile(TF_PROFILETYPE_INPUTPROCESSOR,md::Language,md::ServiceId,md::ProfileId,nullptr,&p);
    std::cout<<"TSF profile hr="<<std::hex<<unsigned(hr)<<" flags="<<p.dwFlags<<" caps="<<p.dwCaps<<std::dec<<"\n";
    if (required) {
        CHECK(hr==S_OK && p.clsid==md::ServiceId && p.guidProfile==md::ProfileId);
        CHECK(p.catid==GUID_TFCAT_TIP_KEYBOARD);
        CHECK(p.dwFlags&TF_IPP_FLAG_ENABLED);
        ComPtr<ITfTextInputProcessorEx> instance;
        OK(CoCreateInstance(md::ServiceId,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&instance)));
        HMODULE h=GetModuleHandleW(md::library().c_str());
        CHECK(h);
        ComPtr<ITfFnConfigure> config;
        OK(instance.As(&config));
        BSTR caption=nullptr;
        OK(config->GetDisplayName(&caption));
        CHECK(caption && std::wstring_view(caption)==L"墨点五笔设置");
        SysFreeString(caption);
        std::cout<<"COM server load and ITfFnConfigure: OK\n";
    }
}
void status(bool installed) {
    auto input=LoadLibraryExW(L"input.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    CHECK(input);
    auto list=reinterpret_cast<EnumTips>(reinterpret_cast<void*>(GetProcAddress(input,"EnumEnabledLayoutOrTip")));
    CHECK(list);
    auto n=list(nullptr,nullptr,nullptr,nullptr,0);
    CHECK(n>0 && n<=1000);
    std::vector<InputProfile> items(n);
    n=list(nullptr,nullptr,nullptr,items.data(),n);
    unsigned ours=0,stale=0;
    for (size_t i=0;i<std::min<size_t>(n,items.size());++i) {
        auto& p=items[i];
        std::cout<<i<<" lang="<<std::hex<<p.language<<" type="<<p.type<<" flags="<<p.flags<<" "<<std::dec;
        if (p.type==1) {guid(p.clsid);guid(p.profile);}
        std::cout<<"\n";
        if (p.clsid==md::ServiceId && p.profile==md::ProfileId) ++ours;
        if ((p.clsid==md::ClassicService && p.profile==md::ClassicProfile) ||
            (p.clsid==md::PreviousService && p.profile==md::PreviousProfile)) ++stale;
    }
    std::cout<<"Modian in enabled list: "<<(ours?"yes":"no")<<"\n";
    std::cout<<"Current entries "<<ours<<", retired entries "<<stale<<"\n";
    if (installed) CHECK(ours==1 && !stale);
    FreeLibrary(input);
}
void runKeys(ITfInputProcessorProfileMgr* profiles,bool rightClick,bool menuClick) {
    ComPtr<ITfThreadMgrEx> tm;
    OK(CoCreateInstance(CLSID_TF_ThreadMgr,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&tm)));
    TfClientId app=0;
    OK(tm->ActivateEx(&app,rightClick?0:TF_TMAE_UIELEMENTENABLEDONLY));
    ComPtr<ITfDocumentMgr> document;
    OK(tm->CreateDocumentMgr(&document));
    ComPtr<Host> host;
    host.Attach(new Host);
    host->showPanel=rightClick;
    CHECK(host->window);
    ComPtr<ITfContext> ctx;
    TfEditCookie cookie=0;
    OK(document->CreateContext(app,0,static_cast<ITextStoreACP*>(host.Get()),&ctx,&cookie));
    OK(document->Push(ctx.Get()));
    ComPtr<ITfSource> events;
    OK(tm.As(&events));
    DWORD sink=TF_INVALID_COOKIE;
    OK(events->AdviseSink(__uuidof(ITfUIElementSink),static_cast<ITfUIElementSink*>(host.Get()),&sink));
    // A real active HWND is required for the OS key manager to route keys.
    // Use a dedicated, short-lived test window and never type in another app.
    SetWindowLongPtrW(host->window,GWL_STYLE,WS_POPUP|WS_CAPTION|WS_SYSMENU);
    SetWindowTextW(host->window,sizeof(void*)==8?L"墨点五笔 · 64 位输入验证":L"墨点五笔 · 32 位输入验证");
    SetWindowPos(host->window,nullptr,120,120,440,94,SWP_NOZORDER|SWP_FRAMECHANGED);
    ShowWindow(host->window,SW_SHOWNORMAL);
    SetForegroundWindow(host->window);
    ComPtr<ITfDocumentMgr> oldDoc;
    OK(tm->AssociateFocus(host->window,document.Get(),&oldDoc));
    SetFocus(host->window);
    OK(tm->SetFocus(document.Get()));
    for (int i=0;i<350;++i) {
        host->drain(); BOOL active=FALSE;tm->IsThreadFocus(&active);
        if (active) break;
        if (i==8) std::cout<<"Waiting for focus on the test window\n";
        Sleep(50);
    }
    BOOL active=FALSE;
    OK(tm->IsThreadFocus(&active));
    if (!active) throw std::runtime_error("test window did not receive input focus, try again");
    auto previous=GetKeyboardLayout(0);
    HKL layouts[128]{};
    int count=GetKeyboardLayoutList(128,layouts);
    for (int i=0;i<count;i++) {
        if (LOWORD(reinterpret_cast<ULONG_PTR>(layouts[i]))==md::Language) {
            ActivateKeyboardLayout(layouts[i],0);break;
        }
    }
    auto hr=profiles->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR,md::Language,md::ServiceId,md::ProfileId,nullptr,TF_IPPMF_FORPROCESS);
    std::cout<<"ActivateProfile hr="<<std::hex<<unsigned(hr)<<std::dec<<"\n";
    OK(hr);
    for (int t=0;t<8;++t) { Sleep(30); host->drain(); }
    TF_INPUTPROCESSORPROFILE actual{};
    OK(profiles->GetActiveProfile(GUID_TFCAT_TIP_KEYBOARD,&actual));
    std::cout<<"Active keyboard ";guid(actual.clsid);std::cout<<"\n";
    CHECK(actual.clsid==md::ServiceId && actual.guidProfile==md::ProfileId);
    ComPtr<ITfKeystrokeMgr> km;
    OK(tm.As(&km));
    CLSID foreground{};
    auto foregroundResult=km->GetForeground(&foreground);
    std::cout<<"FG hr="<<std::hex<<unsigned(foregroundResult)<<" cls=";guid(foreground);
    DWORD flags=0;tm->GetActiveFlags(&flags);
    std::cout<<" tm-flags="<<flags<<" hkl="<<GetKeyboardLayout(0)<<" focus="<<GetFocus()<<" hwnd="<<host->window<<std::dec<<"\n";
    OK(foregroundResult);
    CHECK(foreground==md::ServiceId);
    auto compartment=[&](IUnknown* obj,REFGUID id) {
        ComPtr<ITfCompartmentMgr> cm;
        ComPtr<ITfCompartment> c;
        if (!obj || FAILED(obj->QueryInterface(IID_PPV_ARGS(&cm))) || FAILED(cm->GetCompartment(id,&c))) return -3;
        VARIANT v{};
        int value=SUCCEEDED(c->GetValue(&v)) && v.vt==VT_I4?v.lVal:-2;
        VariantClear(&v);
        return value;
    };
    OK(tm->SetFocus(document.Get()));
    ComPtr<ITfDocumentMgr> focused;
    ComPtr<ITfContext> top;
    tm->GetFocus(&focused);
    if (focused) focused->GetTop(&top);
    BOOL focus=FALSE;
    tm->IsThreadFocus(&focus);
    std::cout<<"doc="<<(focused.Get()==document.Get())<<" ctx="<<(top.Get()==ctx.Get())<<" thread focus="<<focus
        <<" open="<<compartment(tm.Get(),GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)
        <<" conversion="<<compartment(tm.Get(),GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION)
        <<" disabled="<<compartment(ctx.Get(),GUID_COMPARTMENT_KEYBOARD_DISABLED)
        <<" empty="<<compartment(ctx.Get(),GUID_COMPARTMENT_EMPTYCONTEXT)
        <<" CapsLock="<<(GetKeyState(VK_CAPITAL)&1)
        <<" Ctrl="<<(GetKeyState(VK_CONTROL)<0)<<" Shift="<<(GetKeyState(VK_SHIFT)<0)
        <<" Alt="<<(GetKeyState(VK_MENU)<0)<<"\n";
    auto type=[&](std::string_view codes,bool drain=true) {
        for (unsigned char ch:codes) {
            BOOL taken=FALSE;
            LPARAM lp=1|(MapVirtualKeyW(ch,MAPVK_VK_TO_VSC)<<16);
            OK(km->TestKeyDown(ch,lp,&taken));
            if (!taken) std::cerr<<"unhandled VK "<<int(ch)<<"\n";
            CHECK(taken);
            OK(km->KeyDown(ch,lp,&taken));
            CHECK(taken);
            lp|=LPARAM(0xc0000000UL);
            if (km->TestKeyUp(ch,lp,&taken)==S_OK && taken) OK(km->KeyUp(ch,lp,&taken));
            if (drain) host->drain();
        }
    };
    type("WQ");
    CHECK(host->uiId!=TF_INVALID_UIELEMENTID);
    if (rightClick) {
        RECT frame{};
        auto panel=host->popup();
        CHECK(panel && GetWindowRect(panel,&frame));
        std::cout<<"Registered native popup "<<frame.right-frame.left<<" x "<<frame.bottom-frame.top<<"\n";
    }
    host->defer=true;
    type("VB \x1b",false);
    CHECK(host->uiId==TF_INVALID_UIELEMENTID && !host->popup());
    host->drain();
    CHECK(host->doc.empty());
    host->defer=true;
    type("WQVB KHLG ",false);
    host->drain();
    CHECK(host->doc==L"你好中国");
    host->setDocument(L"",0,0);
    std::cout<<"PASS installed deferred cancel, late grant and queued burst\n";
    type("WQVB ");
    CHECK(host->doc==L"你好");
    type("KHLG ");
    CHECK(host->doc==L"你好中国");
    type("GGTTLTIF");
    CHECK(host->doc==L"你好中国五笔输入法");
    type("ZNIHAO ");
    CHECK(host->doc==L"你好中国五笔输入法你好");
    type("KHLG2");
    CHECK(host->doc==L"你好中国五笔输入法你好跨国");
    type("WQ\x1b");
    CHECK(host->doc==L"你好中国五笔输入法你好跨国");
    auto keyByte=[](unsigned vk) {return std::string(1,static_cast<char>(vk));};
    type(keyByte(VK_OEM_2));
    CHECK(host->doc.ends_with(L"跨国、"));
    type(keyByte(VK_OEM_1)+"ABC"+keyByte(VK_OEM_2)+"XYZ ");
    CHECK(host->doc.ends_with(L"、abc/xyz"));
    type("KHLG"+keyByte(VK_OEM_1));
    CHECK(host->doc.ends_with(L"abc/xyz跨国"));
    ComPtr<ITfLangBarItemMgr> bar;
    OK(tm.As(&bar));
    ComPtr<ITfLangBarItem> item;
    auto barResult=bar->GetItem(GUID_LBI_INPUTMODE,&item);
    std::cout<<"Language bar input mode item hr="<<std::hex<<unsigned(barResult)<<std::dec<<"\n";
    ComPtr<ITfLangBarItemButton> button;
    UINT settingsId=0;
    CHECK(SUCCEEDED(barResult) && item);
    if (SUCCEEDED(barResult) && item) {
        TF_LANGBARITEMINFO info{};
        OK(item->GetInfo(&info));
        CHECK(info.clsidService==md::ServiceId && info.guidItem==GUID_LBI_INPUTMODE);
        OK(item.As(&button));
        settingsId=checkModeMenu(button.Get());
        OK(button->OnClick(TF_LBI_CLK_LEFT,{},nullptr));host->drain();
        BOOL eaten=TRUE;
        OK(km->TestKeyDown('X',1,&eaten));CHECK(!eaten);
        type(keyByte(VK_OEM_1)+"WQVB ");
        CHECK(host->doc.ends_with(L"跨国你好"));
        OK(km->TestKeyDown('X',1,&eaten));CHECK(!eaten);
        OK(button->OnClick(TF_LBI_CLK_LEFT,{},nullptr));host->drain();
        type("KHLG ");
        CHECK(host->doc.ends_with(L"跨国你好中国"));
        auto tapShift=[&](LPARAM scan) {
            BOOL used=TRUE;
            OK(km->TestKeyDown(VK_SHIFT,scan,&used));CHECK(!used);
            auto up=scan|LPARAM(0xc0000000UL);
            OK(km->TestKeyUp(VK_SHIFT,up,&used));CHECK(used);
            OK(km->KeyUp(VK_SHIFT,up,&used));CHECK(used);
            host->drain();
        };
        tapShift(0x360001);
        OK(km->TestKeyDown('X',1,&eaten));CHECK(!eaten);
        type(keyByte(VK_OEM_1)+"WQVB ");
        CHECK(host->doc.ends_with(L"中国你好"));
        OK(km->TestKeyDown('X',1,&eaten));CHECK(!eaten);
        tapShift(0x2a0001);
        type("KHLG ");
        CHECK(host->doc.ends_with(L"中国你好中国"));
        std::cout<<"PASS right and left Shift taps through ITfKeystrokeMgr\n";
        std::cout<<"PASS mode toggle, English and one-shot Chinese\n";
    }
    // Each modifier applies only to the probe's thread. The input manager
    // receives virtual keys directly, without desktop keyboard injection.
    auto modified=[&](int modifier,unsigned vk) {
        BYTE saved[256]{},local[256]{};
        CHECK(GetKeyboardState(saved));
        local[modifier]=local[modifier==VK_CONTROL?VK_LCONTROL:VK_LSHIFT]=0x80;
        CHECK(SetKeyboardState(local));
        try {type(keyByte(vk));}
        catch (...) {SetKeyboardState(saved);throw;}
        CHECK(SetKeyboardState(saved));
    };
    modified(VK_SHIFT,VK_SPACE);
    type("8"+keyByte(VK_OEM_2));
    CHECK(host->doc.ends_with(L"８、"));
    modified(VK_CONTROL,VK_OEM_PERIOD);
    type(keyByte(VK_OEM_2));
    CHECK(host->doc.ends_with(L"８、／"));
    modified(VK_SHIFT,VK_SPACE);
    BOOL slash=TRUE;
    OK(km->TestKeyDown(VK_OEM_2,1,&slash));CHECK(!slash);
    modified(VK_CONTROL,VK_OEM_PERIOD);
    type(keyByte(VK_OEM_2));
    CHECK(host->doc.ends_with(L"８、／、"));
    std::cout<<"PASS Shift+Space, Ctrl+period, Chinese slash and raw slash\n";
    CHECK(host->began>0 && host->began==host->ended && host->shown>0 && host->shown==host->hidden);
    std::cout<<"Text verified. Native TSF compositions "<<host->began<<", candidate lists "<<host->shown<<"\n";
    // Make a menu request from the registered COM button, as a shell that
    // handles TF_LBI_STYLE_BTN_MENU would do. Keep the direct click separate.
    if (menuClick) {
        OK(button->OnMenuSelect(settingsId));
        std::cout<<"PASS settings action from registered TSF menu\n";
    } else if (rightClick) {
        CHECK(button);
        POINT pt{};GetCursorPos(&pt);
        RECT rect{pt.x,pt.y,pt.x+16,pt.y+16};
        OK(button->OnClick(TF_LBI_CLK_RIGHT,pt,&rect));
        std::cout<<"PASS right click on registered TSF mode item\n";
    }
    {
        ComPtr<ITfFunctionProvider> settingsProvider;
        auto discovered=tm->GetFunctionProvider(md::ServiceId,&settingsProvider);
        std::cout<<"Settings provider hr="<<std::hex<<unsigned(discovered)<<std::dec<<"\n";
        OK(discovered);CHECK(settingsProvider);
        ComPtr<IUnknown> configure;
        OK(settingsProvider->GetFunction(GUID_NULL,__uuidof(ITfFnConfigure),&configure));
        ComPtr<ITfFnConfigure> dialog;
        OK(configure.As(&dialog));
        BSTR caption=nullptr;
        OK(dialog->GetDisplayName(&caption));
        CHECK(caption && std::wstring(caption)==L"墨点五笔设置");
        SysFreeString(caption);
    }
    button.Reset();item.Reset();bar.Reset();
    OK(events->UnadviseSink(sink));
    ShowWindow(host->window,SW_HIDE);
    SetFocus(nullptr);
    ComPtr<ITfDocumentMgr> detach;
    OK(tm->AssociateFocus(host->window,oldDoc.Get(),&detach));
    OK(tm->SetFocus(nullptr));
    OK(document->Pop(TF_POPF_ALL));
    if (previous) ActivateKeyboardLayout(previous,0);
    OK(tm->Deactivate());
}
// Optional manual smoke test. Unlike runKeys, this uses the system Rich Edit
// control and the normal desktop message loop. It sends no keys, reads only
// its own control on close and never writes the contents to a log.
struct Editor {
    HWND prompt=nullptr;
    HWND edit=nullptr;
    bool matches=false;
};
LRESULT CALLBACK editorProc(HWND hwnd,UINT message,WPARAM wp,LPARAM lp) {
    if (message==WM_NCCREATE) {
        auto params=reinterpret_cast<CREATESTRUCTW*>(lp);
        SetWindowLongPtrW(hwnd,GWLP_USERDATA,reinterpret_cast<LONG_PTR>(params->lpCreateParams));
    }
    auto e=reinterpret_cast<Editor*>(GetWindowLongPtrW(hwnd,GWLP_USERDATA));
    if (!e) return DefWindowProcW(hwnd,message,wp,lp);
    switch (message) {
    case WM_SETFOCUS:
        if (e->edit) SetFocus(e->edit);
        return 0;
    case WM_SIZE:
        if (e->prompt) MoveWindow(e->prompt,12,9,LOWORD(lp)-24,30,TRUE);
        if (e->edit) MoveWindow(e->edit,12,40,LOWORD(lp)-24,HIWORD(lp)-52,TRUE);
        return 0;
    case WM_CLOSE: {
        wchar_t own[64]={};
        GetWindowTextW(e->edit,own,static_cast<int>(std::size(own)));
        e->matches=std::wstring_view(own)==L"你好中国、abc/xyz";
        DestroyWindow(hwnd);
        return 0;
    }
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    default: return DefWindowProcW(hwnd,message,wp,lp);
    }
}
// Manual end-to-end check: do not call OnClick, InitMenu, OnMenuSelect or
// send input. Wait for the user to right-click the real Windows indicator.
bool foregroundSettings() {
    HWND w=FindWindowW(nullptr,L"墨点五笔 · 设置");
    if (!w || !IsWindowVisible(w) || IsIconic(w) || GetForegroundWindow()!=w) return false;
    DWORD pid=0;
    GetWindowThreadProcessId(w,&pid);
    auto process=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,FALSE,pid);
    if (!process) return false;
    wchar_t path[32768]{};
    DWORD len=static_cast<DWORD>(std::size(path));
    BOOL ok=QueryFullProcessImageNameW(process,0,path,&len);
    CloseHandle(process);
    return ok && std::wstring_view(path,len).ends_with(L"\\ModianWubi\\ModianWubi.exe");
}
void runEditor(ITfInputProcessorProfileMgr* profiles,bool exercise,bool taskbar) {
    auto rich=LoadLibraryExW(L"msftedit.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    CHECK(rich);
    ComPtr<ITfThreadMgr> tm;
    OK(CoCreateInstance(CLSID_TF_ThreadMgr,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&tm)));
    TfClientId id;
    OK(tm->Activate(&id));
    auto previous=GetKeyboardLayout(0);
    WNDCLASSW wc{};
    wc.lpfnWndProc=editorProc;
    wc.hInstance=GetModuleHandleW(nullptr);
    wc.hCursor=LoadCursorW(nullptr,IDC_ARROW);
    wc.hbrBackground=GetSysColorBrush(COLOR_BTNFACE);
    wc.lpszClassName=L"ModianWubiEditorTest";
    CHECK(RegisterClassW(&wc));
    Editor state;
    auto hwnd=CreateWindowExW(0,wc.lpszClassName,taskbar?L"墨点五笔 · 任务栏右键验证":sizeof(void*)==8?L"墨点五笔 · RichEdit 64 位试打":L"墨点五笔 · RichEdit 32 位试打",
        WS_OVERLAPPEDWINDOW,CW_USEDEFAULT,CW_USEDEFAULT,660,248,nullptr,nullptr,wc.hInstance,&state);
    CHECK(hwnd);
    state.prompt=CreateWindowExW(0,L"STATIC",taskbar?
        L"请右击任务栏中的「中 / A」。若出现菜单，点「输入法设置」。验证框会自动关闭。":
        L"请试打「你好中国、abc/xyz」，关闭窗口核对结果。内容不保存。",
        WS_CHILD|WS_VISIBLE,12,9,600,30,hwnd,nullptr,wc.hInstance,nullptr);
    state.edit=CreateWindowExW(WS_EX_CLIENTEDGE,L"RICHEDIT50W",L"",
        WS_CHILD|WS_VISIBLE|ES_LEFT|ES_MULTILINE|ES_WANTRETURN|WS_TABSTOP|WS_VSCROLL,12,40,600,144,
        hwnd,nullptr,wc.hInstance,nullptr);
    CHECK(state.edit && state.prompt);
    auto font=CreateFontW(-20,0,0,0,400,FALSE,FALSE,FALSE,DEFAULT_CHARSET,0,0,0,0,L"Microsoft YaHei UI");
    CHECK(font);
    SendMessageW(state.prompt,WM_SETFONT,reinterpret_cast<WPARAM>(GetStockObject(DEFAULT_GUI_FONT)),TRUE);
    SendMessageW(state.edit,WM_SETFONT,reinterpret_cast<WPARAM>(font),TRUE);
    SendMessageW(state.edit,EM_SETEDITSTYLE,SES_USECTF,SES_USECTF);
    ShowWindow(hwnd,SW_SHOWNORMAL);
    SetForegroundWindow(hwnd);
    SetFocus(state.edit);
    // Activate the profile only once the control owns input focus. Windows
    // may select the default layout during the transition to the foreground.
    bool ready=false,opened=false;
    ComPtr<ITfKeystrokeMgr> keys;
    OK(tm.As(&keys));
    auto selectProfile=[&]() {
        if(ready || GetFocus()!=state.edit || GetForegroundWindow()!=hwnd) return;
        ready=true;
        HKL layouts[128]{};
        int count=GetKeyboardLayoutList(128,layouts);
        for (int i=0;i<count;i++) {
            if (LOWORD(reinterpret_cast<ULONG_PTR>(layouts[i]))==md::Language) {
                ActivateKeyboardLayout(layouts[i],0);break;
            }
        }
        OK(profiles->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR,md::Language,md::ServiceId,md::ProfileId,nullptr,TF_IPPMF_FORPROCESS));
        TF_INPUTPROCESSORPROFILE active{};
        OK(profiles->GetActiveProfile(GUID_TFCAT_TIP_KEYBOARD,&active));
        ComPtr<ITfDocumentMgr> doc;
        ComPtr<ITfContext> ctx;
        tm->GetFocus(&doc);
        if(doc) doc->GetTop(&ctx);
        CLSID fg{};
        keys->GetForeground(&fg);
        if(taskbar) {
            CHECK(active.guidProfile==md::ProfileId && fg==md::ServiceId && ctx);
            ComPtr<ITfLangBarItemMgr> manager;
            OK(tm.As(&manager));
            ComPtr<ITfLangBarItem> item;
            OK(manager->GetItem(GUID_LBI_INPUTMODE,&item));
            TF_LANGBARITEMINFO info{};
            OK(item->GetInfo(&info));
            CHECK(info.clsidService==md::ServiceId);
            std::cout<<"Manual mode button style 0x"<<std::hex<<info.dwStyle<<std::dec<<"\n";
        }
        std::cout<<"Chosen profile "<<(active.guidProfile==md::ProfileId)
                 <<" service "<<(fg==md::ServiceId)<<" text context "<<bool(ctx)<<"\n";
    };
    // This optional loop drives only our focused Rich Edit control through
    // its own TSF manager. No SendInput, WM_KEYDOWN posting or clipboard.
    const std::vector<UINT> sequence{'W','Q','V','B',' ','K','H','L','G',VK_OEM_2,
        VK_OEM_1,'A','B','C',VK_OEM_2,'X','Y','Z',VK_RETURN};
    constexpr int rounds=24;
    size_t step=0;
    int passed=0;
    bool focusLost=false;
    const auto started=GetTickCount64();
    ULONGLONG waitUntil=0;
    auto tick=[&](){
        if (!ready) {
            if (GetTickCount64()-started>20000) throw std::runtime_error("text control did not receive focus");
            return;
        }
        if (taskbar) {
            opened=foregroundSettings();
            if (opened || GetTickCount64()-started>60000) SendMessageW(hwnd,WM_CLOSE,0,0);
            return;
        }
        if (!exercise) {KillTimer(hwnd,1);return;}
        if(GetForegroundWindow()!=hwnd || GetFocus()!=state.edit) {
            focusLost=true;
            SendMessageW(hwnd,WM_CLOSE,0,0);
            return;
        }
        if(step==sequence.size()) {
            wchar_t own[64]={};
            GetWindowTextW(state.edit,own,static_cast<int>(std::size(own)));
            if(std::wstring_view(own)!=L"你好中国、abc/xyz") {
                throw std::runtime_error("Rich Edit did not commit the test sentence");
            }
            ++passed;
            if(passed==rounds) {
                SendMessageW(hwnd,WM_CLOSE,0,0);
                return;
            }
            SetWindowTextW(state.edit,L"");
            step=0;
            return;
        }
        if(step==9) {
            // Choosing a candidate slowly is different from a delayed write
            // grant. Keep pumping messages during an ordinary six-second pause.
            if(passed==0) {
                if(!waitUntil) waitUntil=GetTickCount64()+6000;
                if(GetTickCount64()<waitUntil) return;
            }
            wchar_t own[64]={};
            GetWindowTextW(state.edit,own,static_cast<int>(std::size(own)));
            CHECK(std::wstring_view(own)==L"你好khlg");
        }
        auto vk=sequence[step++];
        auto lp=LPARAM(1|(MapVirtualKeyW(vk,MAPVK_VK_TO_VSC)<<16));
        BOOL taken=FALSE;
        OK(keys->TestKeyDown(vk,lp,&taken));
        CHECK(taken);
        OK(keys->KeyDown(vk,lp,&taken));
        CHECK(taken);
        lp|=LPARAM(0xc0000000UL);
        if(keys->TestKeyUp(vk,lp,&taken)==S_OK && taken) OK(keys->KeyUp(vk,lp,&taken));
    };
    SetTimer(hwnd,1,exercise?16:100,nullptr);
    MSG msg{};
    while(GetMessageW(&msg,nullptr,0,0)>0) {
        if(!ready) selectProfile();
        if(msg.hwnd==hwnd && msg.message==WM_TIMER && msg.wParam==1) {tick();continue;}
        if(msg.hwnd==state.edit && (msg.message==WM_KEYDOWN || msg.message==WM_KEYUP)) {
            BOOL eaten=FALSE;
            if(msg.message==WM_KEYDOWN) {
                if (keys->TestKeyDown(msg.wParam,msg.lParam,&eaten)==S_OK && eaten &&
                    keys->KeyDown(msg.wParam,msg.lParam,&eaten)==S_OK && eaten) continue;
            } else if(keys->TestKeyUp(msg.wParam,msg.lParam,&eaten)==S_OK && eaten &&
                keys->KeyUp(msg.wParam,msg.lParam,&eaten)==S_OK && eaten) continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if(previous) ActivateKeyboardLayout(previous,0);
    OK(tm->Deactivate());
    UnregisterClassW(wc.lpszClassName,wc.hInstance);
    DeleteObject(font);
    FreeLibrary(rich);
    if(taskbar) {
        CHECK(opened);
        std::cout<<"PASS installed settings window in foreground after manual action\n";
        return;
    }
    if(focusLost) throw std::runtime_error("Rich Edit lost foreground focus during the test");
    if(exercise) {
        CHECK(passed==rounds);
        std::cout<<"PASS "<<passed<<" consecutive Rich Edit sentences and 6s selection pause\n";
    }
    CHECK(state.matches);
    std::cout<<"PASS Windows Rich Edit content and punctuation\n";
}
void probe(std::wstring mode) {
    std::cout<<std::unitbuf<<"Modian Windows "<<sizeof(void*)*8<<"-bit probe\n";
    bool test=mode==L"--live" || mode==L"--tray" || mode==L"--menu";
    const bool editor=mode==L"--editor" || mode==L"--rich" || mode==L"--taskbar";
    const bool installed=test || editor || mode==L"--registered";
    status(installed);
    ComPtr<ITfInputProcessorProfileMgr> profiles;
    OK(CoCreateInstance(CLSID_TF_InputProcessorProfiles,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&profiles)));
    checkProfile(profiles.Get(),installed);
    if (test) runKeys(profiles.Get(),mode==L"--tray",mode==L"--menu");
    if (editor) runEditor(profiles.Get(),mode==L"--rich",mode==L"--taskbar");
}
}
int wmain(int argc,wchar_t** argv) try {
    std::wstring mode=argc==2?argv[1]:L"--status";
    if (mode!=L"--live" && mode!=L"--tray" && mode!=L"--menu" && mode!=L"--editor" && mode!=L"--rich" && mode!=L"--taskbar" && mode!=L"--registered" && mode!=L"--status") return 2;
    OK(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED));
    probe(mode);
    CoUninitialize();
    std::cout<<"PASS "<<checks<<" installed-profile checks\n";
    return 0;
} catch (const std::exception& ex) {
    std::cerr<<"FAIL "<<ex.what()<<"\n";return 1;
}
