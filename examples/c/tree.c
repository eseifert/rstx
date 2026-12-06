/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Parses a document and prints its tree: the kind of each node, indented
 * by depth, and the text of text nodes. Build:
 *   cc tree.c $(pkg-config --cflags --libs rstx) -o tree */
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

/* Prints node `id` and its descendants without recursion: the tree is
 * walked through the parent and sibling links. */
static int print_tree(const rstx_document *doc, uint32_t root) {
    uint32_t id = root;
    int depth = 0;
    while (id != RSTX_NO_NODE) {
        int32_t kind;
        const char *name, *text;
        size_t name_len, text_len;
        if (!check(rstx_node_kind(doc, id, &kind)) ||
            !check(rstx_node_kind_name(kind, &name, &name_len)))
            return 0;
        if (kind == RSTX_NODE_TEXT) {
            if (!check(rstx_node_text(doc, id, &text, &text_len)))
                return 0;
            printf("%*s\"%.*s\"\n", depth * 2, "", (int)text_len, text);
        } else {
            printf("%*s<%.*s>\n", depth * 2, "", (int)name_len, name);
        }
        uint32_t next;
        if (!check(rstx_node_first_child(doc, id, &next)))
            return 0;
        if (next != RSTX_NO_NODE) {
            depth++;
            id = next;
            continue;
        }
        /* Up until a node has a next sibling. */
        while (id != root) {
            if (!check(rstx_node_next_sibling(doc, id, &next)))
                return 0;
            if (next != RSTX_NO_NODE)
                break;
            if (!check(rstx_node_parent(doc, id, &id)))
                return 0;
            depth--;
        }
        id = id == root ? RSTX_NO_NODE : next;
    }
    return 1;
}

int main(void) {
    const char *src = "Title\n=====\n\nSome *emphasis* and ``code``.\n\n- one\n- two\n";
    rstx_options *options;
    rstx_document *doc;
    uint32_t root;
    if (!check(rstx_options_new(&options)) ||
        !check(rstx_options_set_int(options, RSTX_OPT_REPORT_LEVEL, 1)) ||
        !check(rstx_parse(src, strlen(src), options, &doc)))
        return 1;
    rstx_options_free(options);
    int ok = check(rstx_document_root(doc, &root)) && print_tree(doc, root);
    rstx_document_free(doc);
    return ok ? 0 : 1;
}
