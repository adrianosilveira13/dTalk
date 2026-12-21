#import <mach/mach_time.h>
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <Security/Security.h>
#import <SystemConfiguration/SystemConfiguration.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <ifaddrs.h>
#import <net/if.h>
#import <net/if_dl.h>
#import <arpa/inet.h>
#import <libproc.h>

// Add-only. An inaccessible key or a collision never replaces an existing key.
bool mg_key(const char *account, const uint8_t *create, uint8_t *dest) {
    @autoreleasepool {
        NSMutableDictionary *query = [@{
            (__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
            (__bridge id)kSecAttrService:@"io.github.adrianosilveira13.Manga",
            (__bridge id)kSecAttrAccount:[NSString stringWithUTF8String:account]
        } mutableCopy];
        if (create) {
            NSDictionary *item = @{
                (__bridge id)kSecAttrLabel:@"Manga · perfil local",
                (__bridge id)kSecValueData:[NSData dataWithBytes:create length:32]
            };
            [query addEntriesFromDictionary:item];
            if (SecItemAdd((__bridge CFDictionaryRef)query, NULL) != errSecSuccess) return false;
            [query removeObjectsForKeys:item.allKeys];
        }
        query[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef result = NULL;
        if (SecItemCopyMatching((__bridge CFDictionaryRef)query, &result) != errSecSuccess) return false;
        NSData *data = CFBridgingRelease(result);
        if (data.length != 32) return false;
        memcpy(dest, data.bytes, 32);
        return true;
    }
}

char *mg_pick(const char *title, const char *prompt, const char *extensions, bool multiple) {
    @autoreleasepool {
        __block char *result = NULL;
        void (^show)(void) = ^{
            NSOpenPanel *panel = [NSOpenPanel openPanel];
            panel.title = [NSString stringWithUTF8String:title];
            panel.prompt = [NSString stringWithUTF8String:prompt];
            panel.canChooseDirectories = !*extensions;
            panel.canChooseFiles = !!*extensions;
            panel.canCreateDirectories = !*extensions;
            panel.allowsMultipleSelection = multiple;
            if (*extensions && *extensions != '*') {
                NSMutableArray *types = [NSMutableArray array];
                for (NSString *ext in [[NSString stringWithUTF8String:extensions] componentsSeparatedByString:@","]) {
                    UTType *type = [UTType typeWithFilenameExtension:ext];
                    if (type) [types addObject:type];
                }
                panel.allowedContentTypes = types;
            }
            NSMutableArray *paths = [NSMutableArray array];
            if ([panel runModal] == NSModalResponseOK) {
                for (NSURL *url in panel.URLs) {
                    if (!url.fileURL) return;
                    [paths addObject:url.path];
                }
            }
            NSData *data = [NSJSONSerialization dataWithJSONObject:paths options:0 error:nil];
            if (data) result = strdup([[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] UTF8String]);
        };
        if (NSThread.isMainThread) show();
        else dispatch_sync(dispatch_get_main_queue(), show);
        return result;
    }
}

void mg_report(const char *message) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"Manga";
        alert.informativeText = [NSString stringWithUTF8String:message];
        [alert runModal];
    }
}
void mg_bounds(float *size) {
    @autoreleasepool {
        NSRect frame = NSScreen.mainScreen.visibleFrame;
        if (frame.size.width > 640 && frame.size.height > 420) {
            size[0] = MIN(size[0],frame.size.width-16);
            size[1] = MIN(size[1],frame.size.height-46);
        }
    }
}

void *mg_watch_restore(void *view, void (*callback)(void)) {
    NSWindow *window = ((__bridge NSView *)view).window;
    if (!window) return NULL;
    // Keep calls alive when the last window is closed. Dock restore and the
    // status icon use the same AppKit miniaturization path.
    NSButton *close = [window standardWindowButton:NSWindowCloseButton];
    close.target = window;
    close.action = @selector(performMiniaturize:);
    window.titleVisibility = NSWindowTitleHidden;
    window.titlebarAppearsTransparent = YES;
    id token = [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowDidDeminiaturizeNotification
                    object:window queue:nil
                usingBlock:^(NSNotification *note) { callback(); }];
    return (__bridge_retained void *)token;
}
void mg_unwatch_restore(void *token) {
    if (token) [NSNotificationCenter.defaultCenter removeObserver:CFBridgingRelease(token)];
}

bool mg_animations(void) {
    @autoreleasepool { return !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
}
double mg_idle(void) {
    return CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateCombinedSessionState,kCGAnyInputEventType);
}
bool mg_resources(uint64_t *cpu, uint32_t *memory) {
    struct proc_taskinfo info;
    if (proc_pidinfo(getpid(), PROC_PIDTASKINFO, 0, &info, sizeof(info)) != sizeof(info)) return false;
    mach_timebase_info_data_t scale;
    if (mach_timebase_info(&scale)) return false;
    *cpu = (info.pti_total_user + info.pti_total_system) * scale.numer / scale.denom / 100;
    *memory = info.pti_resident_size / 1048576;
    return true;
}

// A route change invalidates the user's last upload measurement.
uint32_t mg_route(uint32_t *gateway, uint64_t *sent) {
    @autoreleasepool {
        NSDictionary *network = CFBridgingRelease(SCDynamicStoreCopyValue(NULL, CFSTR("State:/Network/Global/IPv4")));
        NSString *name = network[@"PrimaryInterface"], *router = network[@"Router"];
        if (!name.length) return 0;
        if (router.length) inet_pton(AF_INET,router.UTF8String,gateway);
        struct ifaddrs *list;
        if (getifaddrs(&list) == 0) {
            for (const struct ifaddrs *a=list; a; a=a->ifa_next) {
                if (a->ifa_addr && a->ifa_addr->sa_family == AF_LINK && a->ifa_data &&
                    !strcmp(a->ifa_name,name.UTF8String)) {
                    *sent = ((struct if_data *)a->ifa_data)->ifi_obytes;
                    break;
                }
            }
            freeifaddrs(list);
        }
        return if_nametoindex(name.UTF8String);
    }
}

// Register just the three requested hot keys. No event monitor or input tap.
static EventHotKeyRef keys[3];
static EventHandlerRef handler;
static OSStatus hotkey(EventHandlerCallRef next, EventRef event, void *ctx) {
    EventHotKeyID key;
    if (GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID, NULL,
                          sizeof(key), NULL, &key) || key.signature != 'MGK1') return eventNotHandledErr;
    ((void (*)(unsigned))ctx)(key.id);
    return noErr;
}
void mg_unbind(void) {
    for (int i=0; i<3; i++) {
        if (keys[i]) UnregisterEventHotKey(keys[i]);
        keys[i] = NULL;
    }
    if (handler) RemoveEventHandler(handler);
    handler = NULL;
}
bool mg_bind(void (*callback)(unsigned)) {
    EventTypeSpec event = { kEventClassKeyboard,kEventHotKeyPressed };
    if (InstallApplicationEventHandler(hotkey,1,&event,callback,&handler)) return false;
    unsigned codes[] = {kVK_F8,kVK_F9,kVK_F10};
    for (unsigned i=0; i<3; i++) {
        EventHotKeyID id = {'MGK1', i};
        if (RegisterEventHotKey(codes[i],controlKey|shiftKey,id,GetApplicationEventTarget(),0,&keys[i])) {
            mg_unbind();
            return false;
        }
    }
    return true;
}

@interface MGMenu : NSObject
@property (strong) NSStatusItem *item;
@property void (*callback)(unsigned);
@end
@implementation MGMenu
- (void)request:(NSMenuItem *)sender { self.callback((unsigned)sender.tag); }
@end
static MGMenu *menu;
static void mg_commands(const char **names) {
    NSMenu *bar = [NSMenu new];
    NSMenu *(^section)(NSString *) = ^NSMenu *(NSString *title) {
        NSMenuItem *item = [bar addItemWithTitle:title action:nil keyEquivalent:@""];
        item.submenu = [[NSMenu alloc] initWithTitle:title];
        return item.submenu;
    };
    void (^command)(NSMenu *,int,NSString *,SEL) = ^(NSMenu *parent,int index,NSString *key,SEL selector) {
        NSString *name = [NSString stringWithUTF8String:names[index]];
        NSMenuItem *item = [parent addItemWithTitle:name action:selector ?: @selector(request:) keyEquivalent:key];
        if (!selector) {
            item.target = menu;
            item.tag = index;
        }
    };
    NSMenu *app = section(@"Manga");
    command(app,5,@",",NULL);
    command(app,6,@"",NULL);
    [app addItem:NSMenuItem.separatorItem];
    command(app,7,@"h",@selector(hide:));
    command(app,4,@"q",NULL);
    NSMenu *window = section([NSString stringWithUTF8String:names[8]]);
    command(window,9,@"w",@selector(performMiniaturize:));
    command(window,10,@"m",@selector(performMiniaturize:));
    command(window,11,@"f",NULL);
    command(window,12,@"f",@selector(toggleFullScreen:));
    window.itemArray.lastObject.keyEquivalentModifierMask = NSEventModifierFlagControl | NSEventModifierFlagCommand;
    NSMenu *help = section([NSString stringWithUTF8String:names[13]]);
    command(help,14,@"",NULL);
    NSApp.mainMenu = bar;
    NSApp.helpMenu = help;
}
void mg_menu(const char **names, bool call, void (*callback)(unsigned), const uint8_t *pixels) {
    if (!menu) {
        menu = [MGMenu new];
        menu.item = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
        menu.callback = callback;
    }
    mg_commands(names);
    NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:36 pixelsHigh:36
        bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace
        bitmapFormat:NSBitmapFormatAlphaNonpremultiplied bytesPerRow:144 bitsPerPixel:32];
    memcpy(bitmap.bitmapData, pixels, 36*36*4);
    NSImage *icon = [[NSImage alloc] initWithSize:NSMakeSize(18,18)];
    [icon addRepresentation:bitmap];
    menu.item.button.image = icon;
    menu.item.button.toolTip = @"Manga";
    NSMenu *items = [NSMenu new];
    for (int i=0; i<5; i++) {
        if (!call && i>0 && i<4) continue;
        if (i==4) [items addItem:NSMenuItem.separatorItem];
        NSMenuItem *row = [items addItemWithTitle:[NSString stringWithUTF8String:names[i]]
                                          action:@selector(request:) keyEquivalent:@""];
        row.target = menu;
        row.tag = i;
    }
    menu.item.menu = items;
}
void mg_menu_remove(void) {
    if (menu) [NSStatusBar.systemStatusBar removeStatusItem:menu.item];
    menu = nil;
}

bool mg_language(char *dest, size_t count) {
    @autoreleasepool {
        return [NSLocale.preferredLanguages.firstObject getCString:dest maxLength:count encoding:NSUTF8StringEncoding];
    }
}

#ifdef MANGA_QA
// Simulate a Dock click inside this test process, bypassing egui commands.
void mg_qa_minimize(bool close) {
    for (NSWindow *window in NSApp.windows) {
        if (window.isVisible && window.canBecomeMainWindow) {
            [[window standardWindowButton:close ? NSWindowCloseButton : NSWindowMiniaturizeButton] performClick:nil];
            return;
        }
    }
}
bool mg_qa_restore(void) {
    for (NSWindow *window in NSApp.windows) {
        if (window.isMiniaturized) {
            [window deminiaturize:nil];
            return true;
        }
    }
    return false;
}
#endif
