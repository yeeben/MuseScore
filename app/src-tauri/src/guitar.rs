//! The guitar view of the Chords screen: chord shapes for the chord on show and for each chord of
//! the progression, and the progression written as tab.
//!
//! The shapes come from [`muse_theory::guitar`]; this module spells them for the key and puts
//! them in the form the screen draws: one entry a string, low E first, with its fret, finger,
//! note and chord tone, and the MIDI notes to play.

use muse_theory::guitar::{self, GuitarShape};
use muse_theory::{Chord, Key};
use serde::Serialize;

use crate::chords::{ChordRef, ChordsError};

/// One string of a shape, as the screen draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StringView {
    /// The fret pressed: 0 for open, `None` when the string is not played.
    pub fret: Option<u8>,
    /// The finger, 1 to 4, for a fretted string.
    pub finger: Option<u8>,
    /// The note it sounds, spelled for the chord, such as `F♯`.
    pub note: Option<String>,
    /// Which chord tone it is, such as `3` or `♭7`.
    pub degree: Option<String>,
}

/// The first finger laid across several strings, counting strings from 0 for the low E.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BarreView {
    pub fret: u8,
    pub from: usize,
    pub to: usize,
}

/// A way to play a chord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShapeView {
    /// The six strings, low E first.
    pub strings: Vec<StringView>,
    pub barre: Option<BarreView>,
    /// "Open position", "Barre at fret 3" or "Fret 5".
    pub label: String,
    /// The shape as chord charts write it, low E first, such as `x32010`.
    pub diagram: String,
    /// The fret at the top of a five-fret chord box: 1 when the shape fits in the first five
    /// frets, or else its lowest fret.
    pub first_fret: u8,
    /// The notes sounded, lowest string first, as MIDI numbers.
    pub midi: Vec<u8>,
}

/// A chord's shapes and the one chosen to play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuitarChord {
    /// The chord symbol, spelled for the key.
    pub symbol: String,
    /// Shapes from the bottom of the neck up; empty when the chord has none.
    pub shapes: Vec<ShapeView>,
    /// Which shape to play: the first for the chord on show, and for the progression the one
    /// that keeps the hand moving least.
    pub chosen: Option<usize>,
}

/// Everything the guitar view shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuitarView {
    /// The chord on show, when there is one.
    pub current: Option<GuitarChord>,
    /// Each chord of the progression.
    pub progression: Vec<GuitarChord>,
    /// The progression as tab, four chords a line: each line is the chord symbols and then the
    /// six strings, high e first.
    pub tab: Vec<Vec<String>>,
}

fn shape_view(shape: &GuitarShape) -> ShapeView {
    let lowest = shape.lowest_fret();
    ShapeView {
        strings: shape
            .strings
            .iter()
            .map(|string| StringView {
                fret: string.fret,
                finger: string.finger,
                note: string.note.map(|note| note.to_string()),
                degree: string.degree.map(|degree| degree.label()),
            })
            .collect(),
        barre: shape.barre.map(|barre| BarreView {
            fret: barre.fret,
            from: barre.from,
            to: barre.to,
        }),
        label: shape.label(),
        diagram: shape.diagram(),
        first_fret: if shape.highest_fret() <= 5 { 1 } else { lowest },
        midi: shape.pitches().iter().map(|pitch| pitch.midi()).collect(),
    }
}

/// Shapes for the chord on show and the progression in a key, with the progression's tab.
pub fn guitar_chords(
    key: &str,
    current: Option<&ChordRef>,
    progression: &[ChordRef],
) -> Result<GuitarView, ChordsError> {
    let key: Key = key.parse()?;
    let current = current
        .map(|stored| -> Result<GuitarChord, ChordsError> {
            let chord = stored.chord(Some(&key))?;
            let shapes: Vec<ShapeView> = guitar::guitar_shapes(&chord)
                .iter()
                .map(shape_view)
                .collect();
            let chosen = (!shapes.is_empty()).then_some(0);
            Ok(GuitarChord {
                symbol: chord.symbol(),
                shapes,
                chosen,
            })
        })
        .transpose()?;
    let chords = progression
        .iter()
        .map(|stored| stored.chord(Some(&key)))
        .collect::<Result<Vec<Chord>, ChordsError>>()?;
    let chosen = guitar::progression_shapes(&chords);
    let tab = guitar::tab(
        &chords
            .iter()
            .zip(&chosen)
            .map(|(chord, (shapes, index))| {
                (chord.symbol(), index.map(|index| shapes[index].frets()))
            })
            .collect::<Vec<_>>(),
    );
    let progression = chords
        .iter()
        .zip(chosen)
        .map(|(chord, (shapes, index))| GuitarChord {
            symbol: chord.symbol(),
            shapes: shapes.iter().map(shape_view).collect(),
            chosen: index,
        })
        .collect();
    Ok(GuitarView {
        current,
        progression,
        tab,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(symbol: &str) -> ChordRef {
        ChordRef::of(&symbol.parse::<Chord>().unwrap())
    }

    #[test]
    fn the_chord_on_show_starts_with_its_open_shape() {
        let view = guitar_chords("C major", Some(&stored("C")), &[]).unwrap();
        let current = view.current.unwrap();
        assert_eq!(current.symbol, "C");
        assert_eq!(current.chosen, Some(0));
        let open = &current.shapes[0];
        assert_eq!(open.diagram, "x32010");
        assert_eq!(open.first_fret, 1);
        assert_eq!(open.midi, [48, 52, 55, 60, 64]);
        assert_eq!(open.strings[1].note.as_deref(), Some("C"));
        assert_eq!(open.strings[1].finger, Some(3));
        assert_eq!(open.strings[2].degree.as_deref(), Some("3"));
        assert_eq!(open.strings[0].fret, None);
        assert!(view.progression.is_empty());
        assert!(view.tab.is_empty());
    }

    #[test]
    fn a_high_shape_shows_its_own_frets() {
        let view = guitar_chords("C major", Some(&stored("F")), &[]).unwrap();
        let high = view
            .current
            .unwrap()
            .shapes
            .into_iter()
            .find(|shape| shape.diagram == "x8(10)(10)(10)8")
            .unwrap();
        assert_eq!(high.first_fret, 8);
        assert_eq!(high.label, "Barre at fret 8");
    }

    #[test]
    fn the_progression_is_spelled_for_the_key_and_written_as_tab() {
        let chords = [stored("Gm7"), stored("C7"), stored("Fmaj7")];
        let view = guitar_chords("F major", None, &chords).unwrap();
        assert!(view.current.is_none());
        let symbols: Vec<&str> = view
            .progression
            .iter()
            .map(|chord| chord.symbol.as_str())
            .collect();
        assert_eq!(symbols, ["Gm7", "C7", "Fmaj7"]);
        assert!(view.progression.iter().all(|chord| chord.chosen.is_some()));
        assert_eq!(view.tab.len(), 1);
        assert_eq!(view.tab[0].len(), 7);
        assert!(view.tab[0][0].contains("Gm7"));
        assert!(view.tab[0][1].starts_with("e|"));
        assert!(view.tab[0][6].starts_with("E|"));
    }

    #[test]
    fn a_bad_key_is_refused() {
        assert!(guitar_chords("H major", None, &[]).is_err());
    }
}
