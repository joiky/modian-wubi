#pragma once
// Only Win32 ABI declarations. No production headers or runtime dependency.
#include <windows.h>
#include <msctf.h>
#include <ctfutb.h>
#include <wrl/client.h>
#include <vector>
#include <string>
#include <string_view>
#include <utility>
#include <iterator>
namespace md {
inline constexpr GUID ClassicService{0x64dfd239,0x590a,0x4d6e,{0x9e,0x1c,0xed,0x86,0x11,0x4c,0x34,0x61}};
inline constexpr GUID ClassicProfile{0xdba7c5b4,0xb775,0x4b9d,{0x82,0x84,0x99,0xa3,0x3b,0xe7,0x25,0x1e}};
constexpr GUID releaseId(GUID value,int major=MD_MAJOR,int minor=MD_MINOR,int patch=MD_PATCH) {
    int offset=2;
    for (auto part : {major,minor,patch}) {
        value.Data4[offset++]=BYTE(part>>8);
        value.Data4[offset++]=BYTE(part);
    }
    return value;
}
inline constexpr GUID ServiceId=releaseId(ClassicService);
inline constexpr GUID ProfileId=releaseId(ClassicProfile);
// The opt-in --upgrade probe starts on the preceding installed release.
inline constexpr GUID PreviousService=releaseId(ClassicService,2,0,5);
inline constexpr GUID PreviousProfile=releaseId(ClassicProfile,2,0,5);
inline std::wstring library() {
    return L"ModianWubi."+std::to_wstring(MD_MAJOR)+L"."+std::to_wstring(MD_MINOR)+L"."+std::to_wstring(MD_PATCH)+L".dll";
}
inline constexpr LANGID Language=0x0804;
inline constexpr unsigned SwitchWidth=0x140006, SwitchPunctuation=0x140007;
}
