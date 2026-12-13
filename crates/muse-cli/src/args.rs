//! A small argument reader: positional words, `--name value` options and `--help`.

/// The arguments of one subcommand, sorted into kinds.
#[derive(Debug, Default)]
pub struct Arguments {
    /// Words that are not options, in the order given.
    pub positional: Vec<String>,
    /// Whether `--help` or `-h` was given.
    pub help: bool,
    options: Vec<(String, String)>,
}

impl Arguments {
    /// The value given for an option such as `--key`, if it was given.
    pub fn option(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Sorts raw arguments into positional words and options.
///
/// `allowed` lists the options this subcommand takes, each of which needs a value, given as
/// `--name value` or `--name=value`. Anything else starting with `--` is an error, so a typing
/// mistake is reported instead of being read as a note or chord.
pub fn parse(raw: &[String], allowed: &[&str]) -> Result<Arguments, String> {
    let mut arguments = Arguments::default();
    let mut words = raw.iter();

    while let Some(word) = words.next() {
        if word == "--help" || word == "-h" {
            arguments.help = true;
            continue;
        }
        let Some(option) = word.strip_prefix("--") else {
            arguments.positional.push(word.clone());
            continue;
        };

        let (name, inline_value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (option, None),
        };
        if !allowed.contains(&name) {
            return Err(format!("unknown option '--{name}'"));
        }
        if arguments.option(name).is_some() {
            return Err(format!("option '--{name}' was given twice"));
        }
        let value = match inline_value {
            Some(value) => value,
            None => words
                .next()
                .cloned()
                .ok_or_else(|| format!("option '--{name}' needs a value"))?,
        };
        arguments.options.push((name.to_string(), value));
    }
    Ok(arguments)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn separates_options_from_positional_words() {
        let arguments = parse(&words("C3 --key Eb E3 --to=alto"), &["key", "to"]).unwrap();
        assert_eq!(arguments.positional, ["C3", "E3"]);
        assert_eq!(arguments.option("key"), Some("Eb"));
        assert_eq!(arguments.option("to"), Some("alto"));
        assert_eq!(arguments.option("from"), None);
        assert!(!arguments.help);
    }

    #[test]
    fn notices_help() {
        assert!(parse(&words("--help"), &[]).unwrap().help);
        assert!(parse(&words("C -h"), &[]).unwrap().help);
    }

    #[test]
    fn chord_symbols_with_minus_signs_are_positional() {
        let arguments = parse(&words("C-7 F-"), &[]).unwrap();
        assert_eq!(arguments.positional, ["C-7", "F-"]);
    }

    #[test]
    fn reports_mistakes() {
        assert_eq!(
            parse(&words("--kee Eb"), &["key"]).unwrap_err(),
            "unknown option '--kee'"
        );
        assert_eq!(
            parse(&words("C --key"), &["key"]).unwrap_err(),
            "option '--key' needs a value"
        );
        assert_eq!(
            parse(&words("--key C --key D"), &["key"]).unwrap_err(),
            "option '--key' was given twice"
        );
    }
}
