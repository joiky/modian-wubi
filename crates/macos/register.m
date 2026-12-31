#import <Carbon/Carbon.h>
#import <Cocoa/Cocoa.h>
#include <sysexits.h>
#import "InputSource.h"

static BOOL enableSource(NSString *identifier) {
    if (MDKeyboardSources(identifier, NO).count == 1)
        return YES;
    NSArray *sources = MDKeyboardSources(identifier, YES);
    if (sources.count != 1) {
        NSLog(@"Expected one source for %@, found %lu", identifier, (unsigned long)sources.count);
        return NO;
    }
    OSStatus status = TISEnableInputSource((__bridge TISInputSourceRef)sources.firstObject);
    if (status)
        NSLog(@"TISEnableInputSource %@: %d", identifier, status);
    return status == noErr;
}

// Query enabled sources in a fresh process. Enumerating *all* sources first
// can temporarily make a default-on mode look enabled in that process.
static int verifyMode(NSBundle *bundle, BOOL wait) {
    id item = MDSelectableSource(MDInputModeID);
    if (!item && wait) {
        // TISEnableInputSource may return noErr while System Settings is still
        // waiting for consent. Never prompt again while waiting for the reply.
        fprintf(stderr, "请在「系统设置」中确认是否允许 register 启用「墨点五笔」。最多等待 90 秒。\n");
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:90];
        while (!item && deadline.timeIntervalSinceNow > 0) {
            @autoreleasepool {
                [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.5]];
                item = MDSelectableSource(MDInputModeID);
            }
        }
    }
    if (!item || MDKeyboardSources(MDInputMethodID, NO).count != 1) {
        if (MDKeyboardSources(MDInputModeID, YES).count == 1) {
            fprintf(stderr, "墨点五笔已注册，尚未启用。请打开「系统设置 → 键盘 → 文字输入 → 输入法 → 编辑…」。\n"
                            "如果列表中已有「墨点五笔」，请只选中它，点左下角「−」，再点「完成」。\n"
                            "在仓库根目录运行 bash tools/macos.sh activate，按系统提示确认。\n");
            return EX_TEMPFAIL;
        }
        fprintf(stderr, "找不到墨点五笔的中文输入模式。\n");
        return EXIT_FAILURE;
    }
    TISInputSourceRef source = (__bridge TISInputSourceRef)item;
    NSString *name = (__bridge NSString *)TISGetInputSourceProperty(source, kTISPropertyLocalizedName);
    NSURL *icon = (__bridge NSURL *)TISGetInputSourceProperty(source, kTISPropertyIconImageURL);
    NSString *file = [bundle objectForInfoDictionaryKey:(__bridge NSString *)kTSInputMethodIconFileKey];
    NSURL *expected = [bundle URLForResource:file withExtension:nil];
    NSImage *image = [bundle imageForResource:file];
    if (![name isEqualToString:[bundle objectForInfoDictionaryKey:@"CFBundleDisplayName"]] ||
        ![icon.URLByResolvingSymlinksInPath isEqual:expected.URLByResolvingSymlinksInPath] ||
        !image.valid || !image.template) {
        NSLog(@"请核对输入源名称和图标：%@ %@", name, icon);
        return EXIT_FAILURE;
    }
    BOOL selected = TISGetInputSourceProperty(source, kTISPropertyInputSourceIsSelected) == kCFBooleanTrue;
    NSLog(@"%@已启用，可切换。%@ 菜单图标为 %@", name, selected ? @"当前已选中。" : @"当前未选中。",
          icon.lastPathComponent);
    return EXIT_SUCCESS;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc == 3 && !strcmp(argv[1], "--stop")) {
            NSString *path = [@(argv[2]) stringByStandardizingPath];
            for (NSRunningApplication *app in [NSRunningApplication
                     runningApplicationsWithBundleIdentifier:MDInputMethodID]) {
                if (app.terminated || ![app.bundleURL.path.stringByStandardizingPath isEqual:path])
                    continue;
                [app terminate];
                for (int i = 0; i < 50 && !app.terminated; i++)
                    [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
                if (!app.terminated) {
                    fprintf(stderr, "The previous input method is still running.\n");
                    return 1;
                }
            }
            return 0;
        }
        BOOL verify = argc == 3 && !strcmp(argv[1], "--verify");
        BOOL wait = argc == 3 && !strcmp(argv[1], "--wait");
        if (!verify && !wait && argc != 2)
            return 2;
        NSURL *url = [NSURL fileURLWithPath:@(argv[argc - 1]) isDirectory:YES];
        NSBundle *bundle = [NSBundle bundleWithURL:url];
        if (![bundle.bundleIdentifier isEqualToString:MDInputMethodID]) {
            NSLog(@"未找到墨点五笔应用，请检查安装位置 %@", url.path);
            return 1;
        }
        if (verify || wait)
            return verifyMode(bundle, wait);
        OSStatus status = TISRegisterInputSource((__bridge CFURLRef)url);
        if (status) {
            fprintf(stderr, "TISRegisterInputSource: %d\n", status);
            return 1;
        }
        // The parent must be enabled first. Rollback can restore a legacy
        // installation that only provided the parent source.
        if (!enableSource(MDInputMethodID))
            return 1;
        if (bundle.infoDictionary[@"ComponentInputModeDict"] && !enableSource(MDInputModeID))
            return 1;
    }
    return 0;
}
