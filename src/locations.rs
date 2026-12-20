//! The source texts a compiled program's `kgen.source_loc` sites are
//! placed against.
//!
//! Each site reports its line, column, and file
//! ([`crate::mir::resolve_source_locations`]). Only the driver holds the
//! entry's in-memory text; every other file is read from disk when a site
//! first names it.

use crate::lexer::Lexer;
use crate::mir::{MirFunction, SourcePoint, resolve_source_locations};
use crate::token::{LineIndex, SourceSpan, Span, Token};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// The texts sites are placed against, by the source label a span carries.
#[derive(Debug, Default)]
pub struct SourceTexts {
    /// The texts the compilation was handed rather than read: an entry
    /// compiled from memory.
    given: HashMap<String, Arc<SourceText>>,
    /// Each file read from disk, or `None` when it could not be read.
    read: Mutex<HashMap<String, Option<Arc<SourceText>>>>,
}

impl SourceTexts {
    /// The texts of a compilation whose entry, labeled `label`, is `text`.
    pub fn with_entry(label: String, text: &str) -> Self {
        let text = Arc::new(SourceText::new(&label, text));
        Self {
            given: HashMap::from([(label, text)]),
            read: Mutex::default(),
        }
    }

    /// Resolve every `kgen.source_loc` of `functions` against these texts
    /// ([`Self::locate`]): the indexes of the bodies that held one.
    pub fn resolve(&self, functions: &mut [(String, MirFunction)]) -> Vec<usize> {
        functions
            .iter_mut()
            .enumerate()
            .filter_map(|(index, (_, function))| {
                resolve_source_locations(function, &|site| self.locate(site)).then_some(index)
            })
            .collect()
    }

    /// The point the site `site` reports, as the pin
    /// places a call: at its argument list's `(`, a subscript's `[`, and
    /// otherwise at the expression's start. The file is the absolute path
    /// of the site's label. `None` when no text holds the site.
    pub fn locate(&self, site: &SourceSpan) -> Option<SourcePoint> {
        let label = site.source.as_deref()?;
        let source = self.text(label)?;
        let (line, column) = source.line_column(source.call_offset(site.span)?)?;
        Some(SourcePoint {
            line: i64::try_from(line).ok()?,
            column: i64::try_from(column).ok()?,
            file: source.file.clone(),
        })
    }

    fn text(&self, label: &str) -> Option<Arc<SourceText>> {
        if let Some(text) = self.given.get(label) {
            return Some(text.clone());
        }
        let mut read = self
            .read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        read.entry(label.to_string())
            .or_insert_with(|| {
                std::fs::read_to_string(label)
                    .ok()
                    .map(|text| Arc::new(SourceText::new(label, &text)))
            })
            .clone()
    }
}

/// The point the site `site` of an imported package's body reports
/// ([`SourceTexts::locate`]), against the files on disk.
///
/// A package's bodies are finished once a process, whichever compile first
/// reaches them, and a package span never names a compile's in-memory
/// entry, so its point is the same for every compile.
pub fn package_locate(site: &SourceSpan) -> Option<SourcePoint> {
    static PACKAGE_TEXTS: LazyLock<SourceTexts> = LazyLock::new(SourceTexts::default);
    PACKAGE_TEXTS.locate(site)
}

/// One text sites are placed against, indexed by line so a site's line
/// and column cost a search, not a scan from the text's start.
#[derive(Debug)]
struct SourceText {
    text: Box<str>,
    lines: LineIndex,
    /// The absolute path the text's label names.
    file: String,
    /// The offset each span placed so far is reported at
    /// ([`Self::call_offset`]), so each span's text is lexed once however
    /// many ops share it, as every op of a synthesized member shares its
    /// declaration's.
    call_offsets: Mutex<HashMap<Span, Option<usize>>>,
}

impl SourceText {
    fn new(label: &str, text: &str) -> Self {
        Self {
            text: text.into(),
            lines: LineIndex::new(text),
            file: absolute_file(label),
            call_offsets: Mutex::default(),
        }
    }

    /// The byte offset the pin reports a site spanning `span` at
    /// ([`call_point`]); `None` when the text holds no such span.
    fn call_offset(&self, span: Span) -> Option<usize> {
        let mut offsets = self
            .call_offsets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *offsets.entry(span).or_insert_with(|| {
            self.text
                .get(span.0..span.1)
                .map(|fragment| span.0 + call_point(fragment))
        })
    }

    /// The 1-based line and byte column of the byte offset `byte`, as
    /// [`crate::token::line_column`] counts them.
    fn line_column(&self, byte: usize) -> Option<(usize, usize)> {
        self.text
            .is_char_boundary(byte)
            .then(|| self.lines.line_column(byte))
    }
}

/// The absolute path `label` names, its `.` and `..` steps resolved
/// lexically, as the pin spells a file it reports.
fn absolute_file(label: &str) -> String {
    let Ok(path) = std::path::absolute(label) else {
        return label.to_string();
    };
    let mut normal = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normal.pop();
            }
            component => normal.push(component),
        }
    }
    normal.display().to_string()
}

/// The offset in an expression's text `fragment` the pin reports a call
/// of it at: the opener of the bracket list that closes it, when that is
/// not its first token, so a call's `(` and a subscript's `[`; otherwise
/// its start.
fn call_point(fragment: &str) -> usize {
    let brackets: Vec<(Token, usize)> = Lexer::new(fragment)
        .map_while(Result::ok)
        .filter(|(token, _)| {
            !matches!(
                token,
                Token::Newline | Token::Indent | Token::Dedent | Token::Eof
            )
        })
        .map(|(token, span)| (token, span.0))
        .collect();
    let Some((last, _)) = brackets.last() else {
        return 0;
    };
    let opener = match last {
        Token::RParen => Token::LParen,
        Token::RBracket => Token::LBracket,
        _ => return 0,
    };
    let mut depth = 0usize;
    for (index, (token, start)) in brackets.iter().enumerate().rev() {
        if *token == brackets[brackets.len() - 1].0 {
            depth += 1;
        } else if *token == opener {
            depth -= 1;
            if depth == 0 {
                return if index == 0 { 0 } else { *start };
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_index_places_every_offset_as_the_scan_does() {
        let text = "def main():\n    print(\"é\")\n\n    let x = 1\n";
        let source = SourceText::new("probe.mojo", text);
        for byte in 0..=text.len() + 1 {
            assert_eq!(
                source.line_column(byte),
                crate::token::line_column(text, byte),
                "offset {byte}"
            );
        }
    }
}
