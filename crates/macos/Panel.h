#import <Cocoa/Cocoa.h>
#include <stdbool.h>

typedef struct Session Session;
typedef struct {
    bool visible;
    size_t selected, page, pages, count;
} MDPage;
typedef struct {
    uint32_t canvas, paper, ink, muted, edge, accent, onAccent, soft, detail;
    uint8_t radius;
    bool serif;
    uint8_t highlight, motif;
    const void *name;
    size_t nameLen;
    const void *tone;
    size_t toneLen;
} MDStyle;

extern size_t md_skin_count(void);
extern MDStyle md_style(size_t, bool, size_t);
extern MDPage md_page(Session *);
extern const char *md_output(Session *, size_t);
extern Session *md_new(int, size_t, bool);
extern void md_free(Session *);
extern bool md_prepare(Session *, uint16_t, bool);
extern bool md_choose(Session *, size_t);
extern void md_accept(Session *);

void MDShowSettings(void);
void MDRegisterDefaults(void);
NSColor *MDColor(uint32_t color);
void MDMotif(MDStyle style, NSPoint origin);

@interface MDPanelView : NSView
@property(copy) void (^choose)(NSInteger index);
@property(nonatomic) MDStyle style;
@property(nonatomic) MDPage page;
@property(nonatomic, copy) NSString *code, *mode;
@property(nonatomic, copy) NSArray<NSString *> *words, *hints;
- (void)loadSession:(Session *)session;
- (NSSize)measure:(CGFloat)limit size:(CGFloat)size vertical:(BOOL)vertical;
@end
