// A reproducible 2x contact sheet of the native view. No desktop capture,
// application text or live user settings are involved.
#import "../Panel.h"
#include <assert.h>

static void label(NSString *text, NSPoint at, CGFloat size, uint32_t color, NSFontWeight weight) {
    [text drawAtPoint:at
        withAttributes:@{
            NSFontAttributeName : [NSFont systemFontOfSize:size weight:weight],
            NSForegroundColorAttributeName : MDColor(color),
        }];
}

static void sample(MDPanelView *v, NSUInteger skin, BOOL dark, const char *code, int points, BOOL vertical,
                   NSRect bounds, BOOL showName) {
    Session *s = md_sample(skin, points, vertical);
    for (const char *p = code; *p; p++) {
        assert(md_key(s, *p, 0, 0) == MDReady);
        md_accept(s);
    }
    MDPage page = md_page(s);
    page.theme = dark ? 2 : 1;
    assert(page.visible && page.count && page.vertical == vertical);
    if (showName) {
        NSString *name = MDString(s, 28);
        assert(name.length);
        label(name, NSMakePoint(bounds.origin.x, NSMidY(bounds) - 10), 14, dark ? 0xd3dce5 : 0x374851,
              NSFontWeightMedium);
        bounds.origin.x += 75;
        bounds.size.width -= 75;
    }
    NSSize size = [v loadSession:s page:page limit:bounds.size previous:NSZeroSize];
    assert(size.width > 0 && size.width <= bounds.size.width && size.height > 0 &&
           size.height <= bounds.size.height);
    v.frameSize = size;
    [NSGraphicsContext saveGraphicsState];
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    CGContextTranslateCTM(ctx, bounds.origin.x, floor(NSMidY(bounds) - size.height / 2));
    [v drawRect:v.bounds];
    [NSGraphicsContext restoreGraphicsState];
    md_free(s);
}

static void sheet(NSString *path, NSInteger w, NSInteger h, void (^draw)(MDPanelView *)) {
    NSBitmapImageRep *image = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                                      pixelsWide:w * 2
                                                                      pixelsHigh:h * 2
                                                                   bitsPerSample:8
                                                                 samplesPerPixel:4
                                                                        hasAlpha:YES
                                                                        isPlanar:NO
                                                                  colorSpaceName:NSCalibratedRGBColorSpace
                                                                     bytesPerRow:0
                                                                    bitsPerPixel:0];
    NSGraphicsContext *bitmap = [NSGraphicsContext graphicsContextWithBitmapImageRep:image];
    [NSGraphicsContext saveGraphicsState];
    CGContextRef ctx = bitmap.CGContext;
    CGContextTranslateCTM(ctx, 0, h * 2);
    CGContextScaleCTM(ctx, 2, -2);
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:ctx flipped:YES];
    draw([MDPanelView new]);
    [NSGraphicsContext restoreGraphicsState];
    NSData *png = [image representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    assert([png writeToFile:path atomically:YES]);
    puts(path.UTF8String);
}

void MDGallery(void) {
    sheet(@"build/native/skins.png", 644, 1070, ^(MDPanelView *view) {
        for (int dark = 0; dark < 2; dark++) {
            NSInteger x = 322 * dark;
            [MDColor(dark ? 0x10171e : 0xeef2f4) setFill];
            NSRectFill(NSMakeRect(x, 0, 322, 1070));
            label(dark ? @"深色" : @"浅色", NSMakePoint(x + 24, 20), 17, dark ? 0xf9fafa : 0x182e35,
                  NSFontWeightSemibold);
            label(@"墨点五笔   ·   候选窗", NSMakePoint(x + 172, 24), 13, dark ? 0xa2b3c2 : 0x546570,
                  NSFontWeightRegular);
            for (int i = 0; i < 13; i++)
                sample(view, i, dark, "khlg", 16, NO, NSMakeRect(x + 24, 56 + 76 * i, 288, 76), YES);
        }
    });
    sheet(@"build/native/layouts.png", 646, 276, ^(MDPanelView *view) {
        [MDColor(0xeef2f4) setFill];
        NSRectFill(NSMakeRect(0, 0, 646, 276));
        label(@"横向排列", NSMakePoint(24, 18), 15, 0x243d47, NSFontWeightSemibold);
        label(@"纵向排列", NSMakePoint(466, 18), 15, 0x243d47, NSFontWeightSemibold);
        sample(view, 7, NO, "w", 16, NO, NSMakeRect(24, 44, 422, 88), NO);
        sample(view, 2, NO, "nihao", 22, NO, NSMakeRect(24, 143, 422, 110), NO);
        sample(view, 1, NO, "w", 16, YES, NSMakeRect(466, 48, 164, 212), NO);
    });
}
