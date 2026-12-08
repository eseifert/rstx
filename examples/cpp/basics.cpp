/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * The C++ API: parsing with options, walking the tree, attributes,
 * diagnostics, rendering (with an embedded image) and one-call conversion. Build:
 *   c++ -std=c++17 basics.cpp $(pkg-config --cflags --libs rstx) -o basics */
#undef NDEBUG
#include <cassert>
#include <iostream>
#include <string>

#include <rstx.hpp>

/* Prints a node and its descendants (recursion is fine for an example). */
static void print(const rstx::Node &node, int depth) {
    std::cout << std::string(depth * 2, ' ');
    if (node.is_text()) {
        std::cout << '"' << node.text() << "\"\n";
        return;
    }
    std::cout << '<' << node.kind_name();
    for (const rstx::Attribute &attr : node.attributes())
        if (attr.type == RSTX_ATTR_STRING)
            std::cout << ' ' << attr.name << "=\"" << attr.string << '"';
    std::cout << ">\n";
    for (rstx::Node child : node.children())
        print(child, depth + 1);
}

int main() {
    const std::string src = "Titel\n=====\n\n.. _ziel:\n\nEin *Absatz*.\n\n.. note:: Hinweis\n\n*oops\n";
    rstx::Options options;
    options.set(RSTX_OPT_LANGUAGE_CODE, std::string_view("de")).set(RSTX_OPT_SMART_QUOTES, 1);
    rstx::Document doc = rstx::parse(src, options);
    print(doc.root(), 0);

    int warnings = 0;
    for (const rstx::Diagnostic &d : doc.diagnostics()) {
        std::cout << "line " << d.line << ": level " << d.level << ": " << d.message << '\n';
        warnings += d.level >= 2;
    }
    assert(warnings == 1);

    rstx::Node para = *doc.root().first_child()->next_sibling()->next_sibling();
    auto ids = para.attribute("ids");
    assert(ids && ids->list.size() == 1 && ids->list[0] == "ziel");

    std::string html = doc.render(RSTX_FORMAT_HTML,
                                  rstx::RenderOptions().set(RSTX_RENDER_INITIAL_HEADER_LEVEL, 1));
    assert(html.find("Bemerkung") != std::string::npos);
    std::cout << html << rstx::to_markdown("Some *text*.\n");

    // An image embedded in the page, read through the host; safe output
    // embeds SVG images as data: URLs.
    rstx::Document picture = rstx::parse(".. image:: dot.svg\n   :loading: embed\n", options);
    std::string embedded = picture.render(
        RSTX_FORMAT_HTML,
        rstx::RenderOptions().file_reader([](std::string_view path, std::string_view directive) {
            assert(path == "dot.svg" && directive == "image");
            return rstx::FileResult::ok("<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
        }));
    assert(embedded.find("src=\"data:image/svg+xml;base64,") != std::string::npos);

    try {
        rstx::Options().set(RSTX_OPT_REPORT_LEVEL, 9);
        return 1;
    } catch (const rstx::Error &e) {
        assert(e.status() == RSTX_ERROR_INVALID_ARGUMENT);
        std::cout << "error: " << e.what() << '\n';
    }
    return 0;
}
