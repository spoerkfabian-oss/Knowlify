//! Making text comparable for search.

use unicode_normalization::{is_nfc, UnicodeNormalization as _};

/// `s` prepared for searching: one Unicode form (NFC), lower case, and `ß` becomes `ss`.
pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let folded = if is_nfc(s) {
        s.to_lowercase()
    } else {
        s.nfc().collect::<String>().to_lowercase()
    };
    if folded.contains('ß') {
        folded.replace('ß', "ss")
    } else {
        folded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_umlauts_and_sharp_s_are_folded() {
        assert_eq!(fold("Büro"), "büro");
        assert_eq!(fold("Bu\u{308}RO"), "büro");
        assert_eq!(fold("STRASSE"), fold("Straße"));
        assert_ne!(fold("schon"), fold("schön"));
    }
}
