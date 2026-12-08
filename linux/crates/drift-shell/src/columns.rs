//! Columns as the engine counts them (UTF-16 units) and as Pango counts
//! them (bytes of UTF-8). Every place the shell hands one to the other
//! goes through here.

/// The byte offset in `text` of UTF-16 column `column`. A column inside
/// a character (the second half of a surrogate pair) is the character's
/// start; a column past the end is the end.
#[must_use]
pub fn byte_of_column(text: &str, column: u32) -> usize {
    let mut units = 0u32;
    for (index, character) in text.char_indices() {
        let width = character.len_utf16() as u32;
        if units + width > column {
            return index;
        }
        units += width;
    }
    text.len()
}

/// The UTF-16 column of byte offset `byte` in `text`. A byte inside a
/// character counts as that character's start.
#[must_use]
pub fn column_of_byte(text: &str, byte: usize) -> u32 {
    let mut units = 0u32;
    for (index, character) in text.char_indices() {
        if index + character.len_utf8() > byte {
            return units;
        }
        units += character.len_utf16() as u32;
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_one_to_one() {
        assert_eq!(byte_of_column("hello", 3), 3);
        assert_eq!(column_of_byte("hello", 3), 3);
    }

    #[test]
    fn wide_characters_count_by_utf16() {
        // é is 2 bytes and 1 unit; 😀 is 4 bytes and 2 units.
        let text = "é😀x";
        assert_eq!(byte_of_column(text, 1), 2);
        assert_eq!(byte_of_column(text, 3), 6);
        assert_eq!(column_of_byte(text, 6), 3);
        assert_eq!(column_of_byte(text, 2), 1);
    }

    #[test]
    fn inside_a_character_is_its_start() {
        let text = "a😀b";
        assert_eq!(byte_of_column(text, 2), 1);
        assert_eq!(column_of_byte(text, 3), 1);
    }

    #[test]
    fn past_the_end_is_the_end() {
        assert_eq!(byte_of_column("ab", 9), 2);
        assert_eq!(column_of_byte("ab", 9), 2);
    }
}
