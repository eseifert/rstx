// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads arbitrary bytes as image files in HTML, as docutils does: embeds
//! them as an SVG image (parsed as XML, given the image's attributes and
//! written as an `<svg>` element), and reads the size of a scaled raster
//! image from them. Any panic, hang or excessive allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;

/// Serves the fuzzer's bytes as every file.
struct Image<'a>(&'a [u8]);

impl rstx::FileResolver for Image<'_> {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Ok(self.0.to_vec())
    }
}

const SRC: &str = "\
.. image:: image.svg
   :loading: embed
   :width: 20
   :height: 2em
   :align: left
   :class: a
   :alt: An image

.. image:: image.png
   :scale: 50
";

fuzz_target!(|data: &[u8]| {
    let Ok(doc) = rstx::parse(SRC, &rstx::ParseOptions::default()) else {
        return;
    };
    let mut opts = rstx::html::HtmlOptions::default();
    opts.safe = false;
    let _ = rstx::html::parts_with(&doc, &opts, Some(&Image(data)));
});
