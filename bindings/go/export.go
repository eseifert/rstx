// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

// The callbacks the C library calls. A file with //export may only
// declare in its preamble, so the C code that passes them to the library
// is in the files that use them.

/*
#include <rstx.h>
*/
import "C"

import (
	"fmt"
	"unsafe"
)

// rstxGoReadFile is the rstx_file_reader of Files, which does not need the
// directive: userData is a cgo.Handle of an fs.FS. No panic may unwind
// into the library.
//
//export rstxGoReadFile
func rstxGoReadFile(userData unsafe.Pointer, path *C.char, pathLen C.size_t, directive *C.char, directiveLen C.size_t, sink *C.rstx_file_sink) (result C.rstx_file_result) {
	defer func() {
		if r := recover(); r != nil {
			setFileError(sink, fmt.Sprint("panic: ", r))
			result = C.RSTX_FILE_ERROR
		}
	}()
	return readFile(fsysOf(userData), goString(path, pathLen), sink)
}
