#import <Cocoa/Cocoa.h>
#include <stdbool.h>

typedef struct Session Session;
typedef struct {
    bool visible, vertical, numbers, mouse, wheel, bold, compact, follow, force, chinese;
    bool traditional, wide, punctuation, single, showMode;
    uint8_t size, gap, mode, table, status, theme, skin, accent, sound;
    size_t selected, page, pages, count;
} MDPage;
typedef struct {
    uint32_t canvas, paper, ink, muted, edge, accent, onAccent, soft, detail;
    uint8_t radius;
    bool serif;
    uint8_t highlight, motif;
} MDStyle;
typedef struct {
    const void *data;
    size_t length;
} MDText;

typedef struct {
    int32_t left, top, right, bottom;
} MDRect;
typedef struct {
    int32_t width, height, header;
    MDRect code, tag, mark, page, prev, next, cells[9];
} MDLayout;
typedef struct {
    int32_t width, height, previousWidth, previousHeight;
    int32_t digitWidth, mainHeight, digitHeight;
    int32_t code, tag, page, words[9], hints[9];
} MDMeasure;
typedef struct {
    MDLayout layout;
    MDRect numbers[9], words[9], hints[9];
} MDGeometry;
enum { MDPass, MDReady, MDSettings, MDWords };
enum { MDCtrl = 1, MDShift = 2, MDAfterDigit = 4, MDKeypad = 8, MDCaps = 16 };
extern MDStyle md_style(size_t, bool, size_t);
extern MDPage md_page(const Session *);
extern MDText md_output(const Session *, size_t);
extern MDGeometry md_layout(const MDPage *, const MDMeasure *);
extern Session *md_new(void);
#ifdef MD_TESTING
extern Session *md_sample(size_t, size_t, bool);
#endif
extern void md_free(Session *);
extern bool md_decimal(const Session *, uint16_t);
extern bool md_needs_english_context(const Session *);
extern void md_set_english_context(Session *, uint16_t, uint16_t);
extern uint8_t md_key(Session *, uint16_t, uint16_t, uint8_t);
extern bool md_choose(Session *, size_t);
extern bool md_action(Session *, size_t);
extern bool md_shift(Session *, bool);
extern void md_cancel(Session *);
extern void md_accept(Session *);
extern bool md_scheme(size_t, size_t);
extern bool md_reload(void);
extern void md_flush(void);

static inline NSString *MDString(const Session *s, size_t index) {
    MDText t = md_output(s, index);
    return t.length ? [[NSString alloc] initWithBytes:t.data length:t.length encoding:NSUTF8StringEncoding]
                    : @"";
}
void MDShowSettings(NSUInteger page);
@protocol IMKTextInput;
NSRect MDCaretRect(id<IMKTextInput> client, BOOL force);
NSRect MDStatusFrame(NSRect bounds, NSRect caret, NSRect candidate, NSSize size);
NSRect MDCandidateFrame(NSRect bounds, NSRect caret, NSSize size, MDPage page);
MDStyle MDTheme(MDPage page, NSAppearance *appearance);
NSColor *MDColor(uint32_t color);

@interface MDPanelView : NSView
@property (copy) void (^choose)(NSInteger index);
- (NSSize)loadSession:(const Session *)session page:(MDPage)page limit:(NSSize)limit previous:(NSSize)previous;
@end

@interface MDStatusView : NSView
@property (copy) void (^activate)(NSUInteger index);
- (void)update:(const Session *)session page:(MDPage)page;
@end
