//! Making text comparable for search.

use unicode_normalization::{is_nfc, UnicodeNormalization as _};

/// `s` in one Unicode form (NFC) and lower case. Used for file names.
pub fn fold_name(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    if is_nfc(s) {
        return s.to_lowercase();
    }
    s.nfc().collect::<String>().to_lowercase()
}

/// `s` prepared for searching: like [`fold_name`], and `ß` becomes `ss`.
pub fn fold(s: &str) -> String {
    let folded = fold_name(s);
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

    #[test]
    fn file_names_keep_sharp_s_apart() {
        assert_ne!(fold_name("Straße"), fold_name("Strasse"));
    }
}
