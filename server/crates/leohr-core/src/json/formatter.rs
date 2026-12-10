//! serde_json formatters that escape strings exactly like System.Text.Json.
//!
//! * [`Relaxed`] — ASP.NET MVC responses (`JavaScriptEncoder.UnsafeRelaxedJsonEscaping`): `<>&'+` and non-ASCII
//!   letters stay as-is; control/format characters and everything outside the BMP (emoji) become `\uXXXX`.
//! * [`DefaultEncoder`] — a bare `JsonSerializer.Serialize(v)` (`JavaScriptEncoder.Default`), which the C# server
//!   used for JSON stored in text columns: everything outside printable ASCII plus `"&'+<>\`` is escaped.
//!
//! Hex digits are upper-case, as .NET writes them.

use std::io;

use serde::Serialize;
use serde_json::ser::{CharEscape, Formatter};

/// The ASP.NET response encoder.
#[derive(Debug, Clone, Copy, Default)]
pub struct Relaxed;

/// The plain `JsonSerializer.Serialize` encoder.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultEncoder;

/// Serializes `value` like an ASP.NET JSON response body.
pub fn to_vec_relaxed<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(256);
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, Relaxed))?;
    Ok(out)
}

/// Serializes `value` like C# `JsonSerializer.Serialize(value)` with default options.
pub fn to_string_default_encoder<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<String> {
    let mut out = Vec::with_capacity(64);
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, DefaultEncoder))?;
    // Only ASCII is ever written.
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Characters the relaxed encoder still escapes: C1 controls, format/separator characters, private use,
/// non-characters and everything outside the Basic Multilingual Plane.
fn relaxed_must_escape(c: char) -> bool {
    matches!(c as u32,
        0x7F..=0xA0
        | 0xAD
        | 0x0600..=0x0605
        | 0x061C
        | 0x06DD
        | 0x070F
        | 0x1680
        | 0x180E
        | 0x2000..=0x200F
        | 0x2028..=0x202F
        | 0x205F..=0x2064
        | 0x2066..=0x206F
        | 0x3000
        | 0xE000..=0xF8FF
        | 0xFDD0..=0xFDEF
        | 0xFEFF
        | 0xFFF9..=0xFFFB
        | 0xFFFE..
    )
}

fn default_must_escape(c: char) -> bool {
    !(' '..='~').contains(&c) || matches!(c, '"' | '&' | '\'' | '+' | '<' | '>' | '\\' | '`')
}

fn write_unicode_escape<W: ?Sized + io::Write>(writer: &mut W, c: char) -> io::Result<()> {
    let mut units = [0u16; 2];
    for unit in c.encode_utf16(&mut units) {
        write!(writer, "\\u{unit:04X}")?;
    }
    Ok(())
}

fn write_escaped<W: ?Sized + io::Write>(
    writer: &mut W,
    fragment: &str,
    must_escape: fn(char) -> bool,
) -> io::Result<()> {
    let mut start = 0;
    for (i, c) in fragment.char_indices() {
        if must_escape(c) {
            writer.write_all(&fragment.as_bytes()[start..i])?;
            write_unicode_escape(writer, c)?;
            start = i + c.len_utf8();
        }
    }
    writer.write_all(&fragment.as_bytes()[start..])
}

fn write_short_escape<W: ?Sized + io::Write>(writer: &mut W, escape: CharEscape, quote: &[u8]) -> io::Result<()> {
    match escape {
        CharEscape::Quote => writer.write_all(quote),
        CharEscape::ReverseSolidus => writer.write_all(b"\\\\"),
        CharEscape::Solidus => writer.write_all(b"/"),
        CharEscape::Backspace => writer.write_all(b"\\b"),
        CharEscape::FormFeed => writer.write_all(b"\\f"),
        CharEscape::LineFeed => writer.write_all(b"\\n"),
        CharEscape::CarriageReturn => writer.write_all(b"\\r"),
        CharEscape::Tab => writer.write_all(b"\\t"),
        CharEscape::AsciiControl(byte) => write!(writer, "\\u{byte:04X}"),
    }
}

impl Formatter for Relaxed {
    fn write_string_fragment<W: ?Sized + io::Write>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()> {
        write_escaped(writer, fragment, relaxed_must_escape)
    }

    fn write_char_escape<W: ?Sized + io::Write>(&mut self, writer: &mut W, escape: CharEscape) -> io::Result<()> {
        write_short_escape(writer, escape, b"\\\"")
    }
}

impl Formatter for DefaultEncoder {
    fn write_string_fragment<W: ?Sized + io::Write>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()> {
        write_escaped(writer, fragment, default_must_escape)
    }

    fn write_char_escape<W: ?Sized + io::Write>(&mut self, writer: &mut W, escape: CharEscape) -> io::Result<()> {
        write_short_escape(writer, escape, b"\\u0022")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaxed_matches_aspnet_output() {
        let out = to_vec_relaxed("Probe <>&'\"+` Привіт 😀 é").unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            r#""Probe <>&'\"+` Привіт \uD83D\uDE00 é""#
        );
    }

    #[test]
    fn default_encoder_escapes_html_and_non_ascii() {
        let out = to_string_default_encoder(&["a\"b<é>"]).unwrap();
        assert_eq!(out, r#"["a\u0022b\u003C\u00E9\u003E"]"#);
    }
}
