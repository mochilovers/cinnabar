use std::borrow::Borrow;
use std::fmt::{self, Write};
use std::hash::{Hash, Hasher};
use std::ops::Deref;

const ROOM: usize = 22;

#[derive(Clone)]
enum Held {
    Short(u8, [u8; ROOM]),
    Long(Box<str>),
}

#[derive(Clone)]
pub struct Text(Held);

macro_rules! text {
    ($($arg:tt)*) => {
        $crate::text::Text::made(format_args!($($arg)*))
    };
}

pub(crate) use text;

impl Text {
    pub const fn new() -> Text {
        Text(Held::Short(0, [0; ROOM]))
    }

    pub fn made(args: fmt::Arguments) -> Text {
        let mut making = Making {
            len: 0,
            short: [0; ROOM],
            long: String::new(),
        };

        let _ = making.write_fmt(args);

        match making.long.is_empty() {
            true => Text(Held::Short(making.len, making.short)),
            false => Text(Held::Long(making.long.into_boxed_str())),
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        match &self.0 {
            Held::Short(len, bytes) => bytes.get(..*len as usize).unwrap_or_default(),
            Held::Long(text) => text.as_bytes(),
        }
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            Held::Short(..) => str::from_utf8(self.as_bytes()).unwrap_or_default(),
            Held::Long(text) => text,
        }
    }

    pub fn make_ascii_lowercase(&mut self) {
        match &mut self.0 {
            Held::Short(_, bytes) => bytes.make_ascii_lowercase(),
            Held::Long(text) => text.make_ascii_lowercase(),
        }
    }
}

struct Making {
    len: u8,
    short: [u8; ROOM],
    long: String,
}

impl Write for Making {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let at = self.len as usize;
        if self.long.is_empty() {
            if let Some(room) = self.short.get_mut(at..at + text.len()) {
                room.copy_from_slice(text.as_bytes());
                self.len += text.len() as u8;

                return Ok(());
            }

            self.long.reserve((at + text.len()).max(2 * ROOM));
            self.long.push_str(str::from_utf8(&self.short[..at]).unwrap_or_default());
        }

        self.long.push_str(text);

        Ok(())
    }
}

impl Default for Text {
    fn default() -> Text {
        Text::new()
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for Text {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        let mut short = [0; ROOM];

        match short.get_mut(..text.len()) {
            Some(room) => {
                room.copy_from_slice(text.as_bytes());

                Text(Held::Short(text.len() as u8, short))
            }
            None => Text(Held::Long(text.into())),
        }
    }
}

impl From<&[u8]> for Text {
    fn from(bytes: &[u8]) -> Text {
        match str::from_utf8(bytes) {
            Ok(text) if text.is_ascii() => Text::from(text),
            _ => crate::text_of(bytes).into(),
        }
    }
}

impl From<String> for Text {
    fn from(text: String) -> Text {
        match text.len() <= ROOM {
            true => Text::from(text.as_str()),
            false => Text(Held::Long(text.into_boxed_str())),
        }
    }
}

impl From<Text> for String {
    fn from(text: Text) -> String {
        match text.0 {
            Held::Short(..) => text.as_str().to_owned(),
            Held::Long(text) => text.into_string(),
        }
    }
}

macro_rules! numbers {
    ($($kind:ty)*) => {
        $(impl From<$kind> for Text {
            fn from(value: $kind) -> Text {
                Text::from(value.format_into(&mut std::fmt::NumBuffer::new()))
            }
        })*
    };
}

numbers!(u8 u16 u32 u64 usize i32 i64);

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Eq for Text {}

impl PartialEq<str> for Text {
    fn eq(&self, other: &str) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl Hash for Text {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

const SPACES: &str = "                                                                ";

#[inline]
pub fn write_spaces(out: &mut String, mut count: usize) {
    while count > SPACES.len() {
        out.push_str(SPACES);
        count -= SPACES.len();
    }

    out.push_str(&SPACES[..count]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_small_as_a_string_and_the_same_text() {
        assert_eq!(size_of::<Text>(), 24);
        assert_eq!(size_of::<Option<Text>>(), 24);

        for len in 0..60 {
            let whole = "añb\u{f7ff}c0123456789".repeat(4);
            let end = whole.floor_char_boundary(len);
            let plain = &whole[..end];
            let split = plain.floor_char_boundary(end / 2);
            for held in [
                Text::from(plain),
                Text::from(plain.to_owned()),
                text!("{plain}"),
                text!("{}{}", &plain[..split], &plain[split..]),
            ] {
                assert_eq!(held, plain);
                assert_eq!(held.clone(), held);
                assert_eq!(held.as_str(), plain);
                assert_eq!(held.to_string(), plain);
                assert_eq!(format!("{held:?}"), format!("{plain:?}"));

                let map: crate::FxSet<Text> = [held.clone()].into_iter().collect();
                assert!(map.contains(plain));
                assert_eq!(String::from(held), plain);
            }
        }
    }

    #[test]
    fn numbers_and_case() {
        assert_eq!(Text::from(u64::MAX), "18446744073709551615");
        assert_eq!(Text::from(i64::MIN), "-9223372036854775808");
        assert_eq!(Text::from(0u8), "0");

        let mut long = Text::from("A Name That Does Not Fit In The Room");
        long.make_ascii_lowercase();
        assert_eq!(long, "a name that does not fit in the room");

        let mut short = Text::from("Short");
        short.make_ascii_lowercase();
        assert_eq!(short, "short");
        assert_eq!(Text::default(), "");
    }
}
