// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <rstx.h>
*/
import "C"

import (
	"encoding/binary"
	"fmt"
	"iter"
	"strings"
)

// A Kind is the kind of a node: docutils' node classes and Sphinx's (the
// Kind* constants). Kinds are only appended, so a newer library may give
// kinds without a constant here.
type Kind int32

// String returns docutils' name of the kind (its tagname), such as
// "paragraph", or "#text" for text.
func (k Kind) String() string {
	if k >= 0 && int(k) < len(kindNames) {
		return kindNames[k]
	}
	var ptr *C.char
	var n C.size_t
	if C.rstx_node_kind_name(C.int32_t(k), &ptr, &n) == C.RSTX_OK {
		return goString(ptr, n)
	}
	return fmt.Sprintf("Kind(%d)", int32(k))
}

// A Node is a node of a document's tree: an element, or text (of kind
// [KindText]). Nodes are copies of the library's, which stay valid after
// [Document.Close]; they must not be modified.
type Node struct {
	Kind Kind
	// Text is the text of a text node, empty for elements.
	Text string
	// Attrs are the attributes of an element, in the order they were
	// set.
	Attrs []Attr
	// Span is the node's source in [Document.Source]. The children of
	// an inline element have its span.
	Span Span

	Parent, FirstChild, LastChild, PrevSibling, NextSibling *Node
}

// A Span is where a node is in the source: byte offsets into
// [Document.Source], and the 1-based line and 0-based byte column of the
// start.
type Span struct {
	Start, End   int
	Line, Column int
}

// An Attr is an attribute of an element.
type Attr struct {
	Name  string
	Value Value
}

// Attr returns the value of the attribute name, as docutils' node[name],
// and whether the node has it.
func (n *Node) Attr(name string) (Value, bool) {
	for _, a := range n.Attrs {
		if a.Name == name {
			return a.Value, true
		}
	}
	return Value{}, false
}

// ChildNodes returns an iterator over the node's children.
func (n *Node) ChildNodes() iter.Seq[*Node] {
	return func(yield func(*Node) bool) {
		for c := n.FirstChild; c != nil; c = c.NextSibling {
			if !yield(c) {
				return
			}
		}
	}
}

// Descendants returns an iterator over the node's descendants in document
// order (pre-order), without the node itself.
func (n *Node) Descendants() iter.Seq[*Node] {
	return func(yield func(*Node) bool) {
		c := n.FirstChild
		for c != nil {
			if !yield(c) {
				return
			}
			if c.FirstChild != nil {
				c = c.FirstChild
				continue
			}
			for c != n && c.NextSibling == nil {
				c = c.Parent
			}
			if c == n {
				return
			}
			c = c.NextSibling
		}
	}
}

// Ancestors returns an iterator over the node's ancestors, its parent
// first.
func (n *Node) Ancestors() iter.Seq[*Node] {
	return func(yield func(*Node) bool) {
		for p := n.Parent; p != nil; p = p.Parent {
			if !yield(p) {
				return
			}
		}
	}
}

// AsText returns the text of the node and its descendants, joined.
func (n *Node) AsText() string {
	if n.Kind == KindText {
		return n.Text
	}
	var b strings.Builder
	for d := range n.Descendants() {
		b.WriteString(d.Text)
	}
	return b.String()
}

// A ValueKind is the type of an attribute value.
type ValueKind int

const (
	// ValueString is a string.
	ValueString ValueKind = C.RSTX_ATTR_STRING
	// ValueList is a list of strings, such as ids or classes.
	ValueList ValueKind = C.RSTX_ATTR_LIST
	// ValueInt is an integer.
	ValueInt ValueKind = C.RSTX_ATTR_INT
	// ValueBool is a boolean.
	ValueBool ValueKind = C.RSTX_ATTR_BOOL
	// ValueNone is no value, Python's None (as Sphinx gives the label of
	// an equation without one).
	ValueNone ValueKind = C.RSTX_ATTR_NONE
)

// A Value is the value of an attribute. The zero Value is [ValueNone].
type Value struct {
	k    uint8 // the ValueKind plus 1, so that the zero Value is ValueNone
	str  string
	list []string
	num  int64
}

func newValue(kind ValueKind) Value { return Value{k: uint8(kind) + 1} }

// StringValue returns a [ValueString].
func StringValue(s string) Value {
	v := newValue(ValueString)
	v.str = s
	return v
}

// ListValue returns a [ValueList].
func ListValue(items ...string) Value {
	v := newValue(ValueList)
	v.list = items
	return v
}

// Int64Value returns a [ValueInt].
func Int64Value(n int64) Value {
	v := newValue(ValueInt)
	v.num = n
	return v
}

// BoolValue returns a [ValueBool].
func BoolValue(b bool) Value {
	v := newValue(ValueBool)
	v.num = flag(b)
	return v
}

// Kind returns the type of the value. The zero Value is [ValueNone].
func (v Value) Kind() ValueKind {
	if v.k == 0 {
		return ValueNone
	}
	return ValueKind(v.k - 1)
}

// String returns the string of a [ValueString], and other values as fmt
// formats [Value.Any].
func (v Value) String() string {
	if v.Kind() == ValueString {
		return v.str
	}
	return fmt.Sprint(v.Any())
}

// List returns the items of a [ValueList] (which must not be modified),
// and nil for other values.
func (v Value) List() []string { return v.list }

// Int64 returns the integer of a [ValueInt] or [ValueBool] (1 for true),
// and 0 for other values, as [log/slog.Value.Int64] does.
func (v Value) Int64() int64 { return v.num }

// Bool returns the boolean of a [ValueBool] (or whether a [ValueInt] is
// not 0), and false for other values.
func (v Value) Bool() bool { return v.num != 0 }

// Any returns the value as a string, []string, int64, bool or nil.
func (v Value) Any() any {
	switch v.Kind() {
	case ValueString:
		return v.str
	case ValueList:
		return v.list
	case ValueInt:
		return v.num
	case ValueBool:
		return v.num != 0
	}
	return nil
}

// A TargetName is the name of a target of a document, as docutils'
// document.nameids and nametypes hold it.
type TargetName struct {
	// Name is the normalised name (lowercase, whitespace collapsed).
	Name string
	// Explicit says whether an explicit target (".. _name:", a footnote
	// or a citation) has the name, rather than an implicit one (a
	// section title).
	Explicit bool
	// ID is the id of the element with the name; empty if several
	// elements have it.
	ID string
}

// The tree of a document, copied from the library.
type tree struct {
	root   *Node
	names  []TargetName
	source string
}

// load copies the tree from the library the first time it is called.
func (d *Document) load() (*tree, error) {
	d.once.Do(func() {
		d.treeErr = d.use(func(handle *C.rstx_document) error {
			var ptr *C.char
			var n C.size_t
			if err := call(func() C.rstx_status { return C.rstx_document_source(handle, &ptr, &n) }); err != nil {
				return err
			}
			source := goString(ptr, n)
			var buffer *C.rstx_buffer
			if err := call(func() C.rstx_status {
				return C.rstx_document_serialize(handle, C.RSTX_SERIAL_BINARY, &buffer)
			}); err != nil {
				return err
			}
			data, err := takeBytes(buffer)
			if err != nil {
				return err
			}
			t, err := decodeTree(data)
			if err != nil {
				return err
			}
			t.source = source
			d.tree = t
			return nil
		})
	})
	return d.tree, d.treeErr
}

// Root returns the root node of the document's tree, of kind
// [KindDocument]. The first call copies the tree from the library.
func (d *Document) Root() (*Node, error) {
	t, err := d.load()
	if err != nil {
		return nil, err
	}
	return t.root, nil
}

// Source returns the text the document was parsed from (as UTF-8, with
// invalid bytes replaced if [LossyUTF8] was on); spans are byte offsets
// into it.
func (d *Document) Source() (string, error) {
	t, err := d.load()
	if err != nil {
		return "", err
	}
	return t.source, nil
}

// TargetNames returns the names of the document's targets, sorted by
// their bytes. The slice is the document's own and must not be modified.
func (d *Document) TargetNames() ([]TargetName, error) {
	t, err := d.load()
	if err != nil {
		return nil, err
	}
	return t.names, nil
}

// none is the index that stands for no node or string.
const none = 0xFFFFFFFF

// errFormat reports a serialization the package cannot read: a library
// that does not match it, or a bug.
func errFormat(what string) error {
	return &Error{Err: ErrInternal, Message: "unreadable document tree: " + what}
}

// decodeTree reads the binary format of rstx_document_serialize
// (docs/serialization.md in rstx's sources).
func decodeTree(data []byte) (*tree, error) {
	const headerFields = 11
	if len(data) < 8+4*headerFields || string(data[:8]) != "RSTXTREE" {
		return nil, errFormat("no header")
	}
	u32 := func(offset int) uint32 { return binary.LittleEndian.Uint32(data[offset:]) }
	if version := u32(8); version != C.RSTX_SERIAL_BINARY_VERSION {
		return nil, errFormat(fmt.Sprintf("version %d", version))
	}
	headerSize, nodeSize, attrSize := u32(12), u32(16), u32(20)
	if headerSize < 48 || nodeSize < 48 || attrSize < 16 || u32(24) == 0 {
		return nil, errFormat("record sizes")
	}
	// The layout, computed in 64 bits, as 32-bit counts times sizes may
	// not fit an int.
	end := uint64(headerSize) + uint64(u32(24))*uint64(nodeSize) + uint64(u32(28))*uint64(attrSize) +
		uint64(u32(32))*4 + uint64(u32(44))*12 + uint64(u32(36))*8 + uint64(u32(40))
	if end > uint64(len(data)) {
		return nil, errFormat("size")
	}
	nodeCount, attrCount, itemCount := int(u32(24)), int(u32(28)), int(u32(32))
	stringCount, stringBytes, nameCount := int(u32(36)), int(u32(40)), int(u32(44))
	nodesAt := int(headerSize)
	attrsAt := nodesAt + nodeCount*int(nodeSize)
	itemsAt := attrsAt + attrCount*int(attrSize)
	namesAt := itemsAt + itemCount*4
	tableAt := namesAt + nameCount*12
	textAt := tableAt + stringCount*8

	// The strings are slices of one copy of the string data.
	text := string(data[textAt : textAt+stringBytes])
	strs := make([]string, stringCount)
	for i := range strs {
		start, n := int(u32(tableAt+8*i)), int(u32(tableAt+8*i+4))
		if start+n > len(text) || start+n < start {
			return nil, errFormat("string")
		}
		strs[i] = text[start : start+n]
	}
	str := func(i uint32) (string, error) {
		if int(i) >= len(strs) {
			return "", errFormat("string index")
		}
		return strs[i], nil
	}

	items := make([]string, itemCount)
	for i := range items {
		s, err := str(u32(itemsAt + 4*i))
		if err != nil {
			return nil, err
		}
		items[i] = s
	}

	attrs := make([]Attr, 0, attrCount)
	attrIndex := make([]int, attrCount+1) // where each record's Attr starts in attrs
	for i := range attrCount {
		attrIndex[i] = len(attrs)
		at := attrsAt + i*int(attrSize)
		name, err := str(u32(at))
		if err != nil {
			return nil, err
		}
		kind, a, b := ValueKind(u32(at+4)), u32(at+8), u32(at+12)
		var value Value
		switch kind {
		case ValueString:
			s, err := str(a)
			if err != nil {
				return nil, err
			}
			value = StringValue(s)
		case ValueList:
			if uint64(a)+uint64(b) > uint64(len(items)) {
				return nil, errFormat("list")
			}
			value = ListValue(items[a : a+b : a+b]...)
		case ValueInt:
			value = Int64Value(int64(uint64(b)<<32 | uint64(a)))
		case ValueBool:
			value = BoolValue(a != 0)
		case ValueNone:
			value = newValue(ValueNone)
		default:
			continue // a type of a later version
		}
		attrs = append(attrs, Attr{Name: name, Value: value})
	}
	attrIndex[attrCount] = len(attrs)

	nodes := make([]Node, nodeCount)
	link := func(i uint32) (*Node, error) {
		if i == none {
			return nil, nil
		}
		if int(i) >= len(nodes) {
			return nil, errFormat("node index")
		}
		return &nodes[i], nil
	}
	for i := range nodes {
		at := nodesAt + i*int(nodeSize)
		n := &nodes[i]
		n.Kind = Kind(u32(at + 4))
		var err error
		if n.Parent, err = link(u32(at + 8)); err != nil {
			return nil, err
		}
		if n.FirstChild, err = link(u32(at + 12)); err != nil {
			return nil, err
		}
		if n.NextSibling, err = link(u32(at + 16)); err != nil {
			return nil, err
		}
		if t := u32(at + 20); t != none {
			if n.Text, err = str(t); err != nil {
				return nil, err
			}
		}
		start, count := int(u32(at+24)), int(u32(at+28))
		if start+count > attrCount || start+count < start {
			return nil, errFormat("attributes")
		}
		if from, to := attrIndex[start], attrIndex[start+count]; to > from {
			n.Attrs = attrs[from:to:to]
		}
		n.Span = Span{
			Start:  int(u32(at + 32)),
			End:    int(u32(at + 36)),
			Line:   int(u32(at + 40)),
			Column: int(u32(at + 44)),
		}
	}
	for i := range nodes {
		n := &nodes[i]
		if s := n.NextSibling; s != nil {
			s.PrevSibling = n
		}
		if n.Parent != nil && n.NextSibling == nil {
			n.Parent.LastChild = n
		}
	}

	names := make([]TargetName, nameCount)
	for i := range names {
		at := namesAt + 12*i
		name, err := str(u32(at))
		if err != nil {
			return nil, err
		}
		names[i] = TargetName{Name: name, Explicit: u32(at+4) != 0}
		if id := u32(at + 8); id != none {
			if names[i].ID, err = str(id); err != nil {
				return nil, err
			}
		}
	}
	return &tree{root: &nodes[0], names: names}, nil
}
