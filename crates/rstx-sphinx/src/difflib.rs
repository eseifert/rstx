// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2001-2026 Python Software Foundation
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND PSF-2.0

//! Python's `difflib.unified_diff` with its `SequenceMatcher` (without
//! junk, with the `autojunk` heuristic), as `literalinclude`'s `diff`
//! option uses it.
//!
//! Lines are compared as integers: each distinct line gets a number first,
//! so the matcher never compares or hashes text again, and the lengths of
//! matches are kept in arrays instead of dictionaries. `SequenceMatcher`
//! can take time quadratic in the number of lines; the matcher counts its
//! steps and gives up after a fixed number of them (a fraction of a
//! second), which the difference of two versions of a file of 100,000
//! lines with changes every 500 lines takes a tenth of.

use rstx_core::hash::HashMap;

/// The steps of the matcher allowed: lines of `a` and the matches with
/// lines of `b` looked at.
const MAX_STEPS: usize = 100_000_000;

/// The matcher ran out of its step budget.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TooCostly;

/// `unified_diff(a, b, fromfile, tofile)` with the default three lines of
/// context and `\n` line ends, as the list of its lines.
pub(crate) fn unified_diff(
    a: &[String],
    b: &[String],
    fromfile: &str,
    tofile: &str,
) -> Result<Vec<String>, TooCostly> {
    let mut out = Vec::new();
    for (index, group) in grouped_opcodes(a, b, 3)?.iter().enumerate() {
        if index == 0 {
            out.push(format!("--- {fromfile}\n"));
            out.push(format!("+++ {tofile}\n"));
        }
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        out.push(format!(
            "@@ -{} +{} @@\n",
            format_range(first.i1, last.i2),
            format_range(first.j1, last.j2)
        ));
        for op in group {
            let old = a.get(op.i1..op.i2).unwrap_or_default();
            let new = b.get(op.j1..op.j2).unwrap_or_default();
            if op.tag == Tag::Equal {
                out.extend(old.iter().map(|line| format!(" {line}")));
                continue;
            }
            if matches!(op.tag, Tag::Replace | Tag::Delete) {
                out.extend(old.iter().map(|line| format!("-{line}")));
            }
            if matches!(op.tag, Tag::Replace | Tag::Insert) {
                out.extend(new.iter().map(|line| format!("+{line}")));
            }
        }
    }
    Ok(out)
}

/// `_format_range_unified`: a range of lines in the "ed" format.
fn format_range(start: usize, stop: usize) -> String {
    let beginning = start + 1;
    match stop - start {
        1 => beginning.to_string(),
        0 => format!("{},0", beginning - 1),
        length => format!("{beginning},{length}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    Replace,
    Delete,
    Insert,
    Equal,
}

/// An opcode: how `a[i1..i2]` becomes `b[j1..j2]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opcode {
    tag: Tag,
    i1: usize,
    i2: usize,
    j1: usize,
    j2: usize,
}

impl Opcode {
    fn new(tag: Tag, i1: usize, i2: usize, j1: usize, j2: usize) -> Self {
        Opcode {
            tag,
            i1,
            i2,
            j1,
            j2,
        }
    }
}

/// `get_grouped_opcodes(n)`: the opcodes in groups with up to `n` lines of
/// context.
fn grouped_opcodes(a: &[String], b: &[String], n: usize) -> Result<Vec<Vec<Opcode>>, TooCostly> {
    let mut codes = Matcher::new(a, b).opcodes()?;
    if codes.is_empty() {
        codes.push(Opcode::new(Tag::Equal, 0, 1, 0, 1));
    }
    if let Some(first) = codes.first_mut().filter(|c| c.tag == Tag::Equal) {
        first.i1 = first.i1.max(first.i2.saturating_sub(n));
        first.j1 = first.j1.max(first.j2.saturating_sub(n));
    }
    if let Some(last) = codes.last_mut().filter(|c| c.tag == Tag::Equal) {
        last.i2 = last.i2.min(last.i1 + n);
        last.j2 = last.j2.min(last.j1 + n);
    }
    let mut groups = Vec::new();
    let mut group = Vec::new();
    for mut code in codes {
        if code.tag == Tag::Equal && code.i2 - code.i1 > 2 * n {
            group.push(Opcode::new(
                Tag::Equal,
                code.i1,
                code.i2.min(code.i1 + n),
                code.j1,
                code.j2.min(code.j1 + n),
            ));
            groups.push(std::mem::take(&mut group));
            code.i1 = code.i1.max(code.i2.saturating_sub(n));
            code.j1 = code.j1.max(code.j2.saturating_sub(n));
        }
        group.push(code);
    }
    let only_equal = group.len() == 1 && group.first().is_some_and(|c| c.tag == Tag::Equal);
    if !group.is_empty() && !only_equal {
        groups.push(group);
    }
    Ok(groups)
}

/// A matching block: `a[i..i + size]` equals `b[j..j + size]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Match {
    i: usize,
    j: usize,
    size: usize,
}

/// `SequenceMatcher(None, a, b)`, over the numbers of the lines.
struct Matcher {
    a: Vec<u32>,
    b: Vec<u32>,
    /// For each line number, the indices in `b` where it occurs, unless it
    /// is popular (`b2j`).
    b2j: Vec<Vec<usize>>,
    /// The lengths of the matches that end before `b[j]` (at index `j`)
    /// and at the current line of `a` (`newj2len`) or the previous one
    /// (`j2len`), and the indices set, for clearing them.
    j2len: Lengths,
    newj2len: Lengths,
    /// The steps left.
    budget: usize,
}

/// Lengths of matches by index into `b`, mostly zero.
struct Lengths {
    lengths: Vec<usize>,
    set: Vec<usize>,
}

impl Lengths {
    fn new(len: usize) -> Self {
        Lengths {
            lengths: vec![0; len],
            set: Vec::new(),
        }
    }

    fn get(&self, index: usize) -> usize {
        self.lengths.get(index).copied().unwrap_or(0)
    }

    fn set(&mut self, index: usize, length: usize) {
        if let Some(slot) = self.lengths.get_mut(index) {
            *slot = length;
            self.set.push(index);
        }
    }

    /// Sets all lengths to zero.
    fn clear(&mut self) {
        for index in self.set.drain(..) {
            if let Some(slot) = self.lengths.get_mut(index) {
                *slot = 0;
            }
        }
    }
}

impl Matcher {
    /// `__init__` with `__chain_b`.
    fn new<'a>(a: &'a [String], b: &'a [String]) -> Self {
        let mut numbers: HashMap<&'a str, u32> = HashMap::default();
        let mut number = |line: &'a str| {
            let next = u32::try_from(numbers.len()).unwrap_or(u32::MAX);
            *numbers.entry(line).or_insert(next)
        };
        let b: Vec<u32> = b.iter().map(|line| number(line)).collect();
        let a: Vec<u32> = a.iter().map(|line| number(line)).collect();
        let mut b2j = vec![Vec::new(); numbers.len()];
        for (j, &line) in b.iter().enumerate() {
            if let Some(indices) = b2j.get_mut(line as usize) {
                indices.push(j);
            }
        }
        // The `autojunk` heuristic: lines that make up more than 1% of a
        // long `b` are not looked up.
        if b.len() >= 200 {
            let ntest = b.len() / 100 + 1;
            for indices in &mut b2j {
                if indices.len() > ntest {
                    indices.clear();
                }
            }
        }
        let len = b.len() + 1;
        Matcher {
            a,
            b,
            b2j,
            j2len: Lengths::new(len),
            newj2len: Lengths::new(len),
            budget: MAX_STEPS,
        }
    }

    /// Takes `n` steps from the budget.
    fn step(&mut self, n: usize) -> Result<(), TooCostly> {
        self.budget = self.budget.checked_sub(n).ok_or(TooCostly)?;
        Ok(())
    }

    /// `find_longest_match(alo, ahi, blo, bhi)`: the longest matching
    /// block in the ranges, the earliest in `a`, then in `b`.
    fn find_longest_match(
        &mut self,
        alo: usize,
        ahi: usize,
        blo: usize,
        bhi: usize,
    ) -> Result<Match, TooCostly> {
        let (mut best_i, mut best_j, mut best_size) = (alo, blo, 0);
        let Matcher {
            a,
            b2j,
            j2len,
            newj2len,
            budget,
            ..
        } = self;
        for i in alo..ahi {
            let line = a.get(i).copied().unwrap_or_default();
            let indices = b2j.get(line as usize).map_or(&[][..], Vec::as_slice);
            // The indices are sorted: skip those before `blo` at once.
            let start = indices.partition_point(|&j| j < blo);
            let indices = indices.get(start..).unwrap_or_default();
            let mut steps = 1;
            for &j in indices {
                if j >= bhi {
                    break;
                }
                steps += 1;
                let k = j2len.get(j) + 1;
                newj2len.set(j + 1, k);
                if k > best_size {
                    (best_i, best_j, best_size) = (i + 1 - k, j + 1 - k, k);
                }
            }
            std::mem::swap(j2len, newj2len);
            newj2len.clear();
            if let Some(left) = budget.checked_sub(steps) {
                *budget = left;
            } else {
                j2len.clear();
                return Err(TooCostly);
            }
        }
        j2len.clear();
        // Extend the match over equal lines that are popular (no line is
        // junk, so the extensions over junk do nothing).
        let (a, b) = (&self.a, &self.b);
        let equal = |i: usize, j: usize| a.get(i).is_some_and(|x| b.get(j) == Some(x));
        while best_i > alo && best_j > blo && equal(best_i - 1, best_j - 1) {
            (best_i, best_j, best_size) = (best_i - 1, best_j - 1, best_size + 1);
        }
        while best_i + best_size < ahi
            && best_j + best_size < bhi
            && equal(best_i + best_size, best_j + best_size)
        {
            best_size += 1;
        }
        self.step(best_size)?;
        Ok(Match {
            i: best_i,
            j: best_j,
            size: best_size,
        })
    }

    /// `get_matching_blocks`: the matching blocks in order, adjacent ones
    /// joined, with the empty block at the ends of both sequences last.
    fn matching_blocks(&mut self) -> Result<Vec<Match>, TooCostly> {
        let (la, lb) = (self.a.len(), self.b.len());
        let mut queue = vec![(0, la, 0, lb)];
        let mut blocks = Vec::new();
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let m = self.find_longest_match(alo, ahi, blo, bhi)?;
            if m.size > 0 {
                blocks.push(m);
                if alo < m.i && blo < m.j {
                    queue.push((alo, m.i, blo, m.j));
                }
                if m.i + m.size < ahi && m.j + m.size < bhi {
                    queue.push((m.i + m.size, ahi, m.j + m.size, bhi));
                }
            }
        }
        blocks.sort_unstable();
        let mut joined = Vec::new();
        let mut current = Match {
            i: 0,
            j: 0,
            size: 0,
        };
        for m in blocks {
            if current.i + current.size == m.i && current.j + current.size == m.j {
                current.size += m.size;
            } else {
                if current.size > 0 {
                    joined.push(current);
                }
                current = m;
            }
        }
        if current.size > 0 {
            joined.push(current);
        }
        joined.push(Match {
            i: la,
            j: lb,
            size: 0,
        });
        Ok(joined)
    }

    /// `get_opcodes`.
    fn opcodes(&mut self) -> Result<Vec<Opcode>, TooCostly> {
        let (mut i, mut j) = (0, 0);
        let mut answer = Vec::new();
        for m in self.matching_blocks()? {
            let tag = if i < m.i && j < m.j {
                Some(Tag::Replace)
            } else if i < m.i {
                Some(Tag::Delete)
            } else if j < m.j {
                Some(Tag::Insert)
            } else {
                None
            };
            if let Some(tag) = tag {
                answer.push(Opcode::new(tag, i, m.i, j, m.j));
            }
            (i, j) = (m.i + m.size, m.j + m.size);
            if m.size > 0 {
                answer.push(Opcode::new(Tag::Equal, m.i, i, m.j, j));
            }
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.split_inclusive('\n').map(str::to_owned).collect()
    }

    fn diff(a: &str, b: &str) -> String {
        unified_diff(&lines(a), &lines(b), "a", "b")
            .map(|lines| lines.concat())
            .unwrap_or_default()
    }

    // The expected output is Python's:
    // ''.join(difflib.unified_diff(a.splitlines(True), b.splitlines(True), 'a', 'b')).

    #[test]
    fn diffs_as_python() {
        assert_eq!(diff("x\ny\n", "x\ny\n"), "");
        assert_eq!(diff("", "x\n"), "--- a\n+++ b\n@@ -0,0 +1 @@\n+x\n");
        assert_eq!(diff("x\n", ""), "--- a\n+++ b\n@@ -1 +0,0 @@\n-x\n");
        assert_eq!(
            diff("one\ntwo\nthree\nfour\n", "zero\none\ntree\nfour\n"),
            "--- a\n+++ b\n@@ -1,4 +1,4 @@\n+zero\n one\n-two\n-three\n+tree\n four\n"
        );
        let a: String = (1..=20).map(|n| n.to_string() + "\n").collect();
        let b = a.replace("3\n", "three\n").replace("\n17\n", "\n17\n17b\n");
        assert_eq!(
            diff(&a, &b),
            "--- a\n+++ b\n@@ -1,6 +1,6 @@\n 1\n 2\n-3\n+three\n 4\n 5\n 6\n\
             @@ -10,11 +10,12 @@\n 10\n 11\n 12\n-13\n+1three\n 14\n 15\n 16\n 17\n+17b\n \
             18\n 19\n 20\n"
        );
        // A last line without a line end runs into the next.
        assert_eq!(
            diff("a\nb", "a\nc"),
            "--- a\n+++ b\n@@ -1,2 +1,2 @@\n a\n-b+c"
        );
    }

    #[test]
    fn treats_popular_lines_as_python() {
        // 300 lines, a third of them empty (popular), with changes.
        let a: String = (0..300)
            .map(|n| {
                if n % 3 == 0 {
                    "\n".to_owned()
                } else {
                    format!("{n}\n")
                }
            })
            .collect();
        let b = a
            .replace("\n100\n", "\n")
            .replace("\n200\n", "\n200\n\n201b\n");
        assert_eq!(
            diff(&a, &b),
            "--- a\n+++ b\n@@ -98,7 +98,6 @@\n 97\n 98\n \n-100\n 101\n \n 103\n\
             @@ -200,6 +199,8 @@\n 199\n 200\n \n+201b\n+\n 202\n 203\n \n"
        );
    }

    #[test]
    fn gives_up_on_costly_input() {
        // Every line of `a` matches each of `b`, which is short enough for
        // none of them to be popular.
        let a = vec!["x\n".to_owned(); 2_000];
        let b = vec!["x\n".to_owned(); 199];
        let mut matcher = Matcher::new(&a, &b);
        matcher.budget = 100_000;
        assert_eq!(matcher.opcodes(), Err(TooCostly));
    }
}
