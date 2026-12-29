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
inline constexpr GUID ServiceId{0x64dfd239,0x590a,0x4d6e,{0x9e,0x1c,0xed,0x86,0x11,0x4c,0x34,0x61}};
inline constexpr GUID ProfileId{0xdba7c5b4,0xb775,0x4b9d,{0x82,0x84,0x99,0xa3,0x3b,0xe7,0x25,0x1e}};
inline constexpr LANGID Language=0x0804;
inline constexpr unsigned SwitchWidth=0x140006, SwitchPunctuation=0x140007;
}
