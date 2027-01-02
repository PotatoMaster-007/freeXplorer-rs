use std::collections::{HashMap, HashSet};

use crate::CliError;

/// Tiny argument parser: positional words, --name value, --flag, --name=value and a few -x shortcuts.
///
/// Only an option that takes a value can be given one: `--yes=false` is refused, because a flag
/// is either there or not and it would otherwise count as there. A value can only be given once,
/// so that which of two is meant is never guessed. A flag may be repeated, and `-o` adds up.
///
/// The positional words stay loose because "[partition] <path>" can't be told apart without
/// looking at the drive.
#[derive(Debug, Default)]
pub struct Args {
    options: HashMap<String, Option<String>>,
    pub positional: Vec<String>,
}

const SHORTCUTS: [(char, &str); 7] = [
    ('l', "long"),
    ('r', "recursive"),
    ('f', "force"),
    ('y', "yes"),
    ('n', "no"),
    ('a', "auto"),
    ('w', "write"),
];

impl Args {
    pub fn parse(args: &[String], options_with_values: &[&str]) -> Result<Args, CliError> {
        Args::parse_with(args, options_with_values, &[])
    }

    /// `parse` for a command where a short letter means something else than usual.
    pub fn parse_with(
        args: &[String],
        options_with_values: &[&str],
        shortcuts: &[(char, &str)],
    ) -> Result<Args, CliError> {
        let takes_value: HashSet<&str> = options_with_values.iter().copied().collect();
        let mut parsed = Args::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if a == "--" {
                parsed.positional.extend(args[i + 1..].iter().cloned());
                break;
            }
            if let Some(body) = a.strip_prefix("--").filter(|b| !b.is_empty()) {
                if let Some((name, value)) = body.split_once('=') {
                    let name = name.to_lowercase();
                    if !takes_value.contains(name.as_str()) {
                        return Err(CliError::Usage(format!("--{name} doesn't take a value")));
                    }
                    parsed.set_value(&name, value)?;
                } else if takes_value.contains(body.to_lowercase().as_str()) {
                    i += 1;
                    let value = args
                        .get(i)
                        .ok_or_else(|| CliError::Usage(format!("--{body} needs a value")))?;
                    parsed.set_value(&body.to_lowercase(), value)?;
                } else {
                    parsed.options.insert(body.to_lowercase(), None);
                }
            } else if a == "-o" {
                // like mount -o: a comma separated list, and it can be given more than once
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| CliError::Usage("-o needs a list of options".into()))?;
                parsed.add_to_list("o", value);
            } else if let Some(value) = a.strip_prefix("-o").filter(|v| !v.is_empty() && !v.starts_with('-')) {
                parsed.add_to_list("o", value);
            } else if a.len() > 1 && a.starts_with('-') && !a[1..].starts_with(|c: char| c.is_ascii_digit()) {
                for c in a[1..].chars() {
                    let (_, name) = shortcuts
                        .iter()
                        .chain(SHORTCUTS.iter())
                        .find(|(short, _)| *short == c)
                        .ok_or_else(|| CliError::Usage(format!("unknown option -{c}")))?;
                    parsed.options.insert((*name).to_string(), None);
                }
            } else {
                parsed.positional.push(a.clone());
            }
            i += 1;
        }
        Ok(parsed)
    }

    fn set_value(&mut self, name: &str, value: &str) -> Result<(), CliError> {
        // -o is the one that can be given over and over
        if name == "o" {
            self.add_to_list(name, value);
        } else if self.options.insert(name.to_string(), Some(value.to_string())).is_some() {
            return Err(CliError::Usage(format!("--{name} was given more than once")));
        }
        Ok(())
    }

    fn add_to_list(&mut self, name: &str, value: &str) {
        let joined = match self.options.get(name).and_then(|v| v.as_deref()) {
            Some(old) => format!("{old},{value}"),
            None => value.to_string(),
        };
        self.options.insert(name.to_string(), Some(joined));
    }

    pub fn has(&self, name: &str) -> bool {
        self.options.contains_key(name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.options.get(name).and_then(|v| v.as_deref())
    }

    pub fn require(&self, index: usize, what: &str) -> Result<&str, CliError> {
        self.positional
            .get(index)
            .map(String::as_str)
            .ok_or_else(|| CliError::Usage(format!("missing {what}")))
    }

    pub fn reject_unknown(&self, known: &[&str]) -> Result<(), CliError> {
        let mut unknown: Vec<&String> = self.options.keys().filter(|k| !known.contains(&k.as_str())).collect();
        unknown.sort();
        match unknown.first() {
            Some(key) => Err(CliError::Usage(format!("unknown option --{key} for this command"))),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(items: &[&str], with_values: &[&str]) -> Args {
        let items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
        Args::parse(&items, with_values).unwrap()
    }

    #[test]
    fn words_flags_and_values_are_told_apart() {
        let a = parse(
            &["disk:3", "--label", "My Drive", "--yes", "--size=8G", "extra"],
            &["label", "size"],
        );
        assert_eq!(a.positional, ["disk:3", "extra"]);
        assert_eq!(a.get("label"), Some("My Drive"));
        assert_eq!(a.get("size"), Some("8G"));
        assert!(a.has("yes"));
        assert_eq!(a.get("yes"), None);
    }

    #[test]
    fn short_flags_can_be_bunched() {
        let a = parse(&["-lr", "x"], &[]);
        assert!(a.has("long") && a.has("recursive"));
        assert_eq!(a.positional, ["x"]);
    }

    #[test]
    fn a_dash_number_is_a_word_and_double_dash_ends_options() {
        let a = parse(&["-5", "--", "--not-an-option"], &[]);
        assert_eq!(a.positional, ["-5", "--not-an-option"]);
    }

    #[test]
    fn unknown_options_are_named() {
        let a = parse(&["--bogus"], &[]);
        let err = a.reject_unknown(&["fix"]).unwrap_err();
        assert_eq!(err.to_string(), "unknown option --bogus for this command");
    }

    #[test]
    fn dash_o_takes_a_list_and_can_be_repeated() {
        let a = parse(&["img", "-o", "allow_other,noexec", "-odefault_permissions", "x"], &[]);
        assert_eq!(a.positional, ["img", "x"]);
        assert_eq!(a.get("o"), Some("allow_other,noexec,default_permissions"));
        let items = vec!["-o".to_string()];
        assert!(Args::parse(&items, &[]).is_err());
    }

    fn refused(items: &[&str], with_values: &[&str]) -> String {
        let items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
        Args::parse(&items, with_values).unwrap_err().to_string()
    }

    #[test]
    fn a_flag_takes_no_value() {
        for given in [
            "--yes=false",
            "--recursive=false",
            "--dry-run=0",
            "--force=",
            "--YES=no",
        ] {
            assert!(
                refused(&["x", given], &["label"]).contains("doesn't take a value"),
                "{given}"
            );
        }
    }

    #[test]
    fn a_value_is_given_only_once() {
        for items in [
            &["--label", "A", "--label", "B"][..],
            &["--label=A", "--label", "B"],
            &["--label=A", "--Label=A"],
        ] {
            assert!(refused(items, &["label"]).contains("more than once"), "{items:?}");
        }
        // flags repeat harmlessly, and -o adds up however it is written
        let a = parse(&["-rr", "--recursive", "-o", "a", "--o=b"], &["o"]);
        assert!(a.has("recursive"));
        assert_eq!(a.get("o"), Some("a,b"));
    }

    #[test]
    fn a_missing_value_is_an_error() {
        let items = vec!["--label".to_string()];
        assert!(Args::parse(&items, &["label"]).is_err());
    }
}
