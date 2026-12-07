/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Defines a directive and a role with callbacks. Build:
 *   cc extension.c $(pkg-config --cflags --libs rstx) -o extension */
#include <ctype.h>
#include <stdio.h>
#include <string.h>
#include <rstx.h>

/* `.. aside:: TITLE`: a container with class "aside", the title parsed for
 * inline markup and the content parsed into it. */
static rstx_status aside(void *user_data, rstx_extension_context *cx) {
    const char *title;
    size_t len;
    uint32_t box;
    (void)user_data;
    if (rstx_context_argument(cx, 0, &title, &len) != RSTX_OK ||
        rstx_context_new_element(cx, RSTX_NODE_CONTAINER, &box) != RSTX_OK)
        return RSTX_ERROR_INTERNAL;
    rstx_context_add_class(cx, box, "aside", 5);
    rstx_context_parse_inline(cx, box, title, len);
    rstx_context_parse_content(cx, box);
    return rstx_context_emit(cx, box);
}

/* `:shout:`: the text in capitals, as a literal. */
static rstx_status shout(void *user_data, rstx_extension_context *cx) {
    const char *text;
    size_t len;
    uint32_t literal;
    char upper[256];
    (void)user_data;
    if (rstx_context_text(cx, &text, &len) != RSTX_OK || len >= sizeof upper) {
        const char *message = "Too loud.";
        rstx_context_set_error(cx, 3, message, strlen(message));
        return RSTX_ERROR_INVALID_ARGUMENT;
    }
    for (size_t i = 0; i < len; i++)
        upper[i] = (char)toupper((unsigned char)text[i]);
    if (rstx_context_new_element(cx, RSTX_NODE_LITERAL, &literal) != RSTX_OK)
        return RSTX_ERROR_INTERNAL;
    rstx_context_append_text(cx, literal, upper, len);
    return rstx_context_emit(cx, literal);
}

int main(void) {
    const char *src = ".. aside:: A *note*\n\n   Say :shout:`hello`.\n";
    rstx_extensions *ext;
    rstx_options *options;
    rstx_document *doc;
    rstx_buffer *buffer;
    const char *data;
    size_t len;
    if (rstx_extensions_new(&ext) != RSTX_OK)
        return 1;
    rstx_extensions_add_directive(ext, "aside", 5, 1, 0,
                                  RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE | RSTX_DIRECTIVE_CONTENT,
                                  aside, NULL);
    rstx_extensions_add_role(ext, "shout", 5, shout, NULL);
    if (rstx_options_new(&options) != RSTX_OK)
        return 1;
    rstx_status status = rstx_options_set_extensions(options, ext);
    rstx_extensions_free(ext); /* the options keep a copy */
    if (status == RSTX_OK)
        status = rstx_parse(src, strlen(src), options, &doc);
    rstx_options_free(options);
    if (status != RSTX_OK)
        return 1;
    status = rstx_render(doc, RSTX_FORMAT_PSEUDOXML, NULL, &buffer);
    rstx_document_free(doc);
    if (status != RSTX_OK || rstx_buffer_data(buffer, &data, &len) != RSTX_OK)
        return 1;
    printf("%.*s", (int)len, data);
    int ok = strstr(data, "<container classes=\"aside\">") && strstr(data, "HELLO");
    rstx_buffer_free(buffer);
    return ok ? 0 : 1;
}
