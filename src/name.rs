use icu_normalizer::ComposingNormalizerBorrowed;

const MAX_BYTES: usize = 180;
const MAX_EXTENSION_BYTES: usize = 16;

/// Turns any text into a plain file name, the same on every system.
///
/// The result is never empty, never a path, never hidden, never a Windows device, and at most 180
/// bytes long. Separators, control characters, and the invisible ones that can disguise an
/// extension become `_`. Accents and emoji stay.
///
/// Dots in front are removed too: `.env` becomes `env`. A dash in front becomes `_`, so that no
/// command takes the name for an option.
pub fn clean_name(received: &str) -> String {
    // A Mac may write "é" as two characters.
    let received = ComposingNormalizerBorrowed::new_nfc().normalize(received);
    let replaced: String =
        received.chars().take(1024).map(|c| if is_dangerous(c) { '_' } else { c }).collect();
    let trimmed = replaced.trim_matches(is_dot_or_space);
    if trimmed.is_empty() {
        return "file".into();
    }
    // Checked after shortening, which can uncover a device name.
    let name = shorten(trimmed);
    if is_windows_device(&name) {
        return shorten(&format!("_{name}"));
    }
    // "rm *" would read a file named "-r" as an option.
    match name.strip_prefix('-') {
        Some(rest) => format!("_{rest}"),
        None => name,
    }
}

/// "photo.jpg", then "photo (1).jpg", "photo (2).jpg".
pub(crate) fn numbered(name: &str, attempt: usize) -> String {
    if attempt == 0 {
        return name.into();
    }
    let (stem, extension) = split_extension(name);
    format!("{stem} ({attempt}){extension}")
}

fn is_dot_or_space(c: char) -> bool {
    c == '.' || c.is_whitespace()
}

fn is_dangerous(c: char) -> bool {
    let separator = matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    // Zero-width characters, and changes of text direction: "photo\u{202E}gpj.exe" is displayed as
    // "photoexe.jpg".
    let invisible = matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
        | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FEFF}'
        | '\u{E0000}'..='\u{E007F}');
    separator || invisible || c.is_control()
}

fn is_windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    // Windows reads the superscript digits as numbers.
    let is_number = |rest: &str| {
        let mut chars = rest.chars();
        matches!((chars.next(), chars.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
    };
    let is_port = ["COM", "LPT"].iter().filter_map(|port| stem.strip_prefix(port)).any(is_number);
    is_port || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
}

/// Cuts a long name but keeps its extension.
fn shorten(name: &str) -> String {
    if name.len() <= MAX_BYTES {
        return name.into();
    }
    let (_, extension) = split_extension(name);
    let extension = if extension.len() <= MAX_EXTENSION_BYTES { extension } else { "" };
    let mut end = MAX_BYTES - extension.len();
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", name[..end].trim_end_matches(is_dot_or_space))
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Component, Path};

    /// The rules, written a second time from the documentation of Windows and not from the code
    /// above.
    fn problem(name: &str) -> Option<&'static str> {
        let mut parts = Path::new(name).components();
        if !matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name)
        {
            return Some("is a path");
        }
        let stem = name.split('.').next().unwrap().trim_end().to_uppercase();
        let is_port = ["COM", "LPT"].iter().any(|port| {
            let number = stem.strip_prefix(port).unwrap_or_default();
            number.chars().count() == 1 && "0123456789¹²³".contains(number)
        });
        if is_port || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) {
            return Some("is a Windows device");
        }
        if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) {
            return Some("has a character that Windows refuses");
        }
        if name.starts_with('.') || name.ends_with('.') || name.trim() != name {
            return Some("is hidden, or ends with something that Windows drops");
        }
        if name.starts_with('-') {
            return Some("looks like an option of a command");
        }
        let is_invisible = |c: char| {
            c.is_control()
                || matches!(c as u32, 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E
                    | 0x2060..=0x206F | 0x3164 | 0xFEFF | 0xE0000..=0xE007F)
        };
        name.contains(is_invisible).then_some("has an invisible character")
    }

    fn check(received: &str) {
        let clean = clean_name(received);
        assert!(clean.len() <= MAX_BYTES, "{received:?} became {clean:?}, too long");
        assert_eq!(clean_name(&clean), clean, "{received:?} changes when cleaned twice");
        for attempt in [0, 1, 9_999] {
            let name = numbered(&clean, attempt);
            if let Some(problem) = problem(&name) {
                panic!("{received:?} became {name:?}, which {problem}");
            }
        }
    }

    #[test]
    fn ordinary_names_stay() {
        for name in
            ["photo.jpg", "Été à la mer.png", "📷.jpg", "archive.tar.gz", "a (1).txt", "日本.pdf"]
        {
            assert_eq!(clean_name(name), name);
        }
    }

    #[test]
    fn examples() {
        for (received, clean) in [
            ("../../etc/passwd", "_.._etc_passwd"),
            ("CON.txt", "_CON.txt"),
            ("photo\u{202E}gpj.exe", "photo_gpj.exe"),
            ("report.txt:hidden", "report.txt_hidden"),
            (".env", "env"),
            ("e\u{301}", "é"),
            ("...", "file"),
            ("-r", "_r"),
            (" --help", "_-help"),
            ("a-b.txt", "a-b.txt"),
        ] {
            assert_eq!(clean_name(received), clean);
        }
    }

    #[test]
    fn every_character() {
        for c in '\0'..=char::MAX {
            for name in [
                format!("{c}"),
                format!("{c}a"),
                format!("a{c}"),
                format!("a{c}b.txt"),
                format!("..{c}"),
                format!("CON{c}"),
                format!("COM{c}.txt"),
                format!("{c}NUL"),
            ] {
                check(&name);
            }
        }
    }

    #[test]
    fn every_mix_of_five_traps() {
        const TRAPS: [&str; 15] = [
            ".", " ", "/", "\\", "\0", "\u{A0}", "\u{202E}", "\u{301}", "a", "é", "1", "¹", "COM",
            "con", "CONIN$",
        ];
        fn extend(name: &mut String, left: usize) {
            check(name);
            if left == 0 {
                return;
            }
            for trap in TRAPS {
                let length = name.len();
                name.push_str(trap);
                extend(name, left - 1);
                name.truncate(length);
            }
        }
        extend(&mut String::new(), 5);
    }

    /// Cutting a name can uncover a trap that was in the middle.
    #[test]
    fn every_length_around_the_cut() {
        for start in ["", "a", "CON", "COM1", "_CON", "a.", "CON."] {
            for filler in ["a", " ", ".", "é", "📷", "e\u{301}", "\u{A0}", "/"] {
                for end in ["", "x", ".", ".txt", " .txt", ". x", ".sixteen_or_more", "CON"] {
                    for count in 0..=200 {
                        check(&format!("{start}{}{end}", filler.repeat(count)));
                    }
                }
            }
        }
    }
}
