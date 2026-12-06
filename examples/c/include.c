/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Lets the include directive read files through a callback: here, files
 * held in memory. Build:
 *   cc include.c $(pkg-config --cflags --libs rstx) -o include */
#include <stdio.h>
#include <string.h>
#include <rstx.h>

struct file {
    const char *path;
    const char *text;
};

static const struct file files[] = {
    {"intro.rst", "Included *text*.\n"},
    {NULL, NULL},
};

/* The file reader: copies the file into the sink, or says why not. */
static int32_t read_file(void *user_data, const char *path, size_t path_len,
                         const char *directive, size_t directive_len, rstx_file_sink *sink) {
    const struct file *all = user_data;
    (void)directive;
    (void)directive_len;
    for (const struct file *f = all; f->path; f++) {
        if (strlen(f->path) == path_len && memcmp(f->path, path, path_len) == 0)
            return rstx_file_sink_write(sink, f->text, strlen(f->text)) == RSTX_OK
                       ? RSTX_FILE_OK
                       : RSTX_FILE_ERROR;
    }
    return RSTX_FILE_NOT_FOUND;
}

int main(void) {
    const char *src = ".. include:: intro.rst\n\n.. include:: missing.rst\n";
    rstx_options *options;
    rstx_document *doc;
    rstx_buffer *buffer;
    const char *data;
    size_t len;
    if (rstx_options_new(&options) != RSTX_OK)
        return 1;
    rstx_status status = rstx_options_set_file_reader(options, read_file, (void *)files);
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
    /* The included text, and an error about the missing file. */
    int ok = strstr(data, "<emphasis>") && strstr(data, "No such file or directory");
    rstx_buffer_free(buffer);
    return ok ? 0 : 1;
}
