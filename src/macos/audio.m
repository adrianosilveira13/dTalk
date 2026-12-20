// All streams have a single Rust worker. AudioQueue converts the device format
// to the 48 kHz float PCM shared by the voice pipeline and soundboard.
#import <AVFoundation/AVFoundation.h>
#import <AudioToolbox/AudioToolbox.h>
#import <CoreAudio/CoreAudio.h>
#import <stdatomic.h>

static NSString *property(AudioObjectID object, AudioObjectPropertySelector selector) {
    AudioObjectPropertyAddress addr = {selector, kAudioObjectPropertyScopeGlobal, 0};
    CFStringRef value = NULL;
    UInt32 length = sizeof(value);
    if (AudioObjectGetPropertyData(object, &addr, 0, NULL, &length, &value)) return nil;
    return CFBridgingRelease(value);
}

// Reading device names does not open a recording session.
char *mg_devices(bool input) {
    @autoreleasepool {
        AudioObjectID system = kAudioObjectSystemObject, preferred = 0;
        AudioObjectPropertyAddress addr = {
            input ? kAudioHardwarePropertyDefaultInputDevice : kAudioHardwarePropertyDefaultOutputDevice,
            kAudioObjectPropertyScopeGlobal, 0
        };
        UInt32 size = sizeof(preferred);
        AudioObjectGetPropertyData(system, &addr, 0, NULL, &size, &preferred);
        addr.mSelector = kAudioHardwarePropertyDevices;
        if (AudioObjectGetPropertyDataSize(system, &addr, 0, NULL, &size)) return NULL;
        NSMutableData *buffer = [NSMutableData dataWithLength:size];
        AudioObjectID *devices = buffer.mutableBytes;
        if (AudioObjectGetPropertyData(system, &addr, 0, NULL, &size, devices)) return NULL;
        NSMutableArray *list = [NSMutableArray array];
        addr.mSelector = kAudioDevicePropertyStreams;
        addr.mScope = input ? kAudioDevicePropertyScopeInput : kAudioDevicePropertyScopeOutput;
        for (int i = 0; i < size / sizeof(*devices); ++i) {
            AudioObjectID device = devices[i];
            UInt32 length = 0;
            if (AudioObjectGetPropertyDataSize(device, &addr, 0, NULL, &length) || !length) continue;
            NSString *uid = property(device, kAudioDevicePropertyDeviceUID);
            NSString *name = property(device, kAudioObjectPropertyName);
            if (uid.length) [list addObject:@[uid, name ?: uid, (device == preferred ? @YES : @NO)]];
        }
        NSData *data = [NSJSONSerialization dataWithJSONObject:list options:0 error:nil];
        return data ? strdup([[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] UTF8String]) : NULL;
    }
}

enum { count = 4, frames = 480 };
typedef struct {
    AudioQueueRef queue;
    dispatch_semaphore_t ready;
    AudioQueueBufferRef slots[count];
    unsigned read;
    _Atomic unsigned written;
} Audio;

static void available(void *context, AudioQueueRef queue, AudioQueueBufferRef buf) {
    Audio *audio = context;
    // The queue has exactly four buffers, so a returned buffer always fits.
    audio->slots[atomic_load(&audio->written) % count] = buf;
    atomic_fetch_add(&audio->written, 1);
    dispatch_semaphore_signal(audio->ready);
}

static void captured(void *context, AudioQueueRef queue, AudioQueueBufferRef buf,
                     const AudioTimeStamp *time, UInt32 n, const AudioStreamPacketDescription *packets) {
    available(context, queue, buf);
}

void mg_audio_close(Audio *audio) {
    if (audio->queue) AudioQueueDispose(audio->queue, true);
    audio->ready = nil;
    free(audio);
}

static bool microphone(void) {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusNotDetermined) {
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            dispatch_semaphore_signal(done);
        }];
        dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC));
        status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    }
    return status == AVAuthorizationStatusAuthorized;
}

Audio *mg_audio_open(bool input, const char *uid) {
    @autoreleasepool {
        if (input && !microphone()) return NULL;
        UInt32 channels = input ? 1 : 2;
        AudioStreamBasicDescription format = {
            .mSampleRate = 48000, .mFormatID = kAudioFormatLinearPCM,
            .mFormatFlags = kAudioFormatFlagsNativeFloatPacked,
            .mBytesPerPacket = 4 * channels, .mFramesPerPacket = 1,
            .mBytesPerFrame = 4 * channels, .mChannelsPerFrame = channels, .mBitsPerChannel = 32
        };
        Audio *audio = calloc(1, sizeof(Audio));
        if (!audio) return NULL;
        audio->ready = dispatch_semaphore_create(0);
        OSStatus status = input
            ? AudioQueueNewInput(&format, captured, audio, NULL, NULL, 0, &audio->queue)
            : AudioQueueNewOutput(&format, available, audio, NULL, NULL, 0, &audio->queue);
        if (!status && *uid) {
            NSString *device = [NSString stringWithUTF8String:uid];
            CFStringRef idRef = (__bridge CFStringRef)device;
            status = AudioQueueSetProperty(audio->queue, kAudioQueueProperty_CurrentDevice, &idRef, sizeof(idRef));
        }
        for (unsigned i = 0; !status && i < count; ++i) {
            AudioQueueBufferRef buf;
            status = AudioQueueAllocateBuffer(audio->queue, frames * format.mBytesPerFrame, &buf);
            if (status) break;
            if (!input) {
                buf->mAudioDataByteSize = buf->mAudioDataBytesCapacity;
                memset(buf->mAudioData, 0, buf->mAudioDataByteSize);
            }
            status = AudioQueueEnqueueBuffer(audio->queue, buf, 0, NULL);
        }
        if (!status) status = AudioQueueStart(audio->queue, NULL);
        if (!status) return audio;
        mg_audio_close(audio);
        return NULL;
    }
}

int mg_audio_transfer(Audio *audio, void *pcm, bool input) {
    if (dispatch_semaphore_wait(audio->ready, dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC))) return -1;
    AudioQueueBufferRef buf = audio->slots[audio->read++ % count];
    UInt32 n = buf->mAudioDataByteSize;
    if (input) {
        if (n > frames * sizeof(float)) return -1;
        memcpy(pcm, buf->mAudioData, n);
    } else {
        n = frames * 2 * sizeof(float);
        buf->mAudioDataByteSize = n;
        memcpy(buf->mAudioData, pcm, n);
    }
    return AudioQueueEnqueueBuffer(audio->queue, buf, 0, NULL) ? -1 : (int)n;
}
