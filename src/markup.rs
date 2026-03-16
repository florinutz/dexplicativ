/// Parsed segments of dexonline markup text.
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Plain(String),
    Bold(String),
    Italic(String),
    Abbrev(String),
}

/// Parse dexonline markup into segments.
///
/// Markup conventions:
/// - `@text@` → bold
/// - `$text$` → italic
/// - `#text#` → abbreviation (colored differently)
///
/// Unmatched delimiters are treated as plain text.
pub fn parse(input: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut plain = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if matches!(ch, '@' | '$' | '#') {
            // Look for matching closing delimiter
            if let Some(end) = find_closing(&chars, i + 1, ch) {
                if !plain.is_empty() {
                    segments.push(Segment::Plain(std::mem::take(&mut plain)));
                }
                let inner: String = chars[i + 1..end].iter().collect();
                let segment = match ch {
                    '@' => Segment::Bold(inner),
                    '$' => Segment::Italic(inner),
                    '#' => Segment::Abbrev(inner),
                    _ => unreachable!(),
                };
                segments.push(segment);
                i = end + 1;
                continue;
            }
        }
        plain.push(ch);
        i += 1;
    }

    if !plain.is_empty() {
        segments.push(Segment::Plain(plain));
    }

    segments
}

fn find_closing(chars: &[char], start: usize, delimiter: char) -> Option<usize> {
    (start..chars.len()).find(|&i| chars[i] == delimiter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text() {
        assert_eq!(
            parse("hello world"),
            vec![Segment::Plain("hello world".into())]
        );
    }

    #[test]
    fn bold_markup() {
        assert_eq!(
            parse("a @bold@ word"),
            vec![
                Segment::Plain("a ".into()),
                Segment::Bold("bold".into()),
                Segment::Plain(" word".into()),
            ]
        );
    }

    #[test]
    fn italic_markup() {
        assert_eq!(
            parse("an $italic$ word"),
            vec![
                Segment::Plain("an ".into()),
                Segment::Italic("italic".into()),
                Segment::Plain(" word".into()),
            ]
        );
    }

    #[test]
    fn abbrev_markup() {
        assert_eq!(
            parse("see #adj.#"),
            vec![
                Segment::Plain("see ".into()),
                Segment::Abbrev("adj.".into()),
            ]
        );
    }

    #[test]
    fn mixed_markup() {
        assert_eq!(
            parse("@bold@ and $italic$ and #abbr#"),
            vec![
                Segment::Bold("bold".into()),
                Segment::Plain(" and ".into()),
                Segment::Italic("italic".into()),
                Segment::Plain(" and ".into()),
                Segment::Abbrev("abbr".into()),
            ]
        );
    }

    #[test]
    fn unmatched_delimiter_is_plain() {
        assert_eq!(
            parse("price is 5$"),
            vec![Segment::Plain("price is 5$".into())]
        );
    }

    #[test]
    fn empty_input() {
        assert_eq!(parse(""), Vec::<Segment>::new());
    }

    #[test]
    fn adjacent_markup() {
        // @bold@@italic@ — the middle @@ acts as close-then-open for the same delimiter
        assert_eq!(
            parse("@bold@@italic@"),
            vec![Segment::Bold("bold".into()), Segment::Bold("italic".into()),]
        );
        // Different delimiters adjacent
        assert_eq!(
            parse("@bold@$italic$"),
            vec![
                Segment::Bold("bold".into()),
                Segment::Italic("italic".into()),
            ]
        );
    }
}
