/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Callbacks in C++: a directive and a role, a file reader and a resolver
 * of cross-references to other documents. Build:
 *   c++ -std=c++17 extensions.cpp $(pkg-config --cflags --libs rstx) -o extensions */
#undef NDEBUG
#include <cassert>
#include <cctype>
#include <iostream>
#include <map>
#include <string>

#include <rstx.hpp>

int main() {
    rstx::Extensions ext;
    // `.. aside:: TITLE`: a container with the title and the content.
    ext.add_directive("aside", {1, 0, true, true}, [](rstx::ExtensionContext &cx) {
        // The bytes of text the document can still store, before the node
        // limit; a directive that builds large text would check them.
        assert(cx.remaining_bytes() > 0);
        std::uint32_t box = cx.new_element(RSTX_NODE_CONTAINER);
        cx.add_class(box, "aside");
        cx.parse_inline(box, cx.arguments().at(0));
        cx.parse_content(box);
        cx.emit(box);
    });
    // `:shout:`: the text in capitals; too long a text is an error.
    ext.add_role("shout", [](rstx::ExtensionContext &cx) {
        std::string text(cx.text());
        if (text.size() > 10)
            throw rstx::ExtensionError("Too loud.", 2);
        for (char &c : text)
            c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
        std::uint32_t literal = cx.new_element(RSTX_NODE_LITERAL);
        cx.append_text(literal, text);
        cx.emit(literal);
    });

    const std::map<std::string, std::string> files = {{"intro.rst", "Included *text*.\n"}};
    rstx::Options options;
    options.set(RSTX_OPT_DIALECT, RSTX_DIALECT_SPHINX)
        .extensions(ext)
        .file_reader([&files](std::string_view path, std::string_view) {
            auto found = files.find(std::string(path));
            if (found == files.end())
                return rstx::FileResult::error(RSTX_FILE_NOT_FOUND);
            return rstx::FileResult::ok(found->second);
        })
        .xref_resolver([](const rstx::XrefRequest &request) -> std::optional<rstx::Xref> {
            if (request.kind == "doc" && request.target == "usage")
                return rstx::Xref{"usage.html", "Usage"};
            return std::nullopt;
        });

    const std::string src = ".. aside:: A *note*\n\n   Say :shout:`hello` and :shout:`hello again!`.\n\n"
                            ".. include:: intro.rst\n\nSee :doc:`usage`.\n";
    rstx::Document doc = rstx::parse(src, options);
    std::string tree = doc.render(RSTX_FORMAT_PSEUDOXML);
    std::cout << tree;
    assert(tree.find("<container classes=\"aside\">") != std::string::npos);
    assert(tree.find("HELLO") != std::string::npos);
    // The Sphinx dialect leaves system messages out of the tree, as Sphinx
    // does; they are diagnostics.
    bool too_loud = false;
    for (const rstx::Diagnostic &d : doc.diagnostics())
        too_loud |= d.message == "Too loud." && d.level == 2;
    assert(too_loud);
    assert(tree.find("Included ") != std::string::npos);
    assert(tree.find("refuri=\"usage.html\"") != std::string::npos);
    assert(tree.find("Usage") != std::string::npos);
    return 0;
}
