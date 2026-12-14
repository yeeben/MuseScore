//! Writing a score as MusicXML, the file format the Verovio engraver draws from.
//!
//! The file is a `score-partwise` document with one part on a treble staff, at twelve
//! divisions to the quarter note, so a duration in the file is a length in ticks.
//!
//! Engraving programs do not work everything out for themselves, so the writer decides:
//!
//! - **Spelling.** Each pitch gets a letter, accidental and octave in the written key (see
//!   the `spell` module), and an accidental sign is printed when the note differs from what
//!   the key signature and the bar so far have set up for that line or space.
//! - **Beams.** Notes shorter than a quarter note are beamed together when they lie in the
//!   same beat. Rests break beams.
//! - **Triplets.** Triplet values are marked as three in the time of two and bracketed in
//!   groups that fill a beat.
//! - **Chord symbols** become `harmony` elements. The printed text is given in full on the
//!   chord's kind; alterations are listed as well, hidden, for programs that play chords.
//!
//! The score is stored at sounding pitch. Notes, key signature and chord symbols are moved
//! to the reading instrument's key here and nowhere else.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Write;

use muse_theory::{Accidental, Chord, Instrument, Key, Letter, Mode, NoteName, Pitch, Quality};

use crate::model::{Bar, Item, ItemKind, Score};
use crate::spell::{octave_of, spell};
use crate::values::{notated, TICKS_PER_BEAT};

impl Score {
    /// The score as a MusicXML document, written for an instrument.
    ///
    /// [`Instrument::Concert`] writes what sounds. For a transposing instrument the notes,
    /// the key signature and the chord symbols are all moved together: a tune sounding in
    /// E♭ major is written for the alto saxophone in C major, a major sixth higher.
    pub fn to_musicxml(&self, instrument: Instrument) -> String {
        let written_key = instrument.written_key(&self.key);
        let names = self.spellings(instrument, &written_key);
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(
            "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \
             \"http://www.musicxml.org/dtds/partwise.dtd\">\n",
        );
        xml.push_str("<score-partwise version=\"4.0\">\n");
        if !self.title.trim().is_empty() {
            let _ = writeln!(
                xml,
                "  <work><work-title>{}</work-title></work>",
                escape(self.title.trim())
            );
        }
        xml.push_str("  <part-list>\n    <score-part id=\"P1\">\n");
        xml.push_str("      <part-name print-object=\"no\">Melody</part-name>\n");
        xml.push_str("    </score-part>\n  </part-list>\n  <part id=\"P1\">\n");
        for (index, bar) in self.bars.iter().enumerate() {
            let _ = writeln!(xml, "    <measure number=\"{}\">", index + 1);
            if index == 0 {
                self.write_opening(&mut xml, instrument, &written_key);
            }
            write_bar(&mut xml, bar, &names[index], instrument, &written_key);
            if index + 1 == self.bars.len() {
                xml.push_str("      <barline location=\"right\">\n");
                xml.push_str("        <bar-style>light-heavy</bar-style>\n      </barline>\n");
            }
            xml.push_str("    </measure>\n");
        }
        xml.push_str("  </part>\n</score-partwise>\n");
        xml
    }

    /// What stands at the start of bar 1: key, time, clef, tempo and the swing marking.
    pub(crate) fn write_opening(
        &self,
        xml: &mut String,
        instrument: Instrument,
        written_key: &Key,
    ) {
        xml.push_str("      <attributes>\n");
        let _ = writeln!(xml, "        <divisions>{TICKS_PER_BEAT}</divisions>");
        let mode = match written_key.mode() {
            Mode::Major => "major",
            Mode::Minor => "minor",
        };
        let _ = writeln!(
            xml,
            "        <key><fifths>{}</fifths><mode>{mode}</mode></key>",
            written_key.signature()
        );
        let _ = writeln!(
            xml,
            "        <time><beats>{}</beats><beat-type>4</beat-type></time>",
            self.beats_per_bar
        );
        xml.push_str("        <clef><sign>G</sign><line>2</line></clef>\n");
        let interval = instrument.written_above_sounding();
        if interval.semitones() != 0 {
            // How far below the written note the sound is, for programs that play the part.
            let _ = writeln!(
                xml,
                "        <transpose><diatonic>{}</diatonic><chromatic>{}</chromatic></transpose>",
                -interval.steps(),
                -interval.semitones()
            );
        }
        xml.push_str("      </attributes>\n");

        let tempo = self.tempo_bpm.round().clamp(1.0, 999.0);
        xml.push_str("      <direction placement=\"above\">\n        <direction-type>\n");
        let _ = writeln!(
            xml,
            "          <metronome><beat-unit>quarter</beat-unit><per-minute>{tempo}</per-minute></metronome>"
        );
        xml.push_str("        </direction-type>\n");
        let _ = writeln!(xml, "        <sound tempo=\"{tempo}\"/>");
        xml.push_str("      </direction>\n");
        if self.swing {
            xml.push_str("      <direction placement=\"above\">\n");
            xml.push_str("        <direction-type><words>Swing</words></direction-type>\n");
            xml.push_str("      </direction>\n");
        }
    }

    /// The written pitch and name of every note in the score, bar by bar. Rests have none.
    fn spellings(&self, instrument: Instrument, written_key: &Key) -> Vec<Vec<Option<Written>>> {
        // The written pitch of each note as the reader meets them, so that a note can be
        // spelled by where the melody goes next.
        let line: Vec<Pitch> = self
            .bars
            .iter()
            .flat_map(|bar| &bar.items)
            .filter_map(|item| match item.kind {
                ItemKind::Note { pitch, .. } => Some(written_pitch(instrument, pitch)),
                ItemKind::Rest { .. } => None,
            })
            .collect();

        let mut names = Vec::with_capacity(self.bars.len());
        let mut at = 0;
        let mut carried: Option<Written> = None;
        for bar in &self.bars {
            // A pitch keeps one spelling for the length of a bar.
            let mut in_this_bar: HashMap<u8, NoteName> = HashMap::new();
            let mut bar_names = Vec::with_capacity(bar.items.len());
            for item in &bar.items {
                let ItemKind::Note {
                    tied_from_previous, ..
                } = item.kind
                else {
                    bar_names.push(None);
                    continue;
                };
                let pitch = line[at];
                // A piece tied to the one before it is the same note, so the same name, and
                // the name then holds for the rest of the bar it has been carried into.
                let name = match carried.filter(|_| tied_from_previous) {
                    Some(before) => *in_this_bar.entry(pitch.midi()).or_insert(before.name),
                    None => *in_this_bar.entry(pitch.midi()).or_insert_with(|| {
                        let next = line[at + 1..]
                            .iter()
                            .find(|&&later| later != pitch)
                            .map_or(Ordering::Equal, |later| later.cmp(&pitch));
                        spell(written_key, pitch, next)
                    }),
                };
                let written = Written { pitch, name };
                carried = Some(written);
                bar_names.push(Some(written));
                at += 1;
            }
            names.push(bar_names);
        }
        names
    }
}

/// A note as it is written: which key of the piano and under what name.
#[derive(Debug, Clone, Copy)]
struct Written {
    pitch: Pitch,
    name: NoteName,
}

/// The pitch to write for a sounding pitch. A note that would be written above the top of
/// the keyboard is brought down by octaves, which no real melody needs.
fn written_pitch(instrument: Instrument, sounding: Pitch) -> Pitch {
    let up = instrument.written_above_sounding().semitones();
    (0..=3)
        .find_map(|octaves| sounding.transposed(up - 12 * octaves))
        .unwrap_or(sounding)
}

fn write_bar(
    xml: &mut String,
    bar: &Bar,
    names: &[Option<Written>],
    instrument: Instrument,
    written_key: &Key,
) {
    let beams = beams(&bar.items);
    let tuplets = tuplets(&bar.items);
    // What each line or space is set to: the key signature to begin with, then whatever
    // accidentals the bar has shown so far.
    let signature: HashMap<Letter, i8> = written_key
        .signature_notes()
        .into_iter()
        .map(|note| (note.letter, note.accidental.semitones()))
        .collect();
    let mut shown: HashMap<(Letter, i32), i8> = HashMap::new();

    for (index, item) in bar.items.iter().enumerate() {
        for symbol in &bar.chords {
            if symbol.tick >= item.tick && symbol.tick < item.tick + item.ticks {
                let chord = instrument.written_chord(&symbol.chord, Some(written_key));
                write_harmony(xml, &chord, symbol.tick - item.tick);
            }
        }

        xml.push_str("      <note>\n");
        let mut accidental = None;
        match (item.kind, names.get(index).copied().flatten()) {
            (ItemKind::Rest { whole_bar: true }, _) => {
                xml.push_str("        <rest measure=\"yes\"/>\n")
            }
            (
                ItemKind::Note {
                    tied_from_previous, ..
                },
                Some(written),
            ) => {
                let name = written.name;
                let octave = octave_of(written.pitch, name);
                let alter = name.accidental.semitones();
                xml.push_str("        <pitch>");
                let _ = write!(xml, "<step>{}</step>", name.letter.as_char());
                if alter != 0 {
                    let _ = write!(xml, "<alter>{alter}</alter>");
                }
                let _ = writeln!(xml, "<octave>{octave}</octave></pitch>");
                // A note tied from before needs no sign of its own, and sets nothing up for
                // the notes after it if it has come over a bar line.
                if !tied_from_previous {
                    let expected = shown
                        .get(&(name.letter, octave))
                        .or_else(|| signature.get(&name.letter))
                        .copied()
                        .unwrap_or(0);
                    if alter != expected {
                        accidental = Some(accidental_name(name.accidental));
                    }
                    shown.insert((name.letter, octave), alter);
                }
            }
            _ => xml.push_str("        <rest/>\n"),
        }
        let _ = writeln!(xml, "        <duration>{}</duration>", item.ticks);

        let (tie_stop, tie_start) = match item.kind {
            ItemKind::Note {
                tied_from_previous,
                tied_to_next,
                ..
            } => (tied_from_previous, tied_to_next),
            ItemKind::Rest { .. } => (false, false),
        };
        if tie_stop {
            xml.push_str("        <tie type=\"stop\"/>\n");
        }
        if tie_start {
            xml.push_str("        <tie type=\"start\"/>\n");
        }
        xml.push_str("        <voice>1</voice>\n");

        let whole_bar = matches!(item.kind, ItemKind::Rest { whole_bar: true });
        let value = notated(item.ticks).filter(|_| !whole_bar);
        if let Some(value) = value {
            let _ = writeln!(xml, "        <type>{}</type>", value.shape);
            if value.dotted {
                xml.push_str("        <dot/>\n");
            }
        }
        if let Some(sign) = accidental {
            let _ = writeln!(xml, "        <accidental>{sign}</accidental>");
        }
        if value.is_some_and(|value| value.triplet) {
            xml.push_str(
                "        <time-modification><actual-notes>3</actual-notes>\
                 <normal-notes>2</normal-notes></time-modification>\n",
            );
        }
        for (level, state) in beams[index].iter().enumerate() {
            if let Some(state) = state {
                let _ = writeln!(xml, "        <beam number=\"{}\">{state}</beam>", level + 1);
            }
        }

        let (tuplet_start, tuplet_stop) = tuplets[index];
        if tie_stop || tie_start || tuplet_start || tuplet_stop {
            xml.push_str("        <notations>");
            if tie_stop {
                xml.push_str("<tied type=\"stop\"/>");
            }
            if tie_start {
                xml.push_str("<tied type=\"start\"/>");
            }
            if tuplet_start {
                xml.push_str("<tuplet type=\"start\" number=\"1\"/>");
            }
            if tuplet_stop {
                xml.push_str("<tuplet type=\"stop\" number=\"1\"/>");
            }
            xml.push_str("</notations>\n");
        }
        xml.push_str("      </note>\n");
    }
}

/// The MusicXML name of an accidental sign.
fn accidental_name(accidental: Accidental) -> &'static str {
    match accidental {
        Accidental::DoubleFlat => "flat-flat",
        Accidental::Flat => "flat",
        Accidental::Natural => "natural",
        Accidental::Sharp => "sharp",
        Accidental::DoubleSharp => "double-sharp",
    }
}

/// The beams on each item of a bar, one entry for each of three beam levels: the eighth-note
/// beam, the sixteenth-note beam and the thirty-second-note beam.
///
/// Notes shorter than a quarter note are beamed with their neighbours in the same beat. A
/// note on its own keeps its flag and gets no beam.
fn beams(items: &[Item]) -> Vec<[Option<&'static str>; 3]> {
    let levels = |item: &Item| -> u8 {
        match item.kind {
            ItemKind::Note { .. } => notated(item.ticks).map_or(0, |value| value.beams),
            ItemKind::Rest { .. } => 0,
        }
    };
    let mut beams = vec![[None; 3]; items.len()];
    let mut start = 0;
    while start < items.len() {
        // A group: notes with flags, one after another, in one beat.
        let beat = items[start].tick / TICKS_PER_BEAT;
        let mut end = start;
        while end < items.len()
            && levels(&items[end]) > 0
            && items[end].tick / TICKS_PER_BEAT == beat
        {
            end += 1;
        }
        if end - start >= 2 {
            for index in start..end {
                for level in 1..=levels(&items[index]) {
                    let joins = |other: usize| levels(&items[other]) >= level;
                    let before = index > start && joins(index - 1);
                    let after = index + 1 < end && joins(index + 1);
                    beams[index][usize::from(level - 1)] = Some(match (before, after) {
                        (false, true) => "begin",
                        (true, true) => "continue",
                        (true, false) => "end",
                        // A short note among longer ones: a stub towards its neighbour.
                        (false, false) if index == start => "forward hook",
                        (false, false) => "backward hook",
                    });
                }
            }
        }
        start = end.max(start + 1);
    }
    beams
}

/// For each item of a bar, whether a triplet bracket starts on it and whether one stops on
/// it. Triplet values that follow one another are bracketed together until they fill whole
/// beats.
fn tuplets(items: &[Item]) -> Vec<(bool, bool)> {
    let is_triplet = |item: &Item| {
        !matches!(item.kind, ItemKind::Rest { whole_bar: true })
            && notated(item.ticks).is_some_and(|value| value.triplet)
    };
    let mut marks = vec![(false, false); items.len()];
    let mut filled = 0;
    for (index, item) in items.iter().enumerate() {
        if !is_triplet(item) {
            continue;
        }
        if filled == 0 {
            marks[index].0 = true;
        }
        filled += item.ticks;
        let last_of_run = items.get(index + 1).is_none_or(|next| !is_triplet(next));
        if filled % TICKS_PER_BEAT == 0 || last_of_run {
            marks[index].1 = true;
            filled = 0;
        }
    }
    marks
}

/// Writes a chord symbol. `offset` is how far into the note that follows it stands, in ticks.
pub(crate) fn write_harmony(xml: &mut String, chord: &Chord, offset: u32) {
    let (kind, degrees) = harmony_kind(chord.quality());
    xml.push_str("      <harmony>\n        <root>");
    let root = chord.root();
    let _ = write!(xml, "<root-step>{}</root-step>", root.letter.as_char());
    if root.accidental != Accidental::Natural {
        let _ = write!(
            xml,
            "<root-alter>{}</root-alter>",
            root.accidental.semitones()
        );
    }
    xml.push_str("</root>\n");
    let _ = writeln!(
        xml,
        "        <kind text=\"{}\">{kind}</kind>",
        escape(chord.quality().suffix())
    );
    if let Some(bass) = chord.bass() {
        xml.push_str("        <bass>");
        let _ = write!(xml, "<bass-step>{}</bass-step>", bass.letter.as_char());
        if bass.accidental != Accidental::Natural {
            let _ = write!(
                xml,
                "<bass-alter>{}</bass-alter>",
                bass.accidental.semitones()
            );
        }
        xml.push_str("</bass>\n");
    }
    for (value, alter, change) in degrees {
        // The kind's text already prints the whole symbol, so the degrees are not printed.
        let _ = writeln!(
            xml,
            "        <degree print-object=\"no\"><degree-value>{value}</degree-value>\
             <degree-alter>{alter}</degree-alter><degree-type>{change}</degree-type></degree>"
        );
    }
    if offset > 0 {
        let _ = writeln!(xml, "        <offset>{offset}</offset>");
    }
    xml.push_str("      </harmony>\n");
}

/// The MusicXML kind of a chord quality, and the notes added to or altered in that kind as
/// (degree, semitones up or down, `add` or `alter`).
fn harmony_kind(quality: Quality) -> (&'static str, &'static [(u8, i8, &'static str)]) {
    match quality {
        Quality::Major => ("major", &[]),
        Quality::Minor => ("minor", &[]),
        Quality::Diminished => ("diminished", &[]),
        Quality::Augmented => ("augmented", &[]),
        Quality::Sus2 => ("suspended-second", &[]),
        Quality::Sus4 => ("suspended-fourth", &[]),
        Quality::Sixth => ("major-sixth", &[]),
        Quality::MinorSixth => ("minor-sixth", &[]),
        Quality::SixNine => ("major-sixth", &[(9, 0, "add")]),
        Quality::Dominant7 => ("dominant", &[]),
        Quality::Major7 => ("major-seventh", &[]),
        Quality::Minor7 => ("minor-seventh", &[]),
        Quality::HalfDiminished7 => ("half-diminished", &[]),
        Quality::Diminished7 => ("diminished-seventh", &[]),
        Quality::MinorMajor7 => ("major-minor", &[]),
        Quality::Dominant7Sus4 => ("suspended-fourth", &[(7, 0, "add")]),
        Quality::Dominant7Sharp5 => ("augmented-seventh", &[]),
        Quality::Dominant7Flat5 => ("dominant", &[(5, -1, "alter")]),
        Quality::Dominant9 => ("dominant-ninth", &[]),
        Quality::Major9 => ("major-ninth", &[]),
        Quality::Minor9 => ("minor-ninth", &[]),
        Quality::Dominant9Sus4 => ("suspended-fourth", &[(7, 0, "add"), (9, 0, "add")]),
        Quality::Dominant11 => ("dominant-11th", &[]),
        Quality::Minor11 => ("minor-11th", &[]),
        Quality::Dominant13 => ("dominant-13th", &[]),
        Quality::Major13 => ("major-13th", &[]),
        Quality::Minor13 => ("minor-13th", &[]),
        Quality::Dominant7Flat9 => ("dominant", &[(9, -1, "add")]),
        Quality::Dominant7Sharp9 => ("dominant", &[(9, 1, "add")]),
        Quality::Dominant7Sharp11 => ("dominant", &[(11, 1, "add")]),
        Quality::Dominant7Flat13 => ("dominant", &[(13, -1, "add")]),
        Quality::Dominant7Sharp9Flat13 => ("dominant", &[(9, 1, "add"), (13, -1, "add")]),
        Quality::Dominant7Flat9Flat13 => ("dominant", &[(9, -1, "add"), (13, -1, "add")]),
        Quality::Dominant13Flat9 => ("dominant-13th", &[(9, -1, "alter")]),
        Quality::Add9 => ("major", &[(9, 0, "add")]),
        Quality::MinorAdd9 => ("minor", &[(9, 0, "add")]),
        Quality::Major7Sharp11 => ("major-seventh", &[(11, 1, "add")]),
    }
}

/// Text made safe to put inside an XML element or attribute.
pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            // Control characters are not allowed in XML at all.
            other if other.is_control() && !matches!(other, '\n' | '\t') => {}
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MelodyNote, ScoreSettings};

    fn note(tick: u32, ticks: u32, midi: i32) -> MelodyNote {
        MelodyNote {
            tick,
            ticks,
            pitch: Pitch::new(midi).unwrap(),
        }
    }

    fn key(text: &str) -> Key {
        text.parse().unwrap()
    }

    fn score_in(key_name: &str, notes: &[MelodyNote]) -> Score {
        let settings = ScoreSettings {
            title: "Test".to_string(),
            key: Some(key(key_name)),
            ..ScoreSettings::default()
        };
        Score::from_melody(notes, &settings)
    }

    /// The text inside the first `<name>…</name>` of some XML.
    fn inside<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
        let open = format!("<{name}>");
        let start = xml.find(&open)? + open.len();
        let end = xml[start..].find(&format!("</{name}>"))? + start;
        Some(&xml[start..end])
    }

    /// Every `<note>` of a document, as its inner XML.
    fn notes_of(xml: &str) -> Vec<&str> {
        xml.split("<note>")
            .skip(1)
            .filter_map(|rest| rest.split("</note>").next())
            .collect()
    }

    /// The notes as text: `E♭5` style names with `r` for rests, then `/` and the duration,
    /// with the accidental sign shown in brackets when one is printed.
    fn line(xml: &str) -> String {
        notes_of(xml)
            .iter()
            .map(|note| {
                let duration = inside(note, "duration").unwrap_or("?");
                let Some(step) = inside(note, "step") else {
                    return format!("r/{duration}");
                };
                let alter = match inside(note, "alter") {
                    Some("-1") => "♭",
                    Some("1") => "♯",
                    Some(other) => other,
                    None => "",
                };
                let octave = inside(note, "octave").unwrap_or("?");
                let sign = inside(note, "accidental")
                    .map(|sign| format!("[{sign}]"))
                    .unwrap_or_default();
                format!("{step}{alter}{octave}/{duration}{sign}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Checks that every tag opened is closed, in order, and that there is one root.
    fn assert_well_formed(xml: &str) {
        let mut open: Vec<&str> = Vec::new();
        let mut roots = 0;
        let mut rest = xml;
        while let Some(start) = rest.find('<') {
            let text = &rest[..start];
            assert!(!text.contains('>'), "a stray '>' in {text:?}");
            assert!(
                !text.contains('&')
                    || text.split('&').skip(1).all(|part| {
                        ["amp;", "lt;", "gt;", "quot;", "apos;"]
                            .iter()
                            .any(|entity| part.starts_with(entity))
                    }),
                "an unescaped '&' in {text:?}"
            );
            let end = rest[start..].find('>').expect("a tag that never closes") + start;
            let tag = &rest[start + 1..end];
            rest = &rest[end + 1..];
            if tag.starts_with('?') || tag.starts_with('!') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                assert_eq!(open.pop(), Some(name), "closed out of order");
                continue;
            }
            let name = tag.split([' ', '/']).next().unwrap_or("");
            assert!(!name.is_empty(), "a tag with no name");
            assert_eq!(
                tag.matches('"').count() % 2,
                0,
                "an attribute left open in <{tag}>"
            );
            if open.is_empty() {
                roots += 1;
            }
            if !tag.ends_with('/') {
                open.push(name);
            }
        }
        assert!(open.is_empty(), "left open: {open:?}");
        assert_eq!(roots, 1, "a document has one root element");
        assert!(rest.trim().is_empty());
    }

    /// The first eight bars of a swung line in E♭ major: eighth notes, a rest, a long note,
    /// a triplet, sixteenth notes and a note pushed over a bar line.
    fn phrase() -> Vec<MelodyNote> {
        vec![
            note(12, 6, 72),
            note(18, 6, 68),
            note(24, 6, 65),
            note(30, 6, 68),
            note(36, 6, 72),
            note(42, 6, 75),
            note(48, 6, 74),
            note(54, 6, 72),
            note(60, 6, 70),
            note(66, 6, 68),
            note(72, 12, 65),
            note(96, 24, 67),
            note(120, 6, 70),
            note(126, 6, 70),
            note(132, 6, 70),
            note(138, 6, 67),
            note(144, 4, 65),
            note(148, 4, 68),
            note(152, 4, 72),
            note(156, 12, 75),
            note(180, 3, 58),
            note(183, 3, 62),
            note(186, 3, 65),
            note(189, 3, 68),
            note(192, 6, 72),
            note(198, 18, 70),
            note(216, 36, 63),
        ]
    }

    #[test]
    fn the_document_has_its_headings() {
        let settings = ScoreSettings {
            title: "Blues & <Greens>".to_string(),
            tempo_bpm: 139.8,
            swing: true,
            ..ScoreSettings::default()
        };
        let xml = Score::from_melody(&phrase(), &settings).to_musicxml(Instrument::Concert);
        assert!(
            xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise")
        );
        assert!(xml.contains("<work-title>Blues &amp; &lt;Greens&gt;</work-title>"));
        assert!(xml.contains("<divisions>12</divisions>"));
        assert!(xml.contains("<key><fifths>-3</fifths><mode>major</mode></key>"));
        assert!(xml.contains("<time><beats>4</beats><beat-type>4</beat-type></time>"));
        assert!(xml.contains("<clef><sign>G</sign><line>2</line></clef>"));
        assert!(xml.contains("<beat-unit>quarter</beat-unit><per-minute>140</per-minute>"));
        assert!(xml.contains("<sound tempo=\"140\"/>"));
        assert!(xml.contains("<words>Swing</words>"));
        assert!(!xml.contains("<transpose>"));
        assert_eq!(xml.matches("<measure number=").count(), 6);
        assert_eq!(xml.matches("<bar-style>light-heavy</bar-style>").count(), 1);
        // These come once, in bar 1.
        assert_eq!(xml.matches("<attributes>").count(), 1);
        assert_well_formed(&xml);

        let plain = Score::from_melody(&phrase(), &ScoreSettings::default());
        let xml = plain.to_musicxml(Instrument::Concert);
        assert!(!xml.contains("<work>"));
        assert!(!xml.contains("Swing"));
    }

    #[test]
    fn every_bar_adds_up() {
        for beats_per_bar in [3, 4] {
            let settings = ScoreSettings {
                beats_per_bar,
                ..ScoreSettings::default()
            };
            let xml = Score::from_melody(&phrase(), &settings).to_musicxml(Instrument::AltoSax);
            let bars: Vec<&str> = xml.split("<measure ").skip(1).collect();
            assert!(bars.len() >= 6);
            for (index, bar) in bars.iter().enumerate() {
                let total: u32 = notes_of(bar)
                    .iter()
                    .map(|note| inside(note, "duration").unwrap().parse::<u32>().unwrap())
                    .sum();
                assert_eq!(total, beats_per_bar * 12, "bar {}", index + 1);
            }
            assert_well_formed(&xml);
        }
    }

    #[test]
    fn concert_pitch_writes_what_sounds() {
        let score = score_in("Eb", &[note(0, 12, 63), note(12, 12, 68), note(24, 24, 70)]);
        let xml = score.to_musicxml(Instrument::Concert);
        assert!(xml.contains("<fifths>-3</fifths>"));
        assert_eq!(line(&xml), "E♭4/12 A♭4/12 B♭4/24");
    }

    #[test]
    fn the_alto_reads_a_major_sixth_higher_in_c() {
        let score = score_in("Eb", &[note(0, 12, 63), note(12, 12, 68), note(24, 24, 70)]);
        let xml = score.to_musicxml(Instrument::AltoSax);
        assert!(xml.contains("<key><fifths>0</fifths><mode>major</mode></key>"));
        assert_eq!(line(&xml), "C5/12 F5/12 G5/24");
        assert!(
            xml.contains("<transpose><diatonic>-5</diatonic><chromatic>-9</chromatic></transpose>")
        );
        // The score itself has not moved.
        assert_eq!(score.key().to_string(), "E♭ major");
        assert!(score
            .to_musicxml(Instrument::Concert)
            .contains("<fifths>-3</fifths>"));
    }

    #[test]
    fn other_instruments_move_by_their_own_intervals() {
        let score = score_in("Eb", &[note(0, 48, 63)]);
        // Tenor: a major ninth up, in F. B♭ instruments: a major second up, also in F.
        let tenor = score.to_musicxml(Instrument::TenorSax);
        assert!(tenor.contains("<fifths>-1</fifths>"));
        assert_eq!(line(&tenor), "F5/48");
        assert_eq!(line(&score.to_musicxml(Instrument::BFlat)), "F4/48");
        assert_eq!(line(&score.to_musicxml(Instrument::BaritoneSax)), "C6/48");
    }

    #[test]
    fn accidentals_are_printed_once_in_a_bar_and_cancelled() {
        // In C: F♯ G F♯ G | F♯ G F♮ E. The sharp is shown once in each bar, and the F after
        // it in bar 2 needs a natural.
        let melody: Vec<MelodyNote> = [66, 67, 66, 67, 66, 67, 65, 64]
            .iter()
            .enumerate()
            .map(|(index, &midi)| note(index as u32 * 12, 12, midi))
            .collect();
        assert_eq!(
            line(&score_in("C", &melody).to_musicxml(Instrument::Concert)),
            "F♯4/12[sharp] G4/12 F♯4/12 G4/12 F♯4/12[sharp] G4/12 F4/12[natural] E4/12"
        );
    }

    #[test]
    fn the_key_signature_needs_no_signs_but_leaving_it_does() {
        // In E♭: A♭ needs nothing, A♮ needs a natural, and the A♭ after it a flat again.
        let score = score_in(
            "Eb",
            &[
                note(0, 12, 68),
                note(12, 12, 69),
                note(24, 12, 68),
                note(36, 12, 67),
            ],
        );
        assert_eq!(
            line(&score.to_musicxml(Instrument::Concert)),
            "A♭4/12 A4/12[natural] A♭4/12[flat] G4/12"
        );
    }

    #[test]
    fn an_accidental_holds_for_its_own_octave_only() {
        let score = score_in("C", &[note(0, 12, 66), note(12, 12, 78), note(24, 24, 79)]);
        assert_eq!(
            line(&score.to_musicxml(Instrument::Concert)),
            "F♯4/12[sharp] F♯5/12[sharp] G5/24"
        );
    }

    #[test]
    fn black_keys_are_spelled_by_where_the_melody_goes() {
        // C C♯ D going up, then D D♭ C coming down.
        let score = score_in(
            "C",
            &[
                note(0, 12, 60),
                note(12, 12, 61),
                note(24, 24, 62),
                note(48, 12, 62),
                note(60, 12, 61),
                note(72, 24, 60),
            ],
        );
        assert_eq!(
            line(&score.to_musicxml(Instrument::Concert)),
            "C4/12 C♯4/12[sharp] D4/24 D4/12 D♭4/12[flat] C4/24"
        );
    }

    #[test]
    fn a_tied_note_keeps_its_name_and_shows_its_sign_once() {
        // F♯ held from beat 4 over the bar line, then another F♯ in the new bar.
        let score = score_in(
            "C",
            &[
                note(0, 36, 67),
                note(36, 24, 66),
                note(60, 12, 66),
                note(72, 24, 67),
            ],
        );
        let xml = score.to_musicxml(Instrument::Concert);
        assert_eq!(line(&xml), "G4/36 F♯4/12[sharp] F♯4/12 F♯4/12[sharp] G4/24");
        let notes = notes_of(&xml);
        assert!(
            notes[1].contains("<tie type=\"start\"/>")
                && notes[1].contains("<tied type=\"start\"/>")
        );
        assert!(
            notes[2].contains("<tie type=\"stop\"/>") && notes[2].contains("<tied type=\"stop\"/>")
        );
        assert!(!notes[3].contains("<tie"));
    }

    #[test]
    fn a_pushed_note_is_an_eighth_tied_to_a_quarter() {
        let score = score_in("C", &[note(0, 42, 60), note(42, 18, 62)]);
        let xml = score.to_musicxml(Instrument::Concert);
        assert_eq!(line(&xml), "C4/36 C4/6 D4/6 D4/12 r/12 r/24");
        let notes = notes_of(&xml);
        assert_eq!(inside(notes[2], "type"), Some("eighth"));
        assert!(notes[2].contains("<tie type=\"start\"/>"));
        assert_eq!(inside(notes[3], "type"), Some("quarter"));
        assert!(notes[3].contains("<tie type=\"stop\"/>"));
        // The bar line falls between them.
        let second_bar = xml.split("<measure number=\"2\">").nth(1).unwrap();
        assert!(second_bar.trim_start().starts_with("<note>"));
        assert_eq!(line(second_bar), "D4/12 r/12 r/24");
    }

    #[test]
    fn note_values_have_their_shapes_and_dots() {
        let score = score_in(
            "C",
            &[
                note(0, 18, 60),
                note(18, 6, 62),
                note(24, 9, 64),
                note(33, 3, 65),
                note(36, 12, 67),
                note(48, 36, 72),
            ],
        );
        let xml = score.to_musicxml(Instrument::Concert);
        let shapes: Vec<String> = notes_of(&xml)
            .iter()
            .map(|note| {
                format!(
                    "{}{}",
                    inside(note, "type").unwrap_or("bar"),
                    if note.contains("<dot/>") { "." } else { "" }
                )
            })
            .collect();
        assert_eq!(
            shapes,
            ["quarter.", "eighth", "eighth.", "16th", "quarter", "half.", "quarter"]
        );
        // A rest that fills a bar has no shape of its own.
        let empty = score_in("C", &[note(0, 12, 60), note(96, 12, 60)]);
        let xml = empty.to_musicxml(Instrument::Concert);
        let whole = notes_of(&xml)
            .into_iter()
            .find(|note| note.contains("<rest measure=\"yes\"/>"))
            .unwrap();
        assert_eq!(inside(whole, "duration"), Some("48"));
        assert!(!whole.contains("<type>"));
    }

    #[test]
    fn a_triplet_is_marked_beamed_and_bracketed() {
        let score = score_in(
            "C",
            &[
                note(0, 4, 60),
                note(4, 4, 62),
                note(8, 4, 64),
                note(12, 36, 65),
            ],
        );
        let xml = score.to_musicxml(Instrument::Concert);
        let notes = notes_of(&xml);
        let ratio = "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>";
        for note in &notes[..3] {
            assert_eq!(inside(note, "type"), Some("eighth"));
            assert_eq!(inside(note, "duration"), Some("4"));
            assert!(note.contains(ratio));
        }
        assert!(notes[0].contains("<beam number=\"1\">begin</beam>"));
        assert!(notes[1].contains("<beam number=\"1\">continue</beam>"));
        assert!(notes[2].contains("<beam number=\"1\">end</beam>"));
        assert!(notes[0].contains("<tuplet type=\"start\" number=\"1\"/>"));
        assert!(!notes[1].contains("<tuplet"));
        assert!(notes[2].contains("<tuplet type=\"stop\" number=\"1\"/>"));
        assert!(!notes[3].contains("time-modification") && !notes[3].contains("<beam"));
    }

    #[test]
    fn two_triplets_in_a_row_get_a_bracket_each() {
        let melody: Vec<MelodyNote> = (0..6)
            .map(|index| note(index * 4, 4, 60 + index as i32))
            .collect();
        let xml = score_in("C", &melody).to_musicxml(Instrument::Concert);
        let marks: Vec<(bool, bool)> = notes_of(&xml)[..6]
            .iter()
            .map(|note| {
                (
                    note.contains("tuplet type=\"start\""),
                    note.contains("tuplet type=\"stop\""),
                )
            })
            .collect();
        assert_eq!(
            marks,
            [
                (true, false),
                (false, false),
                (false, true),
                (true, false),
                (false, false),
                (false, true)
            ]
        );
        // A triplet of a note and two rests is still one group.
        let xml =
            score_in("C", &[note(0, 4, 60), note(12, 36, 62)]).to_musicxml(Instrument::Concert);
        let notes = notes_of(&xml);
        assert_eq!(line(&xml), "C4/4 r/4 r/4 D4/36");
        assert!(
            notes[0].contains("tuplet type=\"start\"") && notes[2].contains("tuplet type=\"stop\"")
        );
        assert!(notes[1].contains("time-modification"));
    }

    #[test]
    fn sixteenth_notes_get_two_beams() {
        let melody: Vec<MelodyNote> = (0..4)
            .map(|index| note(index * 3, 3, 60 + index as i32))
            .collect();
        let xml = score_in("C", &melody).to_musicxml(Instrument::Concert);
        let notes = notes_of(&xml);
        for (note, state) in notes[..4]
            .iter()
            .zip(["begin", "continue", "continue", "end"])
        {
            assert_eq!(inside(note, "type"), Some("16th"));
            assert!(note.contains(&format!("<beam number=\"1\">{state}</beam>")));
            assert!(note.contains(&format!("<beam number=\"2\">{state}</beam>")));
            assert!(!note.contains("time-modification"));
        }
    }

    #[test]
    fn beams_stay_inside_a_beat_and_stop_at_rests() {
        // Two eighths, an eighth with a rest after it, a rest then an eighth, a quarter;
        // then a dotted eighth and a sixteenth.
        let score = score_in(
            "C",
            &[
                note(0, 6, 60),
                note(6, 6, 62),
                note(12, 6, 64),
                note(30, 6, 65),
                note(36, 12, 67),
                note(48, 9, 69),
                note(57, 3, 71),
                note(60, 36, 72),
            ],
        );
        let xml = score.to_musicxml(Instrument::Concert);
        let beams: Vec<String> = notes_of(&xml)
            .iter()
            .map(|note| {
                note.split("<beam number=\"")
                    .skip(1)
                    .map(|rest| {
                        let (level, rest) = rest.split_once("\">").unwrap();
                        format!("{level}:{}", rest.split('<').next().unwrap())
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect();
        assert_eq!(
            beams,
            [
                "1:begin",
                "1:end",
                "",
                "",
                "",
                "",
                "",
                "1:begin",
                "1:end,2:backward hook",
                ""
            ]
        );
    }

    #[test]
    fn chord_symbols_are_written_and_moved_with_the_instrument() {
        let mut score = score_in("Eb", &[note(0, 48, 63), note(48, 48, 65)]);
        let chord = |text: &str| text.parse::<Chord>().unwrap();
        assert!(score.set_chord(1, 1, chord("Fm7")));
        assert!(score.set_chord(1, 3, chord("Bb7b9")));
        assert!(score.set_chord(2, 1, chord("Ebmaj7/G")));

        let concert = score.to_musicxml(Instrument::Concert);
        assert!(concert.contains(
            "<root><root-step>F</root-step></root>\n        <kind text=\"m7\">minor-seventh</kind>"
        ));
        assert!(concert.contains("<root><root-step>B</root-step><root-alter>-1</root-alter></root>\n        <kind text=\"7♭9\">dominant</kind>"));
        assert!(concert.contains(
            "<degree print-object=\"no\"><degree-value>9</degree-value><degree-alter>-1</degree-alter><degree-type>add</degree-type></degree>"
        ));
        // The chord on beat 3 stands two beats into the whole note under it.
        assert!(concert.contains("<offset>24</offset>"));
        assert!(concert.contains("<kind text=\"maj7\">major-seventh</kind>\n        <bass><bass-step>G</bass-step></bass>"));
        // Each chord comes before the note it stands over.
        let first_bar = concert.split("<measure number=\"2\">").next().unwrap();
        assert_eq!(first_bar.matches("<harmony>").count(), 2);
        assert!(first_bar.rfind("<harmony>").unwrap() < first_bar.find("<note>").unwrap());
        assert_well_formed(&concert);

        // For the alto: Dm7, G7♭9 and Cmaj7/E.
        let alto = score.to_musicxml(Instrument::AltoSax);
        let roots: Vec<&str> = alto
            .split("<root>")
            .skip(1)
            .filter_map(|rest| rest.split("</root>").next())
            .collect();
        assert_eq!(
            roots,
            [
                "<root-step>D</root-step>",
                "<root-step>G</root-step>",
                "<root-step>C</root-step>"
            ]
        );
        assert!(alto.contains("<bass><bass-step>E</bass-step></bass>"));
        assert!(!alto.contains("root-alter"));
    }

    #[test]
    fn every_chord_quality_has_a_kind() {
        // Kinds MusicXML defines; a misspelled one would be read as an unknown chord.
        let known = [
            "major",
            "minor",
            "augmented",
            "diminished",
            "dominant",
            "major-seventh",
            "minor-seventh",
            "diminished-seventh",
            "augmented-seventh",
            "half-diminished",
            "major-minor",
            "major-sixth",
            "minor-sixth",
            "dominant-ninth",
            "major-ninth",
            "minor-ninth",
            "dominant-11th",
            "major-11th",
            "minor-11th",
            "dominant-13th",
            "major-13th",
            "minor-13th",
            "suspended-second",
            "suspended-fourth",
        ];
        for symbol in [
            "C", "Cm", "Cdim", "Caug", "Csus2", "Csus4", "C6", "Cm6", "C6/9", "C7", "Cmaj7", "Cm7",
            "Cm7b5", "Cdim7", "CmMaj7", "C7sus4", "C7#5", "C7b5", "C9", "Cmaj9", "Cm9", "C9sus4",
            "C11", "Cm11", "C13", "Cmaj13", "Cm13", "C7b9", "C7#9", "C7#11", "C7b13", "C7alt",
            "C7b9b13", "C13b9", "Cadd9", "Cm(add9)", "Cmaj7#11",
        ] {
            let chord: Chord = symbol
                .parse()
                .unwrap_or_else(|_| panic!("{symbol} should parse"));
            let (kind, degrees) = harmony_kind(chord.quality());
            assert!(known.contains(&kind), "{symbol}: {kind}");
            for (value, alter, change) in degrees {
                assert!([5, 7, 9, 11, 13].contains(value) && (-1..=1).contains(alter));
                assert!(["add", "alter"].contains(change));
            }
        }
    }

    #[test]
    fn the_phrase_is_well_formed_for_every_instrument() {
        let settings = ScoreSettings {
            title: "It's a \"test\"".to_string(),
            tempo_bpm: 140.0,
            swing: true,
            ..ScoreSettings::default()
        };
        let mut score = Score::from_melody(&phrase(), &settings);
        assert_eq!(score.key().to_string(), "E♭ major");
        assert_eq!(score.bar_count(), 6);
        score.set_chord(1, 1, "Fm7".parse().unwrap());
        score.set_chord(2, 1, "Bb7".parse().unwrap());
        score.set_chord(3, 1, "Ebmaj7".parse().unwrap());
        for instrument in Instrument::ALL {
            let xml = score.to_musicxml(instrument);
            assert_well_formed(&xml);
            assert!(xml.contains("<work-title>It&apos;s a &quot;test&quot;</work-title>"));
        }
        // The triplet and the run of sixteenth notes are in bars 4 and 4–5.
        let alto = score.to_musicxml(Instrument::AltoSax);
        assert_eq!(alto.matches("<tuplet type=\"start\"").count(), 1);
        assert_eq!(alto.matches("<type>16th</type>").count(), 4);
        // Bar 1 for the alto: a rest, then A F D F A C a major sixth above what sounds.
        let first_bar = alto.split("<measure number=\"2\">").next().unwrap();
        assert_eq!(line(first_bar), "r/12 A5/6 F5/6 D5/6 F5/6 A5/6 C6/6");
    }

    #[test]
    fn xmllint_accepts_the_document_if_it_is_installed() {
        use std::io::Write as _;
        use std::process::{Command, Stdio};

        let mut score = Score::from_melody(&phrase(), &ScoreSettings::default());
        score.set_chord(1, 1, "Fm7".parse().unwrap());
        let xml = score.to_musicxml(Instrument::AltoSax);
        let child = Command::new("xmllint")
            .args(["--noout", "--nonet", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            eprintln!("skipped: xmllint is not installed");
            return;
        };
        child
            .stdin
            .take()
            .expect("xmllint should take input")
            .write_all(xml.as_bytes())
            .expect("the document should be passed on");
        let output = child.wait_with_output().expect("xmllint should finish");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn a_note_too_high_to_transpose_is_brought_down() {
        let top = Pitch::new(127).unwrap();
        assert_eq!(written_pitch(Instrument::Concert, top), top);
        assert_eq!(written_pitch(Instrument::AltoSax, top).midi(), 124);
        // It still writes a document.
        let xml = score_in("C", &[note(0, 48, 127)]).to_musicxml(Instrument::BaritoneSax);
        assert_well_formed(&xml);
    }
}
