//! Primitive field decoding: scalars, lists, records, options, and
//! required-field plumbing.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

#[allow(
    clippy::unused_self,
    reason = "TODO: make an associated function or use the receiver"
)]
impl Decoder {
    pub(super) fn dtype(&mut self, value: &Value) -> Option<Dtype> {
        let atom = self.atom(value)?;
        let parsed = Dtype::from_name(atom);
        if parsed.is_none() {
            self.error(value.span, format!("unknown dtype `{atom}`"));
        }
        parsed
    }

    pub(super) fn locations(&mut self, value: &Value) -> SpanTable {
        let mut output = HashMap::new();
        let Ok(values) = self.list(value) else {
            return SpanTable(output);
        };
        for value in values {
            let Ok(fields) = self.record(value, "reg_loc") else {
                continue;
            };
            let Some(reg) = self.identity(self.field(fields, "reg").ok(), "%r") else {
                continue;
            };
            let Some(location) = self.option_value(self.field(fields, "location").ok()) else {
                continue;
            };
            let Some((span, origin)) = self.loc(location) else {
                continue;
            };
            output.insert(reg as u32, (span, origin));
        }
        SpanTable(output)
    }

    /// A `loc` record: a span of a file of the artifact's table, and the
    /// variable a register's span originates in.
    pub(super) fn loc(
        &mut self,
        location: &Value,
    ) -> Option<(SourceSpan, Option<mojito_hir::hir::VarId>)> {
        let fields = self.record(location, "loc").ok()?;
        let file = self.identity(self.field(fields, "file").ok(), "file")?;
        let start = self.uint(self.field(fields, "start").ok().unwrap_or(location))?;
        let end = self.uint(self.field(fields, "end").ok().unwrap_or(location))?;
        if start > end {
            self.error(location.span, "source span start exceeds end");
            return None;
        }
        let origin = self
            .option_identity(self.field(fields, "origin").ok(), "$v")
            .map(|v| v as u32);
        if !self.files.contains_key(&file) {
            self.error(location.span, format!("unknown file{file}"));
            return None;
        }
        let source = self.files.get(&file).cloned().flatten();
        Some((SourceSpan::new(source, (start, end)), origin))
    }

    /// An op's location: a `loc` record, or a `callsite` record naming the
    /// function its code was inlined from, its own location in that
    /// function, and the location of the call it was inlined at.
    pub(super) fn op_loc(&mut self, location: &Value) -> Option<MirLoc> {
        let ValueKind::Record(tag, fields) = &location.kind else {
            return self.loc(location).map(|(span, _)| MirLoc::from(span));
        };
        if tag != "callsite" {
            return self.loc(location).map(|(span, _)| MirLoc::from(span));
        }
        let callee = self.required(location, fields, "callee")?;
        let callee = self.string(callee)?;
        let own = self.required(location, fields, "loc")?;
        let (span, _) = self.loc(own)?;
        let caller = self.required(location, fields, "caller")?;
        let call = self.op_loc(caller)?;
        Some(MirLoc {
            span,
            inlined_at: Some(std::sync::Arc::new(InlinedAt { callee, call })),
        })
    }

    /// A `kgen.source_loc`'s call-site chain, each site naming its file by
    /// path.
    pub(super) fn sites(&mut self, value: &Value) -> Option<Vec<SourceSpan>> {
        let values = self.list(value).ok()?;
        let mut sites = Vec::with_capacity(values.len());
        for value in values {
            let fields = self.record(value, "site").ok()?;
            let path = self.required(value, fields, "path")?;
            let source = match self.option_value(Some(path)) {
                Some(path) => Some(self.string(path)?),
                None => None,
            };
            let start = self.required(value, fields, "start")?;
            let start = self.uint(start)?;
            let end = self.required(value, fields, "end")?;
            let end = self.uint(end)?;
            if start > end {
                self.error(value.span, "source span start exceeds end");
                return None;
            }
            sites.push(SourceSpan::new(source, (start, end)));
        }
        Some(sites)
    }

    pub(super) fn type_map(
        &mut self,
        value: &Value,
        tag: &str,
        id_field: &str,
        prefix: &str,
    ) -> BTreeMap<usize, Ty> {
        let mut out = BTreeMap::new();
        if let Ok(values) = self.list(value) {
            for value in values {
                if let Ok(fields) = self.record(value, tag)
                    && let (Some(id), Some(ty)) = (
                        self.identity(self.field(fields, id_field).ok(), prefix),
                        self.field(fields, "type").ok().and_then(|v| self.ty(v)),
                    )
                    && out.insert(id, ty).is_some()
                {
                    self.error(value.span, format!("duplicate {prefix}{id}"));
                }
            }
        }
        out
    }
    /// The slots of the `var_types` rows `value` whose type is written as a
    /// `ref` record, not a `lit_ref` one: what read as `ref` bindings before
    /// schema 1.224, when the two tags were two types.
    pub(super) fn slots_written_as_ref(
        &mut self,
        value: &Value,
    ) -> std::collections::BTreeSet<u32> {
        let ValueKind::List(rows) = &value.kind else {
            return std::collections::BTreeSet::new();
        };
        rows.iter()
            .filter_map(|row| match &row.kind {
                ValueKind::Record(tag, fields) if tag == "var_type" => Some(fields),
                _ => None,
            })
            .filter(|fields| {
                field_value(fields, "type")
                    .is_some_and(|ty| matches!(&ty.kind, ValueKind::Record(tag, _) if tag == "ref"))
            })
            .filter_map(|fields| self.identity(field_value(fields, "var"), "$v"))
            .filter_map(|slot| u32::try_from(slot).ok())
            .collect()
    }
    pub(super) fn types(&mut self, value: &Value) -> Vec<Ty> {
        self.list(value)
            .map_or_default(|v| v.iter().filter_map(|v| self.ty(v)).collect())
    }
    pub(super) fn strings(&mut self, value: &Value) -> Vec<String> {
        self.list(value)
            .map_or_default(|v| v.iter().filter_map(|v| self.symbol(v)).collect())
    }
    pub(super) fn bools(&mut self, value: &Value) -> Vec<bool> {
        self.list(value)
            .map_or_default(|v| v.iter().filter_map(|v| self.boolean(v)).collect())
    }
    pub(super) fn option_ty(&mut self, value: Option<&Value>) -> Option<Ty> {
        self.option_value(value).and_then(|v| self.ty(v))
    }
    pub(super) fn option_string(&mut self, value: Option<&Value>) -> Option<String> {
        self.option_value(value).and_then(|v| self.string(v))
    }
    pub(super) fn option_identity(&mut self, value: Option<&Value>, prefix: &str) -> Option<usize> {
        self.option_value(value)
            .and_then(|v| self.identity(Some(v), prefix))
    }
    pub(super) fn option_value<'a>(&mut self, value: Option<&'a Value>) -> Option<&'a Value> {
        let value = value?;
        match &value.kind {
            ValueKind::Atom(v) if v == "absent" => None,
            ValueKind::Positional(tag, inner) if tag == "present" => Some(inner),
            _ => {
                self.error(value.span, "expected `absent` or `present(...)`");
                None
            }
        }
    }
    pub(super) fn list<'a>(&mut self, value: &'a Value) -> Result<&'a [Value], ()> {
        if let ValueKind::List(v) = &value.kind {
            Ok(v)
        } else {
            self.error(value.span, "expected list");
            Err(())
        }
    }
    pub(super) fn record<'a>(
        &mut self,
        value: &'a Value,
        expected: &str,
    ) -> Result<&'a [Field], ()> {
        match &value.kind {
            ValueKind::Record(tag, fields) if tag == expected => Ok(fields),
            ValueKind::Record(tag, _) => {
                self.error(
                    value.span,
                    format!("expected `{expected}` record, found `{tag}`"),
                );
                Err(())
            }
            _ => {
                self.error(value.span, format!("expected `{expected}` record"));
                Err(())
            }
        }
    }
    pub(super) fn any_record<'a>(&mut self, value: &'a Value) -> Option<(&'a str, &'a [Field])> {
        if let ValueKind::Record(tag, fields) = &value.kind {
            Some((tag, fields))
        } else {
            self.error(value.span, "expected record");
            None
        }
    }
    pub(super) fn field<'a>(&self, fields: &'a [Field], name: &str) -> Result<&'a Value, ()> {
        let mut found = fields.iter().filter(|f| f.name == name);
        let Some(first) = found.next() else {
            return Err(());
        };
        Ok(&first.value)
    }
    pub(super) fn unknown(&mut self, fields: &[Field], known: &[&str]) {
        let mut seen = std::collections::BTreeSet::new();
        for field in fields {
            if !seen.insert(field.name.as_str()) {
                self.error(field.name_span, format!("duplicate field `{}`", field.name));
            }
            if !known.contains(&field.name.as_str()) {
                self.error(field.name_span, format!("unknown field `{}`", field.name));
            }
        }
    }
    pub(super) fn atom<'a>(&mut self, value: &'a Value) -> Option<&'a str> {
        if let ValueKind::Atom(v) = &value.kind {
            Some(v)
        } else {
            self.error(value.span, "expected word or number");
            None
        }
    }
    pub(super) fn string(&mut self, value: &Value) -> Option<String> {
        if let ValueKind::String(v) = &value.kind {
            Some(v.clone())
        } else {
            self.error(value.span, "expected string");
            None
        }
    }
    pub(super) fn symbol(&mut self, value: &Value) -> Option<String> {
        match &value.kind {
            ValueKind::Atom(v) | ValueKind::String(v) => Some(v.clone()),
            _ => {
                self.error(value.span, "expected symbol");
                None
            }
        }
    }
    /// A symbol spelling read as a reference to that symbol.
    pub(super) fn symbol_ref(&mut self, value: &Value) -> Option<SymbolRef> {
        self.symbol(value).map(SymbolRef::new)
    }
    pub(super) fn uint(&mut self, value: &Value) -> Option<usize> {
        self.atom(value)?.parse().ok().or_else(|| {
            self.error(value.span, "expected unsigned integer");
            None
        })
    }
    pub(super) fn boolean(&mut self, value: &Value) -> Option<bool> {
        match self.atom(value)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => {
                self.error(value.span, "expected boolean");
                None
            }
        }
    }
    pub(super) fn identity(&mut self, value: Option<&Value>, prefix: &str) -> Option<usize> {
        let value = value?;
        let atom = self.atom(value)?;
        atom.strip_prefix(prefix)
            .and_then(|v| v.parse().ok())
            .or_else(|| {
                self.error(value.span, format!("expected {prefix} identity"));
                None
            })
    }
    /// The identity of a binder record (`param`, `type_param`, `value_param`):
    /// its `owner`/`slot` fields, or — in a schema 1.0/1.1 artifact, whose
    /// binders carry only a spelling — one identity per spelling, so the
    /// artifact's own uses still find their declaration.
    pub(super) fn binder_id(
        &mut self,
        value: &Value,
        fields: &[Field],
        name: &str,
    ) -> Option<mojito_types::param_expr::ParamId> {
        if self.field(fields, "owner").is_err() && self.field(fields, "slot").is_err() {
            return Some(mojito_types::param_expr::ParamId::new(
                &format!("$mir-1.1:{name}"),
                0,
            ));
        }
        let owner = self.req(value, fields, "owner", Self::string)?;
        let slot = self.req(value, fields, "slot", Self::uint)?;
        Some(self.upgraded_id(&owner, slot))
    }
    /// A register list a later schema added to a region op or terminator:
    /// 1.82 a loop's `results` and a break's `values`, 1.83 a loop's
    /// `operands` and `arguments` and a continue's `values`, 1.84 an
    /// `if`'s and a `match`'s `else_arguments`, an elif's
    /// `condition_arguments` and `then_arguments`, a case's `arguments`, and
    /// an elifcond's and a `match.next`'s `values`. An older
    /// artifact's op carried none, so its absence reads exactly as empty.
    pub(super) fn added_regs(&mut self, fields: &[Field], name: &str) -> Vec<Reg> {
        self.field(fields, name)
            .map_or_else(|()| Vec::new(), |found| self.regs(found))
    }
    /// A field the canonical emitter always writes; absence is a diagnostic,
    /// never a silent default.
    pub(super) fn required<'a>(
        &mut self,
        value: &Value,
        fields: &'a [Field],
        name: &str,
    ) -> Option<&'a Value> {
        if let Ok(found) = self.field(fields, name) {
            Some(found)
        } else {
            self.error(value.span, format!("missing required field `{name}`"));
            None
        }
    }
    /// Look up a required field and decode it in one step — the nesting
    /// `self.decode(self.required(..)?)` would borrow the decoder twice.
    pub(super) fn req<T>(
        &mut self,
        value: &Value,
        fields: &[Field],
        name: &str,
        decode: impl FnOnce(&mut Self, &Value) -> Option<T>,
    ) -> Option<T> {
        if let Ok(found) = self.field(fields, name) {
            decode(self, found)
        } else {
            self.error(value.span, format!("missing required field `{name}`"));
            None
        }
    }
    pub(super) fn positional_value<'a>(
        &mut self,
        value: &'a Value,
    ) -> Option<(&'a str, &'a Value)> {
        if let ValueKind::Positional(tag, inner) = &value.kind {
            Some((tag, inner))
        } else {
            self.error(value.span, "expected tagged value");
            None
        }
    }
    pub(super) fn option_uint(&mut self, value: &Value) -> Option<usize> {
        self.option_value(Some(value)).and_then(|v| self.uint(v))
    }
    pub(super) fn uint32(&mut self, value: &Value) -> Option<u32> {
        let parsed = self.atom(value)?.parse().ok();
        if parsed.is_none() {
            self.error(value.span, "expected unsigned 32-bit integer");
        }
        parsed
    }
    pub(super) fn int64(&mut self, value: &Value) -> Option<i64> {
        let parsed = self.atom(value)?.parse().ok();
        if parsed.is_none() {
            self.error(value.span, "expected integer");
        }
        parsed
    }
    pub(super) fn uint64(&mut self, value: &Value) -> Option<u64> {
        let parsed = self.atom(value)?.parse().ok();
        if parsed.is_none() {
            self.error(value.span, "expected unsigned integer");
        }
        parsed
    }
    pub(super) fn float_bits(&mut self, value: &Value) -> Option<u64> {
        let atom = self.atom(value)?;
        let parsed = (atom.len() == 16)
            .then(|| u64::from_str_radix(atom, 16).ok())
            .flatten();
        if parsed.is_none() {
            self.error(value.span, "expected 16 lowercase hex digits");
        }
        parsed
    }
    pub(super) fn int_literal(&mut self, value: &Value) -> Option<IntLiteral> {
        let parsed = parse_int_literal(self.atom(value)?);
        if parsed.is_none() {
            self.error(value.span, "expected integer literal");
        }
        parsed
    }
    pub(super) fn float_literal(&mut self, value: &Value) -> Option<FloatLiteral> {
        let parsed = FloatLiteral::parse_exact(self.atom(value)?);
        if parsed.is_none() {
            self.error(value.span, "expected exact float literal");
        }
        parsed
    }
    pub(super) fn mark(&mut self, path: impl Into<String>, span: (usize, usize)) {
        self.source_map.entries.insert(path.into(), span);
    }
    pub(super) fn error(&mut self, span: (usize, usize), message: impl Into<String>) {
        if self.diagnostics.len() < MAX_DIAGNOSTICS {
            self.diagnostics.push(diagnostic(span, message));
        }
    }
}

/// The value of the field `name` among `fields`, reporting nothing.
fn field_value<'a>(fields: &'a [Field], name: &str) -> Option<&'a Value> {
    fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| &field.value)
}
