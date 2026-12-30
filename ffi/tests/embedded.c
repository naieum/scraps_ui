#include <bamboo/embedded_c.h>
#include <assert.h>
#include <string.h>
#include <stdio.h>

static BambooElement *build(BambooUi *ui, void *userdata) {
    int *count = userdata;
    (*count)++;
    BambooElement *root = bamboo_element_new();
    BambooElement *label = bamboo_element_new();
    bamboo_element_set_text(label, ui, *count == 1 ? "Metal" : "Rust", 23);
    bamboo_element_add_child(root, label);
    return root;
}
int main(void) {
    enum {W = 203, H = 81};
    uint8_t first[W*H*4], second[W*H*4];
    int calls = 0, stride = 0;
    assert(!bamboo_embedded_create(NULL, NULL));
    BambooEmbedded *app = bamboo_embedded_create(build, &calls);
    assert(app);
    assert(!bamboo_embedded_render(app, W, H, NULL, NULL));
    assert(!bamboo_embedded_render(app, 0, -3, first, NULL));
    assert(bamboo_embedded_render(app, W, H, first, &stride));
    assert(stride == W*4 && calls == 1);
    bamboo_embedded_pointer(app, 10, 10);
    bamboo_embedded_mouse(app, 1);
    bamboo_embedded_mouse(app, 0);
    assert(bamboo_embedded_render(app, W, H, second, NULL));
    assert(calls == 2 && memcmp(first, second, sizeof first));
    for (int i = 3; i < W*H*4; i+=4) assert(first[i] == 255);
    bamboo_embedded_destroy(app);
    bamboo_embedded_destroy(NULL);
    puts("C ABI frame test passed");
    return 0;
}
