// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The docstrings of Sphinx's napoleon tests, and what napoleon makes of
//! them (`tests/corpus/napoleon/cases.json`, from
//! `scripts/gen_napoleon_cases.py`).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use rstx_docstring::{CustomSection, DocstringOptions, DocstringStyle};
use serde_json::Value;

/// The options of a case: its style, `what`, `name` and napoleon settings.
fn options(case: &Value) -> DocstringOptions {
    let mut options = DocstringOptions::default();
    options.style = match case["style"].as_str().unwrap() {
        "numpy" => DocstringStyle::Numpy,
        _ => DocstringStyle::Google,
    };
    case["what"].as_str().unwrap().clone_into(&mut options.what);
    case["name"].as_str().unwrap().clone_into(&mut options.name);
    for (key, value) in case["config"].as_object().unwrap() {
        let flag = value.as_bool().unwrap_or(false);
        match key.as_str() {
            "napoleon_use_admonition_for_examples" => options.use_admonition_for_examples = flag,
            "napoleon_use_admonition_for_notes" => options.use_admonition_for_notes = flag,
            "napoleon_use_admonition_for_references" => {
                options.use_admonition_for_references = flag;
            }
            "napoleon_use_ivar" => options.use_ivar = flag,
            "napoleon_use_param" => options.use_param = flag,
            "napoleon_use_rtype" => options.use_rtype = flag,
            "napoleon_use_keyword" => options.use_keyword = flag,
            "napoleon_preprocess_types" => options.preprocess_types = flag,
            "napoleon_type_aliases" => {
                options.type_aliases = value
                    .as_object()
                    .map(|aliases| {
                        aliases
                            .iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "napoleon_custom_sections" => {
                options.custom_sections = value
                    .as_array()
                    .map(|sections| {
                        sections
                            .iter()
                            .map(|s| match s {
                                Value::Array(pair) => CustomSection::Alias(
                                    pair[0].as_str().unwrap().to_owned(),
                                    pair[1].as_str().unwrap().to_owned(),
                                ),
                                other => CustomSection::Generic(other.as_str().unwrap().to_owned()),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            other => unreachable!("unknown setting {other}"),
        }
    }
    options
}

#[test]
fn napoleon_cases() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/napoleon/cases.json"
    );
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut failures = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let actual = match &case["input"] {
            Value::Array(lines) => {
                let lines: Vec<String> = lines
                    .iter()
                    .map(|l| l.as_str().unwrap().to_owned())
                    .collect();
                rstx_docstring::napoleon_lines(&lines, &options(case))
            }
            input => rstx_docstring::napoleon(input.as_str().unwrap(), &options(case)),
        };
        let expected = case["output"].as_str().unwrap();
        if actual != expected {
            failures.push(format!(
                "case {i} ({}, {}):\n--- input\n{}\n--- expected\n{expected}\n--- actual\n{actual}\n",
                case["style"], case["config"], case["input"]
            ));
        }
    }
    println!(
        "napoleon: {}/{} cases pass",
        cases.len() - failures.len(),
        cases.len()
    );
    assert_eq!(failures, [] as [String; 0], "{}", failures.join("\n"));
}
