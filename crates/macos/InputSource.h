#pragma once
#import <Carbon/Carbon.h>
#import <Foundation/Foundation.h>

static NSString *const MDInputMethodID = @"com.joiky.inputmethod.ModianWubi";
static NSString *const MDInputModeID = @"com.joiky.inputmethod.ModianWubi.Hans";

// A mode-enabled input method has a non-selectable parent. Only the child
// represents the menu entry. Query the enabled list separately from discovery.
static inline NSArray *MDKeyboardSources(NSString *identifier, BOOL includeAll) {
    NSDictionary *filter = @{
        (__bridge NSString *)kTISPropertyInputSourceCategory : (__bridge NSString *)kTISCategoryKeyboardInputSource,
        (__bridge NSString *)kTISPropertyBundleID : MDInputMethodID,
        (__bridge NSString *)kTISPropertyInputSourceID : identifier,
    };
    return CFBridgingRelease(TISCreateInputSourceList((__bridge CFDictionaryRef)filter, includeAll));
}

static inline id MDSelectableSource(NSString *identifier) {
    NSArray *items = MDKeyboardSources(identifier, NO);
    if (items.count != 1)
        return nil;
    TISInputSourceRef source = (__bridge TISInputSourceRef)items.firstObject;
    if (TISGetInputSourceProperty(source, kTISPropertyInputSourceIsEnabled) != kCFBooleanTrue ||
        TISGetInputSourceProperty(source, kTISPropertyInputSourceIsSelectCapable) != kCFBooleanTrue)
        return nil;
    return items.firstObject;
}
