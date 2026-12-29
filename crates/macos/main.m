#import <Cocoa/Cocoa.h>
#import <InputMethodKit/InputMethodKit.h>
#import "Panel.h"

static const NSRange current = {NSNotFound, NSNotFound};

@interface ModianController : IMKInputController
@end

@implementation ModianController {
    Session *_session;
    NSPanel *_panel;
    MDPanelView *_view;
    BOOL _marked, _writing;
    NSInteger _scheme;
}

- (void)dealloc { md_free(_session); }

- (void)resetSession {
    md_free(_session);
    _scheme = [NSUserDefaults.standardUserDefaults integerForKey:@"scheme"];
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    _session = md_new((int)_scheme, [prefs integerForKey:@"count"], [prefs boolForKey:@"hints"]);
    [_panel orderOut:nil];
}

- (void)activateServer:(id)sender {
    [super activateServer:sender];
    [self resetSession];
}

- (void)commitComposition:(id<IMKTextInput>)sender {
    if (_writing) return;
    _writing = YES;
    @try {
        if (_marked) [sender insertText:@"" replacementRange:current];
    } @finally {
        _marked = NO;
        [self resetSession];
        _writing = NO;
    }
}

- (void)deactivateServer:(id)sender {
    [self commitComposition:sender];
    [super deactivateServer:sender];
}

- (void)hidePalettes { [_panel orderOut:nil]; }

- (NSMenu *)menu {
    NSMenu *menu = [NSMenu new];
    for (NSString *title in @[@"极点五笔 86 · 混输", @"五笔 98 · 混输", @"拼音"]) {
        NSInteger index = menu.numberOfItems;
        NSMenuItem *item = [menu addItemWithTitle:title action:@selector(changeScheme:) keyEquivalent:@""];
        item.target = self;
        item.tag = index;
        item.state = index == _scheme ? NSControlStateValueOn : NSControlStateValueOff;
    }
    [menu addItem:NSMenuItem.separatorItem];
    NSMenuItem *settings = [menu addItemWithTitle:@"皮肤与外观…" action:@selector(openSettings:) keyEquivalent:@""];
    settings.target = self;
    return menu;
}

- (void)openSettings:(id)sender { MDShowSettings(); }
- (void)showPreferences:(id)sender { MDShowSettings(); }

- (void)changeScheme:(NSMenuItem *)item {
    [NSUserDefaults.standardUserDefaults setInteger:item.tag forKey:@"scheme"];
    [self commitComposition:self.client];
}

- (void)showPanel:(id<IMKTextInput>)client {
    if (!md_page(_session).visible) {
        [_panel orderOut:nil];
        return;
    }
    if (!_panel) {
        _panel = [[NSPanel alloc] initWithContentRect:NSZeroRect
            styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
            backing:NSBackingStoreBuffered defer:NO];
        _panel.level = NSPopUpMenuWindowLevel;
        _panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
                                    NSWindowCollectionBehaviorFullScreenAuxiliary;
        _panel.acceptsMouseMovedEvents = YES;
        _panel.hidesOnDeactivate = NO;
        _panel.opaque = NO;
        _panel.backgroundColor = NSColor.clearColor;
        _panel.hasShadow = YES;
        _view = [MDPanelView new];
        __weak ModianController *weakSelf = self;
        _view.choose = ^(NSInteger i) { [weakSelf chooseItem:i]; };
        _panel.contentView = _view;
    }
    [_view loadSession:_session];
    NSRect caret = NSZeroRect;
    [client attributesForCharacterIndex:0 lineHeightRectangle:&caret];
    if (NSIsEmptyRect(caret) && caret.size.height <= 0)
        caret.origin = NSEvent.mouseLocation;
    NSScreen *screen = NSScreen.mainScreen;
    for (NSScreen *s in NSScreen.screens)
        if (NSPointInRect(caret.origin, s.frame)) screen = s;
    NSRect bounds = NSInsetRect(screen.visibleFrame, 4, 4);
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    NSSize size = [_view measure:NSWidth(bounds) size:[prefs integerForKey:@"fontSize"]
                       vertical:[prefs boolForKey:@"vertical"]];
    CGFloat width = size.width, height = size.height;
    CGFloat x = MAX(NSMinX(bounds), MIN(NSMinX(caret), NSMaxX(bounds)-width));
    CGFloat y = NSMinY(caret)-height-5;
    if (y < NSMinY(bounds)) y = NSMaxY(caret)+5;
    y = MAX(NSMinY(bounds), MIN(y, NSMaxY(bounds)-height));
    [_panel setFrame:NSMakeRect(x, y, width, height) display:NO];
    [_panel invalidateShadow];
    [_panel orderFrontRegardless];
}

- (NSUInteger)recognizedEvents:(id)sender { return NSEventMaskKeyDown; }

- (BOOL)handleEvent:(NSEvent *)event client:(id<IMKTextInput>)client {
    if (_writing || event.type != NSEventTypeKeyDown) return NO;
    if ((event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask) ==
            (NSEventModifierFlagControl | NSEventModifierFlagShift) && event.keyCode == 35) {
        MDShowSettings();
        return YES;
    }
    if (event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl |
                               NSEventModifierFlagOption | NSEventModifierFlagCapsLock)) {
        if (_marked || _panel.visible) [self commitComposition:client];
        return NO;
    }
    if (event.characters.length != 1) return NO;
    if (!_session) [self resetSession];
    unichar key = [event.characters characterAtIndex:0];
    BOOL digit = NO;
    if (!_marked && (key == '.' || key == ',')) {
        NSRange r = client.selectedRange;
        if (r.location != NSNotFound && r.location > 0 && !r.length) {
            NSString *prev = [client attributedSubstringFromRange:NSMakeRange(r.location-1, 1)].string;
            digit = prev.length == 1 && [prev characterAtIndex:0] >= '0' && [prev characterAtIndex:0] <= '9';
        }
    }
    if (!md_prepare(_session, key, digit)) return NO;
    return [self apply:client];
}

- (void)chooseItem:(NSInteger)index {
    if (_writing || !_panel.visible || !_session) return;
    BOOL ready = index >= 0 ? md_choose(_session,index)
        : md_prepare(_session,index == -2 ? NSPageUpFunctionKey : NSPageDownFunctionKey,false);
    if (ready) [self apply:self.client];
}

- (BOOL)apply:(id<IMKTextInput>)client {
    NSString *text = @(md_output(_session, 0));
    NSString *mark = @(md_output(_session, 1));
    _writing = YES;
    @try {
        if (text.length || (_marked && !mark.length)) {
            [client insertText:text replacementRange:current];
            _marked = NO;
        }
        if (mark.length) {
            [client setMarkedText:mark selectionRange:NSMakeRange(mark.length, 0) replacementRange:current];
            _marked = YES;
        }
        [self showPanel:client];
        md_accept(_session);
    } @finally {
        _writing = NO;
    }
    return YES;
}
@end

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        MDRegisterDefaults();
        NSBundle *bundle = NSBundle.mainBundle;
        __attribute__((objc_precise_lifetime)) IMKServer *server = [[IMKServer alloc]
            initWithName:[bundle objectForInfoDictionaryKey:@"InputMethodConnectionName"]
            bundleIdentifier:bundle.bundleIdentifier];
        if (!server) return 1;
        [NSApp run];
    }
    return 0;
}
