#import "Panel.h"

// The IMK process owns only lightweight non-activating palettes. Studio is
// launched on demand and remains a single regular, independently focused app.
void MDShowSettings(NSUInteger page) {
    NSArray *arguments = @[ @"--settings", @"--dictionary", @"--trial", @"--guide", @"--skins", @"--panel" ];
    if (page < 1 || page > arguments.count)
        return;
    NSURL *url =
        [NSBundle.mainBundle.bundleURL URLByAppendingPathComponent:@"Contents/Helpers/ModianSettings.app"
                                                       isDirectory:YES];
    for (NSRunningApplication *app in
         [NSRunningApplication runningApplicationsWithBundleIdentifier:@"com.joiky.ModianWubi.Settings"]) {
        if (!app.terminated &&
            [app.bundleURL.path.stringByStandardizingPath isEqual:url.path.stringByStandardizingPath]) {
            [NSDistributedNotificationCenter.defaultCenter postNotificationName:@"com.joiky.ModianWubi.show"
                                                                         object:@(page).stringValue
                                                                       userInfo:nil
                                                             deliverImmediately:YES];
            [app activateWithOptions:0];
            return;
        }
    }
    NSWorkspaceOpenConfiguration *config = NSWorkspaceOpenConfiguration.configuration;
    config.arguments = @[ arguments[page - 1] ];
    config.activates = YES;
    [NSWorkspace.sharedWorkspace openApplicationAtURL:url
                                        configuration:config
                                    completionHandler:^(NSRunningApplication *__unused app, NSError *error) {
                                        if (error)
                                            dispatch_async(dispatch_get_main_queue(), ^{
                                                NSAlert *alert = [NSAlert new];
                                                alert.messageText = @"无法打开墨点五笔设置";
                                                alert.informativeText = error.localizedDescription;
                                                [alert runModal];
                                            });
                                    }];
}
