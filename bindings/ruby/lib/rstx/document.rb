# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require "json"
require_relative "calls"
require_relative "options"

module Rstx
  # A problem found in a document.
  #
  # +level+ is docutils' level (Level::WARNING, ...), +span+ the byte
  # offsets of the source it is about (a Range, for String#byteslice), +line+
  # the line number docutils reports, if any, and +source+ the included file
  # the line is in, if not the document.
  Diagnostic = Data.define(:level, :message, :span, :line, :source) do
    # The level as a Symbol: :debug, :info, :warning, :error or :severe.
    def severity = Level::NAMES.fetch(level, :unknown)
  end

  # The name of a target in a document, as docutils' nameids and nametypes
  # hold them: the name, normalised (lowercase, whitespace collapsed),
  # whether it is an explicit target's name (as <tt>.. _name:</tt>), unlike
  # a section title, and the id of the element it names (nil if several
  # elements have the name).
  TargetName = Data.define(:name, :explicit, :id) do
    def explicit? = explicit
  end

  # A document's tree, decoded from the binary format of
  # rstx_document_serialize (docs/serialization.md): per-node arrays,
  # indexed by the nodes' positions in document order. Internal.
  class Tree
    NONE = 0xFFFFFFFF

    attr_reader :nodes, :names, :strings

    def initialize(data)
      magic, version, header_size, node_size, attr_size, nodes, attrs, items, strings, string_bytes, names =
        data.unpack("a8L<10")
      unless magic == "RSTXTREE" && version == ABI::SERIAL_BINARY_VERSION
        raise Error.new("unknown serialization format (version #{version})", status: ABI::ERROR_INTERNAL)
      end

      @data = data
      @offset = header_size
      # id, kind, parent, first child, next sibling, text, attribute start
      # and count, span start and end, line, column.
      @nodes = records(nodes, node_size, 12)
      # name, type, a, b.
      @attrs = records(attrs, attr_size, 4)
      @items = words(items)
      found = words(3 * names)
      table = words(2 * strings)
      @strings = decode(table, data.byteslice(@offset, string_bytes))
      @data = nil
      @index = @nodes.each_with_index.to_h { |node, position| [node[0], position] }
      @names = found.each_slice(3).map do |name, explicit, id|
        TargetName.new(name: @strings[name], explicit: explicit == 1, id: id == NONE ? nil : @strings[id])
      end.freeze
    end

    # The position of the node with +id+.
    def index(id)
      @index.fetch(id) { raise Error.new("no node #{id}", status: ABI::ERROR_NOT_FOUND) }
    end

    # The attributes of the node at +i+: [name, value] pairs.
    def attributes(position)
      start, count = @nodes[position][6, 2]
      (start...(start + count)).filter_map { |k| attribute(k) }
    end

    private

    # The strings of the string table +table+ in +text+, frozen, as nodes
    # share them.
    def decode(table, text)
      table.each_slice(2).map { |start, size| text.byteslice(start, size).force_encoding(Encoding::UTF_8).freeze }
    end

    # The next +count+ integers of the data.
    def words(count)
      found = @data.unpack("L<#{count}", offset: @offset)
      @offset += count * 4
      found
    end

    # The next +count+ records of +size+ bytes, each cut to its first
    # +fields+ integers (later versions may append fields).
    def records(count, size, fields)
      words(count * size / 4).each_slice(size / 4).map { |record| record.first(fields) }
    end

    def attribute(position)
      name, type, a, b = @attrs[position]
      value = case type
              when ABI::ATTR_STRING then @strings[a]
              when ABI::ATTR_LIST then @items[a, b].map { |i| @strings[i] }
              when ABI::ATTR_INT
                v = a | (b << 32)
                v >= 1 << 63 ? v - (1 << 64) : v
              when ABI::ATTR_BOOL then a == 1
              when ABI::ATTR_NONE then nil
              else return nil # a type of a later version
              end
      [@strings[name], value]
    end
  end

  # A parsed document. Close it to free it early, or pass a block to
  # Rstx.parse; otherwise it is freed when it is garbage collected.
  class Document
    # Internal: documents come from Rstx.parse and Rstx.parse_docstring.
    def initialize(pointer)
      @pointer = FFI::AutoPointer.new(pointer, Native.method(:rstx_document_free))
      # Close waits for calls that use the document: one may run in another
      # thread, without the GVL.
      @lock = Mutex.new
      @users = 0
      @closed = false
      @tree = nil
    end

    # Whether the document was closed.
    def closed?
      @closed
    end

    # Frees the document; its nodes cannot be used any more. Closing it again
    # does nothing.
    def close
      @lock.synchronize do
        unless @closed
          @closed = true
          @tree = nil
          @pointer.free if @users.zero?
        end
      end
      nil
    end

    # The root node, of kind "document".
    def root
      id = use { |handle| Calls.value_out(:uint32) { |out| Native.rstx_document_root(handle, out) } }
      Node.new(self, id)
    end

    # The source the document was parsed from.
    def source
      use do |handle|
        status, text = Calls.string_out { |pointer, size| Native.rstx_document_source(handle, pointer, size) }
        Calls.check(status)
        text
      end
    end

    # The names of the document's targets, sorted (TargetName).
    def target_names
      tree.names.dup
    end

    # Every problem found, also those below the report level (Diagnostic).
    def diagnostics
      use do |handle|
        count = Calls.value_out(:size_t) { |out| Native.rstx_document_diagnostic_count(handle, out) }
        Array.new(count) { |i| diagnostic(handle, i) }
      end
    end

    # Renders the document. +format+ is :html (the body of a page),
    # :html_page, :json, :markdown, :commonmark, :myst, :text, :pseudoxml,
    # :html_parts (see #html_parts), :xml (docutils' XML), :man (a manual
    # page), :latex (LaTeX for pdfTeX) or :xetex (LaTeX for XeTeX and LuaTeX;
    # parse with +toc_by_writer+ and +trim_footnote_reference_space+ for
    # docutils' LaTeX, as Rstx.convert does), :typst, :docbook (DocBook 5),
    # or :odt (OpenDocument text, as a binary string). Keyword arguments set
    # the options of the writers (listed in the README). +files+ and +file_root+
    # let the HTML writer read the images it embeds, and the sizes of scaled
    # images, as they let Rstx.parse read files: <tt>files.call(path,
    # "image")</tt> with the path of the image's URI, relative to where the
    # page goes; the ODT writer reads the images it stores the same way, with
    # their paths relative to the document's source.
    def render(format = :html, files: nil, file_root: nil, **options)
      number = Options.format(format)
      data = Options.render_options(options, files: files, file_root: file_root) do |render_options|
        use do |handle|
          Calls.around { Calls.take_buffer { |out| Native.rstx_render(handle, number, render_options, out) } }
        end
      end
      number == Options::FORMATS[:odt] ? data : data.force_encoding(Encoding::UTF_8)
    end

    # The parts of the document's HTML page, as docutils' publish_parts
    # returns them, with Symbol keys: :whole, :head, :body, :html_body,
    # :title and the others. The arguments are those of #render.
    def html_parts(files: nil, file_root: nil, **)
      JSON.parse(render(:html_parts, files: files, file_root: file_root, **), symbolize_names: true)
    end

    def inspect
      "#<#{self.class}#{' (closed)' if @closed}>"
    end

    # Internal: the decoded tree, read in one call when a node is first used.
    def tree
      @lock.synchronize { raise ClosedError, "the document is closed" if @closed }
      @tree ||= use do |handle|
        Tree.new(Calls.take_buffer { |out| Native.rstx_document_serialize(handle, ABI::SERIAL_BINARY, out) })
      end
    end

    private

    # Calls the block with the library's document, which close does not free
    # until the block returns.
    def use
      @lock.synchronize do
        raise ClosedError, "the document is closed" if @closed

        @users += 1
      end
      begin
        yield @pointer
      ensure
        @lock.synchronize do
          @users -= 1
          @pointer.free if @closed && @users.zero?
        end
      end
    end

    def diagnostic(handle, index)
      level = FFI::MemoryPointer.new(:int32)
      bounds = Array.new(3) { FFI::MemoryPointer.new(:size_t) }
      status, message = Calls.string_out do |pointer, size|
        Native.rstx_document_diagnostic(handle, index, level, pointer, size, *bounds)
      end
      Calls.check(status)
      start, stop, line = bounds.map { |out| out.read(:size_t) }
      status, source = Calls.string_out do |pointer, size|
        Native.rstx_document_diagnostic_source(handle, index, pointer, size)
      end
      Diagnostic.new(level: level.read_int32, message: message, span: start...stop, line: line.zero? ? nil : line,
                     source: status == ABI::OK ? source : nil)
    end
  end
end
