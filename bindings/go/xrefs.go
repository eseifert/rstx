// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <stdint.h>
#include <rstx.h>

// The resolver, exported by export.go.
extern rstx_xref_result rstxGoResolveXref(void *, const char *, size_t, const char *, size_t, const char *, size_t,
	const char *, size_t, rstx_xref_sink *);

// Passes a cgo.Handle as the resolver's user data.
static rstx_status rstx_go_options_set_xrefs(rstx_options *options, uintptr_t handle) {
	return rstx_options_set_xref_resolver(options, rstxGoResolveXref, (void *)handle);
}
*/
import "C"

// An Xref is a cross-reference the document cannot resolve itself, such
// as a reference to a label in another document of the host's project.
type Xref struct {
	// Domain is the reference's domain, as Sphinx names them: "std" for
	// :ref:, :doc:, :term: and the like, "py" for :py:func: (also
	// :func:), "c", "cpp", ...; empty for :any:.
	Domain string
	// Kind is the role's name without the domain, such as "ref", "doc"
	// or "func".
	Kind string
	// Target is the target, as written.
	Target string
	// Title is the title written with the reference, empty if none.
	Title string
}

// An XrefResolver says where cross-references lead that the document
// cannot resolve itself (in [DialectSphinx]): the URI, and a title to show
// if the reference has none (such as the title of the section it refers
// to; empty to show the target). It returns ok false for references it
// does not know, which are shown as text.
//
// It is called on the goroutine that parses, during [Parse]; a resolver
// that several goroutines parse with at once must be safe for concurrent
// use, as an [net/http.Handler] must.
type XrefResolver interface {
	ResolveXref(ref Xref) (uri, title string, ok bool)
}

// XrefResolverFunc is a function that is an [XrefResolver].
type XrefResolverFunc func(ref Xref) (uri, title string, ok bool)

// ResolveXref calls f(ref).
func (f XrefResolverFunc) ResolveXref(ref Xref) (uri, title string, ok bool) { return f(ref) }

type xrefsOption struct{ resolver XrefResolver }

func (o xrefsOption) applyParse(c *parseConfig) { c.xrefs = o.resolver }

// Xrefs resolves the cross-references the document cannot resolve itself
// with resolver; nil removes a resolver given before. If the resolver
// panics, [Parse] panics with the same value once the library returns.
func Xrefs(resolver XrefResolver) ParseOption { return xrefsOption{resolver} }

func setXrefs(opts *options, resolver XrefResolver) error {
	return call(func() C.rstx_status { return C.rstx_go_options_set_xrefs(opts.ptr, opts.add(resolver)) })
}

// resolveXref asks resolver about a reference and writes what it found
// into sink; it returns an RSTX_XREF_* value.
func resolveXref(resolver XrefResolver, ref Xref, sink *C.rstx_xref_sink) C.rstx_xref_result {
	uri, title, ok := resolver.ResolveXref(ref)
	if !ok {
		return C.RSTX_XREF_NOT_FOUND
	}
	ptr, n := cString(uri)
	C.rstx_xref_sink_set_uri(sink, ptr, n)
	if title != "" {
		ptr, n = cString(title)
		C.rstx_xref_sink_set_title(sink, ptr, n)
	}
	return C.RSTX_XREF_FOUND
}
