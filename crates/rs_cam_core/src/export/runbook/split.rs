//! One program per tool segment, cut from the emitted program text.
//!
//! Each part keeps the header lines of the program (the modal reset and the
//! work offset), then its own change block (`M5`, the message, `M6`, the
//! spindle start), its moves up to the next change block, then `M5` and
//! `M30`. The program builder retracts to the top of the program before
//! each change block (`push_retract_to_program_max_z`), so each part ends
//! at that height. The split reads the text; it does not re-emit.

use super::{RunBookData, ToolStart};

/// One split program.
#[derive(Debug, Clone)]
pub struct SplitFile {
    /// The file name, for example `job_b_T3.nc`.
    pub name: String,
    pub gcode: String,
}

/// The first word of a line, upper case, with no comment.
fn word(line: &str) -> String {
    line.split(['(', ';'])
        .next()
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
}

fn is_m6(line: &str) -> bool {
    let w = word(line);
    w == "M6" || w == "M06"
}

fn is_pause(line: &str) -> bool {
    let w = word(line);
    w == "M0" || w == "M00"
}

/// The line index where the block of the M6 or M0 at `at` starts: the
/// `M5` before it, with the message lines between.
fn block_start(lines: &[&str], at: usize) -> usize {
    let mut i = at;
    while i > 0 {
        let prev = lines.get(i - 1).copied().unwrap_or("");
        let w = word(prev);
        if w == "M5" || w == "M05" {
            return i - 1;
        }
        // A message or a comment line belongs to the block.
        if w.is_empty() {
            i -= 1;
            continue;
        }
        break;
    }
    at
}

/// Cut `gcode` into one program per tool segment of `data`.
///
/// A segment that changes the tool starts at its change block (`M5`, the
/// message, `M6`, `M3`). A segment that keeps the tool across a setup
/// starts after the setup pause (`M0`), at the spindle start the program
/// writes there. A part ends at the next part start, or at the setup pause
/// block before it.
///
/// # Errors
/// The sentence the page prints when the program does not have one M6 per
/// tool change and one M0 per setup change (a post with no M6 writes a
/// pause in place of the change).
pub(super) fn split_by_tool(
    gcode: &str,
    data: &RunBookData,
    program_file: &str,
) -> Result<Vec<SplitFile>, String> {
    // (letter, tool number, start, setup index, ordinal of the setup among
    // the setups with a segment).
    let mut segments: Vec<(char, Option<u32>, ToolStart, usize, usize)> = Vec::new();
    let mut ordinal = 0usize;
    for (si, setup) in data.setups.iter().enumerate() {
        if setup.segments.is_empty() {
            continue;
        }
        for seg in &setup.segments {
            segments.push((seg.letter, seg.tool_number, seg.start, si, ordinal));
        }
        ordinal += 1;
    }
    if segments.is_empty() {
        return Err("The program has no tool segment.".to_owned());
    }
    let lines: Vec<&str> = gcode.lines().collect();
    let m6: Vec<usize> = (0..lines.len())
        .filter(|i| lines.get(*i).is_some_and(|l| is_m6(l)))
        .collect();
    let m0: Vec<usize> = (0..lines.len())
        .filter(|i| lines.get(*i).is_some_and(|l| is_pause(l)))
        .collect();
    let changes = segments.iter().filter(|s| s.2 != ToolStart::Kept).count();
    let pauses = ordinal.saturating_sub(1);
    if m6.len() != changes || m0.len() != pauses {
        return Err(format!(
            "The program has {} M6 lines for {changes} tool changes and {} M0 lines for {pauses} \
             setup changes, so it does not split at each tool change (a post with no M6 writes \
             a pause). The split files are not written.",
            m6.len(),
            m0.len(),
        ));
    }
    let pause_starts: Vec<usize> = m0.iter().map(|i| block_start(&lines, *i)).collect();
    let mut next_m6 = m6.iter();
    let mut starts: Vec<usize> = Vec::with_capacity(segments.len());
    for seg in &segments {
        let start = match seg.2 {
            ToolStart::First | ToolStart::Change => {
                block_start(&lines, next_m6.next().copied().unwrap_or(lines.len()))
            }
            // The pause before setup `ordinal` is pause `ordinal - 1`.
            ToolStart::Kept => seg
                .4
                .checked_sub(1)
                .and_then(|k| m0.get(k))
                .map_or(lines.len(), |i| i + 1),
        };
        starts.push(start);
    }
    let header_end = starts.first().copied().unwrap_or(0);
    let header: Vec<&str> = lines.get(..header_end).unwrap_or(&[]).to_vec();
    let stem = program_file
        .rsplit_once('.')
        .map_or(program_file, |(stem, _)| stem);
    let ext = program_file.rsplit_once('.').map_or("nc", |(_, ext)| ext);
    let mut files = Vec::with_capacity(segments.len());
    for (k, (letter, number, _, si, _)) in segments.iter().enumerate() {
        let from = starts.get(k).copied().unwrap_or(lines.len());
        let next = starts.get(k + 1).copied().unwrap_or(lines.len());
        // Stop at a setup pause block between this part and the next.
        let to = pause_starts
            .iter()
            .copied()
            .find(|p| *p >= from && *p < next)
            .unwrap_or(next);
        let body: Vec<&str> = lines
            .get(from..to)
            .unwrap_or(&[])
            .iter()
            .copied()
            .filter(|l| {
                let w = word(l);
                // Each part takes one end below.
                w != "M30" && w != "M2" && w != "M02"
            })
            .collect();
        let mut text = String::new();
        for l in &header {
            text.push_str(l);
            text.push('\n');
        }
        if starts_kept(&segments, k) {
            // This part has no tool change: the tool of the part before
            // stays in the spindle. Say so where the sender shows it.
            let tool = number.map_or_else(|| "the tool".to_owned(), |n| format!("T{n}"));
            text.push_str(&format!(
                "(MSG,No tool change: {tool} stays in the spindle)\n"
            ));
        }
        for l in &body {
            text.push_str(l);
            text.push('\n');
        }
        let last_word = body.iter().rev().map(|l| word(l)).find(|w| !w.is_empty());
        if last_word.as_deref() != Some("M5") && last_word.as_deref() != Some("M05") {
            text.push_str("M5\n");
        }
        text.push_str("M30\n");
        let setup_tag = data
            .setups
            .get(*si)
            .map(|s| sanitize(&s.name))
            .unwrap_or_default();
        let tool_tag = number.map_or_else(|| "T".to_owned(), |n| format!("T{n}"));
        let name = if ordinal > 1 {
            format!("{stem}_{setup_tag}_{letter}_{tool_tag}.{ext}")
        } else {
            format!("{stem}_{letter}_{tool_tag}.{ext}")
        };
        files.push(SplitFile { name, gcode: text });
    }
    Ok(files)
}

/// The part `k` keeps the tool of the part before.
fn starts_kept(segments: &[(char, Option<u32>, ToolStart, usize, usize)], k: usize) -> bool {
    segments.get(k).is_some_and(|s| s.2 == ToolStart::Kept)
}

/// A file-name part: letters, digits, `-` and `_`; the rest becomes `_`.
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::{block_start, is_m6};

    #[test]
    fn a_change_block_starts_at_its_m5() {
        let lines = vec![
            "G0 Z36.000",
            "M5",
            "(MSG,TOOL CHANGE: 6 mm [T1])",
            "M6 T1",
            "M3 S12000",
        ];
        assert!(is_m6("M6 T1"));
        assert!(!is_m6("(M6 in a comment)"));
        assert_eq!(block_start(&lines, 3), 1);
    }
}
