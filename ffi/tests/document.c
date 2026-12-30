/* SPDX-License-Identifier: Apache-2.0 */
#include <bamboo/embedded_rust.h>
#include <assert.h>
#include <stdio.h>
#include <string.h>

static const char form[] =
    "{\"schema\":1,\"state\":{\"name\":\"\"},"
    "\"root\":{\"type\":\"col\",\"children\":["
      "{\"type\":\"input\",\"key\":\"field\",\"change\":\"name\","
       "\"props\":{\"value\":{\"bind\":\"name\"}}},"
      "{\"type\":\"button\",\"key\":\"send\",\"props\":{\"value\":\"Send\"},"
       "\"click\":{\"action\":\"message\",\"value\":\"submit\"}}]}}";

int main(void) {
    enum { w = 580, h = 250 };
    static uint8_t frame[w*h*4];
    assert(!bamboo_embedded_create_document(NULL));
    assert(!bamboo_embedded_create_document("{"));
    assert(!bamboo_embedded_create_document("{\"schema\":1,\"root\":{\"type\":\"typo\"}}"));
    assert(strstr(bamboo_last_error(), "typo"));
    BambooEmbedded *host = bamboo_embedded_create_document(form);
    assert(host);
    assert(!bamboo_embedded_set_state(host, "missing", "123"));
    assert(!bamboo_embedded_set_state(host, "name", "true"));
    assert(!bamboo_embedded_get_state(host, "missing"));
    assert(!bamboo_embedded_set_document(host, "{}"));
    assert(!bamboo_embedded_render_at(host, w, h, 2, 0, frame, sizeof frame-1));
    assert(strstr(bamboo_last_error(), "undersized"));
    assert(!bamboo_embedded_render_at(host, w, h, 0, 0, frame, sizeof frame));
    assert(!bamboo_embedded_render_at(host, w, h, 2, -1, frame, sizeof frame));
    assert(bamboo_embedded_render_at(host, w, h, 2, 0, frame, sizeof frame));
    bamboo_embedded_pointer(host, 18, 16);
    bamboo_embedded_mouse(host, 1);
    bamboo_embedded_mouse(host, 0);
    assert(bamboo_embedded_text(host, "François"));
    assert(bamboo_embedded_render_at(host, w, h, 2, 0.1, frame, sizeof frame));
    assert(strcmp(bamboo_embedded_get_state(host, "name"), "\"François\"") == 0);
    assert(bamboo_embedded_key(host, "Backspace", 1, 0, 0));
    assert(bamboo_embedded_key(host, "Backspace", 0, 0, 0));
    assert(bamboo_embedded_text(host, "s 新"));
    assert(strcmp(bamboo_embedded_get_state(host, "name"), "\"François 新\"") == 0);
    assert(bamboo_embedded_set_document(host, form));
    assert(bamboo_embedded_render_at(host, w, h, 2, 0.2, frame, sizeof frame));
    assert(strcmp(bamboo_embedded_get_state(host, "name"), "\"François 新\"") == 0);
    assert(bamboo_embedded_set_state(host, "name", "\"OK\""));
    assert(bamboo_embedded_render_at(host, w, h, 2, 0.3, frame, sizeof frame));
    assert(strcmp(bamboo_embedded_get_state(host, "name"), "\"OK\"") == 0);
    bamboo_embedded_pointer(host, 24, 60);
    bamboo_embedded_mouse(host, 1);
    bamboo_embedded_mouse(host, 0);
    assert(strstr(bamboo_embedded_requests(host), "submit"));
    assert(strcmp(bamboo_embedded_requests(host), "[]") == 0);
    assert(bamboo_embedded_wheel(host, 0, 20));
    bamboo_embedded_destroy(host);
    bamboo_element_destroy(bamboo_element_new());
    bamboo_element_destroy(NULL);
    puts("C document host test passed");
    return 0;
}
