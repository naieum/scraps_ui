// Query only the test application's own NSView, on the AppKit thread.
#import <AppKit/AppKit.h>

static int button(id node, NSString *title, BOOL press, unsigned depth) {
    if (!node || depth > 64) return 0;
    if ([node respondsToSelector:@selector(accessibilityRole)] &&
        [[node accessibilityRole] isEqualToString:NSAccessibilityButtonRole] &&
        [node respondsToSelector:@selector(accessibilityTitle)] &&
        [[node accessibilityTitle] isEqualToString:title]) {
        if (!press) return 1;
        if (![node respondsToSelector:@selector(accessibilityPerformPress)]) return -1;
        return [node accessibilityPerformPress] ? 1 : -1;
    }
    if ([node respondsToSelector:@selector(accessibilityChildren)]) {
        for (id child in [node accessibilityChildren]) {
            int found = button(child, title, press, depth + 1);
            if (found != 0) return found;
        }
    }
    return 0;
}

int scraps_ui_test_button(void *view, const char *title, int press) {
    @autoreleasepool {
        return button((__bridge NSView *)view, [NSString stringWithUTF8String:title], press != 0, 0);
    }
}
