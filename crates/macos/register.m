#import <Carbon/Carbon.h>
#import <Foundation/Foundation.h>

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 2) return 2;
        NSURL *url = [NSURL fileURLWithPath:@(argv[1]) isDirectory:YES];
        OSStatus status = TISRegisterInputSource((__bridge CFURLRef)url);
        if (status) fprintf(stderr, "TISRegisterInputSource: %d\n", status);
        NSDictionary *filter = @{(__bridge NSString *)kTISPropertyInputSourceID:
                                  @"com.joiky.inputmethod.ModianWubi"};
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
