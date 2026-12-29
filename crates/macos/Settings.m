#import "Panel.h"

static NSDictionary *defaults(void) {
    return @{@"skin":@0, @"accent":@0, @"theme":@0, @"vertical":@0,
             @"fontSize":@17, @"count":@5, @"hints":@YES};
}
void MDRegisterDefaults(void) {
    [NSUserDefaults.standardUserDefaults registerDefaults:defaults()];
}

static NSString *string(const void *bytes, size_t length) {
    return [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
}

@interface FlippedView : NSView
@end
@implementation FlippedView
- (BOOL)isFlipped { return YES; }
@end

static NSTextField *caption(NSView *view, NSString *title, CGFloat x, CGFloat y, CGFloat size) {
    NSTextField *field = [NSTextField labelWithString:title];
    field.font = [NSFont systemFontOfSize:size weight:NSFontWeightMedium];
    [field sizeToFit];
    field.frameOrigin = NSMakePoint(x,y);
    [view addSubview:field];
    return field;
}

@interface SkinButton : NSButton
@property MDStyle skin;
@property BOOL chosen;
@end
@implementation SkinButton
- (BOOL)isFlipped {return YES;}
- (void)drawRect:(NSRect)rect {
    MDStyle s = _skin;
    NSColor *ink = MDColor(_chosen ? s.accent : s.ink);
    if (_chosen || self.highlighted) {
        [MDColor(s.soft) setFill];
        [[NSBezierPath bezierPathWithRoundedRect:self.bounds xRadius:8 yRadius:8] fill];
    }
    [MDColor(s.canvas) setFill];
    [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(8,5,24,24)] fill];
    MDMotif(s,NSMakePoint(20,17));
    [self.title drawAtPoint:NSMakePoint(42,7) withAttributes:@{
        NSFontAttributeName:[NSFont systemFontOfSize:14 weight:_chosen ? NSFontWeightSemibold:NSFontWeightRegular],
        NSForegroundColorAttributeName:ink}];
    if (_chosen) [@"✓" drawAtPoint:NSMakePoint(147,7) withAttributes:@{
        NSFontAttributeName:[NSFont boldSystemFontOfSize:14],NSForegroundColorAttributeName:ink}];
    else [string(s.tone,s.toneLen) drawAtPoint:NSMakePoint(132,9) withAttributes:@{
        NSFontAttributeName:[NSFont systemFontOfSize:11],NSForegroundColorAttributeName:MDColor(s.muted)}];
}
@end

@interface MDSettings : NSObject {
    Session *_sample;
    NSSegmentedControl *_examples;
}
@property NSWindow *window;
@property FlippedView *root, *sidebar, *stage;
@property MDPanelView *preview;
@property NSTextField *title, *subtitle, *example;
@property NSMutableArray<SkinButton *> *buttons;
@property NSMutableDictionary<NSString *,NSSegmentedControl *> *controls;
@end

@implementation MDSettings
- (void)row:(NSString *)name key:(NSString *)key labels:(NSArray *)labels y:(CGFloat)y {
    caption(_root,name,235,y+5,13);
    NSSegmentedControl *control = [NSSegmentedControl segmentedControlWithLabels:labels
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(change:)];
    control.identifier = key;
    control.frame = NSMakeRect(322,y,430,29);
    control.segmentDistribution = NSSegmentDistributionFillEqually;
    [_root addSubview:control];
    _controls[key] = control;
}
- (instancetype)init {
    if (!(self=[super init])) return nil;
    _window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,790,612)
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskFullSizeContentView
        backing:NSBackingStoreBuffered defer:NO];
    _window.releasedWhenClosed = NO;
    _window.titlebarAppearsTransparent = YES;
    _window.titleVisibility = NSWindowTitleHidden;
    _window.title = @"墨点五笔 · 皮肤与外观";
    _window.movableByWindowBackground = YES;
    _window.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace;
    _root = [[FlippedView alloc] initWithFrame:NSMakeRect(0,0,790,612)];
    _window.contentView = _root;
    _root.wantsLayer = YES;
    _sidebar = [[FlippedView alloc] initWithFrame:NSMakeRect(0,0,202,612)];
    _sidebar.wantsLayer = YES;
    [_root addSubview:_sidebar];
    caption(_sidebar,@"皮肤与外观",23,41,18);
    _buttons = [NSMutableArray array];
    for (NSUInteger i=0;i<md_skin_count();i++) {
        MDStyle style = md_style(i,false,0);
        SkinButton *button = [[SkinButton alloc] initWithFrame:NSMakeRect(13,80+39*i,176,34)];
        button.title = string(style.name,style.nameLen);
        button.tag = i;
        button.bordered = NO;
        button.target = self;
        button.action = @selector(selectSkin:);
        [_sidebar addSubview:button];
        [_buttons addObject:button];
    }
    _title = caption(_root,@"",234,36,24);
    _subtitle = caption(_root,@"",235,73,12);
    NSButton *reset = [NSButton buttonWithTitle:@"恢复默认" target:self action:@selector(reset:)];
    reset.frame = NSMakeRect(659,45,99,30);
    [_root addSubview:reset];
    _stage = [[FlippedView alloc] initWithFrame:NSMakeRect(236,108,518,216)];
    _stage.wantsLayer=YES;
    _stage.layer.cornerRadius = 14;
    [_root addSubview:_stage];
    _example = caption(_stage,@"候选窗预览",18,12,12);
    _preview = [MDPanelView new];
    _examples = [NSSegmentedControl segmentedControlWithLabels:@[@"khlg",@"w",@"ni"]
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(refresh)];
    _examples.frame = NSMakeRect(350,7,155,25);
    _examples.selectedSegment = 0;
    _examples.controlSize = NSControlSizeSmall;
    _examples.segmentDistribution = NSSegmentDistributionFillEqually;
    [_stage addSubview:_examples];
    __weak MDSettings *owner = self;
    _preview.choose = ^(NSInteger index) { [owner previewIndex:index]; };
    [_stage addSubview:_preview];
    _controls = [NSMutableDictionary dictionary];
    [self row:@"外观" key:@"theme" labels:@[@"跟随系统",@"浅色",@"深色"] y:345];
    [self row:@"强调色" key:@"accent" labels:@[@"原色",@"蓝",@"朱",@"紫",@"金",@"青"] y:387];
    [self row:@"候选排列" key:@"vertical" labels:@[@"横排",@"竖排"] y:429];
    [self row:@"字号" key:@"fontSize" labels:@[@"14",@"15",@"16",@"17",@"18",@"19",@"20",@"21",@"22"] y:471];
    [self row:@"每页词数" key:@"count" labels:@[@"3",@"4",@"5",@"6",@"7",@"8",@"9"] y:513];
    [self row:@"编码提示" key:@"hints" labels:@[@"隐藏",@"显示"] y:555];
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *e) {
        MDSettings *ui = owner;
        if (!ui || e.window != ui.window) return e;
        if (e.keyCode==53) { [ui.window close]; return nil; }
        if (e.keyCode==125 || e.keyCode==126) {
            NSInteger i = [NSUserDefaults.standardUserDefaults integerForKey:@"skin"];
            NSInteger n = ui.buttons.count;
            [ui selectSkin:ui.buttons[(i+n+(e.keyCode==125?1:-1))%n]];
            return nil;
        }
        return e;
    }];
    [_window center];
    [self refresh];
    return self;
}
- (void)selectSkin:(NSButton *)sender {
    [NSUserDefaults.standardUserDefaults setInteger:sender.tag forKey:@"skin"];
    [self refresh];
}
- (NSInteger)base:(NSString *)key {
    return [key isEqual:@"fontSize"]?14:([key isEqual:@"count"]?3:0);
}
- (void)change:(NSSegmentedControl *)sender {
    [NSUserDefaults.standardUserDefaults setInteger:sender.selectedSegment+[self base:sender.identifier]
                                            forKey:sender.identifier];
    [self refresh];
}
- (void)reset:(id)sender {
    for (NSString *key in defaults()) [NSUserDefaults.standardUserDefaults removeObjectForKey:key];
    [self refresh];
}
- (void)dealloc { md_free(_sample); }

- (void)previewIndex:(NSInteger)index {
    if (index >= 0) {
        MDPage page = _preview.page;
        page.selected = index;
        _preview.page = page;
        _preview.needsDisplay = YES;
    } else if (md_prepare(_sample,index == -2 ? NSPageUpFunctionKey : NSPageDownFunctionKey,false)) {
        [self displaySample];
    }
}

- (void)displaySample {
    if (md_page(_sample).visible) [_preview loadSession:_sample];
    md_accept(_sample);
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    NSSize size = [_preview measure:1200 size:[prefs integerForKey:@"fontSize"]
                          vertical:[prefs boolForKey:@"vertical"]];
    CGFloat scale = MIN(1,MIN(486/size.width,168/size.height));
    _preview.frame = NSMakeRect(floor((518-size.width*scale)/2),floor((244-size.height*scale)/2),
                                size.width*scale,size.height*scale);
    _preview.bounds = NSMakeRect(0,0,size.width,size.height);
}

- (void)refresh {
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    NSInteger index = [prefs integerForKey:@"skin"], theme = [prefs integerForKey:@"theme"];
    BOOL dark = theme==2 || (!theme && [[NSApp.effectiveAppearance
        bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua,NSAppearanceNameDarkAqua]]
        isEqual:NSAppearanceNameDarkAqua]);
    _window.appearance = [NSAppearance appearanceNamed:dark?NSAppearanceNameDarkAqua:NSAppearanceNameAqua];
    MDStyle s = md_style(index,dark,[prefs integerForKey:@"accent"]);
    _root.layer.backgroundColor = MDColor(s.paper).CGColor;
    _sidebar.layer.backgroundColor = MDColor(s.canvas).CGColor;
    _stage.layer.backgroundColor = MDColor(s.soft).CGColor;
    for (SkinButton *button in _buttons) {
        button.skin = md_style(button.tag,dark,0);
        button.chosen = button.tag==index;
        button.needsDisplay = YES;
    }
    _title.stringValue = string(s.name,s.nameLen);
    _title.textColor = MDColor(s.ink);
    [_title sizeToFit];
    NSArray *styles = @[@"色块",@"圆角胶囊",@"描边",@"侧边线",@"下划线",@"印章"];
    _subtitle.stringValue = [NSString stringWithFormat:@"%@  ·  %@  ·  %@    设置自动保存",
        string(s.tone,s.toneLen),s.serif?@"宋体":@"黑体",styles[s.highlight]];
    [_subtitle sizeToFit];
    _subtitle.textColor = _example.textColor = MDColor(s.muted);
    md_free(_sample);
    _sample = md_new(_examples.selectedSegment==2 ? 2 : 0, [prefs integerForKey:@"count"],
                     [prefs boolForKey:@"hints"]);
    NSString *keys = [_examples labelForSegment:_examples.selectedSegment];
    for (NSUInteger i=0;i<keys.length;i++) {
        if (!md_prepare(_sample,[keys characterAtIndex:i],false)) break;
        if (i+1 == keys.length) [self displaySample];
        else md_accept(_sample);
    }
    for (NSString *key in _controls) {
        _controls[key].selectedSegment = [prefs integerForKey:key]-[self base:key];
    }
}
@end

void MDShowSettings(void) {
    static MDSettings *settings;
    if (!settings) settings = [MDSettings new];
    [settings refresh];
    [NSApp activateIgnoringOtherApps:YES];
    [settings.window makeKeyAndOrderFront:nil];
}
