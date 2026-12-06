/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Converts reStructuredText in one call (rstx_convert), and renders a
 * parsed document with options (rstx_render). Build:
 *   cc convert.c $(pkg-config --cflags --libs rstx) -o convert */
#include <stdio.h>
#include <string.h>
#include <rstx.h>

static int check(rstx_status status) {
    if (status != RSTX_OK) {
        const char *msg;
        size_t len;
        rstx_last_error(&msg, &len);
        fprintf(stderr, "rstx error %d: %.*s\n", (int)status, (int)len, msg);
    }
    return status == RSTX_OK;
}

/* Prints a buffer and frees it. */
static int print_buffer(rstx_buffer *buffer) {
    const char *data;
    size_t len;
    int ok = check(rstx_buffer_data(buffer, &data, &len));
    if (ok)
        printf("%.*s", (int)len, data);
    rstx_buffer_free(buffer);
    return ok;
}

int main(void) {
    const char *src = "Title\n=====\n\nSome *text* and a `link <https://example.org>`_.\n\n"
                      ".. note:: Careful.\n";
    rstx_buffer *buffer;

    /* One call, the secure defaults. */
    if (!check(rstx_convert(src, strlen(src), RSTX_FORMAT_MARKDOWN, &buffer)) ||
        !print_buffer(buffer))
        return 1;

    /* A parsed document, rendered with options. */
    rstx_document *doc;
    rstx_render_options *options;
    if (!check(rstx_parse(src, strlen(src), NULL, &doc)))
        return 1;
    int ok = check(rstx_render_options_new(&options)) &&
             check(rstx_render_options_set_int(options, RSTX_RENDER_INITIAL_HEADER_LEVEL, 1)) &&
             check(rstx_render(doc, RSTX_FORMAT_HTML, options, &buffer)) && print_buffer(buffer);
    rstx_render_options_free(options);
    rstx_document_free(doc);
    return ok ? 0 : 1;
}
