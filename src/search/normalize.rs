/// Normalize Romanian diacritics to ASCII for search.
///
/// Folds: ș/Ș→s/S, ț/Ț→t/T, ă/Ă→a/A, â/Â→a/A, î/Î→i/I
/// Also normalizes cedilla forms (ş/ţ) to comma-below (ș/ț) first.
pub fn to_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'ș' | 'ş' => out.push('s'),
            'Ș' | 'Ş' => out.push('S'),
            'ț' | 'ţ' => out.push('t'),
            'Ț' | 'Ţ' => out.push('T'),
            'ă' => out.push('a'),
            'Ă' => out.push('A'),
            'â' => out.push('a'),
            'Â' => out.push('A'),
            'î' => out.push('i'),
            'Î' => out.push('I'),
            // Strip dexonline stress markers
            '\'' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Normalize cedilla diacritics to comma-below (correct Romanian forms).
///
/// ş (U+015F) → ș (U+0219)
/// ţ (U+0163) → ț (U+021B)
pub fn fix_cedilla(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'ş' => out.push('ș'),
            'Ş' => out.push('Ș'),
            'ţ' => out.push('ț'),
            'Ţ' => out.push('Ț'),
            _ => out.push(ch),
        }
    }
    out
}

/// Check if a string contains any Romanian diacritics.
pub fn has_diacritics(input: &str) -> bool {
    input.chars().any(|ch| {
        matches!(
            ch,
            'ș' | 'Ș' | 'ş' | 'Ş' | 'ț' | 'Ț' | 'ţ' | 'Ţ' | 'ă' | 'Ă' | 'â' | 'Â' | 'î' | 'Î'
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_folding() {
        assert_eq!(to_ascii("știință"), "stiinta");
        assert_eq!(to_ascii("casă"), "casa");
        assert_eq!(to_ascii("fântână"), "fantana");
        assert_eq!(to_ascii("împărțire"), "impartire");
    }

    #[test]
    fn cedilla_normalization() {
        assert_eq!(fix_cedilla("ştiinţă"), "știință");
        assert_eq!(fix_cedilla("Şcoală"), "Școală");
    }

    #[test]
    fn plain_ascii_unchanged() {
        assert_eq!(to_ascii("hello"), "hello");
        assert_eq!(fix_cedilla("hello"), "hello");
    }

    #[test]
    fn has_diacritics_check() {
        assert!(has_diacritics("casă"));
        assert!(has_diacritics("știință"));
        assert!(!has_diacritics("casa"));
        assert!(!has_diacritics("stiinta"));
    }

    #[test]
    fn mixed_text() {
        assert_eq!(
            to_ascii("Dicționar al limbii române"),
            "Dictionar al limbii romane"
        );
    }
}
