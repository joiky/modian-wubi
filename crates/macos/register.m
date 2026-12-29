#import <Carbon/Carbon.h>
#import <Cocoa/Cocoa.h>

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc == 3 && !strcmp(argv[1], "--stop")) {
            NSString *path = [@(argv[2]) stringByStandardizingPath];
            for (NSRunningApplication *app in [NSRunningApplication
                     runningApplicationsWithBundleIdentifier:@"com.joiky.inputmethod.ModianWubi"]) {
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
        if (argc != 2)
            return 2;
        NSURL *url = [NSURL fileURLWithPath:@(argv[1]) isDirectory:YES];
        OSStatus status = TISRegisterInputSource((__bridge CFURLRef)url);
        if (status)
            fprintf(stderr, "TISRegisterInputSource: %d\n", status);
        NSDictionary *filter =
            @{(__bridge NSString *)kTISPropertyInputSourceID : @"com.joiky.inputmethod.ModianWubi"};
        NSArray *sources = CFBridgingRelease(TISCreateInputSourceList((__bridge CFDictionaryRef)filter, true));
        if (sources.count != 1) {
            fprintf(stderr, "Expected one Modian input source, found %lu\n", (unsigned long)sources.count);
            return 1;
        }
        TISInputSourceRef source = (__bridge TISInputSourceRef)sources.firstObject;
        if (TISGetInputSourceProperty(source, kTISPropertyInputSourceIsEnabled) != kCFBooleanTrue) {
            status = TISEnableInputSource(source);
            if (status) {
                fprintf(stderr, "TISEnableInputSource: %d\n", status);
                return 1;
            }
        }
        NSLog(@"Requested activation of %@", TISGetInputSourceProperty(source, kTISPropertyLocalizedName));
    }
    return 0;
}
