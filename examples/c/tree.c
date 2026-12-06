/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Parses a document and prints its tree (the kind and attributes of each
 * node, indented by depth, and the text of text nodes), then its
 * diagnostics. Build:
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

/* Prints the attributes of node `id` as name="value" pairs. */
static int print_attrs(const rstx_document *doc, uint32_t id) {
    size_t count;
    if (!check(rstx_node_attr_count(doc, id, &count)))
        return 0;
    for (size_t i = 0; i < count; i++) {
        const char *name, *value;
        size_t name_len, value_len, items;
        int32_t type;
        int64_t number;
        if (!check(rstx_node_attr(doc, id, i, &name, &name_len, &type)))
            return 0;
        switch (type) {
        case RSTX_ATTR_STRING:
            if (!check(rstx_node_attr_string(doc, id, i, &value, &value_len)))
                return 0;
            printf(" %.*s=\"%.*s\"", (int)name_len, name, (int)value_len, value);
            break;
        case RSTX_ATTR_LIST:
            if (!check(rstx_node_attr_list_len(doc, id, i, &items)))
                return 0;
            if (items == 0)
                break;
            printf(" %.*s=\"", (int)name_len, name);
            for (size_t k = 0; k < items; k++) {
                if (!check(rstx_node_attr_list_item(doc, id, i, k, &value, &value_len)))
                    return 0;
                printf("%s%.*s", k ? " " : "", (int)value_len, value);
            }
            printf("\"");
            break;
        case RSTX_ATTR_INT:
        case RSTX_ATTR_BOOL:
            if (!check(rstx_node_attr_int(doc, id, i, &number)))
                return 0;
            printf(" %.*s=\"%lld\"", (int)name_len, name, (long long)number);
            break;
        default: /* a type this program does not know */
            break;
        }
    }
    return 1;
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
            printf("%*s<%.*s", depth * 2, "", (int)name_len, name);
            if (!print_attrs(doc, id))
                return 0;
            printf(">\n");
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

/* Prints the problems found in the document. */
static int print_diagnostics(const rstx_document *doc) {
    size_t count;
    if (!check(rstx_document_diagnostic_count(doc, &count)))
        return 0;
    for (size_t i = 0; i < count; i++) {
        int32_t level;
        const char *message;
        size_t message_len, start, end, line;
        if (!check(rstx_document_diagnostic(doc, i, &level, &message, &message_len, &start, &end,
                                            &line)))
            return 0;
        printf("line %zu: level %d: %.*s\n", line, (int)level, (int)message_len, message);
    }
    return 1;
}

int main(void) {
    const char *src = "Title\n=====\n\nSome *emphasis* and ``code``.\n\n- one\n- two\n\n*oops\n";
    rstx_options *options;
    rstx_document *doc;
    uint32_t root;
    if (!check(rstx_options_new(&options)) ||
        !check(rstx_options_set_int(options, RSTX_OPT_REPORT_LEVEL, 1)) ||
        !check(rstx_parse(src, strlen(src), options, &doc)))
        return 1;
    rstx_options_free(options);
    int ok = check(rstx_document_root(doc, &root)) && print_tree(doc, root) &&
             print_diagnostics(doc);
    rstx_document_free(doc);
    return ok ? 0 : 1;
}
