use std::ops::Range;

fn position(source: &str, line: usize, column: usize) -> Option<usize> {
    if line == 0 || column == 0 {
        return None;
    }

    let (mut current_line, mut current_column) = (1, 1);
    let mut characters = source.char_indices().peekable();
    while let Some((byte, character)) = characters.next() {
        if (current_line, current_column) == (line, column) {
            return Some(byte);
        }
        if character == '\n' || character == '\r' {
            if character == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
                characters.next();
            }
            current_line += 1;
            current_column = 1;
        } else {
            current_column += 1;
        }
    }
    ((current_line, current_column) == (line, column)).then_some(source.len())
}

fn select(source: &str, ranges: Vec<Range<usize>>, target: usize) -> Option<Range<usize>> {
    if let Some(range) = ranges.iter().find(|range| range.contains(&target)) {
        return Some(range.clone());
    }
    if let Some(range) = ranges.iter().find(|range| range.end == target) {
        return Some(range.clone());
    }
    if let Some(range) = ranges
        .iter()
        .find(|range| range.start > target && !source[target..range.start].contains(['\n', '\r']))
    {
        return Some(range.clone());
    }
    ranges
        .iter()
        .rev()
        .find(|range| range.end < target && !source[range.end..target].contains(['\n', '\r']))
        .cloned()
}

/// Returns the byte range of a statement at a one-based source position.
/// The native lexer handles comments, doubled quotes and universal line endings.
pub fn statement_range(source: &str, line: usize, column: usize) -> Option<Range<usize>> {
    use crate::syntax::lexer::{TokenKind, lex_for_editor};
    let target = position(source, line, column)?;
    let mut ranges = Vec::new();
    let mut start = None;
    let mut end = 0;
    let (mut parentheses, mut brackets, mut braces) = (0usize, 0usize, 0usize);
    for token in lex_for_editor(source) {
        match token.kind {
            TokenKind::Eof => break,
            TokenKind::Newline => {
                if parentheses == 0
                    && brackets == 0
                    && braces == 0
                    && let Some(start) = start.take()
                {
                    ranges.push(start..end);
                }
                continue;
            }
            _ => {}
        }
        start.get_or_insert(token.range.start);
        end = token.range.end;
        match token.kind {
            TokenKind::Symbol('(') => parentheses += 1,
            TokenKind::Symbol(')') => parentheses = parentheses.saturating_sub(1),
            TokenKind::Symbol('[') => brackets += 1,
            TokenKind::Symbol(']') => brackets = brackets.saturating_sub(1),
            TokenKind::Symbol('{') => braces += 1,
            TokenKind::Symbol('}') => braces = braces.saturating_sub(1),
            _ => {}
        }
    }
    if parentheses != 0 || brackets != 0 || braces != 0 {
        return None;
    }
    if let Some(start) = start {
        ranges.push(start..end);
    }
    select(source, ranges, target)
}
