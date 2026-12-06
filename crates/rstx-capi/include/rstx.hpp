/* SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * rstx.hpp: header-only C++17 API of rstx over its C ABI (rstx.h).
 *
 *   rstx::Document doc = rstx::parse("Hello, *world*!\n");
 *   for (rstx::Node node : doc.root().children())
 *       std::cout << node.kind_name() << '\n';
 *   std::string html = rstx::to_html("Hello, *world*!\n");
 *
 * Handles are owned by RAII classes; text is returned as std::string_view
 * into the document (valid while the document lives) or as std::string
 * for rendered output. Failures throw rstx::Error. */

#ifndef RSTX_HPP
#define RSTX_HPP

#include <cstddef>
#include <cstdint>
#include <iterator>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include <rstx.h>

namespace rstx {

/// A failed call: the status (RSTX_ERROR_*) and the library's message.
class Error : public std::runtime_error {
public:
    Error(rstx_status status, const std::string &message)
        : std::runtime_error(message), status_(status) {}

    /// The status the call returned.
    rstx_status status() const noexcept { return status_; }

private:
    rstx_status status_;
};

namespace detail {

/// Throws an Error for a status other than RSTX_OK.
inline void check(rstx_status status) {
    if (status == RSTX_OK)
        return;
    const char *message = nullptr;
    std::size_t length = 0;
    rstx_last_error(&message, &length);
    throw Error(status, std::string(message ? message : "", length));
}

struct OptionsDeleter {
    void operator()(rstx_options *p) const noexcept { rstx_options_free(p); }
};
struct RenderOptionsDeleter {
    void operator()(rstx_render_options *p) const noexcept { rstx_render_options_free(p); }
};
struct DocumentDeleter {
    void operator()(rstx_document *p) const noexcept { rstx_document_free(p); }
};
struct BufferDeleter {
    void operator()(rstx_buffer *p) const noexcept { rstx_buffer_free(p); }
};

/// The text of a buffer, which is then freed.
inline std::string take(rstx_buffer *raw) {
    std::unique_ptr<rstx_buffer, BufferDeleter> buffer(raw);
    const char *data = nullptr;
    std::size_t length = 0;
    check(rstx_buffer_data(buffer.get(), &data, &length));
    return std::string(data, length);
}

} // namespace detail

/// Parser options (rstx_options). The defaults are safe for untrusted
/// input.
class Options {
public:
    Options() {
        rstx_options *raw = nullptr;
        detail::check(rstx_options_new(&raw));
        handle_.reset(raw);
    }

    /// Sets an integer or flag option (RSTX_OPT_*).
    Options &set(rstx_option option, std::int64_t value) {
        detail::check(rstx_options_set_int(handle_.get(), option, value));
        return *this;
    }

    /// Sets a string option (RSTX_OPT_LANGUAGE_CODE, RSTX_OPT_SOURCE_NAME).
    Options &set(rstx_option option, std::string_view value) {
        detail::check(rstx_options_set_str(handle_.get(), option, value.data(), value.size()));
        return *this;
    }

    /// Lets directives such as include read the files below `directory`.
    Options &file_root(std::string_view directory) {
        detail::check(rstx_options_set_file_root(handle_.get(), directory.data(), directory.size()));
        return *this;
    }

    /// The C handle.
    const rstx_options *get() const noexcept { return handle_.get(); }

private:
    std::unique_ptr<rstx_options, detail::OptionsDeleter> handle_;
};

/// Options of the writers (rstx_render_options).
class RenderOptions {
public:
    RenderOptions() {
        rstx_render_options *raw = nullptr;
        detail::check(rstx_render_options_new(&raw));
        handle_.reset(raw);
    }

    /// Sets an integer or flag option (RSTX_RENDER_*).
    RenderOptions &set(rstx_render_option option, std::int64_t value) {
        detail::check(rstx_render_options_set_int(handle_.get(), option, value));
        return *this;
    }

    /// Sets a string option (RSTX_RENDER_MATHJAX_URL, ...).
    RenderOptions &set(rstx_render_option option, std::string_view value) {
        detail::check(
            rstx_render_options_set_str(handle_.get(), option, value.data(), value.size()));
        return *this;
    }

    /// The C handle.
    const rstx_render_options *get() const noexcept { return handle_.get(); }

private:
    std::unique_ptr<rstx_render_options, detail::RenderOptionsDeleter> handle_;
};

class Node;

/// The children of a node, for range-for.
class Children {
public:
    class iterator {
    public:
        using iterator_category = std::forward_iterator_tag;
        using value_type = Node;
        using difference_type = std::ptrdiff_t;
        using pointer = void;
        using reference = Node;

        iterator(const rstx_document *doc, std::uint32_t id) : doc_(doc), id_(id) {}
        Node operator*() const;
        iterator &operator++() {
            detail::check(rstx_node_next_sibling(doc_, id_, &id_));
            return *this;
        }
        bool operator==(const iterator &other) const { return id_ == other.id_; }
        bool operator!=(const iterator &other) const { return id_ != other.id_; }

    private:
        const rstx_document *doc_;
        std::uint32_t id_;
    };

    Children(const rstx_document *doc, std::uint32_t first) : doc_(doc), first_(first) {}
    iterator begin() const { return iterator(doc_, first_); }
    iterator end() const { return iterator(doc_, RSTX_NO_NODE); }

private:
    const rstx_document *doc_;
    std::uint32_t first_;
};

/// An attribute value: a string, a list of strings, or an integer (also for
/// booleans).
struct Attribute {
    std::string_view name;
    rstx_attr_type type;
    std::string_view string;
    std::vector<std::string_view> list;
    std::int64_t integer = 0;
};

/// A node of a document: the document and the node's id. It borrows from
/// the document, which must outlive it.
class Node {
public:
    Node(const rstx_document *doc, std::uint32_t id) : doc_(doc), id_(id) {}

    /// The node's id.
    std::uint32_t id() const noexcept { return id_; }

    /// The kind (RSTX_NODE_*; kinds may be added, so expect unknown ones).
    std::int32_t kind() const {
        std::int32_t kind = 0;
        detail::check(rstx_node_kind(doc_, id_, &kind));
        return kind;
    }

    /// The docutils name of the kind, such as "paragraph" or "#text".
    std::string_view kind_name() const {
        const char *name = nullptr;
        std::size_t length = 0;
        detail::check(rstx_node_kind_name(kind(), &name, &length));
        return std::string_view(name, length);
    }

    /// Whether this is a text node.
    bool is_text() const { return kind() == RSTX_NODE_TEXT; }

    /// The text of a text node (empty for other nodes).
    std::string_view text() const {
        const char *text = nullptr;
        std::size_t length = 0;
        if (rstx_node_text(doc_, id_, &text, &length) != RSTX_OK)
            return std::string_view();
        return std::string_view(text, length);
    }

    /// The parent, if any.
    std::optional<Node> parent() const { return related(rstx_node_parent); }
    /// The next sibling, if any.
    std::optional<Node> next_sibling() const { return related(rstx_node_next_sibling); }
    /// The first child, if any.
    std::optional<Node> first_child() const { return related(rstx_node_first_child); }

    /// The children, for range-for.
    Children children() const {
        std::uint32_t first = RSTX_NO_NODE;
        detail::check(rstx_node_first_child(doc_, id_, &first));
        return Children(doc_, first);
    }

    /// The byte offsets of the node's source.
    std::pair<std::size_t, std::size_t> span() const {
        std::size_t start = 0, end = 0, line = 0, column = 0;
        detail::check(rstx_node_span(doc_, id_, &start, &end, &line, &column));
        return {start, end};
    }

    /// The 1-based line of the start of the node's source.
    std::size_t line() const {
        std::size_t start = 0, end = 0, line = 0, column = 0;
        detail::check(rstx_node_span(doc_, id_, &start, &end, &line, &column));
        return line;
    }

    /// The attributes, in the order they were set.
    std::vector<Attribute> attributes() const {
        std::size_t count = 0;
        detail::check(rstx_node_attr_count(doc_, id_, &count));
        std::vector<Attribute> result;
        result.reserve(count);
        for (std::size_t i = 0; i < count; i++)
            result.push_back(attribute_at(i));
        return result;
    }

    /// The attribute named `name`, if the node has it.
    std::optional<Attribute> attribute(std::string_view name) const {
        std::size_t index = 0;
        rstx_status status = rstx_node_attr_find(doc_, id_, name.data(), name.size(), &index);
        if (status == RSTX_ERROR_NOT_FOUND)
            return std::nullopt;
        detail::check(status);
        return attribute_at(index);
    }

private:
    using Relation = rstx_status (*)(const rstx_document *, std::uint32_t, std::uint32_t *);

    std::optional<Node> related(Relation relation) const {
        std::uint32_t id = RSTX_NO_NODE;
        detail::check(relation(doc_, id_, &id));
        if (id == RSTX_NO_NODE)
            return std::nullopt;
        return Node(doc_, id);
    }

    Attribute attribute_at(std::size_t index) const {
        Attribute attr;
        const char *ptr = nullptr;
        std::size_t length = 0;
        detail::check(rstx_node_attr(doc_, id_, index, &ptr, &length, &attr.type));
        attr.name = std::string_view(ptr, length);
        switch (attr.type) {
        case RSTX_ATTR_STRING:
            detail::check(rstx_node_attr_string(doc_, id_, index, &ptr, &length));
            attr.string = std::string_view(ptr, length);
            break;
        case RSTX_ATTR_LIST: {
            std::size_t items = 0;
            detail::check(rstx_node_attr_list_len(doc_, id_, index, &items));
            for (std::size_t k = 0; k < items; k++) {
                detail::check(rstx_node_attr_list_item(doc_, id_, index, k, &ptr, &length));
                attr.list.emplace_back(ptr, length);
            }
            break;
        }
        case RSTX_ATTR_INT:
        case RSTX_ATTR_BOOL:
            detail::check(rstx_node_attr_int(doc_, id_, index, &attr.integer));
            break;
        default: // a type added later
            break;
        }
        return attr;
    }

    const rstx_document *doc_;
    std::uint32_t id_;
};

inline Node Children::iterator::operator*() const { return Node(doc_, id_); }

/// A problem found in a document.
struct Diagnostic {
    /// 0 debug, 1 info, 2 warning, 3 error, 4 severe.
    std::int32_t level;
    std::string_view message;
    std::size_t start;
    std::size_t end;
    /// The line docutils reports, or 0.
    std::size_t line;
};

/// A parsed document (rstx_document).
class Document {
public:
    explicit Document(rstx_document *raw) : handle_(raw) {}

    /// The root node.
    Node root() const {
        std::uint32_t id = 0;
        detail::check(rstx_document_root(handle_.get(), &id));
        return Node(handle_.get(), id);
    }

    /// The source the document was parsed from.
    std::string_view source() const {
        const char *ptr = nullptr;
        std::size_t length = 0;
        detail::check(rstx_document_source(handle_.get(), &ptr, &length));
        return std::string_view(ptr, length);
    }

    /// Every problem found, also those below the report level.
    std::vector<Diagnostic> diagnostics() const {
        std::size_t count = 0;
        detail::check(rstx_document_diagnostic_count(handle_.get(), &count));
        std::vector<Diagnostic> result;
        result.reserve(count);
        for (std::size_t i = 0; i < count; i++) {
            Diagnostic d{};
            const char *message = nullptr;
            std::size_t length = 0;
            detail::check(rstx_document_diagnostic(handle_.get(), i, &d.level, &message, &length,
                                                   &d.start, &d.end, &d.line));
            d.message = std::string_view(message, length);
            result.push_back(d);
        }
        return result;
    }

    /// Renders the document in `format` (RSTX_FORMAT_*).
    std::string render(rstx_format format) const {
        rstx_buffer *buffer = nullptr;
        detail::check(rstx_render(handle_.get(), format, nullptr, &buffer));
        return detail::take(buffer);
    }

    /// Renders the document in `format` with `options`.
    std::string render(rstx_format format, const RenderOptions &options) const {
        rstx_buffer *buffer = nullptr;
        detail::check(rstx_render(handle_.get(), format, options.get(), &buffer));
        return detail::take(buffer);
    }

    /// The C handle.
    const rstx_document *get() const noexcept { return handle_.get(); }

private:
    std::unique_ptr<rstx_document, detail::DocumentDeleter> handle_;
};

/// Parses reStructuredText with the defaults, which are safe for untrusted
/// input.
inline Document parse(std::string_view src) {
    rstx_document *raw = nullptr;
    detail::check(rstx_parse(src.data(), src.size(), nullptr, &raw));
    return Document(raw);
}

/// Parses reStructuredText with `options`.
inline Document parse(std::string_view src, const Options &options) {
    rstx_document *raw = nullptr;
    detail::check(rstx_parse(src.data(), src.size(), options.get(), &raw));
    return Document(raw);
}

/// Converts reStructuredText to `format` (RSTX_FORMAT_*) in one call, with
/// the secure defaults.
inline std::string convert(std::string_view src, rstx_format format) {
    rstx_buffer *buffer = nullptr;
    detail::check(rstx_convert(src.data(), src.size(), format, &buffer));
    return detail::take(buffer);
}

/// Converts reStructuredText to the body of an HTML page.
inline std::string to_html(std::string_view src) { return convert(src, RSTX_FORMAT_HTML); }

/// Converts reStructuredText to GitHub Flavored Markdown.
inline std::string to_markdown(std::string_view src) { return convert(src, RSTX_FORMAT_MARKDOWN); }

/// Converts reStructuredText to plain text.
inline std::string to_text(std::string_view src) { return convert(src, RSTX_FORMAT_TEXT); }

} // namespace rstx

#endif // RSTX_HPP
