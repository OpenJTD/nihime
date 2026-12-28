#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#if OPENJTD_THUMBNAIL
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>
#elif !OPENJTD_CHECK
#import <Quartz/Quartz.h>
#endif

extern bool OpenJTDQuickLook(const uint8_t *, size_t, bool, void *,
                             void (*)(void *, const uint8_t *, size_t));
static void copyBytes(void *context, const uint8_t *bytes, size_t length) {
    NSMutableData *result = (__bridge NSMutableData *)context;
    [result appendBytes:bytes length:length];
}

static NSData *render(NSURL *url, bool small, NSError **error) {
    NSNumber *isRegular = nil;
    if (![url getResourceValue:&isRegular forKey:NSURLIsRegularFileKey error:error] || !isRegular.boolValue) return nil;
    NSFileHandle *input = [NSFileHandle fileHandleForReadingFromURL:url error:error];
    if (!input) return nil;
    const NSUInteger limit = 16 * 1024 * 1024;
    NSMutableData *data = [NSMutableData data];
    while (data.length <= limit) {
        NSData *chunk = [input readDataUpToLength:MIN(1024 * 256, limit + 1 - data.length) error:error];
        if (!chunk) return nil;
        if (chunk.length == 0) break;
        [data appendData:chunk];
    }
    [input closeAndReturnError:NULL];
    NSMutableData *result = [NSMutableData data];
    if (!OpenJTDQuickLook(data.bytes, data.length, small, (__bridge void *)result, copyBytes)) {
        *error = [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadCorruptFileError userInfo:nil];
        return nil;
    }
    return result;
}
static CGImageRef readImage(NSData *data) CF_RETURNS_RETAINED {
    if (!data) return NULL;
    CGImageSourceRef src = CGImageSourceCreateWithData((__bridge CFDataRef)data, NULL);
    if (!src) return NULL;
    CGImageRef image = CGImageSourceCreateImageAtIndex(src, 0, NULL);
    CFRelease(src);
    return image;
}

#if OPENJTD_CHECK
int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc != 2) return 1;
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        NSError *error = nil;
        NSData *data = render(url, false, &error);
        if (!data) return 2;
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
        CGPDFDocumentRef doc = CGPDFDocumentCreateWithProvider(provider);
        CGDataProviderRelease(provider);
        if (!doc) return 3;
        size_t pages = CGPDFDocumentGetNumberOfPages(doc);
        CGPDFDocumentRelease(doc);
        CGImageRef image = readImage(render(url, true, &error));
        if (!image) return 4;
        size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
        CGImageRelease(image);
        printf("Quick Look preview %zu pages, thumbnail %zu x %zu\n", pages, w, h);
        return pages && w && h ? 0 : 5;
    }
}
#elif OPENJTD_THUMBNAIL
@interface NihimeThumbnail : QLThumbnailProvider
@end
@implementation NihimeThumbnail
- (void)provideThumbnailForFileRequest:(QLFileThumbnailRequest *)request
                    completionHandler:(void (^)(QLThumbnailReply *, NSError *))handler {
    NSError *error = nil;
    id image = CFBridgingRelease(readImage(render(request.fileURL, true, &error)));
    if (!image) {
        handler(nil, error ?: [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadCorruptFileError userInfo:nil]);
        return;
    }
    CGImageRef cg = (__bridge CGImageRef)image;
    CGFloat width = CGImageGetWidth(cg), height = CGImageGetHeight(cg);
    CGFloat scale = MIN(request.maximumSize.width / width, request.maximumSize.height / height);
    CGSize size = CGSizeMake(floor(width * scale), floor(height * scale));
    QLThumbnailReply *reply = [QLThumbnailReply replyWithContextSize:size drawingBlock:^BOOL(CGContextRef context) {
        CGContextDrawImage(context, (CGRect){CGPointZero, size}, (__bridge CGImageRef)image);
        return YES;
    }];
    handler(reply, nil);
}
@end
#else
@interface NihimePreview : QLPreviewProvider <QLPreviewingController>
@end
@implementation NihimePreview
- (void)providePreviewForFileRequest:(QLFilePreviewRequest *)request
                  completionHandler:(void (^)(QLPreviewReply *, NSError *))handler {
    NSError *error = nil;
    NSData *data = render(request.fileURL, false, &error);
    if (data.length < 4) {
        handler(nil, error ?: [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadCorruptFileError userInfo:nil]);
        return;
    }
    BOOL pdf = memcmp(data.bytes, "%PDF", 4) == 0;
    CGSize size = CGSizeMake(595, 842);
    if (!pdf) {
        CGImageRef image = readImage(data);
        if (!image) {
            handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadCorruptFileError userInfo:nil]);
            return;
        }
        size = CGSizeMake(CGImageGetWidth(image), CGImageGetHeight(image));
        CGImageRelease(image);
    }
    QLPreviewReply *reply = [[QLPreviewReply alloc] initWithDataOfContentType:(pdf ? UTTypePDF : UTTypePNG)
        contentSize:size dataCreationBlock:^NSData *(QLPreviewReply *reply, NSError **outError) { return data; }];
    reply.title = request.fileURL.lastPathComponent;
    handler(reply, nil);
}
@end
#endif
