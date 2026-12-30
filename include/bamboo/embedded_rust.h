/* SPDX-License-Identifier: Apache-2.0
 * Optional extensions supplied by scrapsUI, an independent Rust port of BamboUI.
 * All handles are exclusive and thread-affine. Calls may not re-enter a host.
 * Pass NUL-terminated UTF-8 for every input string. Input strings are copied.
 */
#ifndef BAMBOO_EMBEDDED_RUST_H
#define BAMBOO_EMBEDDED_RUST_H
#include "embedded_c.h"
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Returned strings are borrowed. Copy the contents before the next query
 * on this thread. Do not free them. Failures return 0 or NULL. The latest
 * diagnostic is valid until another failure on this thread. */
const char *bamboo_last_error(void);

/* Build an offscreen host from a schema 1 Document. Use the original
 * bamboo_embedded_destroy to release either kind of host. Document operations
 * require a document host. Replacements preserve existing named state. */
BambooEmbedded *bamboo_embedded_create_document(const char *json);
int bamboo_embedded_set_document(BambooEmbedded *host, const char *json);

/* The key must be declared in the document's state object. Values are JSON
 * including the surrounding quotes for string values. */
const char *bamboo_embedded_get_state(BambooEmbedded *host, const char *key);
int bamboo_embedded_set_state(BambooEmbedded *host, const char *key, const char *json_value);

/* Both kinds of host support the operations below. Physical width and height,
 * logical pointer coordinates, pixels per logical unit, seconds. Supply a
 * writable buffer of at least width * height * 4 bytes. Same RGBA8 layout
 * as bamboo_embedded_render. Do not mix the real and explicit frame clocks. */
int bamboo_embedded_render_at(BambooEmbedded *host, uint32_t width, uint32_t height,
                              float scale, double seconds, uint8_t *rgba, size_t capacity);

/* Use text for insertion and key for shortcuts and navigation. Pass one
 * character, Enter, Escape, Tab, Backspace, Delete, Insert, Home, End, Space,
 * PageUp, PageDown, Left, Right, Up, Down or F1 through F24. */
enum BambooKeyModifier {
    BAMBOO_KEY_SHIFT = 1, BAMBOO_KEY_CTRL = 2,
    BAMBOO_KEY_ALT = 4, BAMBOO_KEY_META = 8
};
int bamboo_embedded_key(BambooEmbedded *host, const char *key, int down, int repeat,
                        uint32_t modifiers);
int bamboo_embedded_text(BambooEmbedded *host, const char *utf8);
int bamboo_embedded_wheel(BambooEmbedded *host, float dx, float dy);

/* Drain pending host requests as an array of JSON objects. The host decides
 * how to handle clipboard, window, link and custom message requests. */
const char *bamboo_embedded_requests(BambooEmbedded *host);

/* For unused elements only. Adding a child or returning a root from the
 * callback consumes it. Never destroy a consumed element. */
void bamboo_element_destroy(BambooElement *element);

#ifdef __cplusplus
}
#endif
#endif
