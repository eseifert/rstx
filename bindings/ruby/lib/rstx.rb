# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "rstx/version"
require_relative "rstx/errors"
require_relative "rstx/native"
require_relative "rstx/calls"
require_relative "rstx/options"
require_relative "rstx/document"
require_relative "rstx/node"
require_relative "rstx/extensions"

# rstx: a fast, safe reStructuredText parser and converter.
#
#   Rstx.to_html("Hello, *world*!\n")
#   # => "<main>\n<p>Hello, <em>world</em>!</p>\n</main>\n"
#   Rstx.parse("Hello, *world*!\n").root.map(&:name)
#   # => ["paragraph"]
#
# The defaults are safe for untrusted input: no files are read, +raw+ is
# disabled, resources are limited and HTML only links to harmless URLs. The
# gem calls the C library librstx through the ffi gem.
module Rstx
  module_function

  # Parses reStructuredText (a String; one that is not UTF-8 or binary is
  # converted to UTF-8) into a Document. With a block, yields the document,
  # closes it when the block returns and returns the block's value, as
  # File.open does.
  #
  # Keyword arguments set the parser options, such as +raw_enabled+,
  # +report_level+, +language_code+, +smart_quotes+, +dialect+ (:sphinx for
  # the single-document Sphinx subset) and the +max_*+ limits (listed in the
  # README). +files+ is a callable <tt>(path, directive)</tt> that returns
  # the content of a file for directives such as +include+ (a String or an
  # IO, or nil if there is none; raise Errno::ENOENT, Errno::EACCES or
  # FileNotAllowedError to refuse it); +file_root+ instead lets the library read
  # the files below a directory. +xrefs+ is a callable <tt>(domain, kind,
  # target, title)</tt> that says where a cross-reference the document
  # cannot resolve itself leads (in the :sphinx dialect): a URI, a
  # <tt>[uri, title]</tt> pair, or nil. +extensions+ are directives and
  # roles written in Ruby (Extensions).
  def parse(text, files: nil, file_root: nil, xrefs: nil, extensions: nil, **options, &)
    document = Calls.with_bytes(text) do |pointer, size|
      Options.parse_options(options, files: files, file_root: file_root, xrefs: xrefs,
                                     extensions: extensions) do |handle|
        Calls.around { Document.new(Calls.handle_out { |out| Native.rstx_parse(pointer, size, handle, out) }) }
      end
    end
    opened(document, &)
  end

  # Parses a Python docstring: its indentation removed, the sections of the
  # Google and NumPy conventions converted as Sphinx's napoleon does
  # (+style+ is :auto, :google, :numpy or :rest), and parsed in the :sphinx
  # dialect unless +dialect+ says otherwise. Keyword arguments set napoleon's
  # settings (+what+, +name+, +use_param+, ...; +type_aliases+, a Hash, and
  # +custom_sections+, names or <tt>[name, like]</tt> pairs) and the parser
  # options as for #parse, as do the other arguments. Positions in the
  # document point into +text+.
  def parse_docstring(text, style: :auto, type_aliases: nil, custom_sections: nil, files: nil, file_root: nil,
                      xrefs: nil, extensions: nil, **options, &)
    napoleon = options.select { |name, _| Options::DOCSTRING.key?(name) }.merge(style: style)
    parser = { dialect: :sphinx }.merge(options.reject { |name, _| Options::DOCSTRING.key?(name) })
    document = Calls.with_bytes(text) do |pointer, size|
      Options.docstring_options(napoleon, type_aliases, custom_sections) do |docstring|
        Options.parse_options(parser, files: files, file_root: file_root, xrefs: xrefs,
                                      extensions: extensions) do |handle|
          Calls.around do
            Document.new(Calls.handle_out { |out| Native.rstx_parse_docstring(pointer, size, docstring, handle, out) })
          end
        end
      end
    end
    opened(document, &)
  end

  # Converts reStructuredText to +format+ (see Document#render) in one call,
  # with the secure defaults: a String, binary for :odt.
  def convert(text, format = :html)
    number = Options.format(format)
    data = Calls.with_bytes(text) do |pointer, size|
      Calls.take_buffer { |out| Native.rstx_convert(pointer, size, number, out) }
    end
    number == Options::FORMATS[:odt] ? data : data.force_encoding(Encoding::UTF_8)
  end

  # The body of an HTML page for +text+, safe for untrusted input.
  def to_html(text) = convert(text, :html)

  # GitHub Flavored Markdown for +text+.
  def to_markdown(text) = convert(text, :markdown)

  # The plain text of +text+.
  def to_text(text) = convert(text, :text)

  # There is no +to_json+: the json gem calls +to_json(state)+ on every
  # object it writes, this module included. The tree as JSON is
  # <tt>convert(text, :json)</tt>.

  # The version of the C library loaded, such as "0.3.5".
  def library_version
    v = Native.rstx_version
    "#{v >> 16}.#{(v >> 8) & 0xFF}.#{v & 0xFF}"
  end

  # Where the C library was loaded from: the file RSTX_LIBRARY names, the
  # copy in a platform gem, or "rstx" if the system's search found it.
  def library_path = Native.library_path

  def opened(document)
    return document unless block_given?

    begin
      yield document
    ensure
      document.close
    end
  end
  private_class_method :opened

  # The gem's glue to the library, which only its own code uses.
  private_constant :ABI, :Native, :Calls, :Options, :Kinds, :Tree
end
