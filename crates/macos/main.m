#import <Cocoa/Cocoa.h>
#import <InputMethodKit/InputMethodKit.h>
#import <Carbon/Carbon.h>
#import "Panel.h"

static const NSRange current = {NSNotFound, NSNotFound};

// Some NSTextInput clients ignore an empty insertText: call. Replacing the
// marked string itself clears just the inline composition, including on Esc.
static void clearMark(id<IMKTextInput> client) {
    [client setMarkedText:@"" selectionRange:NSMakeRange(0, 0) replacementRange:current];
}
static NSString *const savedNotice = @"com.joiky.ModianWubi.saved";
static NSPoint floatingPosition;
static BOOL hasPosition;

static NSPanel *palette(NSView *view) {
    NSPanel *panel =
        [[NSPanel alloc] initWithContentRect:view.frame
                                   styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                     backing:NSBackingStoreBuffered
                                       defer:NO];
    panel.level = NSPopUpMenuWindowLevel;
    panel.collectionBehavior =
        NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    panel.acceptsMouseMovedEvents = YES;
    panel.hidesOnDeactivate = NO;
    panel.opaque = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.hasShadow = YES;
    panel.contentView = view;
    return panel;
}

static NSRect place(NSRect visible, NSPoint origin, NSSize size) {
    origin.x = MAX(NSMinX(visible), MIN(origin.x, NSMaxX(visible) - size.width));
    origin.y = MAX(NSMinY(visible), MIN(origin.y, NSMaxY(visible) - size.height));
    return (NSRect){origin, size};
}

NSRect MDCandidateFrame(NSRect bounds, NSRect caret, NSSize size, MDPage page) {
    if (!page.follow)
        return place(bounds, NSMakePoint(NSMidX(bounds) - size.width / 2, NSMinY(bounds) + 14), size);
    CGFloat y = NSMinY(caret) - page.gap - size.height;
    if (y < NSMinY(bounds))
        y = NSMaxY(caret) + page.gap;
    // Width changes only move the left edge if the window would leave the display.
    return place(bounds, NSMakePoint(NSMinX(caret), y), size);
}

NSRect MDStatusFrame(NSRect bounds, NSRect caret, NSRect candidate, NSSize size) {
    // Prefer the free side of the caret. At a screen edge the popup can
    // already occupy that side, so also try the far side of the popup.
    CGFloat positions[] = {NSMaxY(caret) + 6, NSMinY(caret) - size.height - 6, NSMaxY(candidate) + 6,
                           NSMinY(candidate) - size.height - 6};
    for (int i = 0; i < (NSIsEmptyRect(candidate) ? 2 : 4); i++) {
        NSRect r = place(bounds, NSMakePoint(NSMinX(caret), positions[i]), size);
        if (!NSIntersectsRect(r, caret) && !NSIntersectsRect(r, candidate))
            return r;
    }
    return place(bounds, NSMakePoint(NSMinX(caret), positions[0]), size);
}

static BOOL lineRect(id<IMKTextInput> client, BOOL useSelection, NSRect *caret) {
    @try {
        // IMK index zero is the start of the inline session, or the insertion
        // point without inline text. A code-length offset drifts on backspace.
        NSUInteger index = useSelection ? client.selectedRange.location : 0;
        if (index == NSNotFound)
            return NO;
        *caret = NSZeroRect;
        [client attributesForCharacterIndex:index lineHeightRectangle:caret];
        return NSHeight(*caret) > 0 && isfinite(NSHeight(*caret)) && isfinite(NSMinX(*caret)) &&
               isfinite(NSMinY(*caret));
    } @catch (NSException *exception) {
        return NO;
    }
}

NSRect MDCaretRect(id<IMKTextInput> client, BOOL force) {
    // Some clients only accept one of the two queries. Try the other even
    // when the first throws or returns non-finite screen coordinates.
    NSRect caret;
    if (lineRect(client, force, &caret) || lineRect(client, !force, &caret))
        return caret;
    return (NSRect){NSEvent.mouseLocation, NSZeroSize};
}
static NSScreen *screenAt(NSPoint pt) {
    for (NSScreen *screen in NSScreen.screens)
        if (NSPointInRect(pt, screen.frame))
            return screen;
    return NSScreen.mainScreen;
}
// Read at most one unit on either side of the replacement, never its contents.
// Some editors provide the selection but not the document length.
static unichar followingUnit(id<IMKTextInput> client, NSRange r) {
    @try {
        NSInteger length = client.length;
        if (length <= 0 || length == NSNotFound || r.length >= (NSUInteger)length ||
            r.location >= (NSUInteger)length - r.length)
            return 0;
        NSString *next = [client attributedSubstringFromRange:NSMakeRange(NSMaxRange(r), 1)].string;
        return next.length == 1 ? [next characterAtIndex:0] : 0;
    } @catch (NSException *exception) {
        return 0;
    }
}
static BOOL surroundingUnits(id<IMKTextInput> client, unichar *left, unichar *right) {
    @try {
        NSRange r = client.selectedRange;
        if (r.location == NSNotFound)
            return NO;
        *left = 0;
        // Decimal punctuation only applies at a caret. Word spacing also
        // accounts for the text immediately after a nonempty selection.
        if (r.location && (right || !r.length)) {
            NSString *prev = [client attributedSubstringFromRange:NSMakeRange(r.location - 1, 1)].string;
            if (prev.length != 1)
                return NO;
            *left = [prev characterAtIndex:0];
        }
        if (right)
            *right = followingUnit(client, r);
        return YES;
    } @catch (NSException *exception) {
        return NO;
    }
}
static BOOL afterDigit(id<IMKTextInput> client) {
    unichar c;
    return !surroundingUnits(client, &c, NULL) || (c >= '0' && c <= '9') || (c >= 0xff10 && c <= 0xff19);
}

// The profile stores logical virtual keys. Use hardware codes for navigation
// and shortcuts (Control changes the characters delivered by several clients).
static uint16_t virtualKey(unsigned short code) {
    static const uint8_t keys[128] = {[kVK_Delete] = 8,
                                      [kVK_ForwardDelete] = 46,
                                      [kVK_Tab] = 9,
                                      [kVK_Escape] = 27,
                                      [kVK_Space] = 32,
                                      [kVK_ANSI_A] = 'A',
                                      [kVK_ANSI_B] = 'B',
                                      [kVK_ANSI_C] = 'C',
                                      [kVK_ANSI_D] = 'D',
                                      [kVK_ANSI_E] = 'E',
                                      [kVK_ANSI_F] = 'F',
                                      [kVK_ANSI_G] = 'G',
                                      [kVK_ANSI_H] = 'H',
                                      [kVK_ANSI_I] = 'I',
                                      [kVK_ANSI_J] = 'J',
                                      [kVK_ANSI_K] = 'K',
                                      [kVK_ANSI_L] = 'L',
                                      [kVK_ANSI_M] = 'M',
                                      [kVK_ANSI_N] = 'N',
                                      [kVK_ANSI_O] = 'O',
                                      [kVK_ANSI_P] = 'P',
                                      [kVK_ANSI_Q] = 'Q',
                                      [kVK_ANSI_R] = 'R',
                                      [kVK_ANSI_S] = 'S',
                                      [kVK_ANSI_T] = 'T',
                                      [kVK_ANSI_U] = 'U',
                                      [kVK_ANSI_V] = 'V',
                                      [kVK_ANSI_W] = 'W',
                                      [kVK_ANSI_X] = 'X',
                                      [kVK_ANSI_Y] = 'Y',
                                      [kVK_ANSI_Z] = 'Z',
                                      [kVK_ANSI_0] = '0',
                                      [kVK_ANSI_1] = '1',
                                      [kVK_ANSI_2] = '2',
                                      [kVK_ANSI_3] = '3',
                                      [kVK_ANSI_4] = '4',
                                      [kVK_ANSI_5] = '5',
                                      [kVK_ANSI_6] = '6',
                                      [kVK_ANSI_7] = '7',
                                      [kVK_ANSI_8] = '8',
                                      [kVK_ANSI_9] = '9',
                                      [kVK_ANSI_Semicolon] = 186,
                                      [kVK_ANSI_Equal] = 187,
                                      [kVK_ANSI_Comma] = 188,
                                      [kVK_ANSI_Minus] = 189,
                                      [kVK_ANSI_Period] = 190,
                                      [kVK_ANSI_Slash] = 191,
                                      [kVK_ANSI_Grave] = 192,
                                      [kVK_ANSI_LeftBracket] = 219,
                                      [kVK_ANSI_Backslash] = 220,
                                      [kVK_ANSI_RightBracket] = 221,
                                      [kVK_ANSI_Quote] = 222,
                                      [kVK_F1] = 112,
                                      [kVK_F2] = 113,
                                      [kVK_F3] = 114,
                                      [kVK_F4] = 115,
                                      [kVK_F5] = 116,
                                      [kVK_F6] = 117,
                                      [kVK_F7] = 118,
                                      [kVK_F8] = 119,
                                      [kVK_F9] = 120,
                                      [kVK_F10] = 121,
                                      [kVK_F11] = 122,
                                      [kVK_F12] = 123};
    return code < 128 ? keys[code] : 0;
}

@interface ModianController : IMKInputController
@end
@implementation ModianController {
    Session *_session;
    NSPanel *_panel, *_status;
    MDPanelView *_view;
    MDStatusView *_statusView;
    NSString *_mark;
    BOOL _writing, _digit, _active;
    unsigned short _shift;
    NSTimeInterval _shiftTime;
    NSUInteger _statusTicket;
    MDPage _shown;
}
- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    md_free(_session);
}
- (void)ensureSession {
    if (_session)
        return;
#ifdef MD_TESTING
    _session = md_sample(7, 14, false);
#else
    _session = md_new();
#endif
    [NSNotificationCenter.defaultCenter addObserver:self
                                           selector:@selector(settingsSaved:)
                                               name:savedNotice
                                             object:nil];
}
- (void)settingsSaved:(NSNotification *)note {
    if (!_active || _writing || md_page(_session).visible)
        return;
    md_cancel(_session);
    [self updateStatus:md_page(_session) alert:NO];
}
- (void)activateServer:(id)sender {
    [super activateServer:sender];
    _active = YES;
    if (_session)
        md_reload();
    else
        [self ensureSession];
    md_cancel(_session);
    _shown = md_page(_session);
    [self updateStatus:_shown alert:NO];
}
- (void)commitComposition:(id<IMKTextInput>)sender {
    if (_writing)
        return;
    _writing = YES;
    @try {
        if (_mark.length)
            clearMark(sender);
    } @finally {
        _mark = nil;
        _digit = NO;
        _shift = 0;
        if (_session)
            md_cancel(_session);
        if (_panel.visible)
            [_panel orderOut:nil];
        _writing = NO;
    }
}
- (void)deactivateServer:(id)sender {
    _active = NO;
    [self commitComposition:sender];
    [self hidePalettes];
    [super deactivateServer:sender];
}
- (void)hidePalettes {
    if (_shown.status == 2 && _status.visible) {
        floatingPosition = _status.frame.origin;
        hasPosition = YES;
    }
    [_panel orderOut:nil];
    [_status orderOut:nil];
}
- (NSMenu *)menu {
    [self ensureSession];
    MDPage p = md_page(_session);
    NSMenu *menu = [NSMenu new];
    menu.autoenablesItems = NO;
    // IMK delivers an info dictionary to selectors. Never assume that
    // the sender is a local NSMenuItem or read its tag directly.
    void (^add)(NSString *, SEL, BOOL) = ^(NSString *title, SEL selector, BOOL checked) {
        NSMenuItem *item = [menu addItemWithTitle:title action:selector keyEquivalent:@""];
        item.target = self;
        item.state = checked ? NSControlStateValueOn : NSControlStateValueOff;
    };
    add(@"输入法设置…", @selector(showPreferences:), NO);
    add(@"皮肤与外观…", @selector(openSkins:), NO);
    add(@"候选窗设置…", @selector(openPanel:), NO);
    add(@"个人词库…", @selector(openWords:), NO);
    add(@"输入试打…", @selector(openTrial:), NO);
    [menu addItem:NSMenuItem.separatorItem];
    add(@"五笔 86 · 混输", @selector(mixed86:), p.mode == 0 && !p.table);
    add(@"五笔 98 · 混输", @selector(mixed98:), p.mode == 0 && p.table);
    add(@"纯五笔 86", @selector(wubi86:), p.mode == 1 && !p.table);
    add(@"纯五笔 98", @selector(wubi98:), p.mode == 1 && p.table);
    add(@"拼音", @selector(pinyin:), p.mode == 2);
    [menu addItem:NSMenuItem.separatorItem];
    add(p.chinese ? @"切换到英文" : @"切换到中文", @selector(toggleLanguage:), NO);
    add(@"繁体输出", @selector(toggleScript:), p.traditional);
    add(@"显示状态栏", @selector(toggleStatus:), p.status != 0);
    return menu;
}
- (void)showPreferences:(id)sender {
    MDShowSettings(1);
}
- (void)openWords:(id)sender {
    MDShowSettings(2);
}
- (void)openTrial:(id)sender {
    MDShowSettings(3);
}
- (void)openSkins:(id)sender {
    MDShowSettings(5);
}
- (void)openPanel:(id)sender {
    MDShowSettings(6);
}
- (void)mixed86:(id)sender {
    [self mode:0 table:0];
}
- (void)mixed98:(id)sender {
    [self mode:0 table:1];
}
- (void)wubi86:(id)sender {
    [self mode:1 table:0];
}
- (void)wubi98:(id)sender {
    [self mode:1 table:1];
}
- (void)pinyin:(id)sender {
    [self mode:2 table:0];
}
- (void)toggleLanguage:(id)sender {
    [self activateButton:0];
}
- (void)toggleScript:(id)sender {
    [self activateButton:4];
}
- (void)toggleStatus:(id)sender {
    [self activateButton:6];
}
- (void)mode:(NSUInteger)mode table:(NSUInteger)table {
    if (_writing)
        return;
    if (!md_scheme(mode, table)) {
        NSBeep();
        return;
    }
    [self commitComposition:self.client];
    [self updateStatus:md_page(_session) alert:YES];
}
- (void)activateButton:(NSUInteger)index {
    if (!_writing && _session && md_action(_session, index))
        [self apply:self.client];
}
- (void)followStatusAt:(NSRect)caret avoiding:(NSRect)candidate onScreen:(NSScreen *)screen {
    NSRect bounds = NSInsetRect(screen.visibleFrame, 8, 8);
    NSRect frame = MDStatusFrame(bounds, caret, candidate, _status.frame.size);
    if (!NSEqualRects(frame, _status.frame))
        [_status setFrame:frame display:NO];
    if (!_status.visible)
        [_status orderFrontRegardless];
}
- (void)updateStatus:(MDPage)p alert:(BOOL)alert {
    _shown = p;
    NSUInteger ticket = ++_statusTicket;
    if (!p.status && !(p.showMode && alert)) {
        if (_status.visible)
            [_status orderOut:nil];
        return;
    }
    if (!_status) {
        _statusView = [[MDStatusView alloc] initWithFrame:NSMakeRect(0, 0, 232, 36)];
        _status = palette(_statusView);
        __weak ModianController *weakSelf = self;
        _statusView.activate = ^(NSUInteger i) {
            [weakSelf activateButton:i];
        };
    }
    [_statusView update:_session page:p];
    if (p.status == 1) {
        // During an edit, showPanel shares one IMK caret query with this bar.
        if (!_writing) {
            NSRect anchor = MDCaretRect(self.client, p.force);
            [self followStatusAt:anchor avoiding:NSZeroRect onScreen:screenAt(anchor.origin)];
        }
        return;
    }
    NSRect bounds = NSInsetRect(NSScreen.mainScreen.visibleFrame, 8, 8);
    NSSize size = _status.frame.size;
    NSPoint origin = NSMakePoint(NSMidX(bounds) - size.width / 2, NSMinY(bounds) + 60);
    if (p.status == 2) {
        if (_status.visible)
            origin = _status.frame.origin;
        else
            origin = hasPosition ? floatingPosition
                                 : NSMakePoint(NSMaxX(bounds) - size.width - 30, NSMinY(bounds) + 36);
        bounds = NSInsetRect(screenAt(origin).visibleFrame, 8, 8);
    }
    [_status setFrame:place(bounds, origin, size) display:NO];
    if (!_status.visible)
        [_status orderFrontRegardless];
    if (!p.status) {
        __weak ModianController *weakSelf = self;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 850 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            ModianController *owner = weakSelf;
            if (owner && owner->_statusTicket == ticket)
                [owner->_status orderOut:nil];
        });
    }
}
- (void)showPanel:(id<IMKTextInput>)client page:(MDPage)p {
    BOOL follow = (p.visible && p.follow) || p.status == 1;
    NSRect caret = follow ? MDCaretRect(client, p.force) : NSZeroRect;
    NSScreen *caretScreen = follow ? screenAt(caret.origin) : nil;
    if (!p.visible) {
        if (_panel.visible)
            [_panel orderOut:nil];
        if (p.status == 1)
            [self followStatusAt:caret avoiding:NSZeroRect onScreen:caretScreen];
        return;
    }
    if (!_panel) {
        _view = [MDPanelView new];
        _panel = palette(_view);
        __weak ModianController *weakSelf = self;
        _view.choose = ^(NSInteger i) {
            [weakSelf chooseItem:i];
        };
    }
    NSScreen *screen = p.follow ? caretScreen : NSScreen.mainScreen;
    NSRect bounds = NSInsetRect(screen.visibleFrame, 0, 5);
    BOOL visible = _panel.visible;
    NSSize previous = !p.count && visible && !md_output(_session, 0).length ? _panel.frame.size : NSZeroSize;
    NSSize size = [_view loadSession:_session page:p limit:bounds.size previous:previous];
    NSRect frame = MDCandidateFrame(bounds, caret, size, p);
    if (!NSEqualRects(frame, _panel.frame)) {
        BOOL resized = !NSEqualSizes(size, _panel.frame.size);
        [_panel setFrame:frame display:NO];
        if (resized)
            [_panel invalidateShadow];
    }
    if (p.status == 1)
        [self followStatusAt:caret avoiding:frame onScreen:caretScreen];
    if (!visible)
        [_panel orderFrontRegardless];
}
- (NSUInteger)recognizedEvents:(id)sender {
    return NSEventMaskKeyDown | NSEventMaskFlagsChanged | NSEventMaskLeftMouseDown;
}
- (BOOL)handleEvent:(NSEvent *)event client:(id<IMKTextInput>)client {
    if (_writing)
        return NO;
    [self ensureSession];
    NSEventModifierFlags f = event.modifierFlags;
    if (event.type == NSEventTypeFlagsChanged) {
        unsigned short code = event.keyCode;
        BOOL shiftKey = code == kVK_Shift || code == kVK_RightShift;
        if (!shiftKey ||
            (f & (NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption))) {
            _shift = 0;
        } else if (f & NSEventModifierFlagShift) {
            _shift = _shift ? 0 : code;
            _shiftTime = event.timestamp;
        } else {
            BOOL tap = _shift == code && event.timestamp - _shiftTime <= .55;
            _shift = 0;
            if (tap && md_shift(_session, code == kVK_RightShift))
                return [self apply:client];
        }
        return NO;
    }
    _shift = 0;
    // Word/line deletion must end the composition before the editor can
    // erase any committed text. A subsequent deletion belongs to the editor.
    if (event.type == NSEventTypeKeyDown && event.keyCode == kVK_Delete &&
        (f & (NSEventModifierFlagControl | NSEventModifierFlagCommand | NSEventModifierFlagOption)) &&
        (_mark.length || md_page(_session).visible)) {
        [self commitComposition:client];
        return YES;
    }
    if (event.type != NSEventTypeKeyDown || (f & (NSEventModifierFlagCommand | NSEventModifierFlagOption))) {
        if (_mark.length || _panel.visible)
            [self commitComposition:client];
        _digit = NO;
        return NO;
    }
    uint16_t vk = virtualKey(event.keyCode);
    NSString *chars = event.characters;
    unichar c = chars.length == 1 ? [chars characterAtIndex:0] : 0;
    uint8_t flags = 0;
    if (f & NSEventModifierFlagControl)
        flags |= MDCtrl;
    if (f & NSEventModifierFlagShift)
        flags |= MDShift;
    if (f & NSEventModifierFlagNumericPad)
        flags |= MDKeypad;
    if (f & NSEventModifierFlagCapsLock)
        flags |= MDCaps;
    if (_digit && !(flags & MDCtrl) && md_decimal(_session, c) && afterDigit(client))
        flags |= MDAfterDigit;
    switch (md_key(_session, c, vk, flags)) {
    case MDReady:
        return [self apply:client];
    case MDSettings:
        MDShowSettings(1);
        return YES;
    case MDWords:
        MDShowSettings(2);
        return YES;
    default:
        _digit = c >= '0' && c <= '9';
        if (_panel.visible && ((flags & MDCtrl) || vk == 46 || vk == 8 || c == 8 || c == 0x7f)) {
            // Don't let an unsupported deletion edit text behind a live page.
            if (!(flags & MDCtrl))
                return YES;
            [self commitComposition:client];
        }
        return NO;
    }
}
- (void)chooseItem:(NSInteger)index {
    if (_writing || !_panel.visible || !_session)
        return;
    BOOL ready = index >= 0 ? md_choose(_session, index)
                            : md_key(_session, index == -2 ? NSPageUpFunctionKey : NSPageDownFunctionKey, 0,
                                     0) == MDReady;
    if (ready)
        [self apply:self.client];
}
- (BOOL)apply:(id<IMKTextInput>)client {
    NSString *text = MDString(_session, 0);
    NSString *mark = MDString(_session, 1);
    _writing = YES;
    @try {
        unichar left, right;
        if (md_needs_english_context(_session) && surroundingUnits(client, &left, &right))
            md_set_english_context(_session, left, right);
        if (text.length) {
            [client insertText:text replacementRange:current];
            _mark = nil;
        } else if (_mark.length && !mark.length) {
            clearMark(client);
            _mark = nil;
        }
        if (mark.length && ![mark isEqualToString:_mark]) {
            [client setMarkedText:mark selectionRange:NSMakeRange(mark.length, 0) replacementRange:current];
            _mark = mark;
        }
        if (text.length && !mark.length) {
            unichar c = [text characterAtIndex:text.length - 1];
            _digit = (c >= '0' && c <= '9') || (c >= 0xff10 && c <= 0xff19);
        } else
            _digit = NO;
        md_accept(_session);
        MDPage page = md_page(_session);
        BOOL alert = _shown.chinese != page.chinese || _shown.mode != page.mode ||
                     _shown.traditional != page.traditional || _shown.wide != page.wide ||
                     _shown.punctuation != page.punctuation || _shown.single != page.single;
        if (alert || _shown.status != page.status || _shown.skin != page.skin || _shown.theme != page.theme)
            [self updateStatus:page alert:alert];
        [self showPanel:client page:page];
        if (page.sound) {
            if (page.sound == 1)
                NSBeep();
            else
                [[NSSound soundNamed:@[ @"Glass", @"Basso", @"Tink" ][page.sound - 2]] play];
        }
    } @catch (NSException *exception) {
        md_cancel(_session);
        _mark = nil;
        [_panel orderOut:nil];
        NSLog(@"墨点五笔：客户端无法更新输入标记。");
    } @finally {
        _writing = NO;
    }
    return YES;
}
@end

#ifndef MD_TESTING
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSBundle *bundle = NSBundle.mainBundle;
        __attribute__((objc_precise_lifetime)) IMKServer *server =
            [[IMKServer alloc] initWithName:[bundle objectForInfoDictionaryKey:@"InputMethodConnectionName"]
                           bundleIdentifier:bundle.bundleIdentifier];
        if (!server)
            return 1;
        [NSDistributedNotificationCenter.defaultCenter
            addObserverForName:savedNotice
                        object:nil
                         queue:NSOperationQueue.mainQueue
                    usingBlock:^(NSNotification *__unused note) {
                        if (md_reload())
                            [NSNotificationCenter.defaultCenter postNotificationName:savedNotice object:nil];
                    }];
        [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationWillTerminateNotification
                                                        object:nil
                                                         queue:NSOperationQueue.mainQueue
                                                    usingBlock:^(NSNotification *__unused note) {
                                                        md_flush();
                                                    }];
        [NSApp run];
    }
    return 0;
}

#endif
