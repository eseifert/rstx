// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <stdint.h>
#include <rstx.h>

// The function of every directive and role, exported by export.go.
extern rstx_status rstxGoRunExtension(void *, rstx_extension_context *);

// These pass a cgo.Handle as the function's user data.
static rstx_status rstx_go_add_directive(rstx_extensions *ext, const char *name, size_t len, uint32_t required,
	uint32_t optional, uint32_t flags, uintptr_t handle) {
	return rstx_extensions_add_directive(ext, name, len, required, optional, flags, rstxGoRunExtension,
		(void *)handle);
}

static rstx_status rstx_go_add_role(rstx_extensions *ext, const char *name, size_t len, uintptr_t handle) {
	return rstx_extensions_add_role(ext, name, len, rstxGoRunExtension, (void *)handle);
}
*/
import "C"

import (
	"errors"
	"fmt"
	"math"
)

// A NodeID identifies an element a directive or role made with
// [ExtensionContext.NewElement], during its call.
type NodeID uint32

// An ExtensionFunc builds the nodes of a directive or role with cx and
// returns those that take its place, in order. An error makes a system
// message take its place instead: an [*ExtensionError] says its level, other
// errors are errors ([LevelError]).
//
// It is called on the goroutine that parses, during [Parse]; Extensions
// used by several goroutines that parse at once call it on each, so it
// must be safe for concurrent use then. If it panics, Parse panics with
// the same value once the library returns.
type ExtensionFunc func(cx *ExtensionContext) ([]NodeID, error)

// A Directive describes a directive written in Go.
type Directive struct {
	// RequiredArguments and OptionalArguments are the numbers of arguments
	// the directive requires and accepts besides (the names of docutils'
	// Directive attributes, as are those below).
	RequiredArguments, OptionalArguments int
	// FinalArgumentWhitespace lets the final argument contain
	// whitespace.
	FinalArgumentWhitespace bool
	// HasContent says whether the directive takes content.
	HasContent bool
	// Run builds the directive's nodes. Options are given as text.
	Run ExtensionFunc
}

// Extensions are directives and roles written in Go. The zero value has
// none. An *Extensions is a [ParseOption]; it must not be changed during
// a parse that uses it.
type Extensions struct {
	directives []namedDirective
	roles      []namedRole
}

type namedDirective struct {
	name string
	Directive
}

type namedRole struct {
	name string
	run  ExtensionFunc
}

// AddDirective adds the directive name. It takes precedence over a standard
// directive of that name.
func (e *Extensions) AddDirective(name string, d Directive) {
	e.directives = append(e.directives, namedDirective{name, d})
}

// AddRole adds the role name, which run builds the nodes of.
func (e *Extensions) AddRole(name string, run ExtensionFunc) {
	e.roles = append(e.roles, namedRole{name, run})
}

func (e *Extensions) applyParse(c *parseConfig) { c.extensions = e }

// setExtensions gives the options a registry of the directives and roles
// of e.
func setExtensions(opts *options, e *Extensions) error {
	var registry *C.rstx_extensions
	if err := call(func() C.rstx_status { return C.rstx_extensions_new(&registry) }); err != nil {
		return err
	}
	defer C.rstx_extensions_free(registry)
	for _, d := range e.directives {
		if d.Run == nil || d.RequiredArguments < 0 || d.OptionalArguments < 0 {
			return &Error{Err: ErrInvalidArgument, Message: fmt.Sprintf("directive %q: invalid description", d.name)}
		}
		var flags C.uint32_t
		if d.FinalArgumentWhitespace {
			flags |= C.RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE
		}
		if d.HasContent {
			flags |= C.RSTX_DIRECTIVE_CONTENT
		}
		err := call(func() C.rstx_status {
			ptr, n := cString(d.name)
			return C.rstx_go_add_directive(registry, ptr, n, C.uint32_t(d.RequiredArguments), C.uint32_t(d.OptionalArguments),
				flags, opts.add(d.Run))
		})
		if err != nil {
			return err
		}
	}
	for _, r := range e.roles {
		if r.run == nil {
			return &Error{Err: ErrInvalidArgument, Message: fmt.Sprintf("role %q: no function", r.name)}
		}
		err := call(func() C.rstx_status {
			ptr, n := cString(r.name)
			return C.rstx_go_add_role(registry, ptr, n, opts.add(r.run))
		})
		if err != nil {
			return err
		}
	}
	return call(func() C.rstx_status { return C.rstx_options_set_extensions(opts.ptr, registry) })
}

// An ExtensionError is an error of a directive or role, which a system
// message of Level reports in the document.
type ExtensionError struct {
	Level   Level
	Message string
}

// Error returns the message.
func (e *ExtensionError) Error() string { return e.Message }

// An ExtensionContext is what a directive or role runs with: its parts and the
// means to build its nodes. It is valid only during the call.
//
// The methods that build nodes record the first error, which [ExtensionContext.Err]
// returns and which makes the directive or role fail, and do nothing
// after it.
type ExtensionContext struct {
	ptr *C.rstx_extension_context
	err error
}

// Err returns the first error of the methods that build nodes.
func (cx *ExtensionContext) Err() error { return cx.err }

// do runs f unless an error happened before, and records its error.
func (cx *ExtensionContext) do(f func() C.rstx_status) {
	if cx.err != nil {
		return
	}
	if cx.ptr == nil {
		cx.err = errors.New("rstx: ExtensionContext used after its call")
		return
	}
	cx.err = call(f)
}

// str returns a string the library gives, or "" on an error.
func (cx *ExtensionContext) str(f func(**C.char, *C.size_t) C.rstx_status) string {
	if cx.ptr == nil {
		return ""
	}
	var ptr *C.char
	var n C.size_t
	if f(&ptr, &n) != C.RSTX_OK {
		return ""
	}
	return goString(ptr, n)
}

// Name returns the name of the directive or role, as written.
func (cx *ExtensionContext) Name() string {
	return cx.str(func(ptr **C.char, n *C.size_t) C.rstx_status { return C.rstx_context_name(cx.ptr, ptr, n) })
}

// Arguments returns a directive's arguments.
func (cx *ExtensionContext) Arguments() []string {
	var count C.uint32_t
	if cx.ptr == nil || C.rstx_context_argument_count(cx.ptr, &count) != C.RSTX_OK {
		return nil
	}
	args := make([]string, count)
	for i := range args {
		args[i] = cx.str(func(ptr **C.char, n *C.size_t) C.rstx_status {
			return C.rstx_context_argument(cx.ptr, C.uint32_t(i), ptr, n)
		})
	}
	return args
}

// Option returns a directive's option name (empty for an option without
// a value) and whether it was given.
func (cx *ExtensionContext) Option(name string) (string, bool) {
	if cx.ptr == nil {
		return "", false
	}
	key, length := cString(name)
	var ptr *C.char
	var n C.size_t
	if C.rstx_context_option(cx.ptr, key, length, &ptr, &n) != C.RSTX_OK {
		return "", false
	}
	return goString(ptr, n), true
}

// Content returns a directive's content, its lines joined with "\n".
func (cx *ExtensionContext) Content() string {
	return cx.str(func(ptr **C.char, n *C.size_t) C.rstx_status { return C.rstx_context_content(cx.ptr, ptr, n) })
}

// Text returns a role's text, backslash escapes resolved.
func (cx *ExtensionContext) Text() string {
	return cx.str(func(ptr **C.char, n *C.size_t) C.rstx_status { return C.rstx_context_text(cx.ptr, ptr, n) })
}

// RemainingBytes returns how many more bytes of text and attribute values
// the document can store before it reaches the node limit ([MaxNodes] and
// [MaxNodesPerInputByte]; 0 once it was reached, and after the call): a
// function that builds large text can stop once it outgrows this, as
// appending it would fail anyway.
func (cx *ExtensionContext) RemainingBytes() int {
	var n C.size_t
	if cx.ptr == nil || C.rstx_context_remaining_bytes(cx.ptr, &n) != C.RSTX_OK {
		return 0
	}
	return int(min(uint64(n), math.MaxInt))
}

// NewElement makes a new element of kind, not attached to the tree yet.
func (cx *ExtensionContext) NewElement(kind Kind) NodeID {
	var id C.uint32_t
	cx.do(func() C.rstx_status { return C.rstx_context_new_element(cx.ptr, C.int32_t(kind), &id) })
	return NodeID(id)
}

// AppendText appends a text node with text to the element parent.
func (cx *ExtensionContext) AppendText(parent NodeID, text string) {
	cx.do(func() C.rstx_status {
		ptr, n := cString(text)
		return C.rstx_context_append_text(cx.ptr, C.uint32_t(parent), ptr, n)
	})
}

// AppendChild appends child, which has no parent, to parent.
func (cx *ExtensionContext) AppendChild(parent, child NodeID) {
	cx.do(func() C.rstx_status {
		return C.rstx_context_append_child(cx.ptr, C.uint32_t(parent), C.uint32_t(child))
	})
}

// SetAttr sets the string attribute name of node to value.
func (cx *ExtensionContext) SetAttr(node NodeID, name, value string) {
	cx.do(func() C.rstx_status {
		key, keyLen := cString(name)
		ptr, n := cString(value)
		return C.rstx_context_set_attribute(cx.ptr, C.uint32_t(node), key, keyLen, ptr, n)
	})
}

// AddClass adds the class class to node.
func (cx *ExtensionContext) AddClass(node NodeID, class string) {
	cx.do(func() C.rstx_status {
		ptr, n := cString(class)
		return C.rstx_context_add_class(cx.ptr, C.uint32_t(node), ptr, n)
	})
}

// ParseInline parses text for inline markup into the element parent (in
// a directive); system messages about the markup follow the directive's
// nodes.
func (cx *ExtensionContext) ParseInline(parent NodeID, text string) {
	cx.do(func() C.rstx_status {
		ptr, n := cString(text)
		return C.rstx_context_parse_inline(cx.ptr, C.uint32_t(parent), ptr, n)
	})
}

// ParseContent has a directive's content parsed as reStructuredText into
// node after the function returns.
func (cx *ExtensionContext) ParseContent(node NodeID) {
	cx.do(func() C.rstx_status { return C.rstx_context_parse_content(cx.ptr, C.uint32_t(node)) })
}

// AddName makes the directive's name option, if given, a name of node (a
// hyperlink target).
func (cx *ExtensionContext) AddName(node NodeID) {
	cx.do(func() C.rstx_status { return C.rstx_context_add_name(cx.ptr, C.uint32_t(node)) })
}

// runExtension runs run with the context of a callback, places the nodes
// it returns, and reports its error; it returns an rstx_status.
func runExtension(run ExtensionFunc, ptr *C.rstx_extension_context) C.rstx_status {
	cx := &ExtensionContext{ptr: ptr}
	defer func() { cx.ptr = nil }()
	nodes, err := run(cx)
	if err == nil {
		err = cx.err
	}
	for _, node := range nodes {
		if err != nil {
			break
		}
		cx.do(func() C.rstx_status { return C.rstx_context_emit(ptr, C.uint32_t(node)) })
		err = cx.err
	}
	if err == nil {
		return C.RSTX_OK
	}
	level, message := LevelError, err.Error()
	var e *ExtensionError
	if errors.As(err, &e) {
		level, message = e.Level, e.Message
		if level < LevelDebug || level > LevelSevere {
			level = LevelError
		}
	}
	text, n := cString(message)
	C.rstx_context_set_error(ptr, C.int32_t(level), text, n)
	return C.RSTX_ERROR_INVALID_ARGUMENT
}
