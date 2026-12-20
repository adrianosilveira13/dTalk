// The system picker grants access only to a specific display or window.
// A preview is a single still. No stream starts before confirmation.
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <CoreVideo/CoreVideo.h>
#import <CoreMedia/CoreMedia.h>
#import <AppKit/AppKit.h>

@interface MGSelection : NSObject <SCContentSharingPickerObserver>
@property(atomic, strong) SCContentFilter *filter;
@property(atomic) int state;
@property BOOL cursor;
@end

@implementation MGSelection
- (void)contentSharingPicker:(SCContentSharingPicker *)picker didCancelForStream:(SCStream *)stream {
    if (!stream) self.state = -1;
}
- (void)contentSharingPickerStartDidFailWithError:(NSError *)error { self.state = -1; }
- (void)contentSharingPicker:(SCContentSharingPicker *)picker didUpdateWithFilter:(SCContentFilter *)filter
                  forStream:(SCStream *)stream {
    if (stream || self.state) return;
    self.filter = filter;
    self.state = 1;
}
@end

void *mg_select(bool window, bool cursor) {
    MGSelection *selection = [MGSelection new];
    selection.cursor = cursor;
    SCContentSharingPicker *picker = SCContentSharingPicker.sharedPicker;
    SCContentSharingPickerConfiguration *cfg = [SCContentSharingPickerConfiguration new];
    cfg.allowedPickerModes = window ? SCContentSharingPickerModeSingleWindow : SCContentSharingPickerModeSingleDisplay;
    cfg.allowsChangingSelectedContent = NO;
    picker.defaultConfiguration = cfg;
    [picker addObserver:selection];
    picker.active = YES;
    [picker presentPickerUsingContentStyle:window ? SCShareableContentStyleWindow : SCShareableContentStyleDisplay];
    return (__bridge_retained void *)selection;
}

int mg_poll(void *ptr, int *w, int *h) {
    MGSelection *s = (__bridge MGSelection *)ptr;
    int status = s.state;
    if (status) [SCContentSharingPicker.sharedPicker removeObserver:s];
    if (status > 0) {
        *w = (int)s.filter.contentRect.size.width;
        *h = (int)s.filter.contentRect.size.height;
    }
    return status;
}

void mg_selection_release(void *ptr) {
    MGSelection *s = CFBridgingRelease(ptr);
    if (NSThread.isMainThread) { [SCContentSharingPicker.sharedPicker removeObserver:s]; return; }
    dispatch_async(dispatch_get_main_queue(), ^{
        [SCContentSharingPicker.sharedPicker removeObserver:s];
    });
}

static SCStreamConfiguration *configuration(MGSelection *s, int w, int h) {
    SCStreamConfiguration *cfg = [SCStreamConfiguration new];
    cfg.width = w;
    cfg.height = h;
    cfg.pixelFormat = kCVPixelFormatType_32BGRA;
    cfg.showsCursor = s.cursor;
    cfg.scalesToFit = YES;
    cfg.preservesAspectRatio = YES;
    cfg.backgroundColor = CGColorGetConstantColor(kCGColorBlack);
    return cfg;
}

// Synchronous on a preview worker. Late completions never access Rust memory.
bool mg_preview(void *ptr, uint8_t *dest, int w, int h) {
    @autoreleasepool {
        MGSelection *s = (__bridge MGSelection *)ptr;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        __block NSMutableData *rgba;
        [SCScreenshotManager captureImageWithFilter:s.filter configuration:configuration(s,w,h)
            completionHandler:^(CGImageRef image, NSError *error) {
                if (image && !error) {
                    NSMutableData *data = [NSMutableData dataWithLength:w*h*4];
                    CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
                    CGContextRef ctx = CGBitmapContextCreate(data.mutableBytes,w,h,8,w*4,rgb,
                                                             kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
                    CGColorSpaceRelease(rgb);
                    if (ctx) {
                        CGContextDrawImage(ctx, CGRectMake(0,0,w,h), image);
                        CGContextRelease(ctx);
                        rgba = data;
                    }
                }
                dispatch_semaphore_signal(done);
            }];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 5*NSEC_PER_SEC)) || !rgba) return false;
        memcpy(dest, rgba.bytes, rgba.length);
        return true;
    }
}

@interface MGCapture : NSObject <SCStreamDelegate,SCStreamOutput>
@property(atomic, strong) SCStream *stream;
@property(atomic, strong) id lastFrame;
@property(atomic) BOOL stopped;
@property(strong) NSMutableData *sound;
@end

@implementation MGCapture
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    self.stopped = YES;
    self.lastFrame = nil;
}
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)buffer ofType:(SCStreamOutputType)type {
    if (self.stopped || !CMSampleBufferIsValid(buffer)) return;
    if (type == SCStreamOutputTypeScreen) {
        NSArray *attachments = (__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(buffer, false);
        NSNumber *status = attachments.firstObject[SCStreamFrameInfoStatus];
        if (status.integerValue == SCFrameStatusIdle) return;
        CVPixelBufferRef frame = CMSampleBufferGetImageBuffer(buffer);
        self.lastFrame = status.integerValue == SCFrameStatusComplete ? (__bridge id)frame : nil;
        return;
    }
    if (type != SCStreamOutputTypeAudio || !self.sound) return;
    const AudioStreamBasicDescription *fmt = CMAudioFormatDescriptionGetStreamBasicDescription(CMSampleBufferGetFormatDescription(buffer));
    if (!fmt || fmt->mSampleRate != 48000 || fmt->mChannelsPerFrame != 2 ||
        !(fmt->mFormatFlags & kAudioFormatFlagIsFloat) || fmt->mBitsPerChannel != 32) return;
    struct {AudioBufferList list; AudioBuffer second;} buffers;
    CMBlockBufferRef block = NULL;
    if (CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(buffer, NULL, &buffers.list, sizeof(buffers),
        NULL, NULL, kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment, &block)) return;
    AudioBuffer *a = &buffers.list.mBuffers[0];
    @synchronized(self.sound) {
        if (self.sound.length >= 48000*8/5) self.sound.length = 0;
        if (buffers.list.mNumberBuffers == 1 && a->mNumberChannels == 2) {
            [self.sound appendBytes:a->mData length:a->mDataByteSize];
        } else if (buffers.list.mNumberBuffers == 2 && a->mNumberChannels == 1) {
            int n = MIN(a->mDataByteSize, buffers.second.mDataByteSize)/sizeof(float);
            NSUInteger old = self.sound.length;
            [self.sound increaseLengthBy:n*8];
            float *out = (float *)((uint8_t *)self.sound.mutableBytes + old);
            const float *l = a->mData, *r = buffers.second.mData;
            for (int i=0; i<n; i++) { out[2*i] = l[i]; out[2*i+1] = r[i]; }
        }
    }
    if (block) CFRelease(block);
}
@end

void *mg_capture(void *ptr, int w, int h, int fps, bool audio) {
    @autoreleasepool {
        MGSelection *s = (__bridge MGSelection *)ptr;
        MGCapture *c = [MGCapture new];
        SCStreamConfiguration *cfg = configuration(s,w,h);
        cfg.minimumFrameInterval = CMTimeMake(1, fps);
        cfg.queueDepth = 3;
        cfg.capturesAudio = audio;
        cfg.excludesCurrentProcessAudio = YES;
        cfg.channelCount = 2;
        cfg.sampleRate = 48000;
        if (audio) c.sound = [NSMutableData data];
        SCStream *stream = [[SCStream alloc] initWithFilter:s.filter configuration:cfg delegate:c];
        dispatch_queue_t q = dispatch_queue_create("io.github.adrianosilveira13.Manga.frames", DISPATCH_QUEUE_SERIAL);
        if (![stream addStreamOutput:c type:SCStreamOutputTypeScreen sampleHandlerQueue:q error:nil]) return NULL;
        if (audio && ![stream addStreamOutput:c type:SCStreamOutputTypeAudio sampleHandlerQueue:q error:nil]) return NULL;
        c.stream = stream;
        [stream startCaptureWithCompletionHandler:^(NSError *err){ if (err) c.stopped = YES; }];
        return (__bridge_retained void *)c;
    }
}

void mg_capture_release(void *ptr) {
    @autoreleasepool {
        MGCapture *c = CFBridgingRelease(ptr);
        c.stopped = YES;
        [c.stream stopCaptureWithCompletionHandler:nil];
        c.stream = nil;
    }
}

int mg_frame(void *ptr, uint8_t *dest, int width, int height) {
    @autoreleasepool {
        MGCapture *c = (__bridge MGCapture *)ptr;
        if (c.stopped) return -1;
        __attribute__((objc_precise_lifetime)) id object = c.lastFrame;
        CVPixelBufferRef frame = (__bridge CVPixelBufferRef)object;
        if (!frame) return 0;
        if (CVPixelBufferGetWidth(frame) != width || CVPixelBufferGetHeight(frame) != height ||
            CVPixelBufferGetPixelFormatType(frame) != kCVPixelFormatType_32BGRA ||
            CVPixelBufferLockBaseAddress(frame, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) return -1;
        const uint8_t *base = CVPixelBufferGetBaseAddress(frame);
        size_t stride = CVPixelBufferGetBytesPerRow(frame);
        for (int y=0; y<height; y++) memcpy(dest + y*width*4, base+y*stride, width*4);
        CVPixelBufferUnlockBaseAddress(frame, kCVPixelBufferLock_ReadOnly);
        return 1;
    }
}

int mg_sound(void *ptr, uint8_t *dest) {
    @autoreleasepool {
        MGCapture *c = (__bridge MGCapture *)ptr;
        if (c.stopped || !c.sound) return -1;
        @synchronized(c.sound) {
            if (c.sound.length < 480*8) return 0;
            memcpy(dest, c.sound.bytes, 480*8);
            [c.sound replaceBytesInRange:NSMakeRange(0,480*8) withBytes:NULL length:0];
            return 1;
        }
    }
}
