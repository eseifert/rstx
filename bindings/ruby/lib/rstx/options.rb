# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "calls"

module Rstx
  # The options of the parser, the writers and napoleon: their names, their
  # numbers in rstx.h and the conversion of their values. Internal.
  module Options
    module_function

    def flag(value)
      return value ? 1 : 0 if [true, false].include?(value)

      raise TypeError, "expected true or false, got #{value.inspect}"
    end

    def number(value)
      return value if value.is_a?(Integer)

      raise TypeError, "expected an Integer, got #{value.class}"
    end

    # The lowest level of messages kept: a Level number or name, or :none
    # (or SEVERE + 1).
    def report_level(value)
      return Level::SEVERE + 1 if [:none, "none", Level::SEVERE + 1].include?(value)
      return Level.number(value.to_sym) if value.is_a?(String)

      Level.number(value)
    end

    def text(value)
      return value.to_s if value.is_a?(String) || value.is_a?(Symbol)

      raise TypeError, "expected a String, got #{value.class}"
    end

    def joined(separator)
      lambda do |value|
        return text(value) if value.is_a?(String)
        raise TypeError, "expected an Array of String, got #{value.class}" unless value.respond_to?(:each)

        value.map { |item| text(item) }.join(separator)
      end
    end

    def timestamp(value)
      return value.to_i if value.is_a?(Time)

      number(value)
    end

    # A conversion of the values of +choices+ (with symbols and strings as
    # names) to their numbers.
    def choice(choices)
      names = choices.keys.grep_v(String).map(&:inspect).join(", ")
      lambda do |value|
        choices.fetch(value) { raise ArgumentError, "expected one of #{names}, got #{value.inspect}" }
      end
    end

    # Names, symbols and strings alike, for +choice+.
    def names(*values)
      values.each_with_index.flat_map { |name, number| [[name, number], [name.to_s, number]] }.to_h
    end

    WORDS = joined(" ")
    COMMAS = joined(",")

    # Parser option => [RSTX_OPT_* number, conversion].
    PARSE = {
      raw_enabled: [1, method(:flag)],
      file_insertion_enabled: [2, method(:flag)],
      lossy_utf8: [3, method(:flag)],
      strip_bom: [4, method(:flag)],
      report_level: [5, method(:report_level)],
      tab_width: [6, method(:number)],
      date: [7, method(:timestamp)],
      line_length_limit: [8, method(:number)],
      doctitle_xform: [9, method(:flag)],
      docinfo_xform: [10, method(:flag)],
      sectsubtitle_xform: [11, method(:flag)],
      apply_transforms: [12, method(:flag)],
      smart_quotes: [13, choice({ false => 0, true => 1 }.merge(names(:off, :on, :alternative)))],
      syntax_highlight: [14, choice(names(:none, :long, :short))],
      legacy_ids: [15, method(:flag)],
      strip_comments: [16, method(:flag)],
      max_input_bytes: [17, method(:number)],
      max_nesting_depth: [18, method(:number)],
      max_nodes: [19, method(:number)],
      max_substitution_depth: [20, method(:number)],
      max_substitution_bytes: [21, method(:number)],
      max_include_depth: [22, method(:number)],
      max_table_cells: [23, method(:number)],
      language_code: [24, method(:text)],
      source_name: [25, method(:text)],
      max_nodes_per_input_byte: [26, method(:number)],
      auto_id_prefix: [27, method(:text)],
      dialect: [28, choice(names(:docutils, :sphinx))],
      tags: [29, WORDS],
      default_role: [30, method(:text)],
      trim_footnote_reference_space: [31, method(:flag)],
      toc_backlinks: [32, choice(names(:entry, :top, :none))],
      toc_by_writer: [33, method(:flag)],
      sectnum_by_writer: [34, method(:flag)],
      citations_by_writer: [35, method(:flag)],
      keep_warnings: [36, method(:flag)]
    }.freeze

    # Writer option => [RSTX_RENDER_* number, conversion].
    RENDER = {
      safe: [1, method(:flag)],
      initial_header_level: [2, method(:number)],
      compact_lists: [3, method(:flag)],
      compact_field_lists: [4, method(:flag)],
      footnote_backlinks: [5, method(:flag)],
      contents_title_backlink: [6, method(:flag)],
      section_self_link: [7, method(:flag)],
      cloak_email_addresses: [8, method(:flag)],
      lazy_images: [9, method(:flag)],
      xml_declaration: [10, method(:flag)],
      mathjax_url: [11, method(:text)],
      stylesheet_links: [12, COMMAS],
      flavor: [13, choice(names(:docutils, :sphinx))],
      profile: [14, choice(names(:browser, :qt))],
      math_output: [15, choice(names(:latex, :mathml))],
      embed_images: [16, method(:flag)],
      xml_indents: [17, method(:flag)],
      man_macro_references: [18, method(:flag)],
      latex_documentclass: [19, method(:text)],
      latex_documentoptions: [20, method(:text)],
      latex_preamble: [21, method(:text)],
      latex_stylesheets: [22, COMMAS],
      latex_table_style: [23, COMMAS],
      latex_bibtex: [24, COMMAS],
      latex_docinfo: [25, method(:flag)],
      latex_footnotes: [26, method(:flag)],
      latex_citations: [27, method(:flag)],
      odt_stylesheet: [28, method(:text)],
      odt_links: [29, method(:flag)],
      odt_sections: [30, method(:flag)],
      odt_endnotes: [31, method(:flag)],
      odt_native_toc: [32, method(:flag)],
      odt_header: [33, method(:text)],
      odt_footer: [34, method(:text)],
      odt_creator: [35, method(:text)],
      odt_date: [36, method(:timestamp)],
      typst_preamble: [37, method(:flag)]
    }.freeze

    # napoleon's setting => [RSTX_DOCSTRING_* number, conversion].
    DOCSTRING = {
      style: [0, choice(names(:auto, :rest, :google, :numpy))],
      what: [1, method(:text)],
      name: [2, method(:text)],
      use_admonition_for_examples: [3, method(:flag)],
      use_admonition_for_notes: [4, method(:flag)],
      use_admonition_for_references: [5, method(:flag)],
      use_ivar: [6, method(:flag)],
      use_param: [7, method(:flag)],
      use_rtype: [8, method(:flag)],
      use_keyword: [9, method(:flag)],
      preprocess_types: [10, method(:flag)],
      markdown_fences: [11, method(:flag)]
    }.freeze

    # Output formats (RSTX_FORMAT_*).
    FORMATS = {
      html: 0, html_page: 1, json: 2, markdown: 3, commonmark: 4, myst: 5, text: 6, pseudoxml: 7,
      html_parts: 8, xml: 9, man: 10, latex: 11, xetex: 12, odt: 13, typst: 14, docbook: 15
    }.freeze

    # The number of the output format +name+ (a symbol, or a string such as
    # "html-page").
    def format(name)
      key = name.is_a?(String) ? name.tr("-", "_").to_sym : name
      FORMATS.fetch(key) do
        raise ArgumentError, "unknown format #{name.inspect}; expected one of #{FORMATS.keys.map(&:inspect).join(', ')}"
      end
    end

    # Sets +options+ (name => value) of +table+ through +set_int+ and
    # +set_str+ (blocks of the number and the value), naming the option in
    # errors as Ruby names keyword arguments.
    def set(options, table, set_int, set_str)
      options.each do |name, value|
        number, convert = table[name]
        raise ArgumentError, "unknown keyword: #{name.inspect}" if number.nil?

        begin
          converted = convert.call(value)
        rescue TypeError, ArgumentError => e
          raise e.class, "#{name}: #{e.message}"
        end
        status = if converted.is_a?(String)
                   Calls.with_bytes(converted, name) { |pointer, size| set_str.call(number, pointer, size) }
                 else
                   set_int.call(number, converted)
                 end
        raise ArgumentError, "#{name}: #{Calls.last_error}" if status == ABI::ERROR_INVALID_ARGUMENT

        Calls.check(status)
      end
    end

    # The callback of a file reader +files+, a callable (path, directive)
    # that returns the file's content as a String, or an IO (read in pieces,
    # so that the library's size limit stops large files early), or nil if
    # there is no such file. Errno::ENOENT and Errno::EACCES (or
    # Errno::EPERM) say that it is missing or cannot be read, FileNotAllowedError
    # that it may not be; other errors become the document's message.
    def file_reader(files)
      raise TypeError, "files: expected a callable, got #{files.class}" unless files.respond_to?(:call)

      FFI::Function.new(:int32, %i[pointer pointer size_t pointer size_t pointer]) do |_, path, path_len, directive,
                                                                                         directive_len, sink|
        Calls.callback(ABI::FILE_ERROR) do
          ok, data = Calls.guarded(files, Calls.string(path, path_len), Calls.string(directive, directive_len))
          ok ? write_file(sink, data) : file_error(sink, data)
        end
      end
    end

    CHUNK = 64 * 1024

    def write_file(sink, data)
      return ABI::FILE_NOT_FOUND if data.nil?

      if data.respond_to?(:read)
        while (chunk = data.read(CHUNK))
          status = Calls.with_bytes(chunk) { |pointer, size| Native.rstx_file_sink_write(sink, pointer, size) }
          return ABI::FILE_ERROR if status != ABI::OK
        end
        return ABI::FILE_OK
      end
      status = Calls.with_bytes(data, "file") { |pointer, size| Native.rstx_file_sink_write(sink, pointer, size) }
      status == ABI::OK ? ABI::FILE_OK : ABI::FILE_ERROR
    end

    def file_error(sink, error)
      case error
      when Errno::ENOENT then ABI::FILE_NOT_FOUND
      when Errno::EACCES, Errno::EPERM then ABI::FILE_PERMISSION_DENIED
      when FileNotAllowedError then ABI::FILE_NOT_ALLOWED
      when StandardError
        message = error.message.empty? ? error.class.name : error.message
        Calls.with_bytes(message) { |pointer, size| Native.rstx_file_sink_set_error(sink, pointer, size) }
        ABI::FILE_ERROR
      else
        Calls.defer(error)
        ABI::FILE_ERROR
      end
    end

    # The callback of a cross-reference resolver +xrefs+, a callable
    # (domain, kind, target, title) that returns a URI, a [uri, title] pair,
    # or nil; its exceptions are raised once the parse returns.
    def xref_resolver(xrefs)
      raise TypeError, "xrefs: expected a callable, got #{xrefs.class}" unless xrefs.respond_to?(:call)

      FFI::Function.new(:int32, %i[pointer pointer size_t pointer size_t pointer size_t pointer size_t
                                   pointer]) do |_, domain, domain_len, kind, kind_len, target, target_len, title,
                                                 title_len, sink|
        Calls.callback(ABI::XREF_NOT_FOUND) do
          ok, found = Calls.guarded(xrefs, Calls.string(domain, domain_len), Calls.string(kind, kind_len),
                                    Calls.string(target, target_len),
                                    title.null? ? nil : Calls.string(title, title_len))
          raise found unless ok

          resolved(sink, found)
        end
      end
    end

    def resolved(sink, found)
      return ABI::XREF_NOT_FOUND if found.nil?

      uri, shown = found.is_a?(Array) ? found : [found, nil]
      Calls.check(Calls.with_bytes(uri, "uri") { |pointer, size| Native.rstx_xref_sink_set_uri(sink, pointer, size) })
      unless shown.nil?
        Calls.check(Calls.with_bytes(shown, "title") do |pointer, size|
          Native.rstx_xref_sink_set_title(sink, pointer, size)
        end)
      end
      ABI::XREF_FOUND
    end

    # An rstx_options handle with the keyword arguments of Rstx.parse,
    # passed to the block and freed after it.
    def parse_options(options, files: nil, file_root: nil, xrefs: nil, extensions: nil)
      handle = Calls.handle_out { |out| Native.rstx_options_new(out) }
      # The callbacks, which must live as long as the handle.
      callbacks = []
      begin
        unless extensions.nil?
          raise TypeError, "extensions: expected Rstx::Extensions, got #{extensions.class}" unless
            extensions.is_a?(Extensions)

          Calls.check(Native.rstx_options_set_extensions(handle, extensions.handle))
        end
        set(options, PARSE,
            ->(option, value) { Native.rstx_options_set_int(handle, option, value) },
            ->(option, pointer, size) { Native.rstx_options_set_str(handle, option, pointer, size) })
        unless file_root.nil?
          Calls.with_bytes(path(file_root), "file_root") do |pointer, size|
            Calls.check(Native.rstx_options_set_file_root(handle, pointer, size))
          end
        end
        unless files.nil?
          callbacks << file_reader(files)
          Calls.check(Native.rstx_options_set_file_reader(handle, callbacks.last, nil))
        end
        unless xrefs.nil?
          callbacks << xref_resolver(xrefs)
          Calls.check(Native.rstx_options_set_xref_resolver(handle, callbacks.last, nil))
        end
        yield handle
      ensure
        Native.rstx_options_free(handle)
        callbacks.clear
      end
    end

    # An rstx_render_options handle with +options+ and the reader of the
    # images to embed, or nil for the defaults, passed to the block and
    # freed after it.
    def render_options(options, files: nil, file_root: nil)
      return yield nil if options.empty? && files.nil? && file_root.nil?
      # Both choose how math is written.
      if options.key?(:math_output) && options.key?(:mathjax_url)
        raise ArgumentError, "math_output and mathjax_url cannot both be given"
      end

      handle = Calls.handle_out { |out| Native.rstx_render_options_new(out) }
      # The reader's callback, which must live as long as the handle.
      callbacks = []
      begin
        set(options, RENDER,
            ->(option, value) { Native.rstx_render_options_set_int(handle, option, value) },
            ->(option, pointer, size) { Native.rstx_render_options_set_str(handle, option, pointer, size) })
        unless file_root.nil?
          Calls.with_bytes(path(file_root), "file_root") do |pointer, size|
            Calls.check(Native.rstx_render_options_set_file_root(handle, pointer, size))
          end
        end
        unless files.nil?
          callbacks << file_reader(files)
          Calls.check(Native.rstx_render_options_set_file_reader(handle, callbacks.last, nil))
        end
        yield handle
      ensure
        Native.rstx_render_options_free(handle)
        callbacks.clear
      end
    end

    # An rstx_docstring_options handle, passed to the block and freed after
    # it. +custom_sections+ are names or [name, like] pairs.
    def docstring_options(options, type_aliases, custom_sections)
      handle = Calls.handle_out { |out| Native.rstx_docstring_options_new(out) }
      begin
        set(options, DOCSTRING,
            ->(option, value) { Native.rstx_docstring_options_set_int(handle, option, value) },
            ->(option, pointer, size) { Native.rstx_docstring_options_set_str(handle, option, pointer, size) })
        (type_aliases || {}).each do |name, target|
          a, a_size = Calls.bytes(name, "type_aliases")
          t, t_size = Calls.bytes(target, "type_aliases")
          Calls.check(Native.rstx_docstring_options_add_type_alias(handle, a, a_size, t, t_size))
        end
        (custom_sections || []).each do |section|
          name, like = section.is_a?(Array) ? section : [section, ""]
          n, n_size = Calls.bytes(name, "custom_sections")
          k, k_size = Calls.bytes(like, "custom_sections")
          Calls.check(Native.rstx_docstring_options_add_section(handle, n, n_size, k, k_size))
        end
        yield handle
      ensure
        Native.rstx_docstring_options_free(handle)
      end
    end

    def path(value)
      value = value.to_path if value.respond_to?(:to_path)
      raise TypeError, "file_root: expected a String or Pathname, got #{value.class}" unless value.is_a?(String)

      value
    end
  end
end
