# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

module Rstx
  # The C ABI of librstx as rstx.h declares it: constants and the C types of
  # every function. FUNCTIONS is written as in the header, so that
  # scripts/check_ruby_ffi.py can compare the two; this file needs neither
  # the ffi gem nor the library.
  module ABI
    # The ABI revision this package was written for (RSTX_ABI_VERSION).
    ABI_VERSION = 1

    # Status codes (RSTX_OK, RSTX_ERROR_*).
    OK = 0
    ERROR_NULL_POINTER = 1
    ERROR_INVALID_ARGUMENT = 2
    ERROR_INVALID_UTF8 = 3
    ERROR_TOO_LARGE = 4
    ERROR_NOT_FOUND = 5
    ERROR_INTERNAL = 6

    NO_NODE = 0xFFFFFFFF
    NODE_TEXT = 1

    ATTR_STRING = 0
    ATTR_LIST = 1
    ATTR_INT = 2
    ATTR_BOOL = 3
    ATTR_NONE = 4

    SERIAL_BINARY = 0
    SERIAL_BINARY_VERSION = 1

    FILE_OK = 0
    FILE_NOT_FOUND = 1
    FILE_PERMISSION_DENIED = 2
    FILE_NOT_ALLOWED = 3
    FILE_ERROR = 4

    XREF_NOT_FOUND = 0
    XREF_FOUND = 1

    DIRECTIVE_FINAL_ARGUMENT_WHITESPACE = 1
    DIRECTIVE_CONTENT = 2

    # C type (as written in rstx.h) => ffi type. Strings are pointers, as
    # they are passed with their lengths.
    TYPES = {
      "void" => :void,
      "rstx_status" => :int32,
      "rstx_option" => :int32,
      "rstx_render_option" => :int32,
      "rstx_docstring_option" => :int32,
      "rstx_format" => :int32,
      "rstx_serial_format" => :int32,
      "rstx_attr_type" => :int32,
      "rstx_file_result" => :int32,
      "rstx_xref_result" => :int32,
      "int32_t" => :int32,
      "uint32_t" => :uint32,
      "int64_t" => :int64,
      "size_t" => :size_t,
      "const char *" => :pointer,
      "const char **" => :pointer,
      "void *" => :pointer,
      "int32_t *" => :pointer,
      "rstx_attr_type *" => :pointer,
      "uint32_t *" => :pointer,
      "int64_t *" => :pointer,
      "size_t *" => :pointer,
      "rstx_file_reader" => :rstx_file_reader,
      "rstx_xref_resolver" => :rstx_xref_resolver,
      "rstx_extension_fn" => :rstx_extension_fn
    }.merge(
      %w[rstx_options rstx_render_options rstx_document rstx_buffer rstx_file_sink rstx_xref_sink
         rstx_extensions rstx_extension_context rstx_docstring_options].flat_map do |handle|
        [["#{handle} *", :pointer], ["const #{handle} *", :pointer], ["#{handle} **", :pointer]]
      end.to_h
    ).freeze

    # Every function of rstx.h: name => [return type, parameter types].
    FUNCTIONS = {
      rstx_version: ["uint32_t", []],
      rstx_abi_version: ["uint32_t", []],
      rstx_last_error: ["rstx_status", ["const char **", "size_t *"]],
      rstx_options_new: ["rstx_status", ["rstx_options **"]],
      rstx_options_free: ["void", ["rstx_options *"]],
      rstx_options_set_int: ["rstx_status", ["rstx_options *", "rstx_option", "int64_t"]],
      rstx_options_set_str: ["rstx_status", ["rstx_options *", "rstx_option", "const char *", "size_t"]],
      rstx_options_set_file_reader: ["rstx_status", ["rstx_options *", "rstx_file_reader", "void *"]],
      rstx_options_set_file_root: ["rstx_status", ["rstx_options *", "const char *", "size_t"]],
      rstx_file_sink_write: ["rstx_status", ["rstx_file_sink *", "const char *", "size_t"]],
      rstx_file_sink_set_error: ["rstx_status", ["rstx_file_sink *", "const char *", "size_t"]],
      rstx_options_set_xref_resolver: ["rstx_status", ["rstx_options *", "rstx_xref_resolver", "void *"]],
      rstx_xref_sink_set_uri: ["rstx_status", ["rstx_xref_sink *", "const char *", "size_t"]],
      rstx_xref_sink_set_title: ["rstx_status", ["rstx_xref_sink *", "const char *", "size_t"]],
      rstx_extensions_new: ["rstx_status", ["rstx_extensions **"]],
      rstx_extensions_free: ["void", ["rstx_extensions *"]],
      rstx_extensions_add_directive: [
        "rstx_status",
        ["rstx_extensions *", "const char *", "size_t", "uint32_t", "uint32_t", "uint32_t", "rstx_extension_fn",
         "void *"]
      ],
      rstx_extensions_add_role: [
        "rstx_status", ["rstx_extensions *", "const char *", "size_t", "rstx_extension_fn", "void *"]
      ],
      rstx_options_set_extensions: ["rstx_status", ["rstx_options *", "const rstx_extensions *"]],
      rstx_context_name: ["rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]],
      rstx_context_argument_count: ["rstx_status", ["rstx_extension_context *", "uint32_t *"]],
      rstx_context_argument: [
        "rstx_status", ["rstx_extension_context *", "uint32_t", "const char **", "size_t *"]
      ],
      rstx_context_option: [
        "rstx_status", ["rstx_extension_context *", "const char *", "size_t", "const char **", "size_t *"]
      ],
      rstx_context_content: ["rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]],
      rstx_context_text: ["rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]],
      rstx_context_remaining_bytes: ["rstx_status", ["rstx_extension_context *", "size_t *"]],
      rstx_context_new_element: ["rstx_status", ["rstx_extension_context *", "int32_t", "uint32_t *"]],
      rstx_context_append_text: [
        "rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]
      ],
      rstx_context_append_child: ["rstx_status", ["rstx_extension_context *", "uint32_t", "uint32_t"]],
      rstx_context_set_attribute: [
        "rstx_status",
        ["rstx_extension_context *", "uint32_t", "const char *", "size_t", "const char *", "size_t"]
      ],
      rstx_context_add_class: ["rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]],
      rstx_context_parse_inline: [
        "rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]
      ],
      rstx_context_parse_content: ["rstx_status", ["rstx_extension_context *", "uint32_t"]],
      rstx_context_add_name: ["rstx_status", ["rstx_extension_context *", "uint32_t"]],
      rstx_context_emit: ["rstx_status", ["rstx_extension_context *", "uint32_t"]],
      rstx_context_set_error: [
        "rstx_status", ["rstx_extension_context *", "int32_t", "const char *", "size_t"]
      ],
      rstx_parse: ["rstx_status", ["const char *", "size_t", "const rstx_options *", "rstx_document **"]],
      rstx_docstring_options_new: ["rstx_status", ["rstx_docstring_options **"]],
      rstx_docstring_options_free: ["void", ["rstx_docstring_options *"]],
      rstx_docstring_options_set_int: [
        "rstx_status", ["rstx_docstring_options *", "rstx_docstring_option", "int64_t"]
      ],
      rstx_docstring_options_set_str: [
        "rstx_status", ["rstx_docstring_options *", "rstx_docstring_option", "const char *", "size_t"]
      ],
      rstx_docstring_options_add_type_alias: [
        "rstx_status", ["rstx_docstring_options *", "const char *", "size_t", "const char *", "size_t"]
      ],
      rstx_docstring_options_add_section: [
        "rstx_status", ["rstx_docstring_options *", "const char *", "size_t", "const char *", "size_t"]
      ],
      rstx_parse_docstring: [
        "rstx_status",
        ["const char *", "size_t", "const rstx_docstring_options *", "const rstx_options *", "rstx_document **"]
      ],
      rstx_document_free: ["void", ["rstx_document *"]],
      rstx_document_root: ["rstx_status", ["const rstx_document *", "uint32_t *"]],
      rstx_document_source: ["rstx_status", ["const rstx_document *", "const char **", "size_t *"]],
      rstx_node_kind: ["rstx_status", ["const rstx_document *", "uint32_t", "int32_t *"]],
      rstx_node_kind_name: ["rstx_status", ["int32_t", "const char **", "size_t *"]],
      rstx_node_parent: ["rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]],
      rstx_node_first_child: ["rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]],
      rstx_node_last_child: ["rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]],
      rstx_node_next_sibling: ["rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]],
      rstx_node_text: ["rstx_status", ["const rstx_document *", "uint32_t", "const char **", "size_t *"]],
      rstx_node_span: [
        "rstx_status", ["const rstx_document *", "uint32_t", "size_t *", "size_t *", "size_t *", "size_t *"]
      ],
      rstx_node_attr_count: ["rstx_status", ["const rstx_document *", "uint32_t", "size_t *"]],
      rstx_node_attr: [
        "rstx_status",
        ["const rstx_document *", "uint32_t", "size_t", "const char **", "size_t *", "rstx_attr_type *"]
      ],
      rstx_node_attr_find: [
        "rstx_status", ["const rstx_document *", "uint32_t", "const char *", "size_t", "size_t *"]
      ],
      rstx_node_attr_string: [
        "rstx_status", ["const rstx_document *", "uint32_t", "size_t", "const char **", "size_t *"]
      ],
      rstx_node_attr_int: ["rstx_status", ["const rstx_document *", "uint32_t", "size_t", "int64_t *"]],
      rstx_node_attr_list_len: ["rstx_status", ["const rstx_document *", "uint32_t", "size_t", "size_t *"]],
      rstx_node_attr_list_item: [
        "rstx_status", ["const rstx_document *", "uint32_t", "size_t", "size_t", "const char **", "size_t *"]
      ],
      rstx_document_diagnostic_count: ["rstx_status", ["const rstx_document *", "size_t *"]],
      rstx_document_diagnostic: [
        "rstx_status",
        ["const rstx_document *", "size_t", "int32_t *", "const char **", "size_t *", "size_t *", "size_t *",
         "size_t *"]
      ],
      rstx_document_diagnostic_source: [
        "rstx_status", ["const rstx_document *", "size_t", "const char **", "size_t *"]
      ],
      rstx_render: [
        "rstx_status", ["const rstx_document *", "rstx_format", "const rstx_render_options *", "rstx_buffer **"]
      ],
      rstx_convert: ["rstx_status", ["const char *", "size_t", "rstx_format", "rstx_buffer **"]],
      rstx_buffer_data: ["rstx_status", ["const rstx_buffer *", "const char **", "size_t *"]],
      rstx_buffer_free: ["void", ["rstx_buffer *"]],
      rstx_render_options_new: ["rstx_status", ["rstx_render_options **"]],
      rstx_render_options_free: ["void", ["rstx_render_options *"]],
      rstx_render_options_set_int: ["rstx_status", ["rstx_render_options *", "rstx_render_option", "int64_t"]],
      rstx_render_options_set_str: [
        "rstx_status", ["rstx_render_options *", "rstx_render_option", "const char *", "size_t"]
      ],
      rstx_render_options_set_file_reader: [
        "rstx_status", ["rstx_render_options *", "rstx_file_reader", "void *"]
      ],
      rstx_render_options_set_file_root: ["rstx_status", ["rstx_render_options *", "const char *", "size_t"]],
      rstx_document_serialize: ["rstx_status", ["const rstx_document *", "rstx_serial_format", "rstx_buffer **"]]
    }.freeze

    # The functions that can take long: they run without Ruby's global VM
    # lock, so that other threads run meanwhile (callbacks take the lock).
    BLOCKING = %i[rstx_parse rstx_parse_docstring rstx_render rstx_convert rstx_document_serialize].freeze
  end
end
