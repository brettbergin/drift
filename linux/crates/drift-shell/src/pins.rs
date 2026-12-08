//! Pins: text that stays picked out in every document, each in a color of
//! its own, eight at once (the Mac's `pin`, `unpin` and `pins` in
//! Sources/DriftCore/SearchDisplay.swift, and its chips in PinBarView).
//! The engine keeps them as highlight slots 1 to 8 (`highlight.set`,
//! `highlight.list`); this reads its list and says which slot a pin takes.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How many pins there can be: the slots after slot 0, which is what a
/// window is looking for.
pub const SLOTS: u8 = 8;

/// The most of a pin's text its chip shows.
pub const CHIP_LONGEST: usize = 20;

/// What a pin picks out: as the find bar and the search panel ask for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    /// What to look for.
    pub pattern: String,
    /// Whether `pattern` is a regular expression.
    #[serde(default)]
    pub regex: bool,
    /// Whether capitals matter.
    #[serde(default)]
    pub case_sensitive: bool,
    /// Whether only whole words match.
    #[serde(default)]
    pub whole_word: bool,
}

impl Query {
    /// Text as it is written: what a selection pins.
    #[must_use]
    pub fn text(pattern: &str) -> Self {
        Self {
            pattern: pattern.to_owned(),
            case_sensitive: true,
            ..Self::default()
        }
    }

    /// Read from what the find bar or the search panel asks with
    /// (`pattern`, `regex`, `case_sensitive`, `whole_word`).
    #[must_use]
    pub fn from_args(args: &Value) -> Option<Self> {
        let query: Self = serde_json::from_value(args.clone()).ok()?;
        (!query.pattern.is_empty()).then_some(query)
    }

    /// The arguments of `highlight.set` for this in `slot`.
    #[must_use]
    pub fn args(&self, slot: u8) -> Value {
        json!({
            "slot": slot,
            "pattern": self.pattern,
            "regex": self.regex,
            "case_sensitive": self.case_sensitive,
            "whole_word": self.whole_word,
        })
    }
}

/// One pin: its slot, from 1, and what it picks out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// Which highlight slot, from 1 to [`SLOTS`].
    pub slot: u8,
    /// What it picks out.
    pub query: Query,
}

/// The pins in `highlight.list`'s answer, by slot. What a window is
/// looking for (slot 0) is not a pin.
#[must_use]
pub fn read(answer: &Value) -> Vec<Pin> {
    let mut pins: Vec<Pin> = answer
        .get("highlights")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|highlight| {
            let slot = u8::try_from(highlight.get("slot")?.as_u64()?).ok()?;
            ((1..=SLOTS).contains(&slot)).then_some(())?;
            Some(Pin {
                slot,
                query: Query::from_args(highlight)?,
            })
        })
        .collect();
    pins.sort_by_key(|pin| pin.slot);
    pins
}

/// The slot pinning `query` takes: the one it has if it is pinned already,
/// or else the first free. `None` with nothing to pin, and when every
/// slot is taken.
#[must_use]
pub fn slot_for(pins: &[Pin], query: &Query) -> Option<u8> {
    if query.pattern.is_empty() {
        return None;
    }
    if let Some(had) = pins.iter().find(|pin| pin.query == *query) {
        return Some(had.slot);
    }
    (1..=SLOTS).find(|slot| pins.iter().all(|pin| pin.slot != *slot))
}

/// What a pin's chip says: its text, cut after [`CHIP_LONGEST`]
/// characters, on one line.
#[must_use]
pub fn chip_text(pattern: &str) -> String {
    let flat = pattern.replace(['\n', '\r', '\t'], " ");
    if flat.chars().count() > CHIP_LONGEST {
        let cut: String = flat.chars().take(CHIP_LONGEST).collect();
        format!("{cut}...")
    } else {
        flat
    }
}

/// Which of the theme's sixteen colors a pin in `slot` is drawn on: the
/// editor's color for its marks (`MARK_FOUND + slot`, one of the six
/// after black).
#[must_use]
pub fn palette_index(slot: u8) -> usize {
    usize::from((1 + slot) % 6) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_read_by_slot_and_slot_zero_is_not_one() {
        let answer = json!({"highlights": [
            {"slot": 0, "pattern": "looked", "regex": false, "case_sensitive": false, "whole_word": false},
            {"slot": 3, "pattern": "b", "regex": true, "case_sensitive": false, "whole_word": false},
            {"slot": 1, "pattern": "a", "regex": false, "case_sensitive": true, "whole_word": true},
            {"slot": 9, "pattern": "c"},
        ]});
        let pins = read(&answer);
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0].slot, 1);
        assert!(pins[0].query.whole_word);
        assert_eq!(pins[1].query.pattern, "b");
        assert!(pins[1].query.regex);
    }

    #[test]
    fn a_pin_takes_the_first_free_slot_or_the_one_it_has() {
        let a = Query::text("a");
        let pins = vec![
            Pin {
                slot: 1,
                query: a.clone(),
            },
            Pin {
                slot: 3,
                query: Query::text("c"),
            },
        ];
        assert_eq!(slot_for(&pins, &a), Some(1));
        assert_eq!(slot_for(&pins, &Query::text("new")), Some(2));
        assert_eq!(slot_for(&pins, &Query::text("")), None);
        let full: Vec<Pin> = (1..=SLOTS)
            .map(|slot| Pin {
                slot,
                query: Query::text(&slot.to_string()),
            })
            .collect();
        assert_eq!(slot_for(&full, &Query::text("x")), None);
    }

    #[test]
    fn a_chip_shows_twenty_characters_on_one_line() {
        assert_eq!(chip_text("short"), "short");
        assert_eq!(
            chip_text("abcdefghijklmnopqrstuvwxyz"),
            "abcdefghijklmnopqrst..."
        );
        assert_eq!(chip_text("a\nb"), "a b");
    }

    #[test]
    fn a_query_needs_a_pattern() {
        assert_eq!(Query::from_args(&json!({"pattern": ""})), None);
        let query = Query::from_args(&json!({"pattern": "x", "regex": true})).unwrap();
        assert!(query.regex && !query.case_sensitive);
        assert_eq!(query.args(2)["slot"], 2);
    }
}
