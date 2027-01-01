#import "Panel.h"
#import <CoreText/CoreText.h>

NSColor *MDColor(uint32_t c) {
    return [NSColor colorWithSRGBRed:(c >> 16) / 255.0
                               green:((c >> 8) & 255) / 255.0
                                blue:(c & 255) / 255.0
                               alpha:1];
}

static void box(NSRect r, CGFloat radius, uint32_t fill, uint32_t edge) {
    NSBezierPath *p = [NSBezierPath bezierPathWithRoundedRect:r xRadius:radius yRadius:radius];
    [MDColor(fill) setFill];
    [p fill];
    if (edge) {
        [MDColor(edge) setStroke];
        [p stroke];
    }
}

static void dot(CGFloat x, CGFloat y, CGFloat r, uint32_t c) {
    [MDColor(c) setFill];
    [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(x - r, y - r, r * 2, r * 2)] fill];
}

// Motifs use a 16-point square with the origin at its centre.
static void MDMotif(MDStyle s, NSPoint origin) {
    [NSGraphicsContext saveGraphicsState];
    NSAffineTransform *t = [NSAffineTransform transform];
    [t translateXBy:origin.x yBy:origin.y];
    [t concat];
    uint32_t a = s.accent, d = s.detail;
    NSBezierPath *path = [NSBezierPath bezierPath];
    path.lineWidth = 1.5;
    path.lineCapStyle = NSLineCapStyleRound;
    path.lineJoinStyle = NSLineJoinStyleRound;
#define M(x, y) [path moveToPoint:NSMakePoint(x, y)]
#define L(x, y) [path lineToPoint:NSMakePoint(x, y)]
#define Q(x, y, u, v)                                                                                          \
    [path curveToPoint:NSMakePoint(x, y) controlPoint1:NSMakePoint(u, v) controlPoint2:NSMakePoint(u, v)]
    switch (s.motif) {
    case 0:
        dot(-1, 1, 4.5, a);
        dot(4, -4, 1.8, d);
        dot(-6, -3, 1, d);
        break;
    case 1:
        M(-2, 6);
        L(0, -6);
        M(-1, 1);
        Q(-7, -4, -5, 0);
        M(0, -2);
        Q(6, -6, 4, -2);
        M(-1, 1);
        Q(6, 4, 4, 0);
        break;
    case 2:
        for (int y = -3; y <= 4; y += 4) {
            M(-7, y);
            Q(0, y, -3, y - 4);
            Q(7, y, 3, y + 4);
        }
        break;
    case 3:
        for (int i = 0; i < 5; i++)
            dot(4 * sin(i * 2 * M_PI / 5), -4 * cos(i * 2 * M_PI / 5), 2.25, a);
        dot(0, 0, 1.5, d);
        break;
    case 4:
        box(NSMakeRect(-5, -4, 10, 9), 4, a, 0);
        box(NSMakeRect(-1, -4, 2, 9), 1, d, 0);
        M(-2, -6);
        L(2, -6);
        M(0, 5);
        L(0, 7);
        break;
    case 5:
        dot(-1, 0, 6, a);
        dot(1, -2, 5, s.canvas);
        dot(5, -3, 1.5, d);
        break;
    case 6:
        dot(4, -4, 2, d);
        M(-7, 5);
        L(-1, -6);
        L(2, 0);
        L(4, -2);
        L(7, 5);
        [MDColor(a) setFill];
        [path fill];
        break;
    case 7:
        M(-5, 4);
        Q(-4, -1, -9, 0);
        Q(4, -2, -1, -8);
        Q(5, 4, 9, 1);
        L(0, 4);
        Q(0, 0, -3, 1);
        L(2, 0);
        break;
    case 8:
        box(NSMakeRect(-6, -6, 12, 12), 2, a, 0);
        a = s.onAccent;
        M(-3, -3);
        L(-3, 3);
        M(0, 3);
        L(0, -3);
        L(3, -3);
        L(3, 3);
        break;
    case 9:
        M(-7, 0);
        L(0, -6);
        L(7, 0);
        L(0, 6);
        L(-7, 0);
        dot(0, 0, 2, d);
        break;
    case 10:
        M(0, 5);
        Q(-6, -2, -6, 4);
        Q(0, 5, -1, 0);
        Q(6, -2, 6, 4);
        Q(0, 5, 1, 0);
        M(0, 1);
        Q(0, -6, -3, -3);
        Q(0, 1, 3, -3);
        break;
    case 11:
        for (int i = 0; i < 6; i++) {
            double x = cos(i * M_PI / 3), y = sin(i * M_PI / 3);
            M(0, 0);
            L(7 * x, 7 * y);
            M(4 * x, 4 * y);
            L(5 * x - 2 * y, 5 * y + 2 * x);
        }
        break;
    case 12:
        M(0, 6);
        L(0, 3);
        L(-7, -2);
        Q(-1, -6, -6, -6);
        L(0, -3);
        L(1, -6);
        Q(7, -2, 6, -6);
        L(0, 3);
        [MDColor(d) setFill];
        [path fill];
        break;
    }
    [MDColor(a) setStroke];
    [path stroke];
#undef M
#undef L
#undef Q
    [NSGraphicsContext restoreGraphicsState];
}

MDStyle MDTheme(MDPage page, NSAppearance *appearance) {
    BOOL dark =
        page.theme == 2 ||
        (page.theme == 0 &&
         [[appearance bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
             isEqual:NSAppearanceNameDarkAqua]);
    MDStyle s = md_style(page.skin, dark, page.accent);
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldIncreaseContrast) {
        s.muted = s.ink;
        s.edge = s.ink;
        s.highlight = 0;
    }
    return s;
}

static NSRect area(MDRect r) { return NSMakeRect(r.left, r.top, r.right - r.left, r.bottom - r.top); }

static void background(NSRect bounds, MDStyle s, CGFloat header) {
    NSRect r = NSInsetRect(bounds, .5, .5);
    CGFloat radius = MAX(6, s.radius);
    NSBezierPath *border = [NSBezierPath bezierPathWithRoundedRect:r xRadius:radius yRadius:radius];
    [MDColor(s.paper) setFill];
    [border fill];
    if (header > 0) {
        [NSGraphicsContext saveGraphicsState];
        [border addClip];
        [MDColor(s.canvas) setFill];
        NSRectFill(NSMakeRect(0, 0, NSWidth(bounds), header - 1));
        [NSGraphicsContext restoreGraphicsState];
    }
    [MDColor(s.edge) setStroke];
    [border stroke];
}

static uint32_t selection(NSRect c, MDStyle s) {
    CGFloat radius = MAX(4, s.radius - 2);
    switch (s.highlight) {
    case 0:
    case 1:
        box(c, s.highlight ? NSHeight(c) / 2 : radius, s.accent, 0);
        return s.onAccent;
    case 2:
        box(NSInsetRect(c, .5, .5), radius, s.soft, s.accent);
        break;
    case 3:
        box(c, radius, s.soft, 0);
        box(NSMakeRect(NSMinX(c), NSMinY(c) + 5, 3, NSHeight(c) - 10), 1.5, s.accent, 0);
        break;
    case 4:
        box(c, radius, s.soft, 0);
        box(NSMakeRect(NSMinX(c) + 5, NSMaxY(c) - 2, NSWidth(c) - 10, 2), 1, s.accent, 0);
        break;
    case 5:
        box(NSInsetRect(c, .5, .5), radius, s.paper, s.accent);
        box(NSInsetRect(c, 2, 2), radius - 2, s.accent, 0);
        return s.onAccent;
    }
    return s.ink;
}

// Shape once. Measurement, highlighting, hover and repaints reuse the glyphs.
// CTLine respects composed characters when trimming an unusually long phrase.
@interface MDRun : NSObject
@property (nonatomic, readonly) NSString *text;
@property (nonatomic, readonly) NSInteger width;
@property (nonatomic, readonly) NSInteger height;
- (instancetype)initWithText:(NSString *)text attributes:(NSDictionary *)attributes;
- (void)draw:(CGContextRef)ctx in:(NSRect)r color:(uint32_t)color align:(NSTextAlignment)align;
@end

@implementation MDRun {
    CTLineRef _line;
    CGFloat _baseline;
}
- (instancetype)initWithText:(NSString *)text attributes:(NSDictionary *)attributes {
    if ((self = [super init])) {
        _text = text;
        NSAttributedString *value = [[NSAttributedString alloc] initWithString:text attributes:attributes];
        _line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)value);
        CGFloat ascent, descent;
        _width = ceil(CTLineGetTypographicBounds(_line, &ascent, &descent, NULL));
        _height = ceil(ascent + descent);
        _baseline = (ascent - descent) / 2;
    }
    return self;
}
- (void)dealloc {
    if (_line)
        CFRelease(_line);
}
- (void)draw:(CGContextRef)ctx in:(NSRect)r color:(uint32_t)c align:(NSTextAlignment)align {
    if (NSIsEmptyRect(r))
        return;
    CGFloat x = NSMinX(r);
    if (align == NSTextAlignmentCenter)
        x += MAX(0, (NSWidth(r) - _width) / 2);
    if (align == NSTextAlignmentRight)
        x += MAX(0, NSWidth(r) - _width);
    CGFloat y = round((NSMidY(r) + _baseline) * 2) / 2;
    CGContextSetRGBFillColor(ctx, (c >> 16) / 255., ((c >> 8) & 255) / 255., (c & 255) / 255., 1);
    CGContextSetTextPosition(ctx, x, y);
    if (_width <= NSWidth(r)) {
        CTLineDraw(_line, ctx);
    } else {
        CTLineRef fit = CTLineCreateTruncatedLine(_line, NSWidth(r), kCTLineTruncationEnd, NULL);
        if (fit) {
            CTLineDraw(fit, ctx);
            CFRelease(fit);
        }
    }
}
@end

@interface MDTypeface : NSObject
- (instancetype)initWithFont:(NSFont *)font;
- (MDRun *)run:(NSString *)text;
@end

@implementation MDTypeface {
    NSDictionary *_attributes;
    NSMutableDictionary<NSString *, MDRun *> *_runs;
}
- (instancetype)initWithFont:(NSFont *)font {
    if ((self = [super init])) {
        _attributes = @{
            NSFontAttributeName : font,
            (__bridge NSString *)kCTForegroundColorFromContextAttributeName : @YES
        };
        _runs = [NSMutableDictionary dictionaryWithCapacity:32];
    }
    return self;
}
- (MDRun *)run:(NSString *)text {
    if (!text.length)
        return nil;
    MDRun *run = _runs[text];
    if (!run) {
        run = [[MDRun alloc] initWithText:text attributes:_attributes];
        if (_runs.count >= 128)
            [_runs removeAllObjects];
        if (text.length <= 32)
            _runs[text] = run;
    }
    return run;
}
@end

// Publish controls only when an accessibility client asks. Each action is
// bound to the page it came from, so a delayed press cannot select a new word.
@class MDButton;
@protocol MDButtonOwner
- (BOOL)pressButton:(MDButton *)button;
@end
@interface MDButton : NSAccessibilityElement
@property NSInteger actionIndex;
@end
@implementation MDButton
- (BOOL)accessibilityPerformPress {
    id<MDButtonOwner> owner = self.accessibilityParent;
    return self.accessibilityEnabled && [owner pressButton:self];
}
@end
static MDButton *button(NSView<MDButtonOwner> *owner, NSInteger index, NSString *label, NSRect rect,
                        BOOL enabled) {
    MDButton *element = [MDButton new];
    element.actionIndex = index;
    element.accessibilityParent = owner;
    element.accessibilityRole = NSAccessibilityButtonRole;
    element.accessibilityLabel = label;
    element.accessibilityFrameInParentSpace = rect;
    element.accessibilityEnabled = enabled;
    return element;
}

@interface MDPanelView () <MDButtonOwner>
@end
@interface MDStatusView () <MDButtonOwner>
@end

@implementation MDPanelView {
    MDTypeface *_font, *_small, *_mono, *_tag;
    MDRun *_code, *_mode, *_counter, *_labels[9], *_words[9], *_hints[9];
    MDPage _page;
    MDStyle _style;
    NSArray<MDButton *> *_elements;
    MDGeometry _geometry;
    MDMeasure _measure;
    NSString *_name;
    NSInteger _hover;
    NSTrackingArea *_tracking;
    CGFloat _wheel;
    NSTimeInterval _lastWheel;
}
- (BOOL)isAccessibilityElement {
    return YES;
}
- (NSAccessibilityRole)accessibilityRole {
    return NSAccessibilityGroupRole;
}
- (NSString *)accessibilityLabel {
    return [NSString
        stringWithFormat:@"候选窗 %@ %@ %@", _code.text ?: @"", _mode.text ?: @"", _counter.text ?: @""];
}
- (NSArray *)accessibilityChildren {
    if (!_elements) {
        NSMutableArray *items = [NSMutableArray arrayWithCapacity:_page.count + 2];
        const MDLayout *layout = &_geometry.layout;
        for (NSUInteger i = 0; i < _page.count; i++) {
            NSString *name =
                [NSString stringWithFormat:@"%zu %@ %@", i + 1, _words[i].text, _hints[i].text ?: @""];
            MDButton *b = button(self, i, name, area(layout->cells[i]), _page.mouse);
            b.accessibilitySelected = i == _page.selected;
            [items addObject:b];
        }
        if (_page.pages > 1) {
            [items addObject:button(self, -2, @"上一页", area(layout->prev), _page.page > 0)];
            [items addObject:button(self, -3, @"下一页", area(layout->next), _page.page + 1 < _page.pages)];
        }
        _elements = items;
    }
    return _elements;
}
- (BOOL)pressButton:(MDButton *)element {
    if (!_choose || ![_elements containsObject:element])
        return NO;
    _choose(element.actionIndex);
    return YES;
}
- (BOOL)isFlipped {
    return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    return YES;
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    if (_font) {
        _style = MDTheme(_page, self.effectiveAppearance);
        self.needsDisplay = YES;
    }
}
- (void)updateFonts:(NSString *)name page:(MDPage)p style:(MDStyle)s {
    if (_font && _page.size == p.size && _page.bold == p.bold && _page.compact == p.compact &&
        s.serif == _style.serif && [_name isEqualToString:name])
        return;
    _name = name;
    BOOL system = !name.length || [name caseInsensitiveCompare:@"Microsoft YaHei UI"] == NSOrderedSame;
    NSFont *font = system ? nil : [NSFont fontWithName:name size:p.size];
    font = font ?: [NSFont fontWithName:@"PingFangSC-Regular" size:p.size] ?: [NSFont systemFontOfSize:p.size];
    if (p.bold)
        font = [NSFontManager.sharedFontManager convertFont:font toHaveTrait:NSBoldFontMask] ?: font;
    CGFloat small = p.compact ? MAX(11, p.size - 4) : MAX(12, p.size - 5);
    CGFloat code = MAX(p.size - 1, p.compact ? 12 : 15);
    _font = [[MDTypeface alloc] initWithFont:font];
    _small = [[MDTypeface alloc] initWithFont:[NSFont monospacedDigitSystemFontOfSize:small
                                                                               weight:NSFontWeightMedium]];
    _mono = [[MDTypeface alloc] initWithFont:[NSFont monospacedSystemFontOfSize:code
                                                                         weight:NSFontWeightSemibold]];
    NSFont *serif = s.serif && system ? [NSFont fontWithName:@"Songti SC" size:MAX(small, 12)] : nil;
    _tag = serif ? [[MDTypeface alloc] initWithFont:serif] : _small;
    for (NSInteger i = 0; i < 9; i++)
        _labels[i] = [_small run:@(i + 1).stringValue];
    _measure.digitWidth = (int32_t)_labels[7].width;
    _measure.mainHeight = (int32_t)[_font run:@"中"].height;
    _measure.digitHeight = (int32_t)_labels[7].height;
}
- (NSSize)loadSession:(const Session *)session page:(MDPage)p limit:(NSSize)limit previous:(NSSize)previous {
    MDStyle style = MDTheme(p, self.effectiveAppearance);
    [self updateFonts:MDString(session, 22) page:p style:style];
    _page = p;
    _style = style;
    _code = [_mono run:MDString(session, 2)];
    NSString *mode = MDString(session, 3);
    if (p.traditional)
        mode = [mode stringByAppendingString:@" · 繁"];
    if (p.wide)
        mode = [mode stringByAppendingString:@" · 全"];
    _mode = [_tag run:mode];
    _counter = p.pages > 1 ? [_small run:[NSString stringWithFormat:@"%zu/%zu", p.page + 1, p.pages]] : nil;
    _measure.width = (int32_t)floor(limit.width);
    _measure.height = (int32_t)floor(limit.height);
    _measure.previousWidth = (int32_t)previous.width;
    _measure.previousHeight = (int32_t)previous.height;
    _measure.code = (int32_t)_code.width;
    _measure.tag = (int32_t)_mode.width;
    _measure.page = (int32_t)_counter.width;
    for (NSUInteger i = 0; i < p.count; i++) {
        _words[i] = [_font run:MDString(session, 4 + 2 * i)];
        _hints[i] = [_small run:MDString(session, 5 + 2 * i)];
        _measure.words[i] = (int32_t)_words[i].width;
        _measure.hints[i] = (int32_t)_hints[i].width;
    }
    _geometry = md_layout(&_page, &_measure);
    _elements = nil;
    _hover = -1;
    self.needsDisplay = YES;
    return NSMakeSize(_geometry.layout.width, _geometry.layout.height);
}
- (void)drawRect:(NSRect)dirty {
    MDStyle s = _style;
    const MDLayout *l = &_geometry.layout;
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    // Only the changed cells are dirty during hover. AppKit clips the
    // background to that region. Avoid laying down the header glyphs again.
    BOOL header = NSMinY(dirty) < l->header;
    background(self.bounds, s, header ? l->header : 0);
    if (header && l->mark.right > 0) {
        NSRect mark = area(l->mark);
        MDMotif(s, NSMakePoint(NSMidX(mark), NSMidY(mark)));
    }
    CGContextSetTextMatrix(ctx, CGAffineTransformMakeScale(1, -1));
    if (header) {
        [_code draw:ctx in:area(l->code) color:s.accent align:NSTextAlignmentLeft];
        [_mode draw:ctx in:area(l->tag) color:s.muted align:NSTextAlignmentRight];
    }
    if (header && _counter) {
        [_counter draw:ctx in:area(l->page) color:s.muted align:NSTextAlignmentRight];
        for (int i = 0; i < 2; i++) {
            NSRect r = area(i ? l->next : l->prev);
            if (_hover == -2 - i)
                box(NSInsetRect(r, 1, 2), 5, s.soft, 0);
            BOOL enabled = i ? _page.page + 1 < _page.pages : _page.page > 0;
            CGFloat x = NSMidX(r), y = NSMidY(r), dx = i ? 1.6 : -1.6;
            NSBezierPath *arrow = [NSBezierPath bezierPath];
            [arrow moveToPoint:NSMakePoint(x - dx, y - 3.2)];
            [arrow lineToPoint:NSMakePoint(x + dx, y)];
            [arrow lineToPoint:NSMakePoint(x - dx, y + 3.2)];
            arrow.lineWidth = 1.5;
            arrow.lineCapStyle = NSLineCapStyleRound;
            arrow.lineJoinStyle = NSLineJoinStyleRound;
            [MDColor(enabled ? s.accent : s.muted) setStroke];
            [arrow stroke];
        }
    }
    for (NSUInteger i = 0; i < _page.count; i++) {
        NSRect c = area(l->cells[i]);
        if (!NSIntersectsRect(c, dirty))
            continue;
        uint32_t ink = s.ink, aux = s.muted;
        if (i == _page.selected) {
            ink = selection(c, s);
            aux = ink == s.onAccent ? ink : s.accent;
        } else if (_hover == (NSInteger)i)
            box(c, MAX(4, s.radius - 2), s.soft, 0);
        if (_page.numbers)
            [_labels[i] draw:ctx in:area(_geometry.numbers[i]) color:aux align:NSTextAlignmentCenter];
        [_words[i] draw:ctx in:area(_geometry.words[i]) color:ink align:NSTextAlignmentLeft];
        [_hints[i] draw:ctx in:area(_geometry.hints[i]) color:aux align:NSTextAlignmentLeft];
    }
}
- (NSInteger)hit:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    const MDLayout *l = &_geometry.layout;
    if (_page.mouse)
        for (NSUInteger i = 0; i < _page.count; i++) {
            if (NSPointInRect(p, area(l->cells[i])))
                return i;
        }
    if (_page.page && NSPointInRect(p, area(l->prev)))
        return -2;
    if (_page.page + 1 < _page.pages && NSPointInRect(p, area(l->next)))
        return -3;
    return -1;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_tracking)
        return;
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
                                             options:NSTrackingActiveAlways | NSTrackingMouseMoved |
                                                     NSTrackingMouseEnteredAndExited | NSTrackingInVisibleRect
                                               owner:self
                                            userInfo:nil];
    [self addTrackingArea:_tracking];
}
- (void)invalidateHit:(NSInteger)hit {
    const MDLayout *l = &_geometry.layout;
    if (hit >= 0 && (NSUInteger)hit < _page.count)
        [self setNeedsDisplayInRect:area(l->cells[hit])];
    else if (hit == -2 || hit == -3)
        [self setNeedsDisplayInRect:area(hit == -2 ? l->prev : l->next)];
}
- (void)setHover:(NSInteger)hit {
    if (_hover == hit)
        return;
    [self invalidateHit:_hover];
    _hover = hit;
    [self invalidateHit:hit];
}
- (void)mouseMoved:(NSEvent *)event {
    [self setHover:[self hit:event]];
}
- (void)mouseExited:(NSEvent *)event {
    [self setHover:-1];
}
- (void)rightMouseDown:(NSEvent *)event {
    MDShowSettings(1);
}
- (void)mouseDown:(NSEvent *)event {
    NSInteger index = [self hit:event];
    if (_choose && index != -1)
        _choose(index);
}
- (void)scrollWheel:(NSEvent *)event {
    if (!_page.wheel || !_choose || _page.pages < 2 || event.momentumPhase != NSEventPhaseNone)
        return;
    CGFloat dy = event.scrollingDeltaY;
    if (!dy)
        return;
    if (event.hasPreciseScrollingDeltas) {
        if (event.timestamp - _lastWheel > .25 || _wheel * dy < 0)
            _wheel = 0;
        _lastWheel = event.timestamp;
        _wheel += dy;
        if (fabs(_wheel) < 18.)
            return;
        _wheel = 0;
    }
    if (dy > 0 ? _page.page > 0 : _page.page + 1 < _page.pages)
        _choose(dy > 0 ? -2 : -3);
}
@end

@implementation MDStatusView {
    MDStyle _style;
    NSArray<MDButton *> *_elements;
    MDPage _page;
    MDTypeface *_face;
    MDRun *_buttons[5];
}
static NSRect statusCell(NSRect bounds, NSInteger i) {
    return NSMakeRect(28 + 40 * i, 4, 38, NSHeight(bounds) - 8);
}
- (BOOL)isAccessibilityElement {
    return YES;
}
- (NSAccessibilityRole)accessibilityRole {
    return NSAccessibilityGroupRole;
}
- (NSString *)accessibilityLabel {
    return @"墨点五笔状态栏";
}
- (NSArray *)accessibilityChildren {
    if (!_elements && _face) {
        NSArray *labels = @[ @"中英文", @"输入方案", @"全半角", @"标点", @"简繁" ];
        NSMutableArray *items = [NSMutableArray arrayWithCapacity:5];
        for (NSInteger i = 0; i < 5; i++) {
            NSString *name = [NSString stringWithFormat:@"%@，当前 %@", labels[i], _buttons[i].text];
            [items addObject:button(self, i, name, statusCell(self.bounds, i), YES)];
        }
        _elements = items;
    }
    return _elements;
}
- (BOOL)pressButton:(MDButton *)element {
    if (!_activate || ![_elements containsObject:element])
        return NO;
    _activate(element.actionIndex);
    return YES;
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    if (_face) {
        _style = MDTheme(_page, self.effectiveAppearance);
        self.needsDisplay = YES;
    }
}
- (BOOL)isFlipped {
    return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    return YES;
}
- (void)update:(const Session *)session page:(MDPage)page {
    _elements = nil;
    _page = page;
    _style = MDTheme(page, self.effectiveAppearance);
    if (!_face)
        _face = [[MDTypeface alloc] initWithFont:[NSFont systemFontOfSize:13 weight:NSFontWeightMedium]];
    for (int i = 0; i < 5; i++)
        _buttons[i] = [_face run:MDString(session, 23 + i)];
    self.toolTip = @"切换中英文、输入方案、全半角、标点或简繁。右键打开设置。";
    self.needsDisplay = YES;
}
- (void)drawRect:(NSRect)dirty {
    background(self.bounds, _style, 0);
    MDMotif(_style, NSMakePoint(15, NSMidY(self.bounds)));
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    CGContextSetTextMatrix(ctx, CGAffineTransformMakeScale(1, -1));
    for (int i = 0; i < 5; i++) {
        NSRect r = statusCell(self.bounds, i);
        uint32_t color = _style.ink;
        if (i == 0) {
            box(r, 6, _style.accent, 0);
            color = _style.onAccent;
        }
        [_buttons[i] draw:ctx in:r color:color align:NSTextAlignmentCenter];
    }
}
- (void)rightMouseDown:(NSEvent *)event {
    MDShowSettings(1);
}
- (void)mouseDown:(NSEvent *)event {
    NSInteger x = (NSInteger)[self convertPoint:event.locationInWindow fromView:nil].x - 28;
    if (x < 0 && _page.status == 2)
        [self.window performWindowDragWithEvent:event];
    else if (x < 0)
        MDShowSettings(1);
    else if (_activate && x < 200)
        _activate(x / 40);
}
@end
