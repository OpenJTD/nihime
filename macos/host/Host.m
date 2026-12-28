#import <Cocoa/Cocoa.h>
#import <CoreServices/CoreServices.h>
#import <PDFKit/PDFKit.h>

// Winit owns the NSApplication delegate. Handle document Apple events without
// replacing that delegate or taking over any of the renderer's windows.
typedef void (*OpenJTDCallback)(uint32_t, const char *);
static OpenJTDCallback callback;
@interface OpenJTDHost : NSObject
@property(nonatomic, strong) NSData *logo;
@end
static OpenJTDHost *host;

@implementation OpenJTDHost
- (void)willLaunch:(NSNotification *)note {
    [[NSAppleEventManager sharedAppleEventManager] setEventHandler:self
        andSelector:@selector(openDocuments:reply:) forEventClass:kCoreEventClass andEventID:kAEOpenDocuments];
}
- (void)showWindowMark:(NSNotification *)note {
    [self attachMarkToWindow:note.object];
}
- (void)attachMarkToWindow:(NSWindow *)window {
    if (![window isKindOfClass:NSWindow.class] || [window isKindOfClass:NSPanel.class] ||
        !(window.styleMask & NSWindowStyleMaskTitled) || window.sheetParent) return;
    for (NSTitlebarAccessoryViewController *accessory in window.titlebarAccessoryViewControllers) {
        if ([accessory.view.identifier isEqualToString:@"OpenJTDMark"]) return;
    }

    // A leading accessory lives on the same line as the traffic lights.
    // AppKit keeps the standard title, hit targets and full-screen behavior.
    NSImage *mark = [[NSImage alloc] initWithData:self.logo];
    mark.size = NSMakeSize(20, 20);
    NSImageView *view = [[NSImageView alloc] initWithFrame:NSMakeRect(0, 0, 30, 22)];
    view.identifier = @"OpenJTDMark";
    view.image = mark;
    view.imageScaling = NSImageScaleProportionallyDown;
    view.imageAlignment = NSImageAlignCenter;
    [view setAccessibilityElement:NO];
    NSTitlebarAccessoryViewController *accessory = [NSTitlebarAccessoryViewController new];
    accessory.layoutAttribute = NSLayoutAttributeLeft;
    accessory.view = view;
    [window addTitlebarAccessoryViewController:accessory];
}
- (void)openDocuments:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    NSAppleEventDescriptor *list = [event paramDescriptorForKeyword:keyDirectObject];
    NSInteger count = MIN(list.numberOfItems, 16);
    for (NSInteger i = 1; i <= count; i++) {
        NSAppleEventDescriptor *item = [list descriptorAtIndex:i];
        NSURL *url = [item coerceToDescriptorType:typeFileURL].fileURLValue;
        if (!url.isFileURL || !url.path.isAbsolutePath) continue;
        if (url.fileSystemRepresentation) callback(0, url.fileSystemRepresentation);
    }
}
- (void)menuCommand:(NSMenuItem *)item {
    callback((uint32_t)item.tag, NULL);
}
@end

void OpenJTDInstall(OpenJTDCallback f, const uint8_t *logo, size_t length) {
    @autoreleasepool {
        callback = f;
        host = [[OpenJTDHost alloc] init];
        host.logo = [NSData dataWithBytes:logo length:length];
        // A document opened in the background can be visible before it becomes main.
        for (NSNotificationName event in @[NSWindowDidChangeOcclusionStateNotification, NSWindowDidBecomeMainNotification]) {
            [[NSNotificationCenter defaultCenter] addObserver:host selector:@selector(showWindowMark:)
                name:event object:nil];
        }
        [[NSNotificationCenter defaultCenter] addObserver:host selector:@selector(willLaunch:)
             name:NSApplicationWillFinishLaunchingNotification object:nil];
    }
}

void OpenJTDMenus(const char *json) {
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:json length:strlen(json)];
        dispatch_async(dispatch_get_main_queue(), ^{
            if (NSApp == nil || host == nil) return;
            NSArray *groups = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
            if (![groups isKindOfClass:NSArray.class]) return;
            NSMenu *bar = [[NSMenu alloc] init];
            for (NSArray *group in groups) {
                NSString *label = group[0];
                NSMenuItem *parent = [bar addItemWithTitle:label action:nil keyEquivalent:@""];
                NSMenu *menu = [[NSMenu alloc] initWithTitle:label];
                menu.autoenablesItems = NO;
                for (NSArray *entry in group[1]) {
                    if (!entry.count) { [menu addItem:NSMenuItem.separatorItem]; continue; }
                    NSMenuItem *item = [menu addItemWithTitle:entry[0] action:@selector(menuCommand:) keyEquivalent:entry[2]];
                    item.tag = [entry[1] integerValue];
                    item.target = host;
                    item.keyEquivalentModifierMask = NSEventModifierFlagCommand;
                }
                parent.submenu = menu;
            }
            NSApp.mainMenu = bar;
            // An already-created background window may have no main-window
            // notification until the user clicks it.
            for (NSWindow *window in NSApp.windows) [host attachMarkToWindow:window];
        });
    }
}

bool OpenJTDPrint(const uint8_t *bytes, size_t count, const char *name) {
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:bytes length:count];
        NSString *title = [NSString stringWithUTF8String:name];
        __block bool presented = false;
        void (^show)(void) = ^{
            PDFDocument *doc = [[PDFDocument alloc] initWithData:data];
            NSPrintInfo *info = [NSPrintInfo.sharedPrintInfo copy];
            NSPrintOperation *job = [doc printOperationForPrintInfo:info
                scalingMode:kPDFPrintPageScaleDownToFit autoRotate:YES];
            if (!job || doc.pageCount == 0) return;
            job.jobTitle = title;
            job.showsPrintPanel = YES;
            job.showsProgressPanel = YES;
            presented = true;
            [job runOperation];
        };
        if (NSThread.isMainThread) show();
        else dispatch_sync(dispatch_get_main_queue(), show);
        return presented;
    }
}

// Supply a plain string and a private ODT fragment as two representations of
// the *same* item. Never inspect the pasteboard until the user chooses Paste.
static NSString * const fragmentType = @"org.openjtd.selection.odt";
static bool writeSelection(NSPasteboard *board, NSString *text, NSData *odt) {
    if (!text.length || !odt.length) return false;
    NSPasteboardItem *item = [NSPasteboardItem new];
    if (![item setString:text forType:NSPasteboardTypeString] ||
        ![item setData:odt forType:fragmentType]) return false;
    [board clearContents];
    return [board writeObjects:@[item]];
}

bool OpenJTDWriteSelection(const char *text, const uint8_t *bytes, size_t count) {
    @autoreleasepool {
        return writeSelection(NSPasteboard.generalPasteboard, [NSString stringWithUTF8String:text],
                              [NSData dataWithBytes:bytes length:count]);
    }
}

typedef void (*SelectionReceiver)(void *, const uint8_t *, size_t, const uint8_t *, size_t);
static bool readSelection(NSPasteboard *board, void *context, SelectionReceiver callback,
                          size_t maxText, size_t maxDocument) {
    NSPasteboardItem *item = board.pasteboardItems.firstObject;
    NSData *plain = [[item stringForType:NSPasteboardTypeString] dataUsingEncoding:NSUTF8StringEncoding];
    NSData *rich = [item dataForType:fragmentType];
    if (!plain.length || plain.length > maxText || rich.length > maxDocument) return false;
    callback(context, plain.bytes, plain.length, rich.bytes, rich.length);
    return true;
}

bool OpenJTDReadSelection(void *context, SelectionReceiver callback, size_t maxText, size_t maxDocument) {
    @autoreleasepool {
        return readSelection(NSPasteboard.generalPasteboard, context, callback, maxText, maxDocument);
    }
}

#ifdef OPENJTD_TEST_PASTEBOARD
bool OpenJTDTestSelection(void *context, SelectionReceiver callback) {
    @autoreleasepool {
        NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
        if (!board) return false;
        NSData *data = [@"PK☀" dataUsingEncoding:NSUTF8StringEncoding];
        bool ok = writeSelection(board, @"서울・東京", data) &&
                  readSelection(board, context, callback, 1024, 1024);
        [board releaseGlobally];
        return ok;
    }
}
#endif
