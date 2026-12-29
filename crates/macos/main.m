#import <Cocoa/Cocoa.h>
#import <InputMethodKit/InputMethodKit.h>
#include <stdbool.h>

typedef struct Session Session;
extern Session *md_new(int scheme);
extern void md_free(Session *);
extern bool md_prepare(Session *, uint16_t, bool);
extern const char *md_output(Session *, size_t);
extern void md_accept(Session *);

static const NSRange current = {NSNotFound, NSNotFound};

@interface ModianController : IMKInputController
@end

@implementation ModianController {
    Session *_session;
    NSPanel *_panel;
    NSTextField *_label;
    BOOL _marked, _writing;
    NSInteger _scheme;
}

- (void)dealloc { md_free(_session); }

- (void)resetSession {
    md_free(_session);
    _scheme = [NSUserDefaults.standardUserDefaults integerForKey:@"scheme"];
    _session = md_new((int)_scheme);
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
    return menu;
}

- (void)changeScheme:(NSMenuItem *)item {
    [NSUserDefaults.standardUserDefaults setInteger:item.tag forKey:@"scheme"];
    [self commitComposition:self.client];
}

- (void)showPanel:(NSString *)text client:(id<IMKTextInput>)client {
    if (!text.length) {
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
        _panel.ignoresMouseEvents = YES;
        _panel.hidesOnDeactivate = NO;
        _panel.opaque = NO;
        _panel.backgroundColor = NSColor.clearColor;
        _panel.hasShadow = YES;
        NSVisualEffectView *view = [NSVisualEffectView new];
        view.material = NSVisualEffectMaterialPopover;
        view.state = NSVisualEffectStateActive;
        view.wantsLayer = YES;
        view.layer.cornerRadius = 10;
        view.layer.masksToBounds = YES;
        _panel.contentView = view;
        _label = [NSTextField labelWithString:@""];
        _label.usesSingleLineMode = NO;
        _label.maximumNumberOfLines = 0;
        _label.font = [NSFont systemFontOfSize:17];
        [view addSubview:_label];
    }
    NSRect caret = NSZeroRect;
    [client attributesForCharacterIndex:0 lineHeightRectangle:&caret];
    if (NSIsEmptyRect(caret) && caret.size.height <= 0)
        caret.origin = NSEvent.mouseLocation;
    NSScreen *screen = NSScreen.mainScreen;
    for (NSScreen *s in NSScreen.screens)
        if (NSPointInRect(caret.origin, s.frame)) screen = s;
    NSRect bounds = NSInsetRect(screen.visibleFrame, 4, 4);
    _label.stringValue = text;
    NSSize size = [text sizeWithAttributes:@{NSFontAttributeName:_label.font}];
    CGFloat width = MIN(NSWidth(bounds), MAX(155, ceil(size.width)+36));
    CGFloat height = MIN(NSHeight(bounds), ceil(size.height)+22);
    CGFloat x = MAX(NSMinX(bounds), MIN(NSMinX(caret), NSMaxX(bounds)-width));
    CGFloat y = NSMinY(caret)-height-5;
    if (y < NSMinY(bounds)) y = NSMaxY(caret)+5;
    y = MAX(NSMinY(bounds), MIN(y, NSMaxY(bounds)-height));
    [_panel setFrame:NSMakeRect(x, y, width, height) display:NO];
    _label.frame = NSMakeRect(12, 9, width-24, height-18);
    [_panel orderFrontRegardless];
}

- (NSUInteger)recognizedEvents:(id)sender { return NSEventMaskKeyDown; }

- (BOOL)handleEvent:(NSEvent *)event client:(id<IMKTextInput>)client {
    if (_writing || event.type != NSEventTypeKeyDown) return NO;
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
    NSString *text = @(md_output(_session, 0));
    NSString *mark = @(md_output(_session, 1));
    NSString *panel = @(md_output(_session, 2));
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
        md_accept(_session);
        [self showPanel:panel client:client];
    } @finally {
        _writing = NO;
    }
    return YES;
}
@end

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSBundle *bundle = NSBundle.mainBundle;
        __attribute__((objc_precise_lifetime)) IMKServer *server = [[IMKServer alloc]
            initWithName:[bundle objectForInfoDictionaryKey:@"InputMethodConnectionName"]
            bundleIdentifier:bundle.bundleIdentifier];
        if (!server) return 1;
        [NSApp run];
    }
    return 0;
}
