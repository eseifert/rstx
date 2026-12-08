// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

// The callbacks the C library calls. A file with //export may only
// declare in its preamble, so the C code that passes them to the library
// is in the files that use them. Their user data is a handle of a
// *callback (callbacks.go); they keep panics there instead of unwinding
// into the library.

/*
#include <rstx.h>
*/
import "C"

import (
	"io/fs"
	"unsafe"
)

// rstxGoReadFile is the rstx_file_reader of Files, which does not need the
// directive; the callback's value is an fs.FS.
//
//export rstxGoReadFile
func rstxGoReadFile(userData unsafe.Pointer, path *C.char, pathLen C.size_t, directive *C.char, directiveLen C.size_t, sink *C.rstx_file_sink) (result C.rstx_file_result) {
	cb := callbackOf(userData)
	defer func() {
		if r := recover(); r != nil {
			cb.owner.keep(r)
			result = C.RSTX_FILE_ERROR
		}
	}()
	return readFile(cb.value.(fs.FS), goString(path, pathLen), sink)
}

// rstxGoResolveXref is the rstx_xref_resolver of Xrefs; the callback's
// value is an XrefResolver.
//
//export rstxGoResolveXref
func rstxGoResolveXref(userData unsafe.Pointer, domain *C.char, domainLen C.size_t, kind *C.char, kindLen C.size_t, target *C.char, targetLen C.size_t, title *C.char, titleLen C.size_t, sink *C.rstx_xref_sink) (result C.rstx_xref_result) {
	cb := callbackOf(userData)
	defer func() {
		if r := recover(); r != nil {
			cb.owner.keep(r)
			result = C.RSTX_XREF_NOT_FOUND
		}
	}()
	ref := Xref{
		Domain: goString(domain, domainLen),
		Kind:   goString(kind, kindLen),
		Target: goString(target, targetLen),
		Title:  goString(title, titleLen),
	}
	return resolveXref(cb.value.(XrefResolver), ref, sink)
}

// rstxGoRunExtension is the rstx_extension_fn of every directive and role
// of Extensions; the callback's value is its ExtensionFunc.
//
//export rstxGoRunExtension
func rstxGoRunExtension(userData unsafe.Pointer, cx *C.rstx_extension_context) (status C.rstx_status) {
	cb := callbackOf(userData)
	defer func() {
		if r := recover(); r != nil {
			cb.owner.keep(r)
			status = C.RSTX_ERROR_INTERNAL
		}
	}()
	return runExtension(cb.value.(ExtensionFunc), cx)
}
