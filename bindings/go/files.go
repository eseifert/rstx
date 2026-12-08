// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <stdint.h>
#include <rstx.h>

// The file reader, exported by export.go.
extern rstx_file_result rstxGoReadFile(void *, const char *, size_t, const char *, size_t, rstx_file_sink *);

// These pass a cgo.Handle as the callback's user data; Go code must not
// turn integers into pointers.
static rstx_status rstx_go_options_set_files(rstx_options *options, uintptr_t handle) {
	return rstx_options_set_file_reader(options, rstxGoReadFile, (void *)handle);
}

static rstx_status rstx_go_render_options_set_files(rstx_render_options *options, uintptr_t handle) {
	return rstx_render_options_set_file_reader(options, rstxGoReadFile, (void *)handle);
}
*/
import "C"

import (
	"errors"
	"io"
	"io/fs"
	"path"
	"runtime/cgo"
	"unsafe"
)

// A FileOption says where files are read from: by directives such as
// include, csv-table and literalinclude when it is given to [Parse] (it
// then turns [FileInsertionEnabled] on), and by the HTML writer for the
// images it embeds ([EmbedImages]) and the sizes of scaled images when it
// is given to [Document.Render]. It is both a [ParseOption] and a
// [RenderOption].
type FileOption struct {
	fsys   fs.FS
	root   string
	isRoot bool
}

// Files reads files from fsys. Paths are relative to the document's
// directory, as docutils resolves them, and paths that lead out of fsys
// (with "..", or absolute ones) are refused, as fs.FS paths cannot
// express them. os.DirFS(dir) reads the files below a directory;
// (*os.Root).FS also refuses symbolic links that lead out of it.
// Files(nil) reads no files.
func Files(fsys fs.FS) FileOption { return FileOption{fsys: fsys} }

// FileRoot lets the library read files itself, only those below the
// directory dir (after resolving symbolic links), which must exist. As
// docutils opens files, paths are relative to the working directory, as
// is a relative dir.
func FileRoot(dir string) FileOption { return FileOption{root: dir, isRoot: true} }

func (o FileOption) applyParse(c *parseConfig)   { c.files = &o }
func (o FileOption) applyRender(c *renderConfig) { c.files = &o }

func (o *FileOption) setParse(opts *options) error {
	return call(func() C.rstx_status {
		if o.isRoot {
			ptr, n := cString(o.root)
			return C.rstx_options_set_file_root(opts.ptr, ptr, n)
		}
		if o.fsys == nil {
			return C.rstx_options_set_file_reader(opts.ptr, nil, nil)
		}
		h := cgo.NewHandle(o.fsys)
		opts.handles = append(opts.handles, h)
		return C.rstx_go_options_set_files(opts.ptr, C.uintptr_t(h))
	})
}

func (o *FileOption) setRender(opts *renderOptions) error {
	return call(func() C.rstx_status {
		if o.isRoot {
			ptr, n := cString(o.root)
			return C.rstx_render_options_set_file_root(opts.ptr, ptr, n)
		}
		if o.fsys == nil {
			return C.rstx_render_options_set_file_reader(opts.ptr, nil, nil)
		}
		h := cgo.NewHandle(o.fsys)
		opts.handles = append(opts.handles, h)
		return C.rstx_go_render_options_set_files(opts.ptr, C.uintptr_t(h))
	})
}

// readFile copies the file name of fsys into sink, in pieces, so that
// the library can refuse a file that is too large before it is read
// whole. It returns an RSTX_FILE_* value.
func readFile(fsys fs.FS, name string, sink *C.rstx_file_sink) C.rstx_file_result {
	name = path.Clean(name)
	if !fs.ValidPath(name) {
		return C.RSTX_FILE_NOT_ALLOWED
	}
	f, err := fsys.Open(name)
	if err != nil {
		return fileError(sink, err)
	}
	defer f.Close()
	buf := make([]byte, 64<<10)
	for {
		n, err := f.Read(buf)
		if n > 0 {
			ptr, length := cBytes(buf[:n])
			if C.rstx_file_sink_write(sink, ptr, length) != C.RSTX_OK {
				return C.RSTX_FILE_ERROR // too large; the library says so
			}
		}
		if err == io.EOF {
			return C.RSTX_FILE_OK
		}
		if err != nil {
			return fileError(sink, err)
		}
	}
}

// fileError returns the RSTX_FILE_* value for err, with its message for
// the document if it is none of the known ones.
func fileError(sink *C.rstx_file_sink, err error) C.rstx_file_result {
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return C.RSTX_FILE_NOT_FOUND
	case errors.Is(err, fs.ErrPermission):
		return C.RSTX_FILE_PERMISSION_DENIED
	case errors.Is(err, fs.ErrInvalid):
		return C.RSTX_FILE_NOT_ALLOWED
	}
	setFileError(sink, err.Error())
	return C.RSTX_FILE_ERROR
}

func setFileError(sink *C.rstx_file_sink, message string) {
	ptr, n := cString(message)
	C.rstx_file_sink_set_error(sink, ptr, n)
}

// fsysOf returns the file system of a reader's user data.
func fsysOf(userData unsafe.Pointer) fs.FS {
	fsys, _ := cgo.Handle(uintptr(userData)).Value().(fs.FS)
	return fsys
}
