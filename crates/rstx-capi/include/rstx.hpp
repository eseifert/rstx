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
 * for rendered output. Failures throw rstx::Error. Callbacks (file
 * readers, cross-reference resolvers, directives and roles) are
 * std::functions that the options keep alive; exceptions they throw are
 * reported as their failure and never reach the library. */

#ifndef RSTX_HPP
#define RSTX_HPP

#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <iterator>
#include <list>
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

/// What a file reader returns: the bytes of the file (status RSTX_FILE_OK)
/// or why it cannot be read (another RSTX_FILE_*; for RSTX_FILE_ERROR,
/// `data` is the message).
struct FileResult {
    rstx_file_result status = RSTX_FILE_OK;
    std::string data;

    /// The file's bytes.
    static FileResult ok(std::string data) { return {RSTX_FILE_OK, std::move(data)}; }
    /// A failure: RSTX_FILE_NOT_FOUND, ..., or RSTX_FILE_ERROR with a message.
    static FileResult error(rstx_file_result status, std::string message = {}) {
        return {status, std::move(message)};
    }
};

/// Reads the file `path` (relative to the document's directory) for
/// `directive`, such as include, or for the HTML writer's "image".
using FileReader = std::function<FileResult(std::string_view path, std::string_view directive)>;

/// A cross-reference the document cannot resolve itself (in the Sphinx
/// dialect): see rstx_xref_resolver.
struct XrefRequest {
    std::string_view domain;
    std::string_view kind;
    std::string_view target;
    std::optional<std::string_view> title;
};

/// Where a cross-reference leads, and the text to show if it has no title
/// of its own.
struct Xref {
    std::string uri;
    std::optional<std::string> title;
};

/// Resolves a cross-reference, or returns std::nullopt.
using XrefResolver = std::function<std::optional<Xref>(const XrefRequest &request)>;

/// Raised by a directive or role function: a system message of `level`
/// (0 to 4, docutils' levels; 3, an error, by default) takes its place.
class ExtensionError : public std::runtime_error {
public:
    explicit ExtensionError(const std::string &message, std::int32_t level = 3)
        : std::runtime_error(message), level_(level) {}
    std::int32_t level() const noexcept { return level_; }

private:
    std::int32_t level_;
};

/// What a directive or role function runs with (rstx_extension_context):
/// its parts and the means to build its nodes, which are node ids. It is
/// valid only during the call.
class ExtensionContext {
public:
    explicit ExtensionContext(rstx_extension_context *cx) noexcept : cx_(cx) {}

    /// The name of the directive or role, as written.
    std::string_view name() const { return str(rstx_context_name); }

    /// A directive's arguments.
    std::vector<std::string_view> arguments() const {
        std::uint32_t count = 0;
        detail::check(rstx_context_argument_count(cx_, &count));
        std::vector<std::string_view> result;
        for (std::uint32_t i = 0; i < count; i++) {
            const char *ptr = nullptr;
            std::size_t len = 0;
            detail::check(rstx_context_argument(cx_, i, &ptr, &len));
            result.emplace_back(ptr, len);
        }
        return result;
    }

    /// A directive's option `name` (empty without a value), if given.
    std::optional<std::string_view> option(std::string_view name) const {
        const char *ptr = nullptr;
        std::size_t len = 0;
        rstx_status status = rstx_context_option(cx_, name.data(), name.size(), &ptr, &len);
        if (status == RSTX_ERROR_NOT_FOUND)
            return std::nullopt;
        detail::check(status);
        return std::string_view(ptr, len);
    }

    /// A directive's content, its lines joined.
    std::string_view content() const { return str(rstx_context_content); }

    /// A role's text, backslash escapes resolved.
    std::string_view text() const { return str(rstx_context_text); }

    /// How many more bytes of text and attribute values the document can
    /// store before it reaches the node limit (0 once it was reached): a
    /// function that builds large text can stop once it outgrows this.
    std::size_t remaining_bytes() const {
        std::size_t bytes = 0;
        detail::check(rstx_context_remaining_bytes(cx_, &bytes));
        return bytes;
    }

    /// A new element of `kind` (RSTX_NODE_*), not attached yet.
    std::uint32_t new_element(std::int32_t kind) {
        std::uint32_t id = 0;
        detail::check(rstx_context_new_element(cx_, kind, &id));
        return id;
    }

    /// Appends a text node to `parent`.
    void append_text(std::uint32_t parent, std::string_view text) {
        detail::check(rstx_context_append_text(cx_, parent, text.data(), text.size()));
    }

    /// Appends `child`, which has no parent, to `parent`.
    void append_child(std::uint32_t parent, std::uint32_t child) {
        detail::check(rstx_context_append_child(cx_, parent, child));
    }

    /// Sets the string attribute `name` of `node`.
    void set_attribute(std::uint32_t node, std::string_view name, std::string_view value) {
        detail::check(rstx_context_set_attribute(cx_, node, name.data(), name.size(),
                                                 value.data(), value.size()));
    }

    /// Adds the class `cls` to `node`.
    void add_class(std::uint32_t node, std::string_view cls) {
        detail::check(rstx_context_add_class(cx_, node, cls.data(), cls.size()));
    }

    /// Parses `text` for inline markup into `parent` (in a directive).
    void parse_inline(std::uint32_t parent, std::string_view text) {
        detail::check(rstx_context_parse_inline(cx_, parent, text.data(), text.size()));
    }

    /// Has a directive's content parsed into `node`.
    void parse_content(std::uint32_t node) { detail::check(rstx_context_parse_content(cx_, node)); }

    /// Makes a directive's name option a name of `node`.
    void add_name(std::uint32_t node) { detail::check(rstx_context_add_name(cx_, node)); }

    /// Places `node` where the directive or role is.
    void emit(std::uint32_t node) { detail::check(rstx_context_emit(cx_, node)); }

private:
    using StrFn = rstx_status (*)(rstx_extension_context *, const char **, std::size_t *);

    std::string_view str(StrFn fn) const {
        const char *ptr = nullptr;
        std::size_t len = 0;
        detail::check(fn(cx_, &ptr, &len));
        return std::string_view(ptr, len);
    }

    rstx_extension_context *cx_;
};

/// A directive or role: builds its nodes with the context and places them
/// with ExtensionContext::emit.
using ExtensionFunction = std::function<void(ExtensionContext &cx)>;

/// What a directive takes, with the names of docutils' Directive attributes.
struct DirectiveSpec {
    std::uint32_t required_arguments = 0;
    std::uint32_t optional_arguments = 0;
    bool final_argument_whitespace = false;
    bool has_content = false;
};

namespace detail {

struct ExtensionsDeleter {
    void operator()(rstx_extensions *ext) const noexcept { rstx_extensions_free(ext); }
};

/// The registry and the functions its callbacks call.
struct ExtensionsState {
    std::unique_ptr<rstx_extensions, ExtensionsDeleter> handle;
    std::list<ExtensionFunction> functions; // stable addresses
};

inline rstx_status run_extension(void *user_data, rstx_extension_context *cx) noexcept {
    std::int32_t level = 3;
    std::string message;
    try {
        ExtensionContext context(cx);
        (*static_cast<ExtensionFunction *>(user_data))(context);
        return RSTX_OK;
    } catch (const ExtensionError &e) {
        level = e.level();
        message = e.what();
    } catch (const std::exception &e) {
        message = e.what();
    } catch (...) {
        message = "unknown exception";
    }
    rstx_context_set_error(cx, level >= 0 && level <= 4 ? level : 3, message.data(),
                           message.size());
    return RSTX_ERROR_INVALID_ARGUMENT;
}

inline rstx_file_result read_file(void *user_data, const char *path, std::size_t path_len,
                                  const char *directive, std::size_t directive_len,
                                  rstx_file_sink *sink) noexcept {
    try {
        FileResult result = (*static_cast<FileReader *>(user_data))(
            std::string_view(path, path_len), std::string_view(directive, directive_len));
        if (result.status == RSTX_FILE_OK)
            return rstx_file_sink_write(sink, result.data.data(), result.data.size()) == RSTX_OK
                       ? RSTX_FILE_OK
                       : RSTX_FILE_ERROR;
        if (result.status == RSTX_FILE_ERROR)
            rstx_file_sink_set_error(sink, result.data.data(), result.data.size());
        return result.status;
    } catch (const std::exception &e) {
        std::string_view message = e.what();
        rstx_file_sink_set_error(sink, message.data(), message.size());
    } catch (...) {
    }
    return RSTX_FILE_ERROR;
}

inline rstx_xref_result resolve_xref(void *user_data, const char *domain, std::size_t domain_len,
                                     const char *kind, std::size_t kind_len, const char *target,
                                     std::size_t target_len, const char *title,
                                     std::size_t title_len, rstx_xref_sink *sink) noexcept {
    try {
        XrefRequest request{std::string_view(domain, domain_len), std::string_view(kind, kind_len),
                            std::string_view(target, target_len), std::nullopt};
        if (title)
            request.title = std::string_view(title, title_len);
        std::optional<Xref> found = (*static_cast<XrefResolver *>(user_data))(request);
        if (!found || rstx_xref_sink_set_uri(sink, found->uri.data(), found->uri.size()) != RSTX_OK)
            return RSTX_XREF_NOT_FOUND;
        if (found->title)
            rstx_xref_sink_set_title(sink, found->title->data(), found->title->size());
        return RSTX_XREF_FOUND;
    } catch (...) {
        return RSTX_XREF_NOT_FOUND;
    }
}

} // namespace detail

/// Directives and roles defined by C++ functions (rstx_extensions), for
/// Options::extensions.
class Extensions {
public:
    Extensions() : state_(std::make_shared<detail::ExtensionsState>()) {
        rstx_extensions *raw = nullptr;
        detail::check(rstx_extensions_new(&raw));
        state_->handle.reset(raw);
    }

    /// Adds the directive `name`, which takes what `spec` says and any
    /// options (as text). A directive registered under a name takes
    /// precedence over a standard one.
    Extensions &add_directive(std::string_view name, DirectiveSpec spec, ExtensionFunction run) {
        ExtensionFunction &stored = state_->functions.emplace_back(std::move(run));
        std::uint32_t flags = (spec.final_argument_whitespace ? RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE : 0) |
                              (spec.has_content ? RSTX_DIRECTIVE_CONTENT : 0);
        detail::check(rstx_extensions_add_directive(
            state_->handle.get(), name.data(), name.size(), spec.required_arguments,
            spec.optional_arguments, flags, detail::run_extension, &stored));
        return *this;
    }

    /// Adds the role `name`.
    Extensions &add_role(std::string_view name, ExtensionFunction run) {
        ExtensionFunction &stored = state_->functions.emplace_back(std::move(run));
        detail::check(rstx_extensions_add_role(state_->handle.get(), name.data(), name.size(),
                                               detail::run_extension, &stored));
        return *this;
    }

private:
    friend class Options;
    std::shared_ptr<detail::ExtensionsState> state_;
};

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

    /// Lets directives such as include read files with `reader`, and turns
    /// file insertion on.
    Options &file_reader(FileReader reader) {
        auto stored = std::make_shared<FileReader>(std::move(reader));
        detail::check(rstx_options_set_file_reader(handle_.get(), detail::read_file, stored.get()));
        reader_ = std::move(stored);
        return *this;
    }

    /// Lets `resolver` resolve the cross-references the document cannot
    /// resolve itself (in the Sphinx dialect).
    Options &xref_resolver(XrefResolver resolver) {
        auto stored = std::make_shared<XrefResolver>(std::move(resolver));
        detail::check(
            rstx_options_set_xref_resolver(handle_.get(), detail::resolve_xref, stored.get()));
        resolver_ = std::move(stored);
        return *this;
    }

    /// Parses with the directives and roles of `ext` (as they are now; the
    /// options keep its functions alive).
    Options &extensions(const Extensions &ext) {
        detail::check(rstx_options_set_extensions(handle_.get(), ext.state_->handle.get()));
        extensions_ = ext.state_;
        return *this;
    }

    /// The C handle.
    const rstx_options *get() const noexcept { return handle_.get(); }

private:
    std::unique_ptr<rstx_options, detail::OptionsDeleter> handle_;
    // The callbacks the options call.
    std::shared_ptr<FileReader> reader_;
    std::shared_ptr<XrefResolver> resolver_;
    std::shared_ptr<detail::ExtensionsState> extensions_;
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

    /// Lets the HTML writer read the images it embeds (see
    /// RSTX_RENDER_EMBED_IMAGES), and the sizes of scaled images, below
    /// `directory`.
    RenderOptions &file_root(std::string_view directory) {
        detail::check(
            rstx_render_options_set_file_root(handle_.get(), directory.data(), directory.size()));
        return *this;
    }

    /// Lets the HTML writer read the images it embeds (see
    /// RSTX_RENDER_EMBED_IMAGES), and the sizes of scaled images, with
    /// `reader`; the directive it is called with is "image", the path
    /// relative to where the page goes.
    RenderOptions &file_reader(FileReader reader) {
        auto stored = std::make_shared<FileReader>(std::move(reader));
        detail::check(
            rstx_render_options_set_file_reader(handle_.get(), detail::read_file, stored.get()));
        reader_ = std::move(stored);
        return *this;
    }

    /// The C handle.
    const rstx_render_options *get() const noexcept { return handle_.get(); }

private:
    std::unique_ptr<rstx_render_options, detail::RenderOptionsDeleter> handle_;
    // The callback the options call.
    std::shared_ptr<FileReader> reader_;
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
