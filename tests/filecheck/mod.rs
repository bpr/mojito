//! LLVM's `FileCheck`, as much of it as the tests under `tests/emission/`
//! read: `CHECK`, `-NEXT`, `-SAME`, `-NOT`, `-DAG`, `-LABEL`, and
//! `-COUNT-<n>`, over patterns of literal text, `{{regex}}`,
//! `[[NAME:regex]]`, and `[[NAME]]`.
//!
//! Where it differs from LLVM's it refuses what LLVM accepts: an unknown
//! suffix, a name defined under a `-NOT`, and a name read in the pattern that
//! defines it are errors.

use regex::{Captures, Regex};
use std::collections::HashMap;

/// Match the directives of `checks` spelled with `prefix` against `input`,
/// in order, as `FileCheck --check-prefix=<prefix>` does.
///
/// # Errors
///
/// The first check that does not hold, by its line in `checks`, its pattern,
/// and the line of `input` its search began at; or a directive that does not
/// read.
pub fn check(checks: &str, prefix: &str, input: &str) -> Result<(), String> {
    let checks = directives(checks, prefix)?;
    let lines: Vec<String> = input.lines().map(one_blank).collect();
    let labels = labels(&checks, &lines)?;
    let end = Position {
        line: lines.len(),
        column: 0,
    };
    let mut names = HashMap::new();
    let mut first = 0;
    let mut start = Position::default();
    // Each section runs from its label up to the next one's match.
    for (next, limit) in labels.into_iter().chain([(checks.len(), end)]) {
        let mut section = Section {
            lines: &lines,
            at: start,
            limit,
            names: &mut names,
        };
        section.run(&checks[first..next])?;
        (first, start) = (next, limit);
    }
    Ok(())
}

/// A point of the input. Its order is the input's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    line: usize,
    column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Next,
    Same,
    Not,
    Dag,
    Label,
    Count(usize),
}

#[derive(Debug)]
enum Part {
    Literal(String),
    Regex(String),
    Define(String, String),
    Read(String),
}

#[derive(Debug)]
struct Directive {
    kind: Kind,
    /// Its line in the check file, from 1.
    line: usize,
    pattern: String,
    parts: Vec<Part>,
}

impl Directive {
    /// The pattern as one regex over one line, each name `names` holds
    /// replaced by the text it matched.
    fn regex(&self, names: &HashMap<String, String>) -> Result<Regex, String> {
        let mut regex = String::new();
        for part in &self.parts {
            match part {
                Part::Literal(text) => regex.push_str(&regex::escape(text)),
                Part::Regex(text) => regex.push_str(&format!("(?:{text})")),
                Part::Define(name, text) => regex.push_str(&format!("(?P<{name}>{text})")),
                Part::Read(name) => {
                    regex.push_str(&regex::escape(names.get(name).ok_or_else(|| {
                        self.error(&format!("`{name}` is not defined before it"))
                    })?))
                }
            }
        }
        Regex::new(&regex).map_err(|error| self.error(&error.to_string()))
    }

    fn error(&self, reason: &str) -> String {
        format!("check line {}: `{}`: {reason}", self.line, self.pattern)
    }

    fn defines(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().filter_map(|part| match part {
            Part::Define(name, _) => Some(name.as_str()),
            _ => None,
        })
    }

    fn reads(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().filter_map(|part| match part {
            Part::Read(name) => Some(name.as_str()),
            _ => None,
        })
    }
}

/// The part of the input one label's checks search, and how far they got.
struct Section<'a> {
    lines: &'a [String],
    at: Position,
    limit: Position,
    names: &'a mut HashMap<String, String>,
}

impl Section<'_> {
    /// Run `checks` over the section.
    fn run(&mut self, checks: &[Directive]) -> Result<(), String> {
        // Whether a match precedes, which a `-NEXT` or a `-SAME` needs.
        let mut follows = false;
        let mut absent: Vec<&Directive> = Vec::new();
        let mut rest = checks;
        while let Some((directive, after)) = rest.split_first() {
            if directive.kind == Kind::Not {
                absent.push(directive);
                rest = after;
                continue;
            }
            let from = self.at;
            let (start, taken) = match directive.kind {
                Kind::Dag => {
                    let group = rest
                        .iter()
                        .take_while(|directive| directive.kind == Kind::Dag)
                        .count();
                    (self.unordered(&rest[..group])?, group)
                }
                Kind::Count(count) => {
                    let start = self.next(directive)?;
                    for _ in 1..count {
                        self.next(directive)?;
                    }
                    (start, 1)
                }
                kind => {
                    let start = self.next(directive)?;
                    let crossed = start.line - from.line;
                    let wanted = match kind {
                        Kind::Next => Some(1),
                        Kind::Same => Some(0),
                        _ => None,
                    };
                    if let Some(wanted) = wanted {
                        if !follows {
                            return Err(directive.error("no check before it matches a line"));
                        }
                        if crossed != wanted {
                            return Err(directive.error(&format!(
                                "matched input line {}, but the check before it ended on line {}",
                                start.line + 1,
                                from.line + 1
                            )));
                        }
                    }
                    (start, 1)
                }
            };
            self.refuse(&absent, from, start)?;
            absent.clear();
            follows = true;
            rest = &rest[taken..];
        }
        self.refuse(&absent, self.at, self.limit)
    }

    /// Match `directive` after the last match, and move past it: where it
    /// starts.
    fn next(&mut self, directive: &Directive) -> Result<Position, String> {
        let regex = directive.regex(self.names)?;
        let (start, end, captures) = find(&regex, self.lines, self.at, self.limit)
            .ok_or_else(|| self.missing(directive, self.at))?;
        define(self.names, directive, &captures);
        self.at = end;
        Ok(start)
    }

    /// Match `group`, consecutive `-DAG`s, in any order and apart from each
    /// other, and move past the last: where the first starts.
    fn unordered(&mut self, group: &[Directive]) -> Result<Position, String> {
        let from = self.at;
        let mut matched: Vec<(Position, Position)> = Vec::new();
        for directive in group {
            let regex = directive.regex(self.names)?;
            let mut at = from;
            let (start, end) = loop {
                let (start, end, captures) = find(&regex, self.lines, at, self.limit)
                    .ok_or_else(|| self.missing(directive, from))?;
                match matched
                    .iter()
                    .find(|(other, other_end)| start < *other_end && *other < end)
                {
                    Some((_, other_end)) => at = *other_end,
                    None => {
                        define(self.names, directive, &captures);
                        break (start, end);
                    }
                }
            };
            matched.push((start, end));
        }
        self.at = matched.iter().map(|(_, end)| *end).max().unwrap_or(from);
        Ok(matched
            .iter()
            .map(|(start, _)| *start)
            .min()
            .unwrap_or(from))
    }

    /// Refuse a match of any of `absent` between `from` and `to`.
    fn refuse(&self, absent: &[&Directive], from: Position, to: Position) -> Result<(), String> {
        for directive in absent {
            let regex = directive.regex(self.names)?;
            if let Some((start, ..)) = find(&regex, self.lines, from, to) {
                return Err(directive.error(&format!(
                    "excluded, but input line {} holds it: {}",
                    start.line + 1,
                    self.lines[start.line]
                )));
            }
        }
        Ok(())
    }

    fn missing(&self, directive: &Directive, from: Position) -> String {
        directive.error(&format!(
            "not found from input line {} up to line {}, which starts: {}",
            from.line + 1,
            self.limit.line + 1,
            self.lines
                .get(from.line)
                .map_or("", |line| &line[from.column..])
        ))
    }
}

/// The directives of `checks` spelled with `prefix`, in order.
fn directives(checks: &str, prefix: &str) -> Result<Vec<Directive>, String> {
    let spelled = Regex::new(&format!(
        r"(?:^|[^\w-]){}(?:-([A-Za-z]+)(?:-(\d+))?)?:(.*)$",
        regex::escape(prefix)
    ))
    .map_err(|error| error.to_string())?;
    let mut directives = Vec::new();
    for (index, line) in checks.lines().enumerate() {
        let Some(spelled) = spelled.captures(line) else {
            continue;
        };
        let line = index + 1;
        let pattern = one_blank(spelled[3].trim());
        let count = spelled.get(2).map(|count| count.as_str().parse::<usize>());
        let kind = match (spelled.get(1).map(|suffix| suffix.as_str()), count) {
            (None, None) => Kind::Plain,
            (Some("NEXT"), None) => Kind::Next,
            (Some("SAME"), None) => Kind::Same,
            (Some("NOT"), None) => Kind::Not,
            (Some("DAG"), None) => Kind::Dag,
            (Some("LABEL"), None) => Kind::Label,
            (Some("COUNT"), Some(Ok(count))) if count > 0 => Kind::Count(count),
            (suffix, _) => {
                return Err(format!(
                    "check line {line}: `{prefix}-{}` is no directive",
                    suffix.unwrap_or_default()
                ));
            }
        };
        let directive = Directive {
            kind,
            line,
            parts: parts(&pattern).map_err(|error| format!("check line {line}: {error}"))?,
            pattern,
        };
        if directive.parts.is_empty() {
            return Err(directive.error("an empty pattern"));
        }
        if matches!(kind, Kind::Not | Kind::Label) && directive.defines().next().is_some() {
            return Err(directive.error("a `-NOT` or a `-LABEL` defines no name"));
        }
        if kind == Kind::Label && directive.reads().next().is_some() {
            return Err(directive.error("a `-LABEL` reads no name"));
        }
        if let Some(name) = directive
            .reads()
            .find(|name| directive.defines().any(|defined| defined == *name))
        {
            return Err(directive.error(&format!("`{name}` is read where it is defined")));
        }
        directives.push(directive);
    }
    if directives.is_empty() {
        return Err(format!("no check is spelled with `{prefix}`"));
    }
    Ok(directives)
}

/// The parts of `pattern`.
fn parts(pattern: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(inner) = rest.strip_prefix("{{") {
            let end = inner
                .find("}}")
                .ok_or_else(|| format!("`{rest}` has no `}}}}`"))?;
            parts.push(Part::Regex(inner[..end].to_string()));
            rest = &inner[end + 2..];
        } else if let Some(inner) = rest.strip_prefix("[[") {
            let end = name_end(inner).ok_or_else(|| format!("`{rest}` has no `]]`"))?;
            let (name, regex) = inner[..end]
                .split_once(':')
                .map_or((&inner[..end], None), |(name, regex)| (name, Some(regex)));
            let is_name = name
                .starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
                && name
                    .chars()
                    .all(|each| each.is_ascii_alphanumeric() || each == '_');
            if !is_name {
                return Err(format!("`{name}` is no name"));
            }
            parts.push(regex.map_or_else(
                || Part::Read(name.to_string()),
                |regex| Part::Define(name.to_string(), regex.to_string()),
            ));
            rest = &inner[end + 2..];
        } else {
            let end = ["{{", "[["]
                .iter()
                .filter_map(|open| rest.find(open))
                .min()
                .unwrap_or(rest.len());
            parts.push(Part::Literal(rest[..end].to_string()));
            rest = &rest[end..];
        }
    }
    Ok(parts)
}

/// Where the `]]` closing a name opened before `inner` lies, past the
/// bracketed classes of its regex.
fn name_end(inner: &str) -> Option<usize> {
    let mut depth = 0;
    let mut escaped = false;
    for (at, each) in inner.char_indices() {
        match each {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            ']' if inner[at..].starts_with("]]") => return Some(at),
            _ => {}
        }
    }
    None
}

/// The place among `checks` of each `-LABEL`, with where it matches: each
/// after the one before it, whatever the checks between them match.
fn labels(checks: &[Directive], lines: &[String]) -> Result<Vec<(usize, Position)>, String> {
    let end = Position {
        line: lines.len(),
        column: 0,
    };
    let mut at = Position::default();
    checks
        .iter()
        .enumerate()
        .filter(|(_, directive)| directive.kind == Kind::Label)
        .map(|(index, directive)| {
            let regex = directive.regex(&HashMap::new())?;
            let (start, after, _) = find(&regex, lines, at, end).ok_or_else(|| {
                directive.error(&format!("no such label from input line {}", at.line + 1))
            })?;
            at = after;
            Ok((index, start))
        })
        .collect()
}

/// The first match of `regex` within one line, between `from` and `to`.
fn find<'a>(
    regex: &Regex,
    lines: &'a [String],
    from: Position,
    to: Position,
) -> Option<(Position, Position, Captures<'a>)> {
    (from.line..lines.len().min(to.line + 1)).find_map(|line| {
        let text = if line == to.line {
            &lines[line][..to.column]
        } else {
            &lines[line][..]
        };
        let column = if line == from.line { from.column } else { 0 };
        let captures = (column <= text.len())
            .then(|| regex.captures_at(text, column))
            .flatten()?;
        let whole = captures.get(0)?;
        let at = |column| Position { line, column };
        Some((at(whole.start()), at(whole.end()), captures))
    })
}

/// Keep in `names` what `directive`'s match gave each name it defines.
fn define(names: &mut HashMap<String, String>, directive: &Directive, captures: &Captures<'_>) {
    for name in directive.defines() {
        if let Some(text) = captures.name(name) {
            names.insert(name.to_string(), text.as_str().to_string());
        }
    }
}

/// `line` with each run of blanks as one.
fn one_blank(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    for each in line.chars() {
        let blank = matches!(each, ' ' | '\t');
        if !(blank && text.ends_with(' ')) {
            text.push(if blank { ' ' } else { each });
        }
    }
    text
}
