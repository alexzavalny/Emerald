// The few macOS services that Blood's own packages do not cover.
// Calls that produce bytes keep them for the calling thread. `em_take` hands them over.
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <CommonCrypto/CommonKeyDerivation.h>
#import <CommonCrypto/CommonRandom.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#import <QuartzCore/CAMetalLayer.h>
#import <Security/Security.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

static NSString *const kResult = @"emerald.result";

static NSString *text(const uint8_t *p, size_t n) {
    return n ? [[NSString alloc] initWithBytes:p length:n encoding:NSUTF8StringEncoding] : @"";
}

static int64_t keep(NSData *data) {
    NSMutableDictionary *local = NSThread.currentThread.threadDictionary;
    if (!data) {
        [local removeObjectForKey:kResult];
        return -1;
    }
    local[kResult] = data;
    return (int64_t)data.length;
}

static int64_t keep_text(NSString *s) { return keep([s dataUsingEncoding:NSUTF8StringEncoding]); }

void em_take(uint8_t *out, size_t n) {
    NSMutableDictionary *local = NSThread.currentThread.threadDictionary;
    NSData *data = local[kResult];
    if (n) memcpy(out, data.bytes, MIN(n, data.length));
    [local removeObjectForKey:kResult];
}

// MARK: Text

/// The same files as the Rust app: SF Pro Text when it is installed, or Arial. Slots are those of `layout.blood`.
static NSString *const kSlant = @"/./";
static const CGFloat kLean = 0.25;

static NSString *font_path(uint32_t face) {
    // Italics are slanted upright letters, as in the Rust app. A path with kSlant in it asks for the slant.
    BOOL slant = face < 18 || face == 21;
    BOOL code = face >= 20, strong = face % 2;
    NSString *best = code ? [NSBundle.mainBundle pathForResource:@"Hack-Regular" ofType:@"ttf"] : [NSString stringWithFormat:@"/Library/Fonts/SF-Pro-Text-%@.otf", strong ? @"Semibold" : @"Regular"];
    if (!best || ![NSFileManager.defaultManager isReadableFileAtPath:best])
        best = code ? @"/System/Library/Fonts/Menlo.ttc" : [NSString stringWithFormat:@"/System/Library/Fonts/Supplemental/%@.ttf", strong ? @"Arial Bold" : @"Arial"];
    return slant ? [kSlant stringByAppendingString:best] : best;
}

/// Takes the place of the CoreText function in this app, `pkg/ui` included, which has no slanted faces.
CFArrayRef CTFontManagerCreateFontDescriptorsFromURL(CFURLRef url) {
    CFArrayRef (*real)(CFURLRef) = dlsym(RTLD_NEXT, "CTFontManagerCreateFontDescriptorsFromURL");
    CFArrayRef found = real ? real(url) : NULL;
    if (!found || ![(__bridge NSString *)CFURLGetString(url) containsString:kSlant]) return found;
    NSMutableArray *slanted = [NSMutableArray new];
    CGAffineTransform lean = CGAffineTransformMake(1, 0, kLean, 1, 0, 0);
    NSDictionary *look = @{ (id)kCTFontMatrixAttribute : [NSData dataWithBytes:&lean length:sizeof lean] };
    for (id one in CFBridgingRelease(found))
        [slanted addObject:CFBridgingRelease(CTFontDescriptorCreateCopyWithAttributes((__bridge CTFontDescriptorRef)one, (__bridge CFDictionaryRef)look))];
    return CFBridgingRetain(slanted);
}

int64_t em_font_path(uint32_t face) { return keep_text(font_path(face)); }

static CTFontRef make_font(uint32_t face, CGFloat size) {
    // The faces that pkg/ui draws with, so measured and drawn text agree.
    NSArray *found = CFBridgingRelease(CTFontManagerCreateFontDescriptorsFromURL((__bridge CFURLRef)[NSURL fileURLWithPath:font_path(face)]));
    if (!found.count) return CTFontCreateUIFontForLanguage(kCTFontUIFontSystem, size, NULL);
    return CTFontCreateWithFontDescriptor((__bridge CTFontDescriptorRef)found[0], size, NULL);
}

/// The height of a line of text without extra space.
float em_text_height(uint32_t face, float size) {
    CTFontRef font = make_font(face, size);
    CGFloat h = CTFontGetAscent(font) + CTFontGetDescent(font) + CTFontGetLeading(font);
    CFRelease(font);
    return (float)h;
}

/// Without `kern` letters keep their own widths, as in the Rust app.
/// Fills `out[i]` with the x position of byte `i` in one line of text, and its last item with the width.
void em_text_offsets(uint32_t face, float size, uint32_t kern, const uint8_t *p, size_t n, float *out, size_t cap) {
    static NSMutableDictionary *fonts;
    if (cap < n + 1) return;
    @autoreleasepool {
        if (!fonts) fonts = [NSMutableDictionary new];
        NSNumber *key = @(face * 100000 + (uint32_t)lroundf(size * 64));
        id font = fonts[key];
        if (!font) fonts[key] = font = CFBridgingRelease(make_font(face, size));
        NSString *s = text(p, n);
        memset(out, 0, cap * sizeof(float));
        if (!s.length) return;
        NSDictionary *look = kern ? @{ (id)kCTFontAttributeName : font } : @{ (id)kCTFontAttributeName : font, (id)kCTKernAttributeName : @0 };
        NSAttributedString *styled = [[NSAttributedString alloc] initWithString:s attributes:look];
        CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)styled);
        size_t at = 0;
        for (CFIndex unit = 0; at < n; unit++) {
            float x = (float)CTLineGetOffsetForStringIndex(line, unit, NULL);
            size_t len = p[at] < 0x80 ? 1 : p[at] < 0xe0 ? 2 : p[at] < 0xf0 ? 3 : 4;
            for (size_t i = 0; i < len && at < n; i++) out[at++] = x;
            if (len == 4) unit++;
        }
        out[n] = (float)CTLineGetTypographicBounds(line, NULL, NULL, NULL);
        CFRelease(line);
    }
}

/// How far right a slanted character moves so that its own bottom, not the baseline, stays in place.
float em_lean(uint32_t face, float size, uint32_t c) {
    if (c == 0 || c > 0xffff) return 0;
    CTFontRef font = make_font(face, size);
    UniChar unit = (UniChar)c;
    CGGlyph glyph = 0;
    CGRect box = CGRectZero;
    if (CTFontGetGlyphsForCharacters(font, &unit, &glyph, 1)) CTFontGetBoundingRectsForGlyphs(font, kCTFontOrientationDefault, &glyph, &box, 1);
    CFRelease(font);
    return CGRectIsEmpty(box) ? 0 : (float)(-kLean * box.origin.y);
}

// MARK: Look

/// 0 follows the system, 1 is light, 2 is dark.
void em_set_look(uint32_t look) {
    NSApp.appearance = look == 0 ? nil : [NSAppearance appearanceNamed:look == 1 ? NSAppearanceNameAqua : NSAppearanceNameDarkAqua];
}

static CAMetalLayer *metal_layer(CALayer *layer) {
    if ([layer isKindOfClass:CAMetalLayer.class]) return (CAMetalLayer *)layer;
    for (CALayer *part in layer.sublayers) {
        CAMetalLayer *found = metal_layer(part);
        if (found) return found;
    }
    return nil;
}

// MARK: About, which the menu bar of `pkg/ui` lacks

void em_wake(void);
static BOOL about_chosen = NO;

@interface EmAbout : NSObject
@end
@implementation EmAbout
- (void)show:(id)sender {
    about_chosen = YES;
    em_wake();
}
@end

/// `pkg/ui` makes the menu bar once, when it opens the window.
static void add_about(void) {
    static EmAbout *target;
    NSMenu *menu = NSApp.mainMenu.itemArray.firstObject.submenu;
    if (target || !menu) return;
    target = [EmAbout new];
    [menu insertItemWithTitle:@"About Emerald" action:@selector(show:) keyEquivalent:@"" atIndex:0].target = target;
    [menu insertItem:NSMenuItem.separatorItem atIndex:1];
}

/// Whether About was chosen since the last call. Main thread only.
uint32_t em_about(void) {
    BOOL chosen = about_chosen;
    about_chosen = NO;
    return chosen;
}

/// Dresses the window like the Rust app: colors as the display has them, the plain sidebar material,
/// and the window buttons in their usual corner.
void em_dress_window(void) {
    add_about();
    for (NSWindow *window in NSApp.windows) {
        if (window.toolbar && !(window.styleMask & NSWindowStyleMaskFullScreen)) window.toolbar = nil;
        CAMetalLayer *layer = metal_layer(window.contentView.layer);
        if (layer.colorspace) layer.colorspace = nil;
    }
}

uint32_t em_system_dark(void) {
    return [[NSUserDefaults.standardUserDefaults stringForKey:@"AppleInterfaceStyle"] isEqualToString:@"Dark"];
}

uint32_t em_reduce_motion(void) { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }

void em_drag_window(void) {
    if (NSApp.currentEvent.type == NSEventTypeLeftMouseDown || NSApp.currentEvent.type == NSEventTypeLeftMouseDragged)
        [NSApp.currentEvent.window performWindowDragWithEvent:NSApp.currentEvent];
}

// MARK: Clipboard, panels and Finder

int64_t em_clip_text(void) { return keep_text([NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString]); }

void em_clip_set(const uint8_t *p, size_t n) {
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:text(p, n) ?: @"" forType:NSPasteboardTypeString];
}

/// Asks for a folder (0) or a picture (1).
int64_t em_choose(uint32_t kind, const uint8_t *p, size_t n) {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.message = text(p, n);
    panel.canChooseDirectories = kind == 0;
    panel.canChooseFiles = kind == 1;
    panel.canCreateDirectories = kind == 0;
    if (kind == 1) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        panel.allowedFileTypes = @[ @"png", @"jpg", @"jpeg", @"webp" ];
#pragma clang diagnostic pop
    }
    return [panel runModal] == NSModalResponseOK ? keep_text(panel.URL.path) : keep(nil);
}

uint32_t em_open(const uint8_t *p, size_t n) {
    NSString *target = text(p, n);
    NSURL *url = [target hasPrefix:@"/"] ? [NSURL fileURLWithPath:target] : [NSURL URLWithString:target];
    return url && [NSWorkspace.sharedWorkspace openURL:url];
}

void em_reveal(const uint8_t *p, size_t n) {
    [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[ [NSURL fileURLWithPath:text(p, n)] ]];
}

// MARK: Pictures

static CGImageSourceRef open_picture(NSData *data, uint32_t *format) {
    CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)data, NULL);
    if (!source) return NULL;
    NSString *type = (__bridge NSString *)CGImageSourceGetType(source);
    *format = [type isEqualToString:@"public.png"] ? 1 : [type isEqualToString:@"public.jpeg"] ? 2 : [type isEqualToString:@"org.webmproject.webp"] ? 3 : 0;
    if (*format) return source;
    CFRelease(source);
    return NULL;
}

/// The upright size from the start of the file. `info` gets the width, the height and the format.
uint32_t em_picture_size(const uint8_t *p, size_t n, uint32_t *info, size_t cap) {
    @autoreleasepool {
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:text(p, n)], NULL);
        if (!source || cap < 3) return 0;
        NSDictionary *about = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        CFRelease(source);
        uint32_t w = [about[(id)kCGImagePropertyPixelWidth] unsignedIntValue], h = [about[(id)kCGImagePropertyPixelHeight] unsignedIntValue];
        BOOL turned = [about[(id)kCGImagePropertyOrientation] intValue] >= 5;
        info[0] = turned ? h : w;
        info[1] = turned ? w : h;
        return w && h;
    }
}

/// Decodes a PNG, JPEG or WebP picture to upright RGBA of at most `limit` pixels a side.
/// Returns -1 for another format and -2 for a picture that is broken or too large.
int64_t em_picture(const uint8_t *p, size_t n, uint32_t limit, uint32_t *info, size_t cap) {
    @autoreleasepool {
        if (cap < 3) return -2;
        CGImageSourceRef source = open_picture([NSData dataWithBytesNoCopy:(void *)p length:n freeWhenDone:NO], &info[2]);
        if (!source) return -1;
        NSDictionary *about = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        double pixels = [about[(id)kCGImagePropertyPixelWidth] doubleValue] * [about[(id)kCGImagePropertyPixelHeight] doubleValue];
        if (pixels <= 0 || pixels * 4 > 512e6) {
            CFRelease(source);
            return -2;
        }
        NSDictionary *options = @{
            (id)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
            (id)kCGImageSourceCreateThumbnailWithTransform : @YES,
            (id)kCGImageSourceThumbnailMaxPixelSize : @(limit),
        };
        CGImageRef image = CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options);
        CFRelease(source);
        if (!image) return -2;
        size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
        NSMutableData *pixelData = [NSMutableData dataWithLength:w * h * 4];
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef context = CGBitmapContextCreate(pixelData.mutableBytes, w, h, 8, w * 4, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        if (context) CGContextDrawImage(context, CGRectMake(0, 0, w, h), image);
        CGColorSpaceRelease(space);
        CGImageRelease(image);
        if (!context) return -2;
        CGContextRelease(context);
        // Core Graphics multiplies the colors by alpha. The renderer wants them plain.
        uint8_t *px = pixelData.mutableBytes;
        for (size_t i = 0; i < w * h * 4; i += 4) {
            uint8_t a = px[i + 3];
            if (a == 0 || a == 255) continue;
            for (int k = 0; k < 3; k++) px[i + k] = (uint8_t)MIN(255, (px[i + k] * 255 + a / 2) / a);
        }
        info[0] = (uint32_t)w;
        info[1] = (uint32_t)h;
        return keep(pixelData);
    }
}

/// The file is only in iCloud. Reading it waits for the download.
uint32_t em_dataless(const uint8_t *p, size_t n) {
    struct stat st;
    return lstat(text(p, n).fileSystemRepresentation, &st) == 0 && (st.st_flags & SF_DATALESS) != 0;
}

// MARK: Network

@interface NoRedirects : NSObject <NSURLSessionTaskDelegate>
@end
@implementation NoRedirects
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))done {
    done(nil);
}
@end

/// Sends one request and waits for it. `headers` holds `Name: value` lines. An empty body makes a GET.
/// Returns the status, 0 without an answer, or 1 when the time ran out. The body waits in `em_take`, and its length is in `size`.
uint32_t em_http(const uint8_t *url, size_t url_n, const uint8_t *headers, size_t headers_n, const uint8_t *body, size_t body_n, uint32_t seconds, uint64_t *size) {
    static NSURLSession *session;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSURLSessionConfiguration *setup = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        setup.URLCache = nil;
        session = [NSURLSession sessionWithConfiguration:setup delegate:[NoRedirects new] delegateQueue:nil];
    });
    *size = 0;
    @autoreleasepool {
        NSURL *target = [NSURL URLWithString:text(url, url_n) ?: @""];
        if (!target) return 0;
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:target];
        request.timeoutInterval = seconds;
        for (NSString *line in [text(headers, headers_n) componentsSeparatedByString:@"\n"]) {
            NSRange colon = [line rangeOfString:@": "];
            if (colon.length) [request setValue:[line substringFromIndex:NSMaxRange(colon)] forHTTPHeaderField:[line substringToIndex:colon.location]];
        }
        if (body_n) {
            request.HTTPMethod = @"POST";
            request.HTTPBody = [NSData dataWithBytes:body length:body_n];
        }
        __block NSData *answer = nil;
        __block uint32_t status = 0;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        NSURLSessionDataTask *task = [session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
            if (!error && [response isKindOfClass:NSHTTPURLResponse.class]) {
                answer = data;
                status = (uint32_t)((NSHTTPURLResponse *)response).statusCode;
            } else if (error.code == NSURLErrorTimedOut) {
                status = 1;
            }
            dispatch_semaphore_signal(done);
        }];
        [task resume];
        // The timeout above restarts with every packet. This one covers the whole request.
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, (int64_t)seconds * NSEC_PER_SEC))) {
            [task cancel];
            dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
            return 1;
        }
        *size = answer.length;
        keep(answer ?: NSData.data);
        return status;
    }
}

// MARK: Keychain

static NSMutableDictionary *secret(const uint8_t *service, size_t service_n, const uint8_t *account, size_t account_n) {
    return [@{
        (id)kSecClass : (id)kSecClassGenericPassword,
        (id)kSecAttrService : text(service, service_n),
        (id)kSecAttrAccount : text(account, account_n),
    } mutableCopy];
}

/// The key of an encrypted note. Composed letters make the same password on every keyboard.
int32_t em_derive_key(const uint8_t *password, size_t password_n, const uint8_t *salt, size_t salt_n, uint8_t *key, size_t key_n) {
    NSData *typed = [text(password, password_n).precomposedStringWithCanonicalMapping dataUsingEncoding:NSUTF8StringEncoding];
    if (!typed.length) return kCCParamError;
    return CCKeyDerivationPBKDF(kCCPBKDF2, typed.bytes, typed.length, salt, salt_n, kCCPRFHmacAlgSHA256, 600000, key, key_n);
}

int32_t em_random(uint8_t *out, size_t n) { return CCRandomGenerateBytes(out, n); }

/// Attributes are not protected, so this never shows the Keychain prompt.
int32_t em_secret_exists(const uint8_t *service, size_t service_n, const uint8_t *account, size_t account_n) {
    NSMutableDictionary *query = secret(service, service_n, account, account_n);
    query[(id)kSecReturnAttributes] = @YES;
    CFTypeRef found = NULL;
    OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, &found);
    if (found) CFRelease(found);
    return status;
}

int32_t em_secret_get(const uint8_t *service, size_t service_n, const uint8_t *account, size_t account_n, uint64_t *size) {
    NSMutableDictionary *query = secret(service, service_n, account, account_n);
    query[(id)kSecReturnData] = @YES;
    CFTypeRef found = NULL;
    OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, &found);
    NSData *data = CFBridgingRelease(found);
    *size = data.length;
    if (status == errSecSuccess) keep(data);
    return status;
}

int32_t em_secret_set(const uint8_t *service, size_t service_n, const uint8_t *account, size_t account_n, const uint8_t *value, size_t value_n) {
    NSMutableDictionary *query = secret(service, service_n, account, account_n);
    NSDictionary *change = @{ (id)kSecValueData : [NSData dataWithBytes:value length:value_n] };
    OSStatus status = SecItemUpdate((__bridge CFDictionaryRef)query, (__bridge CFDictionaryRef)change);
    if (status != errSecItemNotFound) return status;
    [query addEntriesFromDictionary:change];
    return SecItemAdd((__bridge CFDictionaryRef)query, NULL);
}

int32_t em_secret_delete(const uint8_t *service, size_t service_n, const uint8_t *account, size_t account_n) {
    return SecItemDelete((__bridge CFDictionaryRef)secret(service, service_n, account, account_n));
}

int64_t em_secret_message(int32_t status) { return keep_text(CFBridgingRelease(SecCopyErrorMessageString(status, NULL))); }

/// Where the pictures and starter notes of the app are.
int64_t em_resources(void) { return keep_text(NSBundle.mainBundle.resourcePath); }

/// A text from Info.plist.
int64_t em_info(const uint8_t *key, size_t n) { return keep_text([NSBundle.mainBundle objectForInfoDictionaryKey:text(key, n)]); }

/// Ends the app at once. A slow request in the background must not hold it open.
void em_quit(void) { exit(0); }

// MARK: Shortcuts in other alphabets

static uint32_t typed_by(TISInputSourceRef source, uint16_t key) {
    CFDataRef data = source ? TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) : NULL;
    if (!data) return 0;
    UInt32 dead = 0;
    UniCharCount n = 0;
    UniChar out[4] = { 0 };
    UCKeyTranslate((const UCKeyboardLayout *)CFDataGetBytePtr(data), key, kUCKeyActionDown, 0, LMGetKbdType(), kUCKeyTranslateNoDeadKeysMask, &dead, 4, &n, out);
    return n == 1 ? out[0] : 0;
}

/// The Latin character on the key that types `c`, so that Command-K works in a Russian layout too.
uint32_t em_latin(uint32_t c) {
    TISInputSourceRef now = TISCopyCurrentKeyboardLayoutInputSource();
    TISInputSourceRef latin = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
    uint32_t found = 0;
    for (uint16_t key = 0; key < 51 && !found; key++)
        if (typed_by(now, key) == c) found = typed_by(latin, key);
    if (now) CFRelease(now);
    if (latin) CFRelease(latin);
    return found ? found : c;
}

// MARK: Waking the window from another thread

static int wake_ends[2] = { -1, -1 };

int32_t em_wake_fd(void) {
    if (wake_ends[0] < 0 && pipe(wake_ends) == 0) {
        for (int i = 0; i < 2; i++) fcntl(wake_ends[i], F_SETFL, O_NONBLOCK);
    }
    return wake_ends[0];
}

void em_wake(void) {
    if (wake_ends[1] >= 0) (void)!write(wake_ends[1], "", 1);
}

void em_wake_clear(void) {
    char sink[64];
    while (read(wake_ends[0], sink, sizeof sink) > 0) {}
}

// MARK: Pinching, which `pkg/ui` does not report

static double pinched = 0;
static NSPoint pinched_at;

/// Main thread only, like `em_pinch`.
void em_watch_pinch(void) {
    static id monitor;
    if (monitor) return;
    monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskMagnify handler:^NSEvent *(NSEvent *e) {
        pinched += e.magnification;
        NSWindow *window = e.window ?: NSApp.windows.firstObject;
        NSPoint at = e.window ? e.locationInWindow : [window convertPointFromScreen:e.locationInWindow];
        pinched_at = NSMakePoint(at.x, window.frame.size.height - at.y);
        em_wake();
        return e;
    }];
}

/// The zoom since the last call, where 1 is none, and its place from the top left corner.
float em_pinch(float *out, size_t n) {
    if (n == 2) { out[0] = pinched_at.x; out[1] = pinched_at.y; }
    double by = pinched;
    pinched = 0;
    return (float)exp(by);
}
