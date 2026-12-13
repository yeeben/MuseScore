//! The subcommands of `muse`. Each one returns the text to print, or a message explaining what
//! was wrong with its arguments. `chords` and `detect`, which read a recording, are in their
//! own modules.

use muse_theory::{
    convert_chord, convert_key, identify, roman_numeral, suggest, voice, Chord, ChordTone,
    Instrument, Key, NoteName, Pitch, VoicedNote, VoicingKind,
};

use crate::args::{self, Arguments};

const USAGE: &str = "\
muse: music theory, and the chords and notes of a recording, from the command line

Usage:
  muse identify <notes>... [--key KEY]
      Name the chord made by some notes.
      muse identify C3 E3 G3 A3

  muse chord <chord> [--voicing KIND] [--inversion N]
      Show the notes of a chord and where to play them.
      muse chord Ebmaj7 --voicing rootless-a

  muse transpose --to INSTRUMENT [--from INSTRUMENT] [--key KEY] [<chords>...]
      Rewrite a key and chords for a transposing instrument.
      muse transpose --to alto --key Eb Ebmaj7 Cm7 Fm7 Bb7

  muse suggest --key KEY [<chords>...]
      Suggest the next chord of a progression.
      muse suggest --key Eb Ebmaj7 Cm7 Fm7

  muse key <key>
      Show a key's signature, scale and chords.
      muse key Eb

  muse chords <recording.mp3> [--tempo BPM] [--downbeat SECONDS] [--key KEY]
      Find the bars of an MP3 and the likely chord of each.
      muse chords tune.mp3

  muse detect <recording.mp3> [--midi FILE] [--json FILE]
      Find the notes in an MP3 of an alto saxophone.
      muse detect solo.mp3 --midi solo.mid

Add --help after a command for its details.
";

const IDENTIFY_HELP: &str = "\
muse identify <notes>... [--key KEY]

Names the chord made by a set of notes, most likely reading first.

Notes can be given three ways, and mixed:
  C3 Eb3 G3      note names with octaves (C4 is middle C)
  C Eb G         bare note names, read upwards starting from octave 3
  48 51 55       MIDI note numbers

The lowest note matters: C E G A is C6, and A C E G is Am7.

Options:
  --key KEY      The key in force, such as Eb or Cm. It decides how notes are
                 spelled (G# or Ab) and breaks ties between readings.
";

const CHORD_HELP: &str = "\
muse chord <chord> [--voicing KIND] [--inversion N]

Shows the notes of a chord and one way to play it on the keyboard.

Chord symbols are read as people type them: Ebmaj7, Cm7, C-7, F#m7b5, Bb7b9,
G7alt, C6/9, D/F#.

Options:
  --voicing KIND   block       every chord tone stacked from the root (default)
                   shell       root, third and seventh
                   rootless-a  third, fifth, seventh, ninth
                   rootless-b  seventh, ninth, third, fifth
                   split       root and seventh in the left hand, the rest in the right
  --inversion N    Move the lowest N notes of the block chord to the top.
";

const TRANSPOSE_HELP: &str = "\
muse transpose --to INSTRUMENT [--from INSTRUMENT] [--key KEY] [<chords>...]

Rewrites a key, chord symbols, or both, for a transposing instrument.

Instruments:
  concert    piano and anything else that reads what it sounds
  alto       alto saxophone in Eb
  tenor      tenor saxophone in Bb
  bflat      soprano saxophone, trumpet and clarinet in Bb
  baritone   baritone saxophone in Eb

Options:
  --to INSTRUMENT    The instrument to write for.
  --from INSTRUMENT  The instrument the input is written for (default: concert).
  --key KEY          The key of the input. Chords are then spelled to match the new key.
";

const SUGGEST_HELP: &str = "\
muse suggest --key KEY [<chords>...]

Suggests chords that could follow a progression, each with its roman numeral
and the reason it works. With no chords, suggests chords to start on.

Options:
  --key KEY    The key of the progression, such as Eb or Cm.
";

const KEY_HELP: &str = "\
muse key <key>

Shows a key's signature, scale, relative key and the seventh chord on each
scale degree. Keys are written like Eb, 'Eb major', Cm or 'C minor'.
";

/// How many readings `identify` prints.
const MAX_READINGS: usize = 5;

/// Runs the command line and returns what to print.
pub fn run(arguments: &[String]) -> Result<String, String> {
    let Some((command, rest)) = arguments.split_first() else {
        return Ok(USAGE.to_string());
    };
    match command.as_str() {
        "--help" | "-h" | "help" => Ok(USAGE.to_string()),
        "identify" => identify_command(rest),
        "chord" => chord_command(rest),
        "transpose" => transpose_command(rest),
        "suggest" => suggest_command(rest),
        "key" => key_command(rest),
        "chords" => crate::chords::chords_command(rest),
        "detect" => crate::detect::detect_command(rest),
        other => Err(format!("unknown command '{other}'")),
    }
}

/// Pads text with spaces to a width, counting characters so that ♭ and ♯ take one column.
pub(crate) fn pad(text: &str, width: usize) -> String {
    let length = text.chars().count();
    let padding = " ".repeat(width.saturating_sub(length));
    format!("{text}{padding}")
}

/// The width of the widest item, in characters.
fn widest<'a>(items: impl IntoIterator<Item = &'a String>) -> usize {
    items
        .into_iter()
        .map(|item| item.chars().count())
        .max()
        .unwrap_or(0)
}

fn parse_key(text: &str) -> Result<Key, String> {
    text.parse::<Key>().map_err(|error| error.to_string())
}

fn parse_chord(text: &str) -> Result<Chord, String> {
    text.parse::<Chord>().map_err(|error| error.to_string())
}

fn parse_chords(words: &[String]) -> Result<Vec<Chord>, String> {
    words.iter().map(|word| parse_chord(word)).collect()
}

fn optional_key(arguments: &Arguments) -> Result<Option<Key>, String> {
    arguments.option("key").map(parse_key).transpose()
}

/// Reads notes given as names with octaves, bare names or MIDI numbers.
///
/// A bare name has no octave, so it is placed on the first key of that name above the note
/// before it, starting from C3. `C E G A` therefore reads as a chord built upwards.
fn parse_notes(words: &[String]) -> Result<Vec<Pitch>, String> {
    let mut pitches: Vec<Pitch> = Vec::new();
    let mut floor = 48;

    let pieces = words
        .iter()
        .flat_map(|word| word.split(','))
        .filter(|piece| !piece.is_empty());
    for piece in pieces {
        let pitch = if piece.chars().all(|character| character.is_ascii_digit()) {
            piece
                .parse::<i32>()
                .ok()
                .and_then(Pitch::new)
                .ok_or_else(|| format!("'{piece}' is not a MIDI note number (0 to 127)"))?
        } else if let Ok(pitch) = piece.parse::<Pitch>() {
            pitch
        } else if let Ok(name) = piece.parse::<NoteName>() {
            let above_floor = (floor..floor + 12)
                .filter_map(Pitch::new)
                .find(|candidate| candidate.pitch_class() == name.pitch_class());
            above_floor.ok_or_else(|| format!("'{piece}' is too high to place on the keyboard"))?
        } else {
            return Err(format!(
                "'{piece}' is not a note (try C3, Eb, F#4 or a MIDI number)"
            ));
        };
        floor = i32::from(pitch.midi()) + 1;
        pitches.push(pitch);
    }
    Ok(pitches)
}

/// Chord tones as `E♭ (R)  G (3)  B♭ (5)`.
fn describe_tones(tones: &[ChordTone]) -> String {
    let parts: Vec<String> = tones
        .iter()
        .map(|tone| format!("{} ({})", tone.note, tone.degree))
        .collect();
    parts.join("  ")
}

fn identify_command(raw: &[String]) -> Result<String, String> {
    let arguments = args::parse(raw, &["key"])?;
    if arguments.help {
        return Ok(IDENTIFY_HELP.to_string());
    }
    let key = optional_key(&arguments)?;
    let pitches = parse_notes(&arguments.positional)?;
    if pitches.is_empty() {
        return Err("identify needs some notes, for example: muse identify C3 E3 G3 A3".into());
    }

    let readings = identify(&pitches, key.as_ref());

    // Spell the notes as the key does, or else as the best reading does.
    let spell = |pitch: &Pitch| -> String {
        let pitch_class = pitch.pitch_class();
        let from_key = key.as_ref().map(|key| key.spell(pitch_class));
        let from_reading = readings.first().and_then(|reading| {
            reading
                .tones
                .iter()
                .find(|tone| tone.note.pitch_class() == pitch_class)
                .map(|tone| tone.note)
        });
        match from_key.or(from_reading) {
            Some(name) => pitch.spelled(name),
            None => pitch.to_string(),
        }
    };
    let mut sorted = pitches.clone();
    sorted.sort();
    let note_names: Vec<String> = sorted.iter().map(spell).collect();

    let mut output = format!("Notes: {}\n", note_names.join(" "));
    if let Some(key) = &key {
        output.push_str(&format!("Key:   {key}\n"));
    }
    output.push('\n');

    if readings.is_empty() {
        output.push_str(
            "No chord has exactly these notes. A chord needs at least three different notes.\n",
        );
        return Ok(output);
    }

    let shown = &readings[..readings.len().min(MAX_READINGS)];
    let symbols: Vec<String> = shown
        .iter()
        .map(|reading| reading.chord.to_string())
        .collect();
    let tones: Vec<String> = shown
        .iter()
        .map(|reading| describe_tones(&reading.tones))
        .collect();
    let symbol_width = widest(&symbols);
    let tones_width = widest(&tones);
    for (index, reading) in shown.iter().enumerate() {
        output.push_str(&format!(
            "{}. {}  {}  {}\n",
            index + 1,
            pad(&symbols[index], symbol_width),
            pad(&tones[index], tones_width),
            reading.reason
        ));
    }
    Ok(output)
}

fn parse_voicing(name: &str) -> Result<VoicingKind, String> {
    let simplified = name.to_lowercase().replace(['-', '_', ' '], "");
    match simplified.as_str() {
        "block" | "root" | "rootposition" => Ok(VoicingKind::Block),
        "shell" => Ok(VoicingKind::Shell),
        "rootlessa" | "a" => Ok(VoicingKind::RootlessA),
        "rootlessb" | "b" => Ok(VoicingKind::RootlessB),
        "split" | "twohands" => Ok(VoicingKind::Split),
        _ => Err(format!(
            "'{name}' is not a voicing (try block, shell, rootless-a, rootless-b or split)"
        )),
    }
}

/// One hand of a voicing as `G3 (3)  B♭3 (5)`.
fn describe_hand(notes: &[VoicedNote]) -> String {
    let parts: Vec<String> = notes
        .iter()
        .map(|note| {
            let label = match note.degree {
                Some(degree) => degree.label(),
                None => "bass".to_string(),
            };
            format!("{} ({label})", note.pitch.spelled(note.name))
        })
        .collect();
    parts.join("  ")
}

fn chord_command(raw: &[String]) -> Result<String, String> {
    let arguments = args::parse(raw, &["voicing", "inversion"])?;
    if arguments.help {
        return Ok(CHORD_HELP.to_string());
    }
    let [symbol] = arguments.positional.as_slice() else {
        return Err("chord needs exactly one chord symbol, for example: muse chord Ebmaj7".into());
    };
    let chord = parse_chord(symbol)?;

    let kind = match (arguments.option("voicing"), arguments.option("inversion")) {
        (None, None) => VoicingKind::Block,
        (Some(name), None) => parse_voicing(name)?,
        (voicing, Some(number)) => {
            let is_block = match voicing {
                Some(name) => parse_voicing(name)? == VoicingKind::Block,
                None => true,
            };
            if !is_block {
                return Err("--inversion only applies to the block voicing".into());
            }
            let number: u8 = number
                .parse()
                .map_err(|_| format!("'{number}' is not an inversion number (try 1, 2 or 3)"))?;
            VoicingKind::Inversion(number)
        }
    };
    let voicing = voice(&chord, kind).map_err(|error| error.to_string())?;

    let midi: Vec<String> = voicing
        .pitches()
        .iter()
        .map(|pitch| pitch.midi().to_string())
        .collect();

    let mut output = format!("{chord}\n");
    output.push_str(&format!(
        "  Tones:       {}\n",
        describe_tones(&chord.tones())
    ));
    output.push_str(&format!("  Voicing:     {kind}\n"));
    if !voicing.left.is_empty() {
        output.push_str(&format!(
            "  Left hand:   {}\n",
            describe_hand(&voicing.left)
        ));
    }
    if !voicing.right.is_empty() {
        output.push_str(&format!(
            "  Right hand:  {}\n",
            describe_hand(&voicing.right)
        ));
    }
    output.push_str(&format!("  MIDI:        {}\n", midi.join(" ")));
    Ok(output)
}

fn parse_instrument(text: &str) -> Result<Instrument, String> {
    text.parse::<Instrument>()
        .map_err(|error| error.to_string())
}

fn transpose_command(raw: &[String]) -> Result<String, String> {
    let arguments = args::parse(raw, &["to", "from", "key"])?;
    if arguments.help {
        return Ok(TRANSPOSE_HELP.to_string());
    }
    let to = arguments
        .option("to")
        .ok_or("transpose needs --to, for example: muse transpose --to alto Ebmaj7")?;
    let to = parse_instrument(to)?;
    let from = match arguments.option("from") {
        Some(name) => parse_instrument(name)?,
        None => Instrument::Concert,
    };
    let key = optional_key(&arguments)?;
    let chords = parse_chords(&arguments.positional)?;
    if key.is_none() && chords.is_empty() {
        return Err("transpose needs a --key, some chords, or both".into());
    }

    let new_key = key.map(|key| convert_key(&key, from, to));
    let mut output = format!("From {from} to {to}\n\n");
    if let (Some(old), Some(new)) = (&key, &new_key) {
        output.push_str(&format!("Key:     {old}  ->  {new}\n"));
    }

    if !chords.is_empty() {
        let before: Vec<String> = chords.iter().map(Chord::to_string).collect();
        let after: Vec<String> = chords
            .iter()
            .map(|chord| convert_chord(chord, from, to, new_key.as_ref()).to_string())
            .collect();
        // Line the two rows up so each chord sits above its transposition.
        let widths: Vec<usize> = before
            .iter()
            .zip(&after)
            .map(|(old, new)| old.chars().count().max(new.chars().count()))
            .collect();
        let row = |symbols: &[String]| -> String {
            let cells: Vec<String> = symbols
                .iter()
                .zip(&widths)
                .map(|(symbol, &width)| pad(symbol, width))
                .collect();
            cells.join("  ").trim_end().to_string()
        };
        output.push_str(&format!("Chords:  {}\n", row(&before)));
        output.push_str(&format!("     ->  {}\n", row(&after)));
    }
    Ok(output)
}

fn suggest_command(raw: &[String]) -> Result<String, String> {
    let arguments = args::parse(raw, &["key"])?;
    if arguments.help {
        return Ok(SUGGEST_HELP.to_string());
    }
    let key = optional_key(&arguments)?
        .ok_or("suggest needs --key, for example: muse suggest --key Eb Ebmaj7 Cm7 Fm7")?;
    let chords = parse_chords(&arguments.positional)?;

    let mut output = format!("Key:     {key}\n");
    if chords.is_empty() {
        output.push_str("So far:  nothing yet\n");
    } else {
        let so_far: Vec<String> = chords
            .iter()
            .map(|chord| format!("{chord} ({})", roman_numeral(chord, &key)))
            .collect();
        output.push_str(&format!("So far:  {}\n", so_far.join("  ")));
    }
    output.push_str("\nWhat could come next:\n");

    let suggestions = suggest(&key, &chords);
    let symbols: Vec<String> = suggestions
        .iter()
        .map(|suggestion| suggestion.chord.to_string())
        .collect();
    let numerals: Vec<String> = suggestions
        .iter()
        .map(|suggestion| suggestion.numeral.clone())
        .collect();
    let symbol_width = widest(&symbols);
    let numeral_width = widest(&numerals);
    for (index, suggestion) in suggestions.iter().enumerate() {
        output.push_str(&format!(
            "{:>3}. {}  {}  {}\n",
            index + 1,
            pad(&symbols[index], symbol_width),
            pad(&numerals[index], numeral_width),
            suggestion.reason
        ));
    }
    Ok(output)
}

fn describe_signature(key: &Key) -> String {
    let notes: Vec<String> = key
        .signature_notes()
        .iter()
        .map(NoteName::to_string)
        .collect();
    let count = notes.len();
    let kind = if key.signature() > 0 { "sharp" } else { "flat" };
    match count {
        0 => "no sharps or flats".to_string(),
        1 => format!("1 {kind} ({})", notes.join(" ")),
        _ => format!("{count} {kind}s ({})", notes.join(" ")),
    }
}

fn key_command(raw: &[String]) -> Result<String, String> {
    let arguments = args::parse(raw, &[])?;
    if arguments.help {
        return Ok(KEY_HELP.to_string());
    }
    if arguments.positional.is_empty() {
        return Err("key needs a key, for example: muse key Eb".into());
    }
    // Allow "muse key Eb minor" without quotes.
    let key = parse_key(&arguments.positional.join(" "))?;

    let scale: Vec<String> = key.scale().iter().map(NoteName::to_string).collect();
    let chords = key.diatonic_sevenths();
    let numerals: Vec<String> = chords
        .iter()
        .map(|chord| roman_numeral(chord, &key))
        .collect();
    let symbols: Vec<String> = chords.iter().map(Chord::to_string).collect();
    let numeral_width = widest(&numerals);
    let symbol_width = widest(&symbols);

    let mut output = format!("{key}\n");
    output.push_str(&format!("  Signature:     {}\n", describe_signature(&key)));
    output.push_str(&format!("  Scale:         {}\n", scale.join(" ")));
    output.push_str(&format!("  Relative key:  {}\n", key.relative()));
    output.push_str("  Seventh chords:\n");
    for (index, chord) in chords.iter().enumerate() {
        let notes: Vec<String> = chord
            .tones()
            .iter()
            .map(|tone| tone.note.to_string())
            .collect();
        output.push_str(&format!(
            "    {}  {}  {}\n",
            pad(&numerals[index], numeral_width),
            pad(&symbols[index], symbol_width),
            notes.join(" ")
        ));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muse(command_line: &str) -> Result<String, String> {
        let arguments: Vec<String> = command_line
            .split_whitespace()
            .map(str::to_string)
            .collect();
        run(&arguments)
    }

    fn midi(command_line: &str) -> Vec<u8> {
        let arguments: Vec<String> = command_line
            .split_whitespace()
            .map(str::to_string)
            .collect();
        parse_notes(&arguments)
            .unwrap()
            .iter()
            .map(|pitch| pitch.midi())
            .collect()
    }

    #[test]
    fn notes_can_be_named_three_ways() {
        assert_eq!(midi("C3 E3 G3 A3"), [48, 52, 55, 57]);
        assert_eq!(midi("48 52 55 57"), [48, 52, 55, 57]);
        assert_eq!(midi("C E G A"), [48, 52, 55, 57]);
        assert_eq!(midi("C3,E3,G3"), [48, 52, 55]);
    }

    #[test]
    fn bare_note_names_climb_from_octave_three() {
        // Each bare name goes above the note before it.
        assert_eq!(midi("A C E G"), [57, 60, 64, 67]);
        assert_eq!(midi("G2 B F"), [43, 47, 53]);
        assert_eq!(midi("C C"), [48, 60]);
    }

    #[test]
    fn bad_notes_are_explained() {
        let error = muse("identify C3 H3").unwrap_err();
        assert!(error.contains("'H3' is not a note"), "{error}");
        let error = muse("identify 200").unwrap_err();
        assert!(error.contains("MIDI note number"), "{error}");
    }

    #[test]
    fn padding_counts_characters_not_bytes() {
        assert_eq!(pad("E♭", 4), "E♭  ");
        assert_eq!(pad("C", 4), "C   ");
        assert_eq!(pad("longer", 2), "longer");
    }

    #[test]
    fn signatures_read_naturally() {
        let describe = |name: &str| describe_signature(&name.parse().unwrap());
        assert_eq!(describe("C"), "no sharps or flats");
        assert_eq!(describe("G"), "1 sharp (F♯)");
        assert_eq!(describe("F"), "1 flat (B♭)");
        assert_eq!(describe("Eb"), "3 flats (B♭ E♭ A♭)");
        assert_eq!(describe("A"), "3 sharps (F♯ C♯ G♯)");
    }

    #[test]
    fn help_is_available_everywhere() {
        assert!(muse("").unwrap().contains("Usage:"));
        assert!(muse("--help").unwrap().contains("Usage:"));
        for command in [
            "identify",
            "chord",
            "transpose",
            "suggest",
            "key",
            "chords",
            "detect",
        ] {
            let help = muse(&format!("{command} --help")).unwrap();
            assert!(help.starts_with(&format!("muse {command}")), "{command}");
        }
    }

    #[test]
    fn voicing_names_are_forgiving() {
        assert_eq!(parse_voicing("rootless-a"), Ok(VoicingKind::RootlessA));
        assert_eq!(parse_voicing("Rootless_B"), Ok(VoicingKind::RootlessB));
        assert_eq!(parse_voicing("shell"), Ok(VoicingKind::Shell));
        assert!(parse_voicing("drop2").is_err());
    }
}
