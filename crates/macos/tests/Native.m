// Local integration checks. Events are ordinary objects passed directly to
// this controller. No application is targeted, no system events are posted,
// and the real profile is never opened.
#import "../Panel.h"
#import "../InputSource.h"
#import <InputMethodKit/InputMethodKit.h>
#import <Carbon/Carbon.h>
#include <assert.h>

void MDGallery(void);
static NSUInteger requested;
void MDShowSettings(NSUInteger page) { requested = page; }

@interface ModianController : IMKInputController
@end
@interface TestController : ModianController
@property MDPage currentPage;
@end
@implementation TestController
- (void)updateStatus:(MDPage)page alert:(BOOL)alert {
}
- (void)showPanel:(id<IMKTextInput>)client page:(MDPage)page {
    self.currentPage = page;
}
@end

@interface Document : NSObject
@property (copy) NSString *body, *mark;
@property NSUInteger writes, reads;
@property BOOL refuseRead;
@property (copy) NSValue *replacement;
@end
@implementation Document
- (void)insertText:(NSString *)text replacementRange:(NSRange)r {
    assert(r.location == NSNotFound);
    if (!text.length)
        return; // NSTextView can ignore an empty insertion.
    self.body = [self.body stringByReplacingCharactersInRange:self.selectedRange withString:text];
    self.replacement = nil;
    self.mark = @"";
    self.writes++;
}
- (void)setMarkedText:(NSString *)text selectionRange:(NSRange)selection replacementRange:(NSRange)r {
    assert(r.location == NSNotFound && selection.length == 0 && selection.location == text.length);
    self.mark = text;
    self.writes++;
}
- (NSRange)selectedRange {
    return self.replacement ? self.replacement.rangeValue : NSMakeRange(self.body.length, 0);
}
- (NSInteger)length {
    return self.body.length;
}
- (NSAttributedString *)attributedSubstringFromRange:(NSRange)r {
    assert(r.length == 1);
    self.reads++;
    if (self.refuseRead)
        [NSException raise:NSRangeException format:@"No context available"];
    return [[NSAttributedString alloc] initWithString:[self.body substringWithRange:r]];
}
@end

static BOOL handleModified(TestController *controller, Document *doc, NSString *input, unsigned short keyCode,
                           NSEventModifierFlags flags) {
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                      location:NSZeroPoint
                                 modifierFlags:flags
                                     timestamp:0
                                  windowNumber:0
                                       context:nil
                                    characters:input
                   charactersIgnoringModifiers:input
                                     isARepeat:NO
                                       keyCode:keyCode];
    return [controller handleEvent:event client:(id)doc];
}
static BOOL handle(TestController *controller, Document *doc, NSString *input, unsigned short keyCode) {
    return handleModified(controller, doc, input, keyCode, 0);
}
static void testInput(void) {
    TestController *c = [TestController new];
    Document *doc = [Document new];
    doc.body = @"你好";
    for (NSString *key in @[ @"\b", @"\x7f", @"" ]) {
        for (NSString *ch in @[ @"k", @"h", @"l" ])
            assert(handle(c, doc, ch, 0));
        assert([doc.mark isEqual:@"khl"] && c.currentPage.visible);
        for (NSString *mark in @[ @"kh", @"k", @"" ]) {
            assert(handle(c, doc, key, kVK_Delete));
            assert([doc.body isEqual:@"你好"] && [doc.mark isEqual:mark]);
            assert(c.currentPage.visible == (mark.length != 0));
        }
        assert(!handle(c, doc, key, kVK_Delete));
    }
    assert(handle(c, doc, @"k", kVK_ANSI_K));
    assert(handle(c, doc, @"\x1b", kVK_Escape));
    assert([doc.body isEqual:@"你好"] && !doc.mark.length);
    for (NSNumber *modifier in
         @[ @(NSEventModifierFlagControl), @(NSEventModifierFlagOption), @(NSEventModifierFlagCommand) ]) {
        for (NSString *ch in @[ @"k", @"h", @"l" ])
            assert(handle(c, doc, ch, 0));
        assert(handleModified(c, doc, @"\x7f", kVK_Delete, modifier.unsignedIntegerValue));
        assert([doc.body isEqual:@"你好"] && !doc.mark.length);
        assert(!handleModified(c, doc, @"\x7f", kVK_Delete, modifier.unsignedIntegerValue));
    }
    assert(handle(c, doc, @"k", kVK_ANSI_K));
    [c commitComposition:(id)doc];
    assert([doc.body isEqual:@"你好"] && !doc.mark.length);
    for (NSString *ch in @[ @"k", @"h", @"l", @"g" ])
        assert(handle(c, doc, ch, 0));
    NSUInteger writes = doc.writes;
    assert(handle(c, doc, @"\uf703", kVK_RightArrow));
    assert(doc.writes == writes && c.currentPage.selected == 1);
    assert(handle(c, doc, @" ", kVK_Space));
    assert([doc.body isEqual:@"你好跨国"] && !doc.mark.length);
    doc.body = @"你好";
    assert(handle(c, doc, @".", kVK_ANSI_Period));
    assert([doc.body isEqual:@"你好。"]);

    doc.body = @"你好";
    for (NSString *ch in @[ @";", @"h", @"e", @"l", @"l", @"o" ])
        assert(handle(c, doc, ch, 0));
    assert([doc.mark isEqual:@"hello"] && [doc.body isEqual:@"你好"]);
    assert(handle(c, doc, @"\r", kVK_Return));
    assert([doc.body isEqual:@"你好 hello"] && !doc.mark.length);
    for (NSString *ch in @[ @"k", @"h", @"l", @"g", @" " ])
        assert(handle(c, doc, ch, 0));
    assert([doc.body isEqual:@"你好 hello 中国"] && !doc.mark.length);

    // An external edit can put the selection at a different sentence start.
    for (NSString *prefix in @[ @"", @"上一行\n", @"已经有 ", @"你好。", @"已有\u3000", @"已有\t" ]) {
        doc.body = prefix;
        doc.reads = 0;
        for (NSString *ch in @[ @";", @"h", @"i", @"\r", @";", @"a", @"l", @"l", @" " ])
            assert(handle(c, doc, ch, 0));
        assert([doc.body isEqual:[prefix stringByAppendingString:@"hi all"]] && !doc.mark.length);
        assert(doc.reads == (prefix.length ? 2 : 1));
    }
    doc.body = @"";
    for (NSString *ch in
         @[ @";", @"h", @"e", @"l", @"l", @"o", @"\r", @";", @"w", @"o", @"r", @"l", @"d", @".", @"\r" ])
        assert(handle(c, doc, ch, 0));
    assert([doc.body isEqual:@"hello world."] && !doc.mark.length);
    for (NSArray *pair in @[ @[ @"中旧文", @"中 hi 文" ], @[ @"中旧。", @"中 hi。" ], @[ @" 旧 ", @" hi " ] ]) {
        doc.body = pair[0];
        doc.replacement = [NSValue valueWithRange:NSMakeRange(1, 1)];
        for (NSString *ch in @[ @";", @"h", @"i", @"\r" ])
            assert(handle(c, doc, ch, 0));
        assert([doc.body isEqual:pair[1]] && !doc.mark.length);
    }
    doc.refuseRead = YES;
    doc.body = @"";
    for (NSString *ch in @[ @"k", @"h", @"l", @"g", @" ", @";", @"h", @"i", @"\r", @";", @"a", @"\r" ])
        assert(handle(c, doc, ch, 0));
    assert([doc.body isEqual:@"中国 hi a"] && !doc.mark.length);
}

// Emulate the editor inserting a printable key that the IME passed through.
static void typeLiteral(TestController *c, Document *doc, NSString *input, unsigned short keyCode) {
    assert(!handle(c, doc, input, keyCode));
    [doc insertText:input replacementRange:NSMakeRange(NSNotFound, NSNotFound)];
}
static void testDigitPunctuation(void) {
    TestController *c = [TestController new];
    Document *doc = [Document new];
    // A digit already in the document must not trigger the decimal rule.
    doc.body = @"１２";
    assert(handle(c, doc, @".", kVK_ANSI_Period));
    assert([doc.body isEqual:@"１２。"]);

    doc.body = @"";
    typeLiteral(c, doc, @"3", kVK_ANSI_3);
    for (int i = 0; i < 2; i++) {
        typeLiteral(c, doc, @".", kVK_ANSI_Period);
        typeLiteral(c, doc, @"8", kVK_ANSI_8);
    }
    typeLiteral(c, doc, @",", kVK_ANSI_Comma);
    assert([doc.body isEqual:@"3.8.8,"]);

    doc.body = @"";
    typeLiteral(c, doc, @"8", kVK_ANSI_8);
    assert(handle(c, doc, @"x", kVK_ANSI_X));
    assert([doc.mark isEqual:@"x"] && c.currentPage.visible);
    assert(handle(c, doc, @"\x7f", kVK_Delete));
    assert([doc.body isEqual:@"8"] && !doc.mark.length && !c.currentPage.visible);
    assert(handle(c, doc, @".", kVK_ANSI_Period));
    assert([doc.body isEqual:@"8。"]);

    // A newly committed full-width digit does qualify, just like a literal digit.
    doc.body = @"";
    assert(handleModified(c, doc, @" ", kVK_Space, NSEventModifierFlagShift));
    assert(handle(c, doc, @"8", kVK_ANSI_8));
    typeLiteral(c, doc, @".", kVK_ANSI_Period);
    assert([doc.body isEqual:@"８."]);
}

static void testInputSourceIcon(void) {
    NSDictionary *plist = [NSDictionary dictionaryWithContentsOfFile:@"crates/macos/Info.plist"];
    NSString *name = plist[(__bridge NSString *)kTSInputMethodIconFileKey];
    NSDictionary *modes = plist[@"ComponentInputModeDict"];
    NSDictionary *list = modes[@"tsInputModeListKey"];
    NSArray *visible = modes[@"tsVisibleInputModeOrderedArrayKey"];
    assert(list.count == 1 && visible.count == 1);
    NSString *modeID = visible.firstObject;
    assert([modeID isEqual:MDInputModeID] && [plist[@"CFBundleIdentifier"] isEqual:MDInputMethodID]);
    NSDictionary *mode = list[modeID];
    assert([mode[@"TISInputSourceID"] isEqual:MDInputModeID]);
    assert([mode[@"tsInputModeDefaultStateKey"] boolValue] && [mode[@"tsInputModeIsVisibleKey"] boolValue]);
    assert([mode[@"tsInputModeMenuIconFileKey"] isEqual:name] && [mode[@"TISIconIsTemplate"] boolValue]);
    NSDictionary *labels =
        [NSDictionary dictionaryWithContentsOfFile:@"crates/macos/zh-Hans.lproj/InfoPlist.strings"];
    assert([labels[modeID] isEqual:@"墨点五笔"]);
    assert([name.stringByDeletingPathExtension hasSuffix:@"Template"]);
    NSImage *image = [[NSImage alloc] initWithContentsOfFile:[@"assets" stringByAppendingPathComponent:name]];
    assert(NSEqualSizes(image.size, NSMakeSize(16, 16)));
    BOOL standard = NO, retina = NO;
    for (NSBitmapImageRep *rep in image.representations) {
        assert(rep.hasAlpha && rep.pixelsWide == rep.pixelsHigh && NSEqualSizes(rep.size, image.size));
        NSInteger scale = rep.pixelsWide / 16;
        standard |= rep.pixelsWide == 16;
        retina |= rep.pixelsWide == 32;
        // The central dot and brush ring must remain separate at both resolutions.
        assert([rep colorAtX:8 * scale y:8 * scale].alphaComponent > .95);
        assert([rep colorAtX:5 * scale y:8 * scale].alphaComponent < .1);
        assert([rep colorAtX:2 * scale y:8 * scale].alphaComponent > .95);
        assert([rep colorAtX:0 y:0].alphaComponent == 0);
    }
    assert(standard && retina);
}

static void testMenu(void) {
    TestController *c = [TestController new];
    NSMenu *menu = c.menu;
    assert([menu.itemArray.firstObject.title isEqual:@"输入法设置…"]);
    assert(menu.itemArray.firstObject.action == @selector(showPreferences:));
    const NSUInteger expected[] = {1, 5, 6, 2, 3};
    for (NSUInteger i = 0; i < 5; i++) {
        NSMenuItem *item = [menu itemAtIndex:i];
        requested = 0;
        [c doCommandBySelector:item.action commandDictionary:@{kIMKCommandMenuItemName : item}];
        assert(requested == expected[i]);
    }
}

@interface TestPanel : MDPanelView
@property NSInteger hovered;
@property NSInteger redraws;
@property NSRect dirty;
@end
@implementation TestPanel
- (NSInteger)hit:(NSEvent *)event {
    return self.hovered;
}
- (void)setNeedsDisplayInRect:(NSRect)rect {
    [super setNeedsDisplayInRect:rect];
    self.redraws++;
    self.dirty = NSUnionRect(self.dirty, rect);
}
@end

static void testHover(void) {
    TestPanel *v = [TestPanel new];
    Session *s = md_sample(0, 14, false);
    assert(md_key(s, 'w', 0, 0) == MDReady);
    md_accept(s);
    v.frameSize = [v loadSession:s page:md_page(s) limit:NSMakeSize(1024, 640) previous:NSZeroSize];
    NSEvent *move = [NSEvent mouseEventWithType:NSEventTypeMouseMoved
                                       location:NSZeroPoint
                                  modifierFlags:0
                                      timestamp:0
                                   windowNumber:0
                                        context:nil
                                    eventNumber:1
                                     clickCount:0
                                       pressure:0];
    v.redraws = 0;
    v.dirty = NSZeroRect;
    v.hovered = 1;
    [v mouseMoved:move];
    assert(v.redraws == 1 && NSWidth(v.dirty) < NSWidth(v.bounds) && NSMinY(v.dirty) > 0);
    [v mouseMoved:move];
    assert(v.redraws == 1);
    v.hovered = 2;
    [v mouseMoved:move];
    assert(v.redraws == 3 && NSWidth(v.dirty) < NSWidth(v.bounds));
    [v mouseExited:move];
    assert(v.redraws == 4);
    md_free(s);
}

@interface CaretClient : NSObject
@property NSUInteger calls;
@property CGFloat start;
@property NSUInteger markedLength;
@property BOOL relativeOnly;
@end
@implementation CaretClient
- (NSRange)selectedRange {
    return NSMakeRange(120, self.markedLength);
}
- (NSDictionary *)attributesForCharacterIndex:(NSUInteger)index lineHeightRectangle:(NSRect *)rect {
    self.calls++;
    if (self.relativeOnly && index > 4)
        [NSException raise:NSRangeException format:@"Requires a relative index"];
    *rect = NSMakeRect(index == 120 ? 1280 : self.start + 8 * index, 200, 0, 18);
    return @{};
}
@end

static void testCandidatePlacement(void) {
    CaretClient *client = [CaretClient new];
    // Growth and backspace must not offset the window from the first marked character.
    client.start = 320;
    for (NSNumber *n in @[ @0, @1, @2, @3, @4, @3 ]) {
        client.markedLength = n.unsignedIntegerValue;
        assert(NSMinX(MDCaretRect((id)client, NO)) == 320);
    }
    assert(client.calls == 6);
    client.start = NAN;
    assert(NSMinX(MDCaretRect((id)client, NO)) == 1280);
    client.start = -430;
    assert(NSMinX(MDCaretRect((id)client, NO)) == -430);
    assert(NSMinX(MDCaretRect((id)client, YES)) == 1280);
    client.relativeOnly = YES;
    assert(NSMinX(MDCaretRect((id)client, YES)) == -430);

    MDPage p = {.follow = true, .gap = 4};
    for (int x = -1440; x <= 0; x += 1440) {
        NSRect screen = NSMakeRect(x, 0, 1440, 800);
        for (int width = 150; width <= 750; width += 150) {
            NSSize size = NSMakeSize(width, 64);
            for (int offset = 0; offset < 1440; offset += 31) {
                for (int y = 0; y <= 780; y += 60) {
                    NSRect caret = NSMakeRect(x + offset, y, 1, 18);
                    NSRect popup = MDCandidateFrame(screen, caret, size, p);
                    assert(NSContainsRect(screen, popup));
                    assert(NSMinX(popup) == MIN(NSMinX(caret), NSMaxX(screen) - width));
                    assert(y < 68 ? NSMinY(popup) == NSMaxY(caret) + 4 : NSMaxY(popup) == y - 4);
                }
            }
        }
    }
    p.follow = false;
    NSRect fixed = MDCandidateFrame(NSMakeRect(0, 0, 1440, 800), NSZeroRect, NSMakeSize(300, 62), p);
    assert(NSMidX(fixed) == 720 && NSMinY(fixed) == 14);
}

static void testEmptyCandidates(void) {
    NSSize limit = NSMakeSize(1040, 700);
    for (int vertical = 0; vertical <= 1; vertical++) {
        Session *s = md_sample(0, 14, vertical);
        MDPanelView *v = [MDPanelView new];
        for (const char *key = "wqv"; *key; key++) {
            assert(md_key(s, *key, 0, 0) == MDReady);
            md_accept(s);
        }
        assert(md_page(s).count == 5);
        NSSize full = [v loadSession:s page:md_page(s) limit:limit previous:NSZeroSize];
        v.frameSize = full;
        NSArray *buttons = v.accessibilityChildren;
        assert(buttons.count >= 5);
        assert(md_key(s, 'x', 0, 0) == MDReady);
        md_accept(s);
        MDPage page = md_page(s);
        assert(page.visible && !page.count && !page.pages);
        NSSize empty = [v loadSession:s page:page limit:limit previous:full];
        assert(empty.width >= full.width && empty.height == full.height);
        assert(!v.accessibilityChildren.count && [v.accessibilityLabel containsString:@"wqvx"]);
        assert(![buttons[0] accessibilityPerformPress] && !md_choose(s, 0));
        assert(md_key(s, 0x7f, 8, 0) == MDReady);
        md_accept(s);
        assert(md_page(s).count == 5);
        assert(NSEqualSizes(full, [v loadSession:s page:md_page(s) limit:limit previous:empty]));
        assert(md_key(s, 27, 0, 0) == MDReady);
        md_accept(s);
        assert(!md_page(s).visible);
        md_free(s);
    }
}

// InputMethodKit supplies global coordinates. Exercise both sides of a
// caret and a secondary display with a negative origin.
static void testStatusPlacement(void) {
    NSSize size = NSMakeSize(232, 36);
    for (int x = -1440; x <= 0; x += 1440) {
        NSRect screen = NSMakeRect(x, 0, 1440, 800);
        for (int y = 0; y <= 780; y += 20) {
            NSRect caret = NSMakeRect(x + 1400, y, 1, 18);
            NSRect popup = NSMakeRect(x + 1120, y < 100 ? y + 24 : y - 84, 320, 78);
            NSRect bar = MDStatusFrame(screen, caret, popup, size);
            assert(NSContainsRect(screen, bar));
            assert(!NSIntersectsRect(bar, caret));
            assert(!NSIntersectsRect(bar, popup));
        }
    }
}

static void testAccessibility(void) {
    __block NSInteger choice = -1;
    MDPanelView *v = [MDPanelView new];
    v.choose = ^(NSInteger n) {
        choice = n;
    };
    Session *s = md_sample(0, 14, false);
    assert(md_key(s, 'w', 0, 0) == MDReady);
    md_accept(s);
    v.frameSize = [v loadSession:s page:md_page(s) limit:NSMakeSize(1024, 640) previous:NSZeroSize];
    NSArray<NSAccessibilityElement *> *children = v.accessibilityChildren;
    assert(children.count == 7 && [v.accessibilityLabel containsString:@"w"]);
    assert([children[0].accessibilityLabel containsString:@"人"] && children[0].accessibilitySelected);
    assert([children[1] accessibilityPerformPress] && choice == 1);
    assert(![children[5] accessibilityPerformPress] && choice == 1);
    assert([children[6] accessibilityPerformPress] && choice == -3);
    assert(md_key(s, 'q', 0, 0) == MDReady);
    md_accept(s);
    v.frameSize = [v loadSession:s page:md_page(s) limit:NSMakeSize(1024, 640) previous:v.frame.size];
    assert(![children[1] accessibilityPerformPress] && choice == -3);
    MDStatusView *bar = [[MDStatusView alloc] initWithFrame:NSMakeRect(0, 0, 232, 36)];
    bar.activate = ^(NSUInteger n) {
        choice = (NSInteger)n;
    };
    [bar update:s page:md_page(s)];
    NSArray<NSAccessibilityElement *> *buttons = bar.accessibilityChildren;
    assert(buttons.count == 5);
    for (int i = 0; i < 5; i++) {
        assert(buttons[i].accessibilityLabel.length > 0);
        assert([buttons[i] accessibilityPerformPress] && choice == i);
    }
    md_free(s);
}

static int cmp(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}
static void report(const char *name, uint64_t *times, int n) {
    qsort(times, n, sizeof(uint64_t), cmp);
    printf("%s  median %.2f us   p95 %.2f us   p99 %.2f us\n", name, times[n / 2] / 1e3,
           times[95 * n / 100] / 1e3, times[99 * n / 100] / 1e3);
    fflush(stdout);
}
static void benchmark(void) {
    Session *s = md_sample(0, 14, false);
    MDPanelView *v = [MDPanelView new];
    NSImage *img = [[NSImage alloc] initWithSize:NSMakeSize(1200, 650)];
    [img lockFocusFlipped:YES];
    const char *cases[] = {"wqvb khlg ", "nihao zhongguo ", "w=-=\033", ";1234567890.12\033"};
    uint64_t times[5000];
    for (int draw = 0; draw < 2; draw++) {
        for (int i = 0; i < 4; i++) {
            int t = 0;
            const char *seq = cases[i];
            for (int cycle = -8; t < (draw ? 700 : 4000); cycle++) {
                for (const char *c = seq; *c; c++)
                    @autoreleasepool {
                        uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
                        if (md_key(s, *c, 0, 0) == MDReady) {
                            (void)MDString(s, 0);
                            (void)MDString(s, 1);
                            md_accept(s);
                            MDPage page = md_page(s);
                            if (draw && page.visible) {
                                v.frameSize = [v loadSession:s
                                                        page:page
                                                       limit:NSMakeSize(1200, 650)
                                                    previous:v.frame.size];
                                [NSGraphicsContext saveGraphicsState];
                                [v drawRect:v.bounds];
                                [NSGraphicsContext restoreGraphicsState];
                            }
                        }
                        if (cycle >= 0)
                            times[t++] = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
                    }
            }
            printf("draw=%d case=%d ", draw, i);
            report("key", times, t);
        }
    }
    [img unlockFocus];
    md_free(s);
}
int main(int argc, const char **argv) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        if (argc > 1 && !strcmp(argv[1], "--bench"))
            benchmark();
        else if (argc > 1 && !strcmp(argv[1], "--gallery"))
            MDGallery();
        else {
            testInput();
            testDigitPunctuation();
            testInputSourceIcon();
            testMenu();
            testHover();
            testAccessibility();
            testCandidatePlacement();
            testEmptyCandidates();
            testStatusPlacement();
            puts("Native IMK composition and menu routing passed");
        }
    }
    return 0;
}
