# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "calls"
require_relative "node"

module Rstx
  # What a directive or role runs with: its parts and the means to build its
  # nodes. Nodes are Integer ids. A context is valid only during its call.
  class ExtensionContext
    # Internal: contexts are made by the library's calls of extensions.
    def initialize(pointer)
      @pointer = pointer
    end

    # The name of the directive or role, as written.
    def name
      string { |pointer, size| Native.rstx_context_name(handle, pointer, size) }
    end

    # A directive's arguments.
    def arguments
      count = Calls.value_out(:uint32) { |out| Native.rstx_context_argument_count(handle, out) }
      Array.new(count) { |i| string { |pointer, size| Native.rstx_context_argument(handle, i, pointer, size) } }
    end

    # A directive's option +name+ (empty without a value), or nil if it was
    # not given.
    def option(name)
      status, value = Calls.with_bytes(name, "name") do |key, key_size|
        Calls.string_out { |pointer, size| Native.rstx_context_option(handle, key, key_size, pointer, size) }
      end
      return nil if status == ABI::ERROR_NOT_FOUND

      Calls.check(status)
      value
    end

    # A directive's content, its lines joined.
    def content
      string { |pointer, size| Native.rstx_context_content(handle, pointer, size) }
    end

    # A role's text, backslash escapes resolved.
    def text
      string { |pointer, size| Native.rstx_context_text(handle, pointer, size) }
    end

    # How many more bytes of text and attribute values the document can
    # store before it reaches the node limit (max_nodes and
    # max_nodes_per_input_byte; 0 once it was reached): an extension that
    # builds large text can stop once it outgrows this, as appending it would
    # fail anyway.
    def remaining_bytes
      Calls.value_out(:size_t) { |out| Native.rstx_context_remaining_bytes(handle, out) }
    end

    # A new element of +kind+ (a docutils name such as :container or
    # "container"), not attached to the tree yet: its id.
    def new_element(kind)
      Calls.value_out(:uint32) { |out| Native.rstx_context_new_element(handle, Kinds.number(kind), out) }
    end

    # Appends a text node to the element +parent+.
    def append_text(parent, text)
      Calls.with_bytes(text) do |pointer, size|
        Calls.check(Native.rstx_context_append_text(handle, parent, pointer, size))
      end
      parent
    end

    # Appends +child+, which has no parent, to +parent+.
    def append_child(parent, child)
      Calls.check(Native.rstx_context_append_child(handle, parent, child))
      parent
    end

    # Sets the string attribute +name+ of +node+.
    def set_attribute(node, name, value)
      key, key_size = Calls.bytes(name, "name")
      data, data_size = Calls.bytes(value, "value")
      Calls.check(Native.rstx_context_set_attribute(handle, node, key, key_size, data, data_size))
      node
    end

    # Adds the class +name+ to +node+.
    def add_class(node, name)
      Calls.with_bytes(name, "name") do |pointer, size|
        Calls.check(Native.rstx_context_add_class(handle, node, pointer, size))
      end
      node
    end

    # Parses +text+ for inline markup into the element +parent+ (in a
    # directive).
    def parse_inline(parent, text)
      Calls.with_bytes(text) do |pointer, size|
        Calls.check(Native.rstx_context_parse_inline(handle, parent, pointer, size))
      end
      parent
    end

    # Has a directive's content parsed into +node+.
    def parse_content(node)
      Calls.check(Native.rstx_context_parse_content(handle, node))
      node
    end

    # Makes a directive's +name+ option a name of +node+.
    def add_name(node)
      Calls.check(Native.rstx_context_add_name(handle, node))
      node
    end

    # Internal: ends the context's call; the library frees the context.
    def invalidate
      @pointer = nil
    end

    private

    def handle
      @pointer or raise ClosedError, "the extension context is only valid during its call"
    end

    def string(&)
      status, value = Calls.string_out(&)
      Calls.check(status)
      value
    end
  end

  # Directives and roles written in Ruby, for Rstx.parse. Each is a block
  # that gets an ExtensionContext and returns the ids of the nodes that take
  # the place of the directive or role (an Array, one id, or nil for none);
  # it may raise ExtensionError for a system message of its level, and
  # other StandardErrors become error messages.
  #
  #   extensions = Rstx::Extensions.new
  #   extensions.role("shout") do |cx|
  #     cx.append_text(cx.new_element(:literal), cx.text.upcase)
  #   end
  #
  # Blocks run in a fiber of their own, as no jump may leave them into the
  # library: give their result as their last expression or with +next+, as
  # +return+, +break+ and +throw+ become errors.
  class Extensions
    def initialize
      pointer = Calls.handle_out { |out| Native.rstx_extensions_new(out) }
      @pointer = FFI::AutoPointer.new(pointer, Native.method(:rstx_extensions_free))
      # The callbacks, which must live as long as the registry.
      @callbacks = []
    end

    # Registers the block as the directive +name+, which takes
    # +required_arguments+ and +optional_arguments+ arguments (the last of
    # them with whitespace if +final_argument_whitespace+), any options, and
    # content if +has_content+: the attributes of docutils' +Directive+.
    # Returns self.
    def directive(name, required_arguments: 0, optional_arguments: 0, final_argument_whitespace: false,
                  has_content: false, &block)
      raise ArgumentError, "no block given" unless block

      flags = (final_argument_whitespace ? ABI::DIRECTIVE_FINAL_ARGUMENT_WHITESPACE : 0) |
              (has_content ? ABI::DIRECTIVE_CONTENT : 0)
      callback = callback(block)
      Calls.with_bytes(name, "name") do |pointer, size|
        Calls.check(Native.rstx_extensions_add_directive(@pointer, pointer, size, Options.number(required_arguments),
                                                         Options.number(optional_arguments), flags, callback, nil))
      end
      self
    end

    # Registers the block as the role +name+. Returns self.
    def role(name, &block)
      raise ArgumentError, "no block given" unless block

      callback = callback(block)
      Calls.with_bytes(name, "name") do |pointer, size|
        Calls.check(Native.rstx_extensions_add_role(@pointer, pointer, size, callback, nil))
      end
      self
    end

    # Internal: the library's registry.
    def handle
      @pointer
    end

    def inspect
      "#<#{self.class}>"
    end

    private

    def callback(block)
      function = FFI::Function.new(:int32, %i[pointer pointer]) do |_, pointer|
        Calls.callback(ABI::ERROR_INTERNAL) { run(block, pointer) }
      end
      @callbacks << function
      function
    end

    def run(block, pointer)
      context = ExtensionContext.new(pointer)
      ok, result = Calls.guarded(block, context)
      if ok
        begin
          nodes = result.nil? ? [] : Array(result)
          nodes.each { |node| Calls.check(Native.rstx_context_emit(pointer, node)) }
          return ABI::OK
        rescue StandardError => e
          result = e
        end
      end
      fail_with(pointer, result)
    ensure
      context&.invalidate
    end

    # Reports +error+ as the extension's system message; exceptions that are
    # not StandardErrors are raised again once the parse returns.
    def fail_with(pointer, error)
      case error
      when ExtensionError
        level = error.level
        message = error.message
      when StandardError
        level = Level::ERROR
        message = "#{error.class}: #{error.message}"
      else
        Calls.defer(error)
        return ABI::ERROR_INTERNAL
      end
      level = Level::ERROR unless level.is_a?(Integer) && level.between?(Level::DEBUG, Level::SEVERE)
      Calls.with_bytes(message) { |data, size| Native.rstx_context_set_error(pointer, level, data, size) }
      ABI::ERROR_INVALID_ARGUMENT
    end
  end
end
