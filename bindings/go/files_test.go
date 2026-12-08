// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"testing/fstest"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func messages(doc *rstx.Document) string {
	var b strings.Builder
	for _, d := range doc.Diagnostics() {
		b.WriteString(d.Message + "\n")
	}
	return b.String()
}

func TestFiles(t *testing.T) {
	fsys := fstest.MapFS{
		"part.rst":     {Data: []byte("Included *text*.\n")},
		"sub/deep.rst": {Data: []byte(".. include:: ../part.rst\n")},
		"data.csv":     {Data: []byte("a,b\n1,2\n")},
	}
	doc := mustParse(t, ".. include:: sub/deep.rst\n\n.. csv-table::\n   :file: data.csv\n", rstx.Files(fsys))
	text := mustRoot(t, doc).AsText()
	if !strings.Contains(text, "Included text.") || !strings.Contains(text, "12") {
		t.Errorf("text = %q; messages:\n%s", text, messages(doc))
	}

	// Without the option, nothing is read.
	doc = mustParse(t, ".. include:: part.rst\n")
	if !strings.Contains(messages(doc), "disabled") {
		t.Errorf("without Files: %s", messages(doc))
	}
	// Files(nil) reads nothing, either.
	doc = mustParse(t, ".. include:: part.rst\n", rstx.Files(fsys), rstx.Files(nil))
	if strings.Contains(mustRoot(t, doc).AsText(), "Included") {
		t.Error("Files(nil) read a file")
	}
}

func TestFilesRefused(t *testing.T) {
	fsys := fstest.MapFS{"big.rst": {Data: []byte(strings.Repeat("x", 10000) + "\n")}}
	cases := []struct{ src, message string }{
		{".. include:: ../outside.rst\n", "not allowed"},
		{".. include:: /etc/passwd\n", "not allowed"},
		{".. include:: missing.rst\n", "No such file"},
		{".. include:: big.rst\n", "exceeds the input size limit"},
	}
	for _, c := range cases {
		doc := mustParse(t, c.src, rstx.Files(fsys), rstx.MaxInputBytes(5000))
		if got := messages(doc); !strings.Contains(strings.ToLower(got), strings.ToLower(c.message)) {
			t.Errorf("%q: messages %q, want %q", c.src, got, c.message)
		}
	}
}

// failingFS fails every Open with err, or panics if err is nil.
type failingFS struct{ err error }

func (f failingFS) Open(string) (fs.File, error) {
	if f.err == nil {
		panic("broken")
	}
	return nil, f.err
}

func TestFilesErrors(t *testing.T) {
	cases := []struct {
		err     error
		message string
	}{
		{fs.ErrPermission, "ermission"},
		{&fs.PathError{Op: "open", Path: "x.rst", Err: fs.ErrNotExist}, "No such file"},
		{errors.New("the disk is on fire"), "the disk is on fire"},
	}
	for _, c := range cases {
		doc := mustParse(t, ".. include:: x.rst\n", rstx.Files(failingFS{c.err}))
		if got := messages(doc); !strings.Contains(got, c.message) {
			t.Errorf("%v: messages %q, want %q", c.err, got, c.message)
		}
	}
}

func TestFilesPanic(t *testing.T) {
	defer func() {
		if r := recover(); r != "broken" {
			t.Errorf("recovered %v", r)
		}
	}()
	rstx.ParseString(".. include:: x.rst\n", rstx.Files(failingFS{}))
	t.Error("no panic")
}

func TestFileRoot(t *testing.T) {
	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "secret.rst"), []byte("Secret.\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(filepath.Join(dir, "root"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "root", "part.rst"), []byte("From the root.\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	t.Chdir(dir)
	doc := mustParse(t, ".. include:: root/part.rst\n\n.. include:: secret.rst\n", rstx.FileRoot("root"))
	if text := mustRoot(t, doc).AsText(); !strings.Contains(text, "From the root.") || strings.Contains(text, "Secret.") {
		t.Errorf("text = %q; messages:\n%s", text, messages(doc))
	}
	if _, err := rstx.ParseString("x\n", rstx.FileRoot("missing")); !errors.Is(err, rstx.ErrNotFound) {
		t.Errorf("a missing root: %v", err)
	}
}

func TestEmbedImages(t *testing.T) {
	svg := `<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"/>`
	fsys := fstest.MapFS{"img/a.svg": {Data: []byte(svg)}}
	doc := mustParse(t, ".. image:: img/a.svg\n")
	html, err := doc.Render(rstx.FormatHTML, rstx.EmbedImages(true), rstx.Files(fsys), rstx.Safe(false))
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(html, "<svg") {
		t.Errorf("not embedded: %q", html)
	}
	html, err = doc.Render(rstx.FormatHTML, rstx.EmbedImages(true))
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(html, "<svg") || !strings.Contains(html, `src="img/a.svg"`) {
		t.Errorf("embedded without files: %q", html)
	}
}
