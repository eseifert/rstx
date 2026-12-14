// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <rstx.h>
*/
import "C"

// ParseDocstring parses a Python docstring: its indentation removed, the
// sections of Google's and NumPy's conventions converted as Sphinx's
// napoleon converts them, and parsed in [DialectSphinx] unless an option
// says otherwise. The options are those of [Parse] and the docstring
// options ([DocstringStyle], [UseParam], [TypeAlias], ...), which Parse
// ignores. Spans and diagnostics point into src.
func ParseDocstring(src string, opts ...ParseOption) (*Document, error) {
	options, err := newOptions(append([]ParseOption{DialectSphinx}, opts...))
	if err != nil {
		return nil, err
	}
	defer options.free()
	var docstring *C.rstx_docstring_options
	if err := call(func() C.rstx_status { return C.rstx_docstring_options_new(&docstring) }); err != nil {
		return nil, err
	}
	defer C.rstx_docstring_options_free(docstring)
	for _, set := range options.docstring {
		if err := call(func() C.rstx_status { return set(docstring) }); err != nil {
			return nil, err
		}
	}
	ptr, n := cString(src)
	var handle *C.rstx_document
	err = call(func() C.rstx_status { return C.rstx_parse_docstring(ptr, n, docstring, options.ptr, &handle) })
	options.raise()
	if err != nil {
		return nil, err
	}
	return newDocument(handle, options.sourceName)
}

// docstringOption is a ParseOption that sets a docstring option.
func docstringOption(set func(*C.rstx_docstring_options) C.rstx_status) ParseOption {
	return parseOptionFunc(func(c *parseConfig) { c.docstring = append(c.docstring, set) })
}

func docstringInt(option C.rstx_docstring_option, value int64) ParseOption {
	return docstringOption(func(o *C.rstx_docstring_options) C.rstx_status {
		return C.rstx_docstring_options_set_int(o, option, C.int64_t(value))
	})
}

func docstringStr(option C.rstx_docstring_option, value string) ParseOption {
	return docstringOption(func(o *C.rstx_docstring_options) C.rstx_status {
		ptr, n := cString(value)
		return C.rstx_docstring_options_set_str(o, option, ptr, n)
	})
}

// A DocstringStyle is the convention of a docstring; it is a
// [ParseOption] for [ParseDocstring].
type DocstringStyle int

const (
	// DocstringStyleAuto finds Google's and NumPy's sections (the default).
	DocstringStyleAuto DocstringStyle = C.RSTX_DOCSTRING_STYLE_AUTO
	// DocstringStyleReST is plain reStructuredText.
	DocstringStyleReST DocstringStyle = C.RSTX_DOCSTRING_STYLE_REST
	// DocstringStyleGoogle is Google's convention.
	DocstringStyleGoogle DocstringStyle = C.RSTX_DOCSTRING_STYLE_GOOGLE
	// DocstringStyleNumPy is NumPy's convention.
	DocstringStyleNumPy DocstringStyle = C.RSTX_DOCSTRING_STYLE_NUMPY
)

func (s DocstringStyle) applyParse(c *parseConfig) {
	docstringInt(C.RSTX_DOCSTRING_STYLE, int64(s)).applyParse(c)
}

// DocstringWhat says what the docstring documents, such as "function" or
// "class" (napoleon's what).
func DocstringWhat(what string) ParseOption { return docstringStr(C.RSTX_DOCSTRING_WHAT, what) }

// DocstringName sets the name of what the docstring documents.
func DocstringName(name string) ParseOption { return docstringStr(C.RSTX_DOCSTRING_NAME, name) }

// UseAdmonitionForExamples writes Examples sections as admonitions
// (default false).
func UseAdmonitionForExamples(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_ADMONITION_FOR_EXAMPLES, flag(enabled))
}

// UseAdmonitionForNotes writes Notes sections as admonitions (default
// false).
func UseAdmonitionForNotes(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_ADMONITION_FOR_NOTES, flag(enabled))
}

// UseAdmonitionForReferences writes References sections as admonitions
// (default false).
func UseAdmonitionForReferences(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_ADMONITION_FOR_REFERENCES, flag(enabled))
}

// UseIvar writes attributes as :ivar: fields (default false).
func UseIvar(enabled bool) ParseOption { return docstringInt(C.RSTX_DOCSTRING_USE_IVAR, flag(enabled)) }

// UseParam writes parameters as :param: fields (default true).
func UseParam(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_PARAM, flag(enabled))
}

// UseRtype writes return types as :rtype: fields (default true).
func UseRtype(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_RTYPE, flag(enabled))
}

// UseKeyword writes keyword arguments as :keyword: fields (default true).
func UseKeyword(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_USE_KEYWORD, flag(enabled))
}

// PreprocessTypes writes types as cross-references (default false).
func PreprocessTypes(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_PREPROCESS_TYPES, flag(enabled))
}

// MarkdownFences turns Markdown code fences into code-block directives
// (default false).
func MarkdownFences(enabled bool) ParseOption {
	return docstringInt(C.RSTX_DOCSTRING_MARKDOWN_FENCES, flag(enabled))
}

// TypeAlias writes the type name as target when types are preprocessed
// ([PreprocessTypes]; napoleon's napoleon_type_aliases). Each TypeAlias
// adds one.
func TypeAlias(name, target string) ParseOption {
	return docstringOption(func(o *C.rstx_docstring_options) C.rstx_status {
		key, keyLen := cString(name)
		ptr, n := cString(target)
		return C.rstx_docstring_options_add_type_alias(o, key, keyLen, ptr, n)
	})
}

// CustomSection adds the section name (napoleon's
// napoleon_custom_sections), parsed as the section like (a known section,
// "params_style" or "returns_style"), or as a generic section if like is
// empty. Each CustomSection adds one.
func CustomSection(name, like string) ParseOption {
	return docstringOption(func(o *C.rstx_docstring_options) C.rstx_status {
		key, keyLen := cString(name)
		ptr, n := cString(like)
		return C.rstx_docstring_options_add_section(o, key, keyLen, ptr, n)
	})
}
