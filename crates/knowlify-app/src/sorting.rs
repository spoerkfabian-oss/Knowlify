//! The order of the notes on the tiles.

use std::cmp::Reverse;

use crate::worker::Listed;

/// An order the user can choose. Known to this computer only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sorting {
    /// The note changed last comes first.
    #[default]
    Newest,
    /// The note changed last comes last.
    Oldest,
    /// From A to Z.
    Title,
}

impl Sorting {
    /// All of them, with their names.
    pub const ALL: [(&str, Sorting); 3] = [
        ("Newest first", Sorting::Newest),
        ("Oldest first", Sorting::Oldest),
        ("By name", Sorting::Title),
    ];

    /// What [`Sorting::word`] wrote; something else is the usual order.
    pub fn read(word: &str) -> Self {
        let all = Self::ALL.iter().map(|(_, sorting)| *sorting);
        let mut it = all.filter(|sorting| sorting.word() == word.trim());
        it.next().unwrap_or_default()
    }

    /// As it is remembered for the next start.
    pub fn word(self) -> &'static str {
        match self {
            Sorting::Newest => "newest",
            Sorting::Oldest => "oldest",
            Sorting::Title => "title",
        }
    }

    /// Puts `notes` in this order.
    pub fn sort(self, notes: &mut [Listed]) {
        let time = |note: &Listed| note.stamp.and_then(|stamp| stamp.modified);
        match self {
            Sorting::Newest => notes.sort_by_key(|note| Reverse(time(note))),
            Sorting::Oldest => notes.sort_by_key(time),
            Sorting::Title => notes.sort_by_cached_key(|note| letters(note.path.title())),
        }
    }
}

/// The title as it is compared: large letters and umlauts stand with their small and plain ones.
fn letters(title: &str) -> String {
    let mut letters = String::new();
    for letter in title.chars().flat_map(char::to_lowercase) {
        match letter {
            'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' => letters.push('a'),
            'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' => letters.push('o'),
            'ü' | 'ú' | 'ù' | 'û' => letters.push('u'),
            'é' | 'è' | 'ê' | 'ë' => letters.push('e'),
            'í' | 'ì' | 'î' | 'ï' => letters.push('i'),
            'ç' => letters.push('c'),
            'ñ' => letters.push('n'),
            'ß' => letters.push_str("ss"),
            letter => letters.push(letter),
        }
    }
    letters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_sorted_like_in_a_phone_book() {
        let mut titles = ["Zoo", "Île", "ärger", "Arm", "über", "Uhr", "Öl"];
        titles.sort_by_cached_key(|title| letters(title));
        assert_eq!(titles, ["ärger", "Arm", "Île", "Öl", "über", "Uhr", "Zoo"]);
    }

    #[test]
    fn the_order_is_remembered() {
        for (_, sorting) in Sorting::ALL {
            assert_eq!(Sorting::read(&format!("{}\n", sorting.word())), sorting);
        }
        assert_eq!(Sorting::read("?"), Sorting::Newest);
    }
}
