// Native dialogs and window routing for the shared egui settings app.
// No AppKit dialog or Studio dependency is loaded into the typing process.
#import <Cocoa/Cocoa.h>
#import <Carbon/Carbon.h>
#import <CoreText/CoreText.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

static NSString *const pageNotice = @"com.joiky.ModianWubi.show";
static NSString *const savedNotice = @"com.joiky.ModianWubi.saved";
static NSString *const settingsID = @"com.joiky.ModianWubi.Settings";

void md_studio_listen(void (*show)(uint32_t)) {
    [NSApplication sharedApplication];
    [NSDistributedNotificationCenter.defaultCenter
        addObserverForName:pageNotice
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *request) {
                    if (![request.object isKindOfClass:NSString.class])
                        return;
                    NSInteger page = [request.object integerValue];
                    if (page < 1 || page > 6)
                        return;
                    show((uint32_t)page);
                    [NSApp activateIgnoringOtherApps:YES];
                    for (NSWindow *window in NSApp.windows) {
                        if (window.canBecomeMainWindow) {
                            [window deminiaturize:nil];
                            [window makeKeyAndOrderFront:nil];
                            break;
                        }
                    }
                }];
}

bool md_reopen(uint32_t page) {
    for (NSRunningApplication *app in
         [NSRunningApplication runningApplicationsWithBundleIdentifier:settingsID]) {
        if (app.processIdentifier == NSProcessInfo.processInfo.processIdentifier || app.terminated ||
            ![app.bundleURL isEqual:NSBundle.mainBundle.bundleURL])
            continue;
        [NSDistributedNotificationCenter.defaultCenter postNotificationName:pageNotice
                                                                     object:@(page).stringValue
                                                                   userInfo:nil
                                                         deliverImmediately:YES];
        [app activateWithOptions:0];
        return true;
    }
    return false;
}

void md_notify_saved(void) {
    [NSDistributedNotificationCenter.defaultCenter postNotificationName:savedNotice
                                                                 object:nil
                                                               userInfo:nil
                                                     deliverImmediately:YES];
}

bool md_alert(const char *message, bool confirm) {
    @autoreleasepool {
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"墨点五笔";
        alert.informativeText = @(message);
        [alert addButtonWithTitle:confirm ? @"继续" : @"好"];
        if (confirm)
            [alert addButtonWithTitle:@"取消"].keyEquivalent = @"\e";
        return [alert runModal] == NSAlertFirstButtonReturn;
    }
}

char *md_pick(const char *extension, bool save) {
    @autoreleasepool {
        NSSavePanel *panel = save ? NSSavePanel.savePanel : NSOpenPanel.openPanel;
        NSString *ext = @(extension);
        if (save) {
            panel.nameFieldStringValue = [@"墨点五笔" stringByAppendingPathExtension:ext];
        } else {
            NSOpenPanel *open = (NSOpenPanel *)panel;
            open.allowsMultipleSelection = NO;
            open.canChooseFiles = YES;
            open.canChooseDirectories = NO;
        }
        if (@available(macOS 11, *)) {
            UTType *type = [UTType typeWithFilenameExtension:ext];
            if (type && (save || ![ext isEqualToString:@"tsv"]))
                panel.allowedContentTypes = @[ type ];
        }
        if ([panel runModal] != NSModalResponseOK || !panel.URL.fileURL)
            return NULL;
        return strdup(panel.URL.fileSystemRepresentation);
    }
}

// The immutable mapped font file is shared by the regular and bold faces.
// CoreText resolves optional system fonts without relying on versioned asset paths.
const uint8_t *md_system_font(size_t *length) {
    static NSData *data;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        @autoreleasepool {
            for (NSString *name in @[ @"PingFangSC-Regular", @"STHeitiSC-Light", @"HiraginoSansGB-W3" ]) {
                NSFont *font = [NSFont fontWithName:name size:14];
                if (!font)
                    continue;
                NSURL *url =
                    CFBridgingRelease(CTFontCopyAttribute((__bridge CTFontRef)font, kCTFontURLAttribute));
                if (url.fileURL)
                    data = [NSData dataWithContentsOfURL:url options:NSDataReadingMappedIfSafe error:NULL];
                if (data.length)
                    break;
            }
        }
    });
    *length = data.length;
    return data.bytes;
}

int md_source_state(void) {
    @autoreleasepool {
        NSDictionary *filter =
            @{(__bridge NSString *)kTISPropertyInputSourceID : @"com.joiky.inputmethod.ModianWubi"};
        NSArray *list = CFBridgingRelease(TISCreateInputSourceList((__bridge CFDictionaryRef)filter, true));
        if (!list.count)
            return 0;
        TISInputSourceRef source = (__bridge TISInputSourceRef)list.firstObject;
        return TISGetInputSourceProperty(source, kTISPropertyInputSourceIsEnabled) == kCFBooleanTrue ? 2 : 1;
    }
}

void md_open_keyboard(void) {
    [NSWorkspace.sharedWorkspace
        openURL:[NSURL URLWithString:@"x-apple.systempreferences:com.apple.Keyboard-Settings.extension"]];
}
void md_hide_gallery(void) {
    for (NSWindow *window in NSApp.windows)
        if ([window.title containsString:@"墨点五笔"])
            window.alphaValue = 0;
}
