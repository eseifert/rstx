# frozen_string_literal: true

# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

require_relative "calls"

module Rstx
  # The node kinds of the loaded library: their docutils names by number and
  # their numbers by name. Internal.
  module Kinds
    NAMES = [].tap do |names|
      loop do
        status, name = Calls.string_out { |pointer, size| Native.rstx_node_kind_name(names.size, pointer, size) }
        break unless status == ABI::OK

        names << name.freeze
      end
    end.freeze
    NUMBERS = NAMES.each_with_index.to_h.freeze

    module_function

    # The number of the kind +name+ (a String or Symbol, such as :paragraph
    # or "#text").
    def number(name)
      NUMBERS.fetch(name.to_s) { raise ArgumentError, "no node kind #{name.inspect}" }
    end

    def name(number)
      NAMES.fetch(number, "unknown")
    end
  end

  # A node of a document, which it keeps alive.
  #
  # As REXML's elements and docutils' nodes, a node is a container of its
  # children (it is Enumerable over them), while #[], #fetch and #key? read
  # its attributes as a Hash's (<tt>node["ids"]</tt>, as in docutils;
  # #attributes is the Hash). Nodes read the document's tree, which the
  # library exports in one call when a node is first used.
  class Node
    include Enumerable

    # The document the node belongs to.
    attr_reader :document
    # The node's id in the C API (rstx_node_* functions).
    attr_reader :id

    LIST_ATTRIBUTES = %w[ids classes names dupnames backrefs].freeze
    private_constant :LIST_ATTRIBUTES

    # Internal: nodes come from Document#root and the methods of nodes.
    def initialize(document, id, index = nil)
      @document = document
      @id = id
      @index = index
    end

    # The name of the node's docutils class (docutils' tagname), such as
    # "paragraph", or "#text" for text; newer libraries may have names the
    # gem does not know.
    def name
      Kinds.name(kind)
    end

    # Whether the node is text (named "#text").
    def text?
      kind == ABI::NODE_TEXT
    end

    def element?
      !text?
    end

    # The text of the node and its descendants, as docutils' astext: a text
    # node's text, or the text of an element's text nodes, joined.
    def text
      own = record[5]
      return tree.strings[own] unless own == Tree::NONE

      each_descendant("#text").map(&:text).join
    end
    alias astext text

    # The parent, or nil for the root.
    def parent
      related(2)
    end

    # The next sibling, or nil.
    def next_sibling
      related(4)
    end

    # The first child, or nil.
    def first_child
      related(3)
    end

    # Calls the block with each child, or returns an Enumerator.
    def each
      return enum_for(:each) { size } unless block_given?

      nodes = tree.nodes
      child = record[3]
      until child == Tree::NONE
        yield Node.new(@document, nodes[child][0], child)
        child = nodes[child][4]
      end
      self
    end

    # The children.
    def children
      each.to_a
    end

    # The number of children.
    def size
      count = 0
      each { count += 1 }
      count
    end
    alias length size

    # The node and its descendants in document order, those of the given
    # kinds (names such as "reference" or :reference, or "#text") or all of
    # them: an Enumerator without a block, as rubocop-ast's each_node.
    def each_node(*kinds, &block)
      return enum_for(:each_node, *kinds) unless block

      subtree(kinds, include_self: true, &block)
      self
    end

    # The descendants in document order, of the given kinds or all.
    def each_descendant(*kinds, &block)
      return enum_for(:each_descendant, *kinds) unless block

      subtree(kinds, include_self: false, &block)
      self
    end

    # The ancestors, from the parent to the root, of the given kinds or all.
    def each_ancestor(*kinds)
      return enum_for(:each_ancestor, *kinds) unless block_given?

      numbers = kinds.map { |k| Kinds.number(k) }
      node = parent
      while node
        yield node if numbers.empty? || numbers.include?(node.kind)
        node = node.parent
      end
      self
    end

    # The ancestors, from the parent to the root.
    def ancestors
      each_ancestor.to_a
    end

    # The attribute +name+ (a String or Symbol), as docutils' node[name], or
    # nil. Elements always have the lists ids, classes, names, dupnames and
    # backrefs, empty by default. Values are Strings, Arrays of Strings,
    # Integers, true or false, or nil for Python's None, which Sphinx gives
    # some attributes.
    def [](name)
      fetch(name, nil)
    end

    # The attribute +name+; without it, +default+, the block's result for
    # the name, or a KeyError, as Hash#fetch.
    def fetch(name, *default)
      key = name.to_s
      found = tree.attributes(index).find { |attribute, _| attribute == key }
      return found[1] if found
      return [] if LIST_ATTRIBUTES.include?(key) && element?
      return yield(name) if block_given?
      return default.first unless default.empty?

      raise KeyError.new("attribute not found: #{name.inspect}", receiver: self, key: name)
    end

    # Whether the node has the attribute +name+: an element has docutils'
    # lists (ids, classes, names, dupnames, backrefs) always.
    def key?(name)
      key = name.to_s
      return true if LIST_ATTRIBUTES.include?(key) && element?

      tree.attributes(index).any? { |attribute, _| attribute == key }
    end
    alias has_attribute? key?

    # The attributes, a Hash of String names, as docutils' Element.attributes:
    # an element's ids, classes, names, dupnames and backrefs first (empty
    # unless set), then the others in the order they were set. Text has none.
    def attributes
      found = tree.attributes(index).to_h
      return found if text?

      LIST_ATTRIBUTES.to_h { |name| [name, []] }.merge(found)
    end

    # The node's source: byte offsets (UTF-8) into Document#source, as a
    # Range for String#byteslice.
    def span
      r = record
      r[8]...r[9]
    end

    # The 1-based line of the start of the node's source.
    def line
      record[10]
    end

    # The 0-based column, in bytes, of the start of the node's source.
    def column
      record[11]
    end

    def ==(other)
      other.is_a?(Node) && other.document.equal?(@document) && other.id == @id
    end
    alias eql? ==

    def hash
      [@document.object_id, @id].hash
    end

    def inspect
      "#<#{self.class} #{name} #{@id}>"
    end

    protected

    # The kind, an RSTX_NODE_* number, for the filters of other nodes.
    def kind
      record[1]
    end

    private

    def tree
      @document.tree
    end

    def index
      @index ||= tree.index(@id)
    end

    def record
      tree.nodes[index]
    end

    def related(field)
      other = record[field]
      other == Tree::NONE ? nil : Node.new(@document, tree.nodes[other][0], other)
    end

    # Descendants follow their ancestor in document order, and their parents
    # are the node or come after it: the subtree ends at the first node whose
    # parent comes before the node.
    def subtree(kinds, include_self:)
      numbers = kinds.map { |k| Kinds.number(k) }
      nodes = tree.nodes
      start = index
      (start...nodes.size).each do |k|
        r = nodes[k]
        if k > start
          break if r[2] == Tree::NONE || r[2] < start
        else
          next unless include_self
        end
        yield Node.new(@document, r[0], k) if numbers.empty? || numbers.include?(r[1])
      end
    end
  end
end
