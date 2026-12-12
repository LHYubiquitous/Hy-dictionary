// Native Apple Vision offline OCR bridge (compiled on target_os = "macos" and target_os = "ios").
// Zero external dependencies, zero temp files, zero network calls.

#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <Vision/Vision.h>
#include <stdlib.h>
#include <string.h>

static char *hy_make_json_error(NSString *msg) {
    NSDictionary *obj = @{@"error": msg ?: @"Apple Vision OCR error"};
    NSData *data = [NSJSONSerialization dataWithJSONObject:obj options:0 error:nil];
    if (!data) {
        return strdup("{\"error\":\"Failed to serialize OCR error\"}");
    }
    NSString *s = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return strdup([s UTF8String]);
}

char *hy_macos_vision_ocr_json(const unsigned char *img_bytes, size_t img_len) {
    @autoreleasepool {
        if (img_bytes == NULL || img_len == 0) {
            return hy_make_json_error(@"Empty image data.");
        }

        NSData *imgData = [NSData dataWithBytesNoCopy:(void *)img_bytes
                                               length:img_len
                                         freeWhenDone:NO];
        CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)imgData, NULL);
        if (source == NULL) {
            return hy_make_json_error(@"Failed to decode image data.");
        }
        CGImageRef cgImage = CGImageSourceCreateImageAtIndex(source, 0, NULL);
        CFRelease(source);
        if (cgImage == NULL) {
            return hy_make_json_error(@"Unsupported or corrupted image.");
        }

        VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
        request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
        request.usesLanguageCorrection = YES;
        request.recognitionLanguages = @[@"en-US", @"zh-Hans", @"zh-Hant", @"ru-RU", @"de-DE"];
        if (@available(macOS 13.0, iOS 16.0, *)) {
            request.automaticallyDetectsLanguage = YES;
        }

        VNImageRequestHandler *handler =
            [[VNImageRequestHandler alloc] initWithCGImage:cgImage options:@{}];
        NSError *err = nil;
        BOOL ok = [handler performRequests:@[request] error:&err];
        CGImageRelease(cgImage);

        if (!ok || err != nil) {
            NSString *msg = err ? err.localizedDescription : @"Vision OCR request failed.";
            return hy_make_json_error(msg);
        }

        NSMutableArray *lines = [NSMutableArray array];
        for (VNRecognizedTextObservation *obs in request.results) {
            NSArray<VNRecognizedText *> *top = [obs topCandidates:1];
            if (top.count == 0) continue;
            VNRecognizedText *cand = top[0];
            NSString *text = [cand.string stringByTrimmingCharactersInSet:
                              [NSCharacterSet whitespaceAndNewlineCharacterSet]];
            if (text.length == 0) continue;

            CGRect box = obs.boundingBox;
            double x = fmax(0.0, fmin(1.0, box.origin.x));
            double yTop = fmax(0.0, fmin(1.0, 1.0 - box.origin.y - box.size.height));
            double w = fmax(0.0, fmin(1.0 - x, box.size.width));
            double h = fmax(0.0, fmin(1.0 - yTop, box.size.height));

            [lines addObject:@{
                @"text": text,
                @"confidence": @(cand.confidence),
                @"bbox": @[@(x), @(yTop), @(w), @(h)]
            }];
        }

        NSDictionary *payload = @{@"lines": lines};
        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:payload options:0 error:&err];
        if (!jsonData || err != nil) {
            return hy_make_json_error(@"Failed to serialize OCR output.");
        }
        NSString *jsonStr = [[NSString alloc] initWithData:jsonData encoding:NSUTF8StringEncoding];
        return strdup([jsonStr UTF8String]);
    }
}

void hy_macos_vision_free(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
