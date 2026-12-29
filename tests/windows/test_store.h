#pragma once
// An isolated in-process TSF host. It never registers a TIP or changes the user's
// enabled profiles. Windows provides the actual manager, context, ranges and locks.
#include "contract.h"
#include <ctffunc.h>
#include <textstor.h>
#include <iostream>
#include <stdexcept>
#include <sstream>
#include <algorithm>
#include <iomanip>
#include <olectl.h>
using Microsoft::WRL::ComPtr;

namespace {
int checks;
void require(bool valid,const char* check,int line,HRESULT hr=S_OK) {
    if (!valid) {
        std::ostringstream msg;
        msg<<"line "<<line<<": "<<check<<" HRESULT=0x"<<std::hex<<unsigned(hr);
        throw std::runtime_error(msg.str());
    }
    ++checks;
}
#define CHECK(x) require(!!(x),#x,__LINE__)
#define OK(x) do { auto status_=(x); require(SUCCEEDED(status_),#x,__LINE__,status_); } while (0)

// Exercise the shell's two distinct TSF paths. Calling OnClick alone will
// succeed even if Windows is not told to ask this button for its menu.
class CapturedMenu final : public ITfMenu {
    LONG refs_=1;
public:
    std::vector<std::pair<UINT,std::wstring>> items;
    STDMETHODIMP QueryInterface(REFIID iid,void** out) override {
        if (!out) return E_POINTER;
        *out=nullptr;
        if (iid!=IID_IUnknown && iid!=__uuidof(ITfMenu)) return E_NOINTERFACE;
        *out=static_cast<ITfMenu*>(this);
        AddRef();
        return S_OK;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs_); }
    STDMETHODIMP_(ULONG) Release() override {
        auto n=InterlockedDecrement(&refs_);
        if (!n) delete this;
        return n;
    }
    STDMETHODIMP AddMenuItem(UINT id,DWORD flags,HBITMAP bitmap,HBITMAP mask,
                             const WCHAR* text,ULONG count,ITfMenu** sub) override {
        if (!id || flags || bitmap || mask || !text || !count || sub) return E_INVALIDARG;
        if (std::any_of(items.begin(),items.end(),[&](auto& pair){return pair.first==id;})) return E_INVALIDARG;
        try { items.emplace_back(id,std::wstring(text,count)); }
        catch (...) { return E_OUTOFMEMORY; }
        return S_OK;
    }
};
UINT checkModeMenu(ITfLangBarItemButton* button) {
    TF_LANGBARITEMINFO info{};
    OK(button->GetInfo(&info));
    CHECK(info.guidItem==GUID_LBI_INPUTMODE && info.clsidService==md::ServiceId);
    CHECK(info.dwStyle & TF_LBI_STYLE_SHOWNINTRAY);
    CHECK(info.dwStyle & TF_LBI_STYLE_BTN_BUTTON);
    CHECK(info.dwStyle & TF_LBI_STYLE_BTN_MENU);
    ComPtr<CapturedMenu> menu;
    menu.Attach(new CapturedMenu());
    OK(button->InitMenu(menu.Get()));
    CHECK(menu->items.size()==10);
    CHECK(menu->items[0].second==L"输入法设置…");
    CHECK(menu->items[0].first==0x140001);
    CHECK(menu->items[1].first==0x14000c && menu->items[1].second==L"皮肤与外观…");
    CHECK(menu->items[2].first==0x14000d && menu->items[2].second==L"候选窗设置…");
    CHECK(menu->items[3].first==0x140002 && menu->items[3].second==L"个人词库…");
    CHECK(menu->items[4].first==0x140003 && menu->items[4].second==L"输入试打…");
    CHECK(menu->items[8].first==md::SwitchWidth);
    CHECK(menu->items[9].first==md::SwitchPunctuation);
    CHECK(button->OnMenuSelect(0xffffffff)==E_INVALIDARG);
    std::cout<<"PASS input mode button, menu styles and ten distinct items\n";
    return menu->items[0].first;
}

class Host final : public ITextStoreACP, public ITfContextOwnerCompositionSink, public ITfUIElementSink {
    LONG refs_=1;
    ComPtr<ITextStoreACPSink> sink_;
public:
    HWND window=CreateWindowExW(0,L"EDIT",L"",WS_POPUP,0,0,500,400,nullptr,nullptr,GetModuleHandle(nullptr),nullptr);
    std::wstring doc;
    LONG a=0,b=0;
    bool locked=false, allow=true, readOnly=false, defer=false;
    DWORD queued=0;
    bool showPanel=false;
    int caretReads=0, lineOffset=0;
    bool rejectTextRead=false;
    unsigned textReads=0;
    HWND popup() const {
        struct Match { HWND owner,found; } match{window,nullptr};
        EnumThreadWindows(GetCurrentThreadId(),[](HWND wnd,LPARAM cookie)->BOOL {
            auto& target=*reinterpret_cast<Match*>(cookie);
            if (GetWindow(wnd,GW_OWNER)==target.owner && IsWindowVisible(wnd)) {
                target.found=wnd;
                return FALSE;
            }
            return TRUE;
        },reinterpret_cast<LPARAM>(&match));
        return match.found;
    }
    int began=0,ended=0,shown=0,hidden=0,updates=0;
    DWORD uiId=TF_INVALID_UIELEMENTID;
    ~Host() { if (window) DestroyWindow(window); }
    STDMETHODIMP QueryInterface(REFIID iid,void** out) override {
        if (!out) return E_POINTER;
        *out=nullptr;
        if (iid==IID_IUnknown || iid==__uuidof(ITextStoreACP)) *out=static_cast<ITextStoreACP*>(this);
        if (iid==__uuidof(ITfContextOwnerCompositionSink)) *out=static_cast<ITfContextOwnerCompositionSink*>(this);
        if (iid==__uuidof(ITfUIElementSink)) *out=static_cast<ITfUIElementSink*>(this);
        if (!*out) return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs_); }
    STDMETHODIMP_(ULONG) Release() override {
        auto n=InterlockedDecrement(&refs_);
        if (!n) delete this;
        return n;
    }
    STDMETHODIMP AdviseSink(REFIID iid,IUnknown* obj,DWORD) override {
        if (iid!=__uuidof(ITextStoreACPSink)) return E_NOINTERFACE;
        return obj->QueryInterface(IID_PPV_ARGS(&sink_));
    }
    STDMETHODIMP UnadviseSink(IUnknown*) override { sink_.Reset(); return S_OK; }
    STDMETHODIMP RequestLock(DWORD flags,HRESULT* out) override {
        if (!sink_) return E_UNEXPECTED;
        if (locked || defer) {
            if (flags&TS_LF_SYNC) *out=TS_E_SYNCHRONOUS;
            else { queued=flags; *out=TS_S_ASYNC; }
            return S_OK;
        }
        locked=true;
        *out=sink_->OnLockGranted(flags);
        locked=false;
        return S_OK;
    }
    void drain() {
        defer=false;
        for (int loop=0;loop<40;loop++) {
            if (queued) {
                auto f=std::exchange(queued,0);
                HRESULT result;
                OK(RequestLock(f,&result));
            }
            MSG msg{};
            int sent=0;
            while (sent<100 && PeekMessageW(&msg,nullptr,0,0,PM_REMOVE)) {
                TranslateMessage(&msg); DispatchMessageW(&msg); ++sent;
            }
            if (!sent && !queued) return;
        }
        throw std::runtime_error("edit queue failed to drain");
    }
    void setDocument(std::wstring value,LONG first,LONG last) {
        TS_TEXTCHANGE change{0,LONG(doc.size()),LONG(value.size())};
        doc=std::move(value); a=first;b=last;
        if (sink_) {
            sink_->OnTextChange(0,&change);
            sink_->OnSelectionChange();
        }
        drain();
    }
    STDMETHODIMP GetStatus(TS_STATUS* status) override {
        status->dwDynamicFlags=readOnly?TS_SD_READONLY:0;
        status->dwStaticFlags=0;
        return S_OK;
    }
    void disable(bool value) {
        readOnly=value;
        if (sink_) sink_->OnStatusChange(TS_SD_READONLY);
    }
    STDMETHODIMP QueryInsert(LONG start,LONG end,ULONG,LONG* x,LONG* y) override {
        *x=start;*y=end;return S_OK;
    }
    STDMETHODIMP GetSelection(ULONG,ULONG count,TS_SELECTION_ACP* sel,ULONG* n) override {
        *n=0;
        if (count) {sel[0]={a,b,{TS_AE_END,FALSE}};*n=1;}
        return S_OK;
    }
    STDMETHODIMP SetSelection(ULONG count,const TS_SELECTION_ACP* sel) override {
        if (count!=1 || sel->acpStart<0 || sel->acpEnd>LONG(doc.size()) || sel->acpStart>sel->acpEnd) return TS_E_INVALIDPOS;
        a=sel->acpStart; b=sel->acpEnd; return S_OK;
    }
    STDMETHODIMP GetText(LONG start,LONG end,WCHAR* buf,ULONG capacity,ULONG* n,
                          TS_RUNINFO* runs,ULONG maxRuns,ULONG* numRuns,LONG* next) override {
        if (end<0) end=LONG(doc.size());
        if (start<0 || end<start || end>LONG(doc.size())) return TS_E_INVALIDPOS;
        ULONG len=ULONG(end-start);
        if (buf && capacity) {
            len=std::min(capacity,len);
            ++textReads;
            if (rejectTextRead) return E_ACCESSDENIED;
        }
        if (n) *n=buf?len:0;
        if (buf && capacity) std::copy_n(doc.data()+start,len,buf);
        if (numRuns) *numRuns=0;
        if (runs && maxRuns && len) {
            runs[0]={len,TS_RT_PLAIN};
            if (numRuns) *numRuns=1;
        }
        *next=start+LONG(len);
        return S_OK;
    }
    STDMETHODIMP SetText(DWORD,LONG start,LONG end,const WCHAR* data,ULONG n,TS_TEXTCHANGE* change) override {
        if (readOnly) return TS_E_READONLY;
        if (!locked) return TS_E_NOLOCK;
        if (start<0 || end<start || end>LONG(doc.size())) return TS_E_INVALIDPOS;
        doc.replace(start,end-start,data?data:L"",n);
        if (change) *change={start,end,start+LONG(n)};
        a=b=start+LONG(n);
        return S_OK;
    }
    STDMETHODIMP InsertTextAtSelection(DWORD flags,const WCHAR* data,ULONG n,LONG* x,LONG* y,TS_TEXTCHANGE* change) override {
        LONG start=a,end=b;
        if (!(flags&TS_IAS_QUERYONLY)) {
            auto hr=SetText(0,start,end,data,n,change); if (FAILED(hr)) return hr;
        }
        if (x) *x=start;
        if (y) *y=(flags&TS_IAS_QUERYONLY)?end:start+LONG(n);
        return S_OK;
    }
    STDMETHODIMP GetFormattedText(LONG,LONG,IDataObject**) override { return E_NOTIMPL; }
    STDMETHODIMP GetEmbedded(LONG,REFGUID,REFIID,IUnknown**) override { return E_NOTIMPL; }
    STDMETHODIMP QueryInsertEmbedded(const GUID*,const FORMATETC*,BOOL* val) override { *val=FALSE;return S_OK; }
    STDMETHODIMP InsertEmbedded(DWORD,LONG,LONG,IDataObject*,TS_TEXTCHANGE*) override { return E_NOTIMPL; }
    STDMETHODIMP InsertEmbeddedAtSelection(DWORD,IDataObject*,LONG*,LONG*,TS_TEXTCHANGE*) override {return E_NOTIMPL;}
    STDMETHODIMP RequestSupportedAttrs(DWORD,ULONG,const TS_ATTRID*) override {return S_OK;}
    STDMETHODIMP RequestAttrsAtPosition(LONG,ULONG,const TS_ATTRID*,DWORD) override {return S_OK;}
    STDMETHODIMP RequestAttrsTransitioningAtPosition(LONG,ULONG,const TS_ATTRID*,DWORD) override {return S_OK;}
    STDMETHODIMP FindNextAttrTransition(LONG,LONG end,ULONG,const TS_ATTRID*,DWORD,LONG* next,BOOL* found,LONG* offset) override {
        *next=end; *found=FALSE; *offset=0; return S_OK;
    }
    STDMETHODIMP RetrieveRequestedAttrs(ULONG,TS_ATTRVAL*,ULONG* count) override {*count=0;return S_OK;}
    STDMETHODIMP GetEndACP(LONG* out) override {*out=LONG(doc.size());return S_OK;}
    STDMETHODIMP GetActiveView(TsViewCookie* view) override {*view=1;return S_OK;}
    STDMETHODIMP GetACPFromPoint(TsViewCookie,const POINT*,DWORD,LONG* pos) override {*pos=a;return S_OK;}
    STDMETHODIMP GetTextExt(TsViewCookie,LONG start,LONG end,RECT* bounds,BOOL* clipped) override {
        ++caretReads;
        *bounds={120+8*start,100+lineOffset,121+8*end,116+lineOffset}; *clipped=FALSE; return S_OK;
    }
    STDMETHODIMP GetScreenExt(TsViewCookie,RECT* r) override {*r={100,100,650,400};return S_OK;}
    STDMETHODIMP GetWnd(TsViewCookie,HWND* h) override {*h=window; return S_OK;}
    STDMETHODIMP OnStartComposition(ITfCompositionView*,BOOL* yes) override {
        *yes=allow; if (allow) ++began; return S_OK;
    }
    STDMETHODIMP OnUpdateComposition(ITfCompositionView*,ITfRange*) override {return S_OK;}
    STDMETHODIMP OnEndComposition(ITfCompositionView*) override {++ended;return S_OK;}
    STDMETHODIMP BeginUIElement(DWORD id,BOOL* show) override {
        ++shown; uiId=id; *show=showPanel;return S_OK;
    }
    STDMETHODIMP UpdateUIElement(DWORD) override { ++updates; return S_OK; }
    STDMETHODIMP EndUIElement(DWORD) override {++hidden;uiId=TF_INVALID_UIELEMENTID;return S_OK;}
};

} // namespace
