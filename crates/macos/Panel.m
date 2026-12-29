#import "Panel.h"

NSColor *MDColor(uint32_t c) {
    return [NSColor colorWithSRGBRed:(c>>16)/255.0 green:((c>>8)&255)/255.0
                                blue:(c&255)/255.0 alpha:1];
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
    [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(x-r,y-r,r*2,r*2)] fill];
}

// Motifs use a 16-point square with the origin at its centre.
void MDMotif(MDStyle s, NSPoint origin) {
    [NSGraphicsContext saveGraphicsState];
    NSAffineTransform *t = [NSAffineTransform transform];
    [t translateXBy:origin.x yBy:origin.y];
    [t concat];
    uint32_t a = s.accent, d = s.detail;
    NSBezierPath *path = [NSBezierPath bezierPath];
    path.lineWidth = 1.5;
    path.lineCapStyle = NSLineCapStyleRound;
    path.lineJoinStyle = NSLineJoinStyleRound;
    #define M(x,y) [path moveToPoint:NSMakePoint(x,y)]
    #define L(x,y) [path lineToPoint:NSMakePoint(x,y)]
    #define Q(x,y,u,v) [path curveToPoint:NSMakePoint(x,y) controlPoint1:NSMakePoint(u,v) controlPoint2:NSMakePoint(u,v)]
    switch (s.motif) {
        case 0: dot(-1,1,4.5,a); dot(4,-4,1.8,d); dot(-6,-3,1,d); break;
        case 1:
            M(-2,6); L(0,-6); M(-1,1); Q(-7,-4,-5,0);
            M(0,-2); Q(6,-6,4,-2); M(-1,1); Q(6,4,4,0); break;
        case 2:
            for (int y=-3;y<=4;y+=4) {
                M(-7,y); Q(0,y,-3,y-4); Q(7,y,3,y+4);
            } break;
        case 3:
            for (int i=0;i<5;i++) dot(4*sin(i*2*M_PI/5),-4*cos(i*2*M_PI/5),2.25,a);
            dot(0,0,1.5,d); break;
        case 4:
            box(NSMakeRect(-5,-4,10,9),4,a,0);
            box(NSMakeRect(-1,-4,2,9),1,d,0);
            M(-2,-6); L(2,-6); M(0,5); L(0,7); break;
        case 5: dot(-1,0,6,a); dot(1,-2,5,s.canvas); dot(5,-3,1.5,d); break;
        case 6:
            dot(4,-4,2,d); M(-7,5); L(-1,-6); L(2,0); L(4,-2); L(7,5);
            [MDColor(a) setFill]; [path fill]; break;
        case 7:
            M(-5,4); Q(-4,-1,-9,0); Q(4,-2,-1,-8); Q(5,4,9,1);
            L(0,4); Q(0,0,-3,1); L(2,0); break;
        case 8:
            box(NSMakeRect(-6,-6,12,12),2,a,0);
            a = s.onAccent; M(-3,-3); L(-3,3); M(0,3); L(0,-3); L(3,-3); L(3,3); break;
        case 9: M(-7,0); L(0,-6); L(7,0); L(0,6); L(-7,0); dot(0,0,2,d); break;
        case 10:
            M(0,5); Q(-6,-2,-6,4); Q(0,5,-1,0); Q(6,-2,6,4); Q(0,5,1,0);
            M(0,1); Q(0,-6,-3,-3); Q(0,1,3,-3); break;
        case 11:
            for (int i=0;i<6;i++) {
                double x=cos(i*M_PI/3), y=sin(i*M_PI/3);
                M(0,0); L(7*x,7*y); M(4*x,4*y); L(5*x-2*y,5*y+2*x);
            } break;
        case 12:
            M(0,6); L(0,3); L(-7,-2); Q(-1,-6,-6,-6); L(0,-3);
            L(1,-6); Q(7,-2,6,-6); L(0,3); [MDColor(d) setFill]; [path fill]; break;
    }
    [MDColor(a) setStroke]; [path stroke];
    #undef M
    #undef L
    #undef Q
    [NSGraphicsContext restoreGraphicsState];
}

static CGFloat width(NSString *text, NSFont *font) {
    return ceil([text sizeWithAttributes:@{NSFontAttributeName:font}].width);
}

static void label(NSString *text, NSFont *font, uint32_t color, NSRect r) {
    if (r.size.width <= 0) return;
    NSMutableParagraphStyle *p = [NSMutableParagraphStyle new];
    p.lineBreakMode = NSLineBreakByTruncatingTail;
    CGFloat h = ceil([text sizeWithAttributes:@{NSFontAttributeName:font}].height);
    [text drawInRect:NSMakeRect(r.origin.x, floor(NSMidY(r)-h/2), r.size.width, h+2)
      withAttributes:@{NSFontAttributeName:font, NSForegroundColorAttributeName:MDColor(color),
                       NSParagraphStyleAttributeName:p}];
}

@implementation MDPanelView {
    NSFont *_font, *_small, *_mono;
    NSRect _cells[9], _prev, _next;
    NSInteger _hover;
    NSTrackingArea *_tracking;
    CGFloat _header;
}
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)loadSession:(Session *)session {
    _page = md_page(session);
    _code = @(md_output(session,2));
    _mode = @(md_output(session,3));
    NSMutableArray *words = [NSMutableArray array], *hints = [NSMutableArray array];
    for (NSUInteger i=0;i<_page.count;i++) {
        [words addObject:@(md_output(session,4+2*i))];
        [hints addObject:@(md_output(session,5+2*i))];
    }
    _words = words; _hints = hints;
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    NSInteger theme = [prefs integerForKey:@"theme"];
    BOOL dark = theme == 2 || (!theme && [[NSApp.effectiveAppearance
        bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua,NSAppearanceNameDarkAqua]]
        isEqual:NSAppearanceNameDarkAqua]);
    _style = md_style([prefs integerForKey:@"skin"], dark, [prefs integerForKey:@"accent"]);
}

- (NSSize)measure:(CGFloat)limit size:(CGFloat)size vertical:(BOOL)vertical {
    _font = (_style.serif ? [NSFont fontWithName:@"Songti SC" size:size] : nil)
        ?: [NSFont systemFontOfSize:size weight:NSFontWeightMedium];
    _small = [NSFont systemFontOfSize:MAX(11,round(size*.69)) weight:NSFontWeightMedium];
    _mono = [NSFont monospacedSystemFontOfSize:MAX(13,round(size*.81)) weight:NSFontWeightSemibold];
    _header = ceil(_mono.pointSize)+14;
    CGFloat row = ceil(size*1.45)+9, total = 6, longest = 0;
    for (NSUInteger i=0;i<_words.count;i++) {
        CGFloat w = 20+width(@"0",_small)+width(_words[i],_font);
        if (_hints[i].length) w += 6+width(_hints[i],_small);
        _cells[i] = NSMakeRect(total,_header+4,w,row);
        total += w+3;
        longest = MAX(longest,w);
    }
    vertical |= total+3 > limit;
    CGFloat head = width(_code,_mono)+width(_mode,_small)+52+(_page.pages>1?96:0);
    CGFloat w = MIN(limit,MAX(MAX(172,head),vertical?longest+12:total+3));
    if (vertical) for (NSUInteger i=0;i<_words.count;i++)
        _cells[i] = NSMakeRect(6,_header+4+i*(row+2),w-12,row);
    _prev = NSMakeRect(w-81,0,22,_header);
    _next = NSMakeRect(w-25,0,22,_header);
    _hover = -1;
    self.needsDisplay = YES;
    return NSMakeSize(w,_header+(_words.count ? (vertical ? _words.count*(row+2)+8 : row+10) : 0));
}

- (void)drawRect:(NSRect)dirty {
    MDStyle s = _style;
    NSRect r = NSInsetRect(self.bounds,.5,.5);
    CGFloat radius = MAX(5,s.radius);
    NSBezierPath *border = [NSBezierPath bezierPathWithRoundedRect:r xRadius:radius yRadius:radius];
    [border addClip];
    [MDColor(s.paper) setFill]; [border fill];
    [MDColor(s.canvas) setFill]; NSRectFill(NSMakeRect(0,0,NSWidth(r)+1,_header));
    CGFloat right = NSMaxX(r)-11;
    if (_page.pages > 1) {
        NSString *count = [NSString stringWithFormat:@"%zu/%zu",_page.page+1,_page.pages];
        label(@"‹",_mono,_page.page ? s.accent:s.muted,NSInsetRect(_prev,6,0));
        label(@"›",_mono,_page.page+1<_page.pages ? s.accent:s.muted,NSInsetRect(_next,6,0));
        label(count,_small,s.muted,NSMakeRect(NSMaxX(_prev)-4,0,42,_header));
        right = NSMinX(_prev)-4;
    }
    right -= width(_mode,_small);
    label(_mode,_small,s.muted,NSMakeRect(right,0,width(_mode,_small)+2,_header));
    MDMotif(s,NSMakePoint(right-14,_header/2));
    label(_code,_mono,s.accent,NSMakeRect(12,0,right-38,_header));
    for (NSUInteger i=0;i<_words.count;i++) {
        NSRect c = _cells[i];
        uint32_t ink=s.ink, tag=s.muted;
        if (i==_page.selected) {
            tag=s.accent;
            switch (s.highlight) {
                case 0: case 1:
                    box(c,s.highlight?NSHeight(c)/2:radius,s.accent,0);
                    ink=tag=s.onAccent; break;
                case 2: box(NSInsetRect(c,.5,.5),radius,s.soft,s.accent); break;
                case 3:
                    box(c,radius,s.soft,0);
                    box(NSMakeRect(NSMinX(c),NSMinY(c)+5,3,NSHeight(c)-10),1.5,s.accent,0); break;
                case 4:
                    box(c,radius,s.soft,0);
                    box(NSMakeRect(NSMinX(c)+5,NSMaxY(c)-2,NSWidth(c)-10,2),1,s.accent,0); break;
                case 5:
                    box(NSInsetRect(c,.5,.5),radius,s.paper,s.accent);
                    box(NSInsetRect(c,2,2),radius-2,s.accent,0);
                    ink=tag=s.onAccent; break;
            }
        } else if (_hover==(NSInteger)i) box(c,radius,s.soft,0);
        c = NSInsetRect(c,8,0);
        label(@(i+1).stringValue,_small,tag,c);
        CGFloat offset=width(@"0",_small)+4;
        c.origin.x+=offset; c.size.width-=offset;
        label(_words[i],_font,ink,c);
        offset=width(_words[i],_font)+6;
        c.origin.x+=offset; c.size.width-=offset;
        label(_hints[i],_small,tag,c);
    }
    [MDColor(s.edge) setStroke]; border.lineWidth=1.5; [border stroke];
}

- (NSInteger)hit:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    for (NSUInteger i=0;i<_words.count;i++) if (NSPointInRect(p,_cells[i])) return i;
    if (_page.page && NSPointInRect(p,_prev)) return -2;
    if (_page.page+1<_page.pages && NSPointInRect(p,_next)) return -3;
    return -1;
}
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (_tracking) [self removeTrackingArea:_tracking];
    if (!_choose) return;
    _tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingActiveAlways|NSTrackingMouseMoved|NSTrackingMouseEnteredAndExited|NSTrackingInVisibleRect
        owner:self userInfo:nil];
    [self addTrackingArea:_tracking];
}
- (void)mouseMoved:(NSEvent *)event { _hover = [self hit:event]; self.needsDisplay=YES; }
- (void)mouseExited:(NSEvent *)event { _hover = -1; self.needsDisplay=YES; }
- (void)rightMouseDown:(NSEvent *)event { MDShowSettings(); }
- (void)mouseDown:(NSEvent *)event {
    NSInteger i = [self hit:event];
    if (_choose && i != -1) _choose(i);
}
@end
