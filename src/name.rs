use icu_normalizer::ComposingNormalizerBorrowed;
use icu_properties::{props::DefaultIgnorableCodePoint, CodePointSetData};

const MAX_BYTES: usize = 180;
const MAX_EXTENSION_BYTES: usize = 16;

/// Turns any text into a plain file name, the same on every system.
///
/// The result is never empty, never a path, never hidden, never a Windows device, and at most 180
/// bytes long. Separators, control characters, and the invisible ones that can disguise an
/// extension become `_`. Accents and emoji stay, with the invisible joiners that some emoji and
/// languages need.
///
/// Dots in front are removed too: `.env` becomes `env`. A dash in front becomes `_`, so that no
/// command takes the name for an option.
pub fn clean_name(received: &str) -> String {
    // A Mac may write "é" as two characters.
    let received = ComposingNormalizerBorrowed::new_nfc().normalize(received);
    let received: Vec<char> = received.chars().take(1024).collect();
    let mut replaced = String::new();
    for (position, &c) in received.iter().enumerate() {
        let (before, after) = (replaced.chars().next_back(), received.get(position + 1).copied());
        let stays = !is_dangerous(c) || shapes_its_neighbours(before, c, after);
        replaced.push(if stays { c } else { '_' });
    }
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
    separator || is_invisible(c) || c.is_control()
}

/// Can disguise an extension. Unicode keeps the list of what is not shown, text direction changes
/// included. It leaves out a blank Braille letter, and what cuts lines or marks a note.
fn is_invisible(c: char) -> bool {
    CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(c)
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{2800}' | '\u{FFF9}'..='\u{FFFB}')
}

/// Some invisible characters are part of what is seen: they join the people of a family emoji, give
/// a heart its colour, or shape a word in Persian or Hindi. Beside a letter of an extension, never.
fn shapes_its_neighbours(before: Option<char>, c: char, after: Option<char>) -> bool {
    let is_shown = |c: char| !c.is_ascii() && !c.is_whitespace() && !is_dangerous(c);
    let is_variant = |c| matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}');
    let Some(before) = before else { return false };
    if matches!(c, '\u{200C}' | '\u{200D}') {
        return (is_shown(before) || is_variant(before)) && after.is_some_and(is_shown);
    }
    // A digit in a square, as on the keys of a phone.
    let is_key = matches!(before, '0'..='9' | '#') && after == Some('\u{20E3}');
    is_variant(c) && (is_shown(before) || is_key)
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
    // The cut can leave half of an emoji.
    let stem = name[..end].trim_end_matches(|c| is_dot_or_space(c) || is_invisible(c));
    format!("{stem}{extension}")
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

    /// Copied from Default_Ignorable_Code_Point in the Unicode standard, then what is blank or only cuts
    /// lines. The code above asks a library instead, so that neither can hide what the other forgot.
    fn is_invisible(c: char) -> bool {
        matches!(c as u32, 0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F
            | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF
            | 0xFFA0 | 0xFFF0..=0xFFF8 | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
            || matches!(c as u32, 0x2028 | 0x2029 | 0x2800 | 0xFFF9..=0xFFFB)
    }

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
        let letters: Vec<char> = name.chars().collect();
        let is_shown = |c: &char| !c.is_ascii() && !c.is_whitespace() && !is_invisible(*c);
        let is_variant = |c: &char| matches!(*c as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF);
        let mut disguises = letters.iter().enumerate().map(|(position, letter)| {
            let before = position.checked_sub(1).map(|before| &letters[before]);
            let after = letters.get(position + 1);
            match *letter as u32 {
                // The parts of an emoji, or of a word in Persian or Hindi.
                0x200C | 0x200D => {
                    !(before.is_some_and(|c| is_shown(c) || is_variant(c))
                        && after.is_some_and(is_shown))
                }
                _ if is_variant(letter) => {
                    let is_key = before.is_some_and(|c| c.is_ascii_digit() || *c == '#')
                        && after == Some(&'\u{20E3}');
                    !(before.is_some_and(is_shown) || is_key)
                }
                _ => letter.is_control() || is_invisible(*letter),
            }
        });
        disguises.any(|is_one| is_one).then_some("has an invisible character")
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
            for filler in [
                "a",
                " ",
                ".",
                "é",
                "📷",
                "e\u{301}",
                "\u{A0}",
                "/",
                "👩\u{200D}",
                "1\u{FE0F}\u{20E3}",
            ] {
                for end in ["", "x", ".", ".txt", " .txt", ". x", ".sixteen_or_more", "CON"] {
                    for count in 0..=200 {
                        check(&format!("{start}{}{end}", filler.repeat(count)));
                    }
                }
            }
        }
    }

    /// Every sequence of up to six pieces of emoji and of what surrounds them.
    #[test]
    fn every_short_mix_of_emoji_pieces_is_harmless() {
        const PIECES: [&str; 8] =
            ["\u{200D}", "\u{FE0F}", "\u{20E3}", "👩", "1", ".", " ", "\u{E0100}"];
        let mut names = vec![String::new()];
        for _ in 0..6 {
            let longer = |name: &String| PIECES.map(|piece| format!("{name}{piece}"));
            names = names.iter().flat_map(longer).collect();
            names.iter().for_each(|name| check(name));
        }
    }

    #[test]
    fn names_of_every_language_and_emoji_stay() {
        for name in [
            "👨\u{200D}👩\u{200D}👧 holiday.jpg",
            "🏳\u{FE0F}\u{200D}🌈.png",
            "👩🏽\u{200D}💻.txt",
            "❤\u{FE0F}.jpg",
            "1\u{FE0F}\u{20E3} first.txt",
            "می\u{200C}خواهم.pdf",
            "क्\u{200D}ष.txt",
            "葛\u{E0100}城.doc",
        ] {
            assert_eq!(clean_name(name), name);
        }
    }

    #[test]
    fn an_extension_cannot_be_pushed_out_of_sight() {
        for blank in ["\u{2800}", "\u{115F}", "\u{FFA0}", "\u{200D}", "\u{FE0F}"] {
            let clean = clean_name(&format!("photo.jpg{}.exe", blank.repeat(40)));
            assert_eq!(clean, format!("photo.jpg{}.exe", "_".repeat(40)));
        }
    }
}
