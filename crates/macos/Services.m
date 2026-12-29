#import <Foundation/Foundation.h>

// One-time migration for installations predating the shared Studio profile.
// No full profile (in particular no personal words) goes into defaults.
const char *md_legacy(void) {
    static NSString *profile;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSDictionary *old =
            [NSUserDefaults.standardUserDefaults persistentDomainForName:@"com.joiky.inputmethod.ModianWubi"];
        NSDictionary *names = @{
            @"count" : @"pageSize",
            @"hints" : @"showCode",
            @"vertical" : @"vertical",
            @"fontSize" : @"fontSize",
            @"skin" : @"skin",
            @"accent" : @"accent",
            @"theme" : @"theme"
        };
        NSMutableString *result = [NSMutableString string];
        for (NSString *key in names) {
            if ([old[key] isKindOfClass:NSNumber.class])
                [result appendFormat:@"@%@=%ld\n", names[key], (long)[old[key] integerValue]];
        }
        NSInteger scheme = [old[@"scheme"] integerValue];
        if (scheme == 1)
            [result appendString:@"@table=1\n"];
        if (scheme == 2)
            [result appendString:@"@mode=2\n"];
        profile = result.copy;
    });
    return profile.UTF8String;
}

char *md_traditional(const uint8_t *input, size_t length) {
    @autoreleasepool {
        NSString *source = [[NSString alloc] initWithBytes:input length:length encoding:NSUTF8StringEncoding];
        NSString *out = [source stringByApplyingTransform:@"Hans-Hant" reverse:NO];
        return out ? strdup(out.UTF8String) : NULL;
    }
}
