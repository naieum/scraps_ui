// A real shared-memory producer used only by the macOS integration test.
#include <bamboo/native/native_surface_c.h>
#include <CoreFoundation/CoreFoundation.h>
#include <IOSurface/IOSurface.h>

static void set(CFMutableDictionaryRef info, CFStringRef key, int value) {
    CFNumberRef number = CFNumberCreate(NULL, kCFNumberIntType, &value);
    CFDictionarySetValue(info, key, number);
    CFRelease(number);
}

static bamboo_native_result make(const bamboo_native_host_api *host,
    const bamboo_native_surface_config *cfg, void **out, char *error, size_t capacity) {
    CFMutableDictionaryRef d = CFDictionaryCreateMutable(NULL, 0,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    set(d, kIOSurfaceWidth, 64);
    set(d, kIOSurfaceHeight, 64);
    set(d, kIOSurfaceBytesPerElement, 4);
    set(d, kIOSurfacePixelFormat, 0x42475241); // BGRA
    *out = IOSurfaceCreate(d);
    CFRelease(d);
    return *out ? BAMBOO_NATIVE_OK : BAMBOO_NATIVE_ERROR_PLUGIN;
}
static void destroy(void *p) { CFRelease(p); }
static void release(void *p, uint64_t frame) {}
static bamboo_native_result paint(void *p, const bamboo_native_frame_request *req,
    bamboo_native_frame *out, char *error, size_t capacity) {
    IOSurfaceRef s = p;
    if (IOSurfaceLock(s, 0, NULL)) return BAMBOO_NATIVE_ERROR_PLUGIN;
    size_t pitch = IOSurfaceGetBytesPerRow(s);
    uint8_t *base = IOSurfaceGetBaseAddress(s);
    for (int y=0; y<64; y++) {
        for (int x=0; x<64; x++) {
            uint8_t *px=base+y*pitch+x*4;
            px[0]=211;
            px[1]=req->frame_sequence;
            px[2]=37;
            px[3]=255;
        }
    }
    IOSurfaceUnlock(s, 0, NULL);
    out->struct_size=sizeof(*out);
    out->api_version=1;
    out->kind=BAMBOO_NATIVE_MODE_SHARED_TEXTURE;
    out->frame_id=req->frame_sequence;
    out->shared_texture=(bamboo_native_shared_texture_desc){
        .struct_size=sizeof(bamboo_native_shared_texture_desc),.api_version=1,
        .kind=BAMBOO_NATIVE_TEXTURE_IOSURFACE,.pixel_format=BAMBOO_NATIVE_PIXEL_BGRA8_UNORM,
        .width=64,.height=64,.premultiplied=1,.native_handle=p
    };
    return BAMBOO_NATIVE_OK;
}
static const bamboo_native_plugin_api api={
    .struct_size=sizeof(api),.api_version=1,.create=make,.destroy=destroy,
    .paint=paint,.release_frame=release
};
BAMBOO_NATIVE_PLUGIN_EXPORT bamboo_native_result bamboo_native_plugin_query(
    uint32_t version, bamboo_native_plugin_metadata *out) {
    *out=(bamboo_native_plugin_metadata){
        .struct_size=sizeof(*out),.api_version=1,.id="iosurface_test",
        .supported_modes=BAMBOO_NATIVE_MODE_SHARED_TEXTURE,
        .supported_texture_kinds=BAMBOO_NATIVE_TEXTURE_KIND_BIT(BAMBOO_NATIVE_TEXTURE_IOSURFACE),
        .flags=BAMBOO_NATIVE_PLUGIN_FLAG_ANIMATED,.api=&api
    };
    return version==1 ? BAMBOO_NATIVE_OK : BAMBOO_NATIVE_ERROR_ABI_MISMATCH;
}
