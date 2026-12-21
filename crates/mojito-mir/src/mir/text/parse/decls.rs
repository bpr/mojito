//! Artifact header plus struct/function declaration decoding.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Decoder {
    pub(super) fn new(legacy: bool, minor: u16) -> Self {
        Self {
            diagnostics: Vec::new(),
            source_map: ArtifactSourceMap::default(),
            files: BTreeMap::new(),
            context: ParamContext::new(),
            legacy_binders: legacy.then(HashMap::new),
            binder_metas: HashMap::new(),
            register_binders: HashMap::new(),
            unlabeled_tries: false,
            legacy_raise: None,
            legacy_raises: false,
            bare_literal_rows: false,
            minor,
            pack_upgrades: packs::PackUpgrades::default(),
            legacy_edge_errors: Vec::new(),
            legacy_calls: Vec::new(),
        }
    }

    pub(super) fn program(
        mut self,
        value: &Value,
    ) -> Result<(MirProgram, ArtifactSourceMap), Vec<ArtifactDiagnostic>> {
        self.mark("artifact", value.span);
        if self.legacy_binders.is_some() {
            self.legacy_binders = Some(Self::legacy_value_binders(value));
        }
        if self.minor <= 159 {
            self.scan_pack_upgrades(value);
        }
        let Ok(fields) = self.record(value, "artifact") else {
            return Err(self.diagnostics);
        };
        let Ok(features) = self.field(fields, "features") else {
            self.error(value.span, "missing required field `features`");
            return Err(self.diagnostics);
        };
        if self.list(features).is_ok_and(|v| !v.is_empty()) {
            self.error(features.span, "features decoding is not available");
        }
        let Ok(files) = self.field(fields, "files") else {
            self.error(value.span, "missing required field `files`");
            return Err(self.diagnostics);
        };
        self.decode_files(files);
        let Ok(structs) = self.field(fields, "structs") else {
            self.error(value.span, "missing required field `structs`");
            return Err(self.diagnostics);
        };
        let structs = self.struct_declarations(structs);
        let Ok(decls) = self.field(fields, "decls") else {
            self.error(value.span, "missing required field `decls`");
            return Err(self.diagnostics);
        };
        let function_declarations = self.function_declarations(decls);
        let mut functions = Vec::new();
        let Ok(function_values) = self.field(fields, "functions") else {
            self.error(value.span, "missing required field `functions`");
            return Err(self.diagnostics);
        };
        let Ok(function_values) = self.list(function_values) else {
            return Err(self.diagnostics);
        };
        let mut legacy = LegacyOperandTables::default();
        for value in function_values {
            if let Some(function) = self.function(value, &function_declarations) {
                legacy.push_function(self.paired_legacy_calls(value, &function));
                functions.push(function);
            }
        }
        // Schema 1.9 lists the declared traits, which schema 1.42 records
        // with their parents; an older artifact names none.
        let traits = self
            .field(fields, "traits")
            .ok()
            .and_then(|value| self.list(value).ok())
            .map_or_default(|values| {
                values
                    .iter()
                    .filter_map(|value| self.trait_declaration(value))
                    .collect()
            });
        self.unknown(
            fields,
            &[
                "features",
                "files",
                "traits",
                "structs",
                "decls",
                "functions",
            ],
        );
        let mut declarations = MirDeclarations {
            structs,
            functions: function_declarations,
            traits,
            imported: None,
            collectors: mojito_checked::declarations::CollectorParams::default(),
        };
        if self.minor < 175 {
            declarations.decide_register_passability();
        }
        // Schema 1.192 passes each operand a callee takes by address as a
        // reference to the caller's storage; an older call may pass a
        // value beside the place it reads.
        // Each upgrade below reads an older call's operand places from
        // `legacy`, which the decoder filled as it read them.
        if !self.diagnostics.is_empty() {
            return Err(self.diagnostics);
        }
        if self.minor < 192 {
            crate::mir::call_addresses::upgrade_call_operands(
                &mut functions,
                &declarations,
                &legacy,
            );
        } else if self.minor < 198 {
            // Schema 1.198 passes the reference a `ref` binding's slot holds
            // as its by-address operand; an older call reads the value
            // through it.
            crate::mir::call_addresses::upgrade_stored_handles(
                &mut functions,
                &declarations,
                &legacy,
            );
        }
        // Schema 1.199 passes a `def(...)` bound's callee to its
        // `__call__` requirement by address; an older call passes the value.
        if self.minor < 199 {
            crate::mir::bound_calls::upgrade_bound_receivers(&mut functions, &legacy);
        }
        // Schema 1.200 passes a `deinit` receiver as the call consumes it:
        // a memory-only one by address, a register-passable one moved out
        // of its storage; an older call names that storage by its receiver
        // place.
        if self.minor < 200 {
            crate::mir::deinit_receivers::upgrade_deinit_receivers(
                &mut functions,
                &declarations,
                &legacy,
            );
        }
        // Schema 1.204 gives a call its callee's whole declared list; an
        // older call carries the argument view.
        if self.minor < 204 {
            crate::mir::nested::upgrade_call_parameter_lists(&mut functions, &declarations);
        }
        // Schema 1.205 gives a call's solved arguments a value for every
        // declared parameter; an older call's bind the argument view.
        if self.minor < 205 {
            crate::mir::nested::upgrade_instantiated_arguments(&mut functions, &declarations);
        }
        // Schema 1.206 orders a struct instance's arguments by its declared
        // list, each origin in place; an older instance carries its origins
        // as a tail after its type and value arguments.
        if self.minor < 206 {
            crate::mir::nested::upgrade_struct_instance_arguments(
                &mut functions,
                &mut declarations,
            );
        }
        // Schema 1.209 gives a struct instance an argument for each of its
        // origins' `mut=` binders; an older instance holds none.
        if self.minor < 209 {
            crate::mir::nested::upgrade_struct_instance_mutability(
                &mut functions,
                &mut declarations,
            );
        }
        // Schema 1.213 spells a member's own struct at every declared
        // parameter, upstream's `Self`; an older member spells it bare.
        if self.minor < 213 {
            crate::mir::nested::upgrade_bare_owner_spellings(&mut functions, &mut declarations);
        }
        // Schema 1.277 calls a requirement through a trait bound by its
        // witness (`call.param`); an older call names the requirement's
        // dispatch symbol as a `call.method`.
        if self.minor < 277 {
            for (_, function) in &mut functions {
                crate::mir::call_witnesses(function, &declarations);
            }
        }
        // Schema 1.278 builds a type parameter's construction through its
        // initializer's witness; an older `type.construct` names the type
        // alone.
        if self.minor < 278 {
            for (_, function) in &mut functions {
                crate::mir::upgrade_initializer_witnesses(function, &declarations);
            }
        }
        // Schema 1.289 makes an initializer's `out self` its result; an
        // older initializer binds it as its receiver, slot 0.
        if self.minor < 289 {
            crate::mir::upgrade_initializer_results(&mut functions, &mut declarations);
        }
        if self.diagnostics.is_empty() {
            Ok((
                MirProgram {
                    functions,
                    declarations,
                    invariant_errors: Vec::new(),
                },
                self.source_map,
            ))
        } else {
            Err(self.diagnostics)
        }
    }

    /// The operand places kept for the call-shaped instructions of
    /// `function`, just read from `value`; an older artifact whose places
    /// do not pair one to one with those instructions is reported, so no
    /// upgrade reads a call's places off another call.
    pub(super) fn paired_legacy_calls(
        &mut self,
        value: &Value,
        (name, function): &(String, MirFunction),
    ) -> Vec<LegacyCallPlaces> {
        let calls = std::mem::take(&mut self.legacy_calls);
        let shaped = call_shaped_count(function);
        if self.minor < 202 && self.diagnostics.is_empty() && calls.len() != shaped {
            self.error(
                value.span,
                format!(
                    "function `{name}` has {shaped} call-shaped instructions but {} \
                     operand place tables",
                    calls.len()
                ),
            );
        }
        calls
    }

    pub(super) fn struct_declarations(&mut self, value: &Value) -> Vec<MirStructDeclaration> {
        self.list(value).map_or_default(|values| {
            values
                .iter()
                .filter_map(|v| self.struct_declaration(v))
                .collect()
        })
    }

    pub(super) fn struct_declaration(&mut self, value: &Value) -> Option<MirStructDeclaration> {
        let fields = self.record(value, "struct").ok()?;
        let name = self.req(value, fields, "name", Self::symbol)?;
        // Before schema 1.225 a field typed with the `ref` record tag, not
        // the `lit_ref` one, was a declared `ref` field.
        let mut ref_tagged_fields = Vec::new();
        let struct_fields = {
            let field = self.required(value, fields, "fields")?;
            let Ok(values) = self.list(field) else {
                return None;
            };
            let mut entries = Vec::new();
            for entry in values {
                let Ok(entry_fields) = self.record(entry, "field") else {
                    continue;
                };
                let field_name = self.req(entry, entry_fields, "name", Self::symbol);
                let ref_tagged = self
                    .field(entry_fields, "type")
                    .is_ok_and(|ty| matches!(&ty.kind, ValueKind::Record(tag, _) if tag == "ref"));
                let field_ty = self.req(entry, entry_fields, "type", Self::ty);
                self.unknown(entry_fields, &["name", "type"]);
                if let (Some(field_name), Some(field_ty)) = (field_name, field_ty) {
                    if ref_tagged {
                        ref_tagged_fields.push(field_name.clone());
                    }
                    entries.push((field_name, field_ty));
                }
            }
            entries
        };
        // Schema 1.199 drops the list of `mut self` methods, which only a
        // receiver write-back read.
        if self.minor < 199 {
            self.required(value, fields, "mut_self_methods")?;
        }
        let mut param_decls =
            self.req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?;
        // Schema 1.168 through 1.205 list the struct's origin parameter ids
        // beside a declared list that may hold no binder for them; each
        // becomes an origin binder after the rest, where the instance's
        // origin tail sat.
        if self.minor < 206
            && let Ok(ids) = self.field(fields, "origin_params")
            && let Ok(ids) = self.list(ids)
        {
            for id in ids {
                let origin = match &id.kind {
                    ValueKind::Positional(tag, inner) if tag == "origin_param" => {
                        self.uint32(inner).map(OriginParamId)
                    }
                    _ => {
                        self.error(id.span, "expected `origin_param(N)`");
                        None
                    }
                };
                if let Some(origin) = origin
                    && !param_decls.iter().any(|decl| {
                        matches!(decl, ParamDecl::Origin { origin: declared, .. } if *declared == origin)
                    })
                {
                    param_decls.push(ParamDecl::Origin {
                        id: mojito_types::param_expr::ParamId::new(&name, origin.0 as usize),
                        name: format!("origin{}", origin.0),
                        origin,
                        mutability: mojito_types::types::OriginMutability::Fixed(false),
                        infer_only: true,
                        keyword_only: false,
                        lit: false,
                        mlir_origin: None,
                    });
                }
            }
        }
        let explicit_destroy_message =
            self.req(value, fields, "explicit_destroy_message", |d, v| {
                Some(d.option_string(Some(v)))
            })?;
        let explicit_destructors = {
            let field = self.required(value, fields, "explicit_destructors")?;
            self.explicit_destructors(field)
        };
        // Schema 1.41 says whether the message was declared and which fields
        // carry their own obligation; an older artifact says neither.
        let declared = self
            .field(fields, "explicit_destroy_declared")
            .ok()
            .and_then(|field| self.boolean(field))
            .unwrap_or(false);
        let obligated_fields = self
            .field(fields, "explicit_destroy_fields")
            .ok()
            .and_then(|entries| self.list(entries).ok())
            .map_or_default(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let entry_fields = self.record(entry, "field").ok()?;
                        let name = self.req(entry, entry_fields, "name", Self::symbol);
                        let owner = self.req(entry, entry_fields, "struct", Self::symbol);
                        self.unknown(entry_fields, &["name", "struct"]);
                        Some((name?, owner?))
                    })
                    .collect()
            });
        let explicit_destroy = explicit_destroy_message.map(|message| {
            mojito_checked::declaration::ExplicitDestroyObligation {
                message,
                declared,
                fields: obligated_fields,
            }
        });
        // Schema 1.9 carries the conformance rows, and schema 1.42 the
        // declared conformances; an older artifact has none.
        let conformances = self.conformance_rows(fields, "conformances");
        let declared = self.conformance_rows(fields, "declared");
        // Schema 1.12 carries the associated types; an older artifact has none.
        let associated_types = self
            .field(fields, "associated_types")
            .ok()
            .and_then(|members| self.list(members).ok())
            .map_or_default(|members| {
                members
                    .iter()
                    .filter_map(|member| {
                        let member_fields = self.record(member, "associated_type").ok()?;
                        let name = self.req(member, member_fields, "name", Self::symbol);
                        let ty = self.req(member, member_fields, "type", Self::ty);
                        self.unknown(member_fields, &["name", "type"]);
                        Some((name?, ty?))
                    })
                    .collect()
            });
        // Schema 1.46 carries the parameterized members; an older artifact
        // has none.
        let parameterized_associated_types = self
            .field(fields, "parameterized_associated_types")
            .ok()
            .and_then(|members| self.list(members).ok())
            .map_or_default(|members| {
                members
                    .iter()
                    .filter_map(|member| self.parameterized_associated_type(member))
                    .collect()
            });
        // Schema 1.36 carries the value members; an older artifact has none.
        let associated_values = self
            .field(fields, "associated_values")
            .ok()
            .and_then(|members| self.list(members).ok())
            .map_or_default(|members| {
                members
                    .iter()
                    .filter_map(|member| {
                        let member_fields = self.record(member, "associated_value").ok()?;
                        let name = self.req(member, member_fields, "name", Self::symbol);
                        let value = self.req(member, member_fields, "value", Self::param_expr);
                        self.unknown(member_fields, &["name", "value"]);
                        Some((name?, value?))
                    })
                    .collect()
            });
        // Schema 1.80 carries the parameterized value members; an older
        // artifact, or a struct that declares none, has none.
        let parameterized_associated_values = self
            .field(fields, "parameterized_associated_values")
            .ok()
            .and_then(|members| self.list(members).ok())
            .map_or_default(|members| {
                members
                    .iter()
                    .filter_map(|member| {
                        let member_fields =
                            self.record(member, "parameterized_associated_value").ok()?;
                        let name = self.req(member, member_fields, "name", Self::symbol);
                        let params = self.req(member, member_fields, "params", |d, v| {
                            Some(d.param_decls(v))
                        });
                        let body = self.req(member, member_fields, "value", Self::param_expr);
                        self.unknown(member_fields, &["name", "params", "value"]);
                        Some(mojito_checked::declaration::ParameterizedAssociatedValue {
                            name: name?,
                            params: params?,
                            body: body?,
                        })
                    })
                    .collect()
            });
        // Schema 1.65 carries the member table; an artifact without one
        // owns no lifecycle member.
        let members = self
            .field(fields, "members")
            .ok()
            .and_then(|entries| self.list(entries).ok())
            .map_or_default(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| {
                        let entry_fields = self.record(entry, "member").ok()?;
                        let member = self.req(entry, entry_fields, "name", Self::symbol);
                        let symbol = self.req(entry, entry_fields, "symbol", Self::symbol);
                        self.unknown(entry_fields, &["name", "symbol"]);
                        Some(crate::mir::MirStructMember {
                            member: member?,
                            symbol: symbol?,
                        })
                    })
                    .collect()
            });
        // Schema 1.89 carries the witness tables; an older artifact, or a
        // struct that declares no conformance with method requirements, has
        // none.
        let witness_tables = self
            .field(fields, "witness_tables")
            .ok()
            .and_then(|tables| self.list(tables).ok())
            .map_or_default(|tables| {
                tables
                    .iter()
                    .filter_map(|table| self.witness_table(table))
                    .collect()
            });
        // Schema 1.225 through 1.240 name the fields declared `ref`, and an
        // older artifact's are the fields the `ref` type tag types. Schema
        // 1.241 removed the `ref` field, which upstream has no form of, and
        // an older one has no value-field reading: the declaration is
        // rejected.
        let ref_fields = if self.minor < 225 {
            ref_tagged_fields
        } else if self.minor < 241 {
            self.field(fields, "ref_fields")
                .ok()
                .and_then(|names| self.list(names).ok())
                .map_or_default(|names| names.iter().filter_map(|name| self.symbol(name)).collect())
        } else {
            Vec::new()
        };
        if !ref_fields.is_empty() {
            self.error(
                value.span,
                format!(
                    "struct `{name}` declares `ref` field(s) `{}`, which MIR 1.241 removed \
                     with the `ref` field; re-emit the artifact",
                    ref_fields.join("`, `")
                ),
            );
            return None;
        }
        let provided_defaults = self
            .field(fields, "provided_defaults")
            .map_or_else(|()| Vec::new(), |entries| self.provided_defaults(entries));
        // Schema 1.175 says whether the struct declares register-passability
        // unconditionally, written only when it does; an older artifact's
        // answer is decided from its declared rows once its traits are read.
        let register_passable = self
            .field(fields, "register_passable")
            .ok()
            .and_then(|field| self.boolean(field))
            .unwrap_or(false);
        let transparent_wrapper = self.transparent_wrapper(fields, struct_fields.len());
        // Schema 1.138's declaring module path; a struct without one has
        // none.
        let module = self
            .field(fields, "module")
            .ok()
            .and_then(|module| self.string(module))
            .unwrap_or_default();
        let known: &[&str] = &[
            "name",
            "module",
            "fields",
            "mut_self_methods",
            "fieldwise_init",
            "ref_fields",
            "param_decls",
            "origin_params",
            "explicit_destroy_message",
            "explicit_destructors",
            "provided_defaults",
            "explicit_destroy_declared",
            "explicit_destroy_fields",
            "conformances",
            "declared",
            "register_passable",
            "transparent_wrapper",
            "associated_types",
            "parameterized_associated_types",
            "associated_values",
            "parameterized_associated_values",
            "members",
            "witness_tables",
        ];
        let known: Vec<&str> = known
            .iter()
            .copied()
            .filter(|field| self.minor < 199 || *field != "mut_self_methods")
            // Schemas before 1.275 write a fieldwise struct's mark, which
            // the reader ignores.
            .filter(|field| self.minor < 275 || *field != "fieldwise_init")
            .filter(|field| self.minor < 206 || *field != "origin_params")
            .filter(|field| self.minor >= 271 || *field != "transparent_wrapper")
            .filter(|field| (225..241).contains(&self.minor) || *field != "ref_fields")
            .collect();
        self.unknown(fields, &known);
        Some(MirStructDeclaration {
            name,
            module,
            fields: struct_fields,
            param_decls,
            explicit_destructors,
            provided_defaults,
            explicit_destroy,
            conformances,
            declared,
            register_passable,
            transparent_wrapper,
            associated_types,
            parameterized_associated_types,
            associated_values,
            parameterized_associated_values,
            members,
            witness_tables,
        })
    }

    /// A struct's `explicit_destructors`: each named `deinit self` method,
    /// beside whether it raises.
    fn explicit_destructors(&mut self, field: &Value) -> HashMap<String, bool> {
        let mut destructors = HashMap::new();
        if let Ok(values) = self.list(field) {
            for entry in values {
                let Ok(entry_fields) = self.record(entry, "destructor") else {
                    continue;
                };
                let destructor_name = self.req(entry, entry_fields, "name", Self::symbol);
                let raises = self.req(entry, entry_fields, "raises", Self::boolean);
                self.unknown(entry_fields, &["name", "raises"]);
                if let (Some(destructor_name), Some(raises)) = (destructor_name, raises)
                    && destructors
                        .insert(destructor_name.clone(), raises)
                        .is_some()
                {
                    self.error(
                        entry.span,
                        format!("duplicate destructor `{destructor_name}`"),
                    );
                }
            }
        }
        destructors
    }

    /// Whether a struct record of `field_count` fields carries
    /// `@__transparent_wrapper`: its `transparent_wrapper` field (schema
    /// 1.271, written only when true). An older artifact's struct of one
    /// field reads as one, as its compiler priced every such struct.
    fn transparent_wrapper(&mut self, fields: &[Field], field_count: usize) -> bool {
        if self.minor < 271 {
            return field_count == 1;
        }
        self.field(fields, "transparent_wrapper")
            .ok()
            .and_then(|field| self.boolean(field))
            .unwrap_or(false)
    }

    /// A struct's `provided_defaults` (schema 1.228, written only when the
    /// struct has one): each inherited default an own member provides.
    fn provided_defaults(&mut self, entries: &Value) -> Vec<(String, usize)> {
        let Ok(entries) = self.list(entries) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|entry| {
                let entry_fields = self.record(entry, "provided_default").ok()?;
                let method = self.req(entry, entry_fields, "name", Self::symbol);
                let arity = self.req(entry, entry_fields, "arity", Self::uint32);
                self.unknown(entry_fields, &["name", "arity"]);
                Some((method?, usize::try_from(arity?).ok()?))
            })
            .collect()
    }

    fn witness_table(
        &mut self,
        value: &Value,
    ) -> Option<mojito_checked::declaration::WitnessTable> {
        let fields = self.record(value, "witness_table").ok()?;
        let trait_name = self.req(value, fields, "trait", Self::symbol);
        let witnesses = self.req(value, fields, "witnesses", |d, v| {
            let entries = d.list(v).ok()?;
            Some(
                entries
                    .iter()
                    .filter_map(|entry| {
                        let entry_fields = d.record(entry, "witness").ok()?;
                        let requirement = d.req(entry, entry_fields, "requirement", Self::symbol);
                        let member = d.req(entry, entry_fields, "member", Self::symbol);
                        d.unknown(entry_fields, &["requirement", "member"]);
                        Some(mojito_checked::declaration::Witness {
                            requirement: requirement?,
                            member: member?,
                        })
                    })
                    .collect(),
            )
        });
        self.unknown(fields, &["trait", "witnesses"]);
        Some(mojito_checked::declaration::WitnessTable {
            trait_name: trait_name?,
            witnesses: witnesses?,
        })
    }

    fn parameterized_associated_type(
        &mut self,
        value: &Value,
    ) -> Option<mojito_checked::declaration::ParameterizedAssociatedType> {
        use mojito_checked::declaration::AssociatedParameter;
        let fields = self.record(value, "parameterized_associated_type").ok()?;
        let name = self.req(value, fields, "name", Self::symbol);
        let params = self.req(value, fields, "params", |d, params| {
            let params = d.list(params).ok()?;
            params
                .iter()
                .map(|param| {
                    let ValueKind::Positional(tag, inner) = &param.kind else {
                        d.error(param.span, "expected associated parameter");
                        return None;
                    };
                    // An older minor's value parameter names its spelling,
                    // which no lookup binds: its row reads as absent.
                    match tag.as_str() {
                        "value_param" if d.minor < 240 => d.symbol(inner).map(|_| None),
                        "type_param" => {
                            d.binder_ref(inner).map(AssociatedParameter::Type).map(Some)
                        }
                        "value_param" => d
                            .binder_ref(inner)
                            .map(AssociatedParameter::Value)
                            .map(Some),
                        "origin_param" => d
                            .uint32(inner)
                            .map(|id| Some(AssociatedParameter::Origin(OriginParamId(id)))),
                        other => {
                            d.error(
                                param.span,
                                format!("unknown associated parameter `{other}`"),
                            );
                            None
                        }
                    }
                })
                .collect::<Option<Vec<_>>>()
        });
        let template = self.req(value, fields, "type", Self::ty);
        self.unknown(fields, &["name", "params", "type"]);
        Some(mojito_checked::declaration::ParameterizedAssociatedType {
            name: name?,
            params: params?.into_iter().collect::<Option<_>>()?,
            template: template?,
        })
    }

    pub(super) fn function_declarations(&mut self, value: &Value) -> Vec<MirFunctionDeclaration> {
        self.list(value).map_or_default(|values| {
            values
                .iter()
                .filter_map(|v| self.function_declaration(v))
                .collect()
        })
    }

    pub(super) fn function_declaration(&mut self, value: &Value) -> Option<MirFunctionDeclaration> {
        let fields = self.record(value, "decl").ok()?;
        let lowered_name = self.req(value, fields, "lowered_name", Self::symbol)?;
        let param_names = self.req(value, fields, "param_names", |d, v| Some(d.strings(v)))?;
        let mut param_types = self.req(value, fields, "param_types", |d, v| Some(d.types(v)))?;
        let defaults = self.req(value, fields, "defaults", |d, v| {
            Some(d.list(v).map_or_default(|values| {
                values
                    .iter()
                    .map(|v| d.option_value(Some(v)).and_then(|v| d.checked_const(v)))
                    .collect::<Vec<_>>()
            }))
        })?;
        let required = self.req(value, fields, "required", |d, v| Some(d.bools(v)))?;
        let variadic = self.req(value, fields, "variadic", |d, v| Some(d.option_ty(Some(v))))?;
        let variadic_convention = self.req(value, fields, "variadic_convention", |d, v| {
            Some(d.option_value(Some(v)).and_then(|v| d.convention(v)))
        })?;
        let variadic_index = self.req(value, fields, "variadic_index", |d, v| {
            Some(d.option_uint(v))
        })?;
        let kw_variadic = self.req(value, fields, "kw_variadic", |d, v| {
            Some(d.option_ty(Some(v)))
        })?;
        let kw_variadic_convention =
            self.req(value, fields, "kw_variadic_convention", |d, v| {
                Some(d.option_value(Some(v)).and_then(|v| d.convention(v)))
            })?;
        let positional_only = self.req(value, fields, "positional_only", |d, v| {
            Some(d.option_uint(v))
        })?;
        let keyword_only =
            self.req(value, fields, "keyword_only", |d, v| Some(d.option_uint(v)))?;
        let param_decls = self.req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?;
        let has_receiver = self.req(value, fields, "has_receiver", Self::boolean)?;
        let receiver_convention = self.req(value, fields, "receiver_convention", |d, v| {
            Some(d.option_value(Some(v)).and_then(|v| d.convention(v)))
        })?;
        let param_conventions = self.req(value, fields, "param_conventions", |d, v| {
            Some(d.conventions(v))
        })?;
        let ret_ty = self.req(value, fields, "return_type", Self::ty)?;
        let returns_reference = self.req(value, fields, "returns_reference", Self::boolean)?;
        let raises = self.req(value, fields, "raises", Self::boolean)?;
        let error_ty = self.req(value, fields, "error_type", |d, v| {
            Some(d.option_ty(Some(v)))
        })?;
        let ref_params = self.req(value, fields, "ref_params", |d, v| Some(d.bools(v)))?;
        // Before 1.286 a `ref` argument's type is its referent, beside a
        // mask of the arguments that write and the origin binder each
        // `ref` clause names; since, the argument's `!lit.ref` type holds
        // both, and so does the `receiver_ref` of a `ref` receiver.
        let legacy_ref_masks = self.minor < 286;
        let param_writes = if legacy_ref_masks {
            self.req(value, fields, "param_writes", |d, v| Some(d.bools(v)))?
        } else {
            Vec::new()
        };
        let receiver_ref = self
            .field(fields, "receiver_ref")
            .ok()
            .and_then(|value| self.ty(value))
            .and_then(|ty| match ty.kind() {
                mojito_types::types::TyKind::Ref(reference) => Some(reference.clone()),
                _ => None,
            });
        // Schema 1.9 carries a member's `where` clauses; an older artifact
        // has none.
        let availability = self
            .field(fields, "availability")
            .map_or_default(|value| self.constraints(value));
        // Schema 1.32 names a nested function's enclosing declaration.
        let enclosing = self
            .field(fields, "enclosing")
            .ok()
            .and_then(|value| self.option_symbol(value));
        // Schema 1.35 declares the binders of the regions a nested function
        // is declared in.
        let region_binders = self
            .field(fields, "region_binders")
            .map_or_default(|value| self.param_decls(value));
        // Schema 1.61 records an inline level other than `automatic`.
        let inline = self
            .field(fields, "inline")
            .ok()
            .and_then(|value| self.inline_level(value))
            .unwrap_or_default();
        // Schema 1.248 to 1.285 names the origin binder a `ref` parameter's
        // clause makes its handle as mutable as; an older artifact names
        // none.
        let reference_binders: Vec<Option<mojito_types::origin::OriginParamId>> = self
            .field(fields, "reference_binders")
            .ok()
            .and_then(|value| self.list(value).ok())
            .map_or_default(|values| {
                values
                    .iter()
                    .map(|value| {
                        let inner = self.option_value(Some(value))?;
                        if let Some(Origin::Param(id)) = self.origin(inner) {
                            Some(id)
                        } else {
                            self.error(inner.span, "expected `origin_param(N)`");
                            None
                        }
                    })
                    .collect()
            });
        // Schema 1.289 marks a result passed in memory; an older artifact
        // passes an initializer's `out self` as its receiver, which
        // [`crate::mir::upgrade_initializer_results`] makes its result.
        let byref_result = self
            .field(fields, "byref_result")
            .ok()
            .and_then(|value| self.boolean(value))
            .unwrap_or_default();
        // Schema 1.70 marks a function the compiler synthesized.
        let provenance = if self
            .field(fields, "synthesized")
            .ok()
            .and_then(|value| self.boolean(value))
            .unwrap_or_default()
        {
            mojito_checked::declaration::FunctionProvenance::Synthesized
        } else {
            mojito_checked::declaration::FunctionProvenance::Source
        };
        for (label, length) in [
            ("param_types", param_types.len()),
            ("defaults", defaults.len()),
            ("required", required.len()),
            ("param_conventions", param_conventions.len()),
            ("ref_params", ref_params.len()),
        ]
        .into_iter()
        .chain(legacy_ref_masks.then_some(("param_writes", param_writes.len())))
        {
            if length != param_names.len() {
                self.error(
                    value.span,
                    format!(
                        "declaration `{lowered_name}` has {} parameter names but `{label}` has \
                         {length} entries",
                        param_names.len()
                    ),
                );
            }
        }
        self.unknown(
            fields,
            &[
                "lowered_name",
                "param_names",
                "param_types",
                "defaults",
                "required",
                "variadic",
                "variadic_convention",
                "variadic_index",
                "kw_variadic",
                "kw_variadic_convention",
                "positional_only",
                "keyword_only",
                "param_decls",
                "has_receiver",
                "receiver_convention",
                "param_conventions",
                "return_type",
                "returns_reference",
                "raises",
                "error_type",
                "ref_params",
                "availability",
                "enclosing",
                "region_binders",
                "inline",
                "synthesized",
                "byref_result",
            ]
            .into_iter()
            // Before 1.287 a declaration records where its keyword collector
            // stands, which is always past every other slot, as upstream's
            // argument list places its pog; since, the layout derives it.
            .chain((self.minor < 287).then_some("kw_variadic_index"))
            .chain(
                if legacy_ref_masks {
                    ["param_writes", "reference_binders"].as_slice()
                } else {
                    ["receiver_ref"].as_slice()
                }
                .iter()
                .copied(),
            )
            .collect::<Vec<_>>(),
        );
        let receiver = usize::from(has_receiver);
        let legacy_reference = |slot: usize, referent: &Ty, writes: bool| {
            let binder = reference_binders.get(slot).copied().flatten();
            let (origin, mutability) = match binder {
                Some(id) => (
                    Origin::Param(id),
                    ParamDecl::origin_mutability(&param_decls, id)?,
                ),
                None if writes => (
                    Origin::Untracked { mutable: true },
                    mojito_types::origin::Mutability::Mutable,
                ),
                None => return None,
            };
            Some(mojito_types::origin::RefTy {
                referent: referent.clone(),
                origin,
                mutability,
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            })
        };
        let receiver_ref = if legacy_ref_masks {
            (has_receiver && receiver_convention == Some(ArgConvention::Ref))
                .then(|| legacy_reference(0, &Ty::self_type(), false))
                .flatten()
        } else {
            receiver_ref
        };
        if legacy_ref_masks {
            for (index, ty) in param_types.iter_mut().enumerate() {
                if param_conventions.get(index).copied().flatten() == Some(ArgConvention::Ref)
                    && let Some(reference) = legacy_reference(
                        receiver + index,
                        ty,
                        param_writes.get(index).copied().unwrap_or_default(),
                    )
                {
                    *ty = Ty::lit_ref(reference);
                }
            }
        }
        Some(MirFunctionDeclaration {
            lowered_name,
            param_names,
            param_types,
            defaults,
            required,
            variadic,
            variadic_convention,
            variadic_index,
            kw_variadic,
            kw_variadic_convention,
            positional_only,
            keyword_only,
            param_decls,
            has_receiver,
            receiver_convention,
            param_conventions,
            ret_ty,
            returns_reference,
            result_convention: mojito_checked::checked::ResultConvention::slot_if(byref_result),
            raises,
            error_ty,
            ref_params,
            receiver_ref,
            availability,
            enclosing,
            region_binders,
            inline,
            provenance,
        })
    }

    pub(super) fn checked_const(&mut self, value: &Value) -> Option<CheckedConst> {
        match &value.kind {
            ValueKind::Atom(tag) if tag == "checked_none" => Some(CheckedConst::None),
            ValueKind::Positional(tag, inner) => match tag.as_str() {
                "checked_int" => self.int_literal(inner).map(CheckedConst::Int),
                "checked_float" => self.float_literal(inner).map(CheckedConst::Float),
                "checked_bool" => self.boolean(inner).map(CheckedConst::Bool),
                "checked_string" => self.string(inner).map(CheckedConst::String),
                "checked_evaluate" => self.string(inner).map(|function| CheckedConst::Evaluate {
                    function: SymbolRef::new(function),
                    arguments: Vec::new(),
                }),
                other => {
                    self.error(value.span, format!("unknown checked constant `{other}`"));
                    None
                }
            },
            // Schema 1.43 applies an evaluated default's function to the
            // arguments of its own binders.
            ValueKind::Record(tag, fields) if tag == "checked_evaluate" => {
                let function = SymbolRef::new(self.string(self.field(fields, "function").ok()?)?);
                let arguments = self.ty_args(self.field(fields, "arguments").ok()?);
                let arguments = self.upgraded_named_arguments(&function, arguments);
                Some(CheckedConst::Evaluate {
                    function,
                    arguments,
                })
            }
            ValueKind::Record(tag, fields) if tag == "checked_construct" => {
                let target = SymbolRef::new(self.string(self.field(fields, "target").ok()?)?);
                let arg = self.checked_const(self.field(fields, "arg").ok()?)?;
                // Schema 1.173 names the parameter a literal `arg`
                // materializes at; an older artifact's has none.
                let parameter = match self.field(fields, "parameter") {
                    Ok(value) => Some(self.ty(value)?),
                    Err(()) => None,
                };
                // Schema 1.238 records the conversion's compile-time
                // application; an older artifact's has none.
                let instantiated_args = self
                    .field(fields, "arguments")
                    .map_or_default(|value| self.ty_args(value));
                Some(CheckedConst::Construct {
                    target,
                    arg: Box::new(arg),
                    parameter,
                    instantiated_args,
                })
            }
            _ => {
                self.error(value.span, "expected checked constant");
                None
            }
        }
    }

    pub(super) fn decode_files(&mut self, value: &Value) {
        let Ok(values) = self.list(value) else {
            return;
        };
        for (expected, value) in values.iter().enumerate() {
            let Ok(fields) = self.record(value, "file") else {
                continue;
            };
            let id = self.identity(self.field(fields, "id").ok(), "file");
            if id != Some(expected) {
                self.error(
                    value.span,
                    format!("file identities must be dense; expected file{expected}"),
                );
            }
            let path = self.option_string(self.field(fields, "path").ok());
            let _module = self.option_string(self.field(fields, "module").ok());
            if let Some(id) = id {
                self.files.insert(id, path);
            }
            self.unknown(fields, &["id", "path", "module"]);
        }
    }

    /// A trait of the artifact's list: a schema 1.42 `trait` record, or an
    /// older artifact's bare name, which records no parents. A record
    /// before schema 1.44 records no requirements, and one before schema
    /// 1.48 no requirement's signature: its empty dispatch symbol names no
    /// call, so a call through a bound passes its arguments by address.
    /// A record before schema 1.227 spells no compile-time parameters: its
    /// trait declares upstream's one, `_Self`.
    fn trait_declaration(&mut self, value: &Value) -> Option<TraitDeclaration> {
        if !matches!(value.kind, ValueKind::Record(..)) {
            let name = self.symbol(value)?;
            return Some(TraitDeclaration {
                param_decls: vec![TraitDeclaration::self_binder(&name)],
                name,
                refines: Vec::new(),
                requirements: Vec::new(),
            });
        }
        let fields = self.record(value, "trait").ok()?;
        let name = self.req(value, fields, "name", Self::symbol);
        let param_decls = self
            .field(fields, "param_decls")
            .ok()
            .map(|value| self.param_decls(value));
        let refines = self.req(value, fields, "refines", |d, v| Some(d.strings(v)));
        let requirements = self
            .field(fields, "requirements")
            .ok()
            .and_then(|rows| self.list(rows).ok())
            .map_or_default(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let row_fields = self.record(row, "requirement").ok()?;
                        let name = self.req(row, row_fields, "name", Self::symbol);
                        let arity = self.req(row, row_fields, "arity", Self::uint);
                        let dispatch = self
                            .field(row_fields, "dispatch")
                            .ok()
                            .and_then(|value| self.symbol(value))
                            .unwrap_or_default();
                        let param_names = self
                            .field(row_fields, "param_names")
                            .map_or_default(|value| self.strings(value));
                        let param_types = self
                            .field(row_fields, "param_types")
                            .map_or_default(|value| self.types(value));
                        let param_conventions = self
                            .field(row_fields, "param_conventions")
                            .map_or_default(|value| self.conventions(value));
                        let variadic_index = self
                            .field(row_fields, "variadic_index")
                            .ok()
                            .and_then(|value| self.option_uint(value));
                        // A record before schema 1.95 spells no call
                        // shape: every parameter is required, and it
                        // collects nothing.
                        let required = self.field(row_fields, "required").map_or_else(
                            |()| vec![true; param_names.len()],
                            |value| self.bools(value),
                        );
                        let positional_only = self
                            .field(row_fields, "positional_only")
                            .ok()
                            .and_then(|value| self.option_uint(value));
                        let keyword_only = self
                            .field(row_fields, "keyword_only")
                            .ok()
                            .and_then(|value| self.option_uint(value));
                        let variadic = self
                            .field(row_fields, "variadic")
                            .ok()
                            .and_then(|value| self.option_ty(Some(value)));
                        let kw_variadic = self
                            .field(row_fields, "kw_variadic")
                            .ok()
                            .and_then(|value| self.option_ty(Some(value)));
                        // A record before schema 1.96 spells no collector
                        // convention.
                        let variadic_convention = self
                            .field(row_fields, "variadic_convention")
                            .ok()
                            .and_then(|value| self.option_value(Some(value)))
                            .and_then(|value| self.convention(value));
                        // A record before schema 1.229 spells no receiver
                        // convention, compile-time parameters, or result.
                        let receiver_convention = self
                            .field(row_fields, "receiver_convention")
                            .ok()
                            .and_then(|value| self.option_value(Some(value)))
                            .and_then(|value| self.convention(value));
                        let requirement_decls = self
                            .field(row_fields, "param_decls")
                            .map_or_default(|value| self.param_decls(value));
                        let return_type = self
                            .field(row_fields, "return_type")
                            .ok()
                            .and_then(|value| self.ty(value))
                            .unwrap_or_else(Ty::none);
                        // A record before schema 1.230 spells no default.
                        let defaults = self
                            .field(row_fields, "defaults")
                            .ok()
                            .and_then(|value| self.list(value).ok())
                            .map_or_else(
                                || vec![None; param_names.len()],
                                |values| {
                                    values
                                        .iter()
                                        .map(|value| {
                                            self.option_value(Some(value))
                                                .and_then(|value| self.checked_const(value))
                                        })
                                        .collect()
                                },
                            );
                        self.unknown(
                            row_fields,
                            &[
                                "name",
                                "arity",
                                "dispatch",
                                "param_names",
                                "param_types",
                                "defaults",
                                "param_conventions",
                                "variadic_index",
                                "required",
                                "positional_only",
                                "keyword_only",
                                "variadic",
                                "kw_variadic",
                                "variadic_convention",
                                "receiver_convention",
                                "param_decls",
                                "return_type",
                            ],
                        );
                        Some(TraitRequirement {
                            name: name?,
                            arity: arity?,
                            dispatch,
                            param_names,
                            param_types,
                            defaults,
                            param_conventions,
                            variadic_index,
                            required,
                            positional_only,
                            keyword_only,
                            variadic,
                            kw_variadic,
                            variadic_convention,
                            receiver_convention,
                            param_decls: requirement_decls,
                            return_type,
                        })
                    })
                    .collect()
            });
        self.unknown(fields, &["name", "param_decls", "refines", "requirements"]);
        let name = name?;
        Some(TraitDeclaration {
            param_decls: param_decls.unwrap_or_else(|| vec![TraitDeclaration::self_binder(&name)]),
            name,
            refines: refines?,
            requirements,
        })
    }

    /// A struct's `conformance` records under `field`, none when it is
    /// absent.
    fn conformance_rows(
        &mut self,
        fields: &[Field],
        field: &str,
    ) -> Vec<mojito_checked::checked::StructConformance> {
        self.field(fields, field)
            .ok()
            .and_then(|rows| self.list(rows).ok())
            .map_or_default(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let row_fields = self.record(row, "conformance").ok()?;
                        let trait_name = self.req(row, row_fields, "trait", Self::symbol);
                        let conditions =
                            self.req(row, row_fields, "conditions", |d, v| Some(d.constraints(v)));
                        self.unknown(row_fields, &["trait", "conditions"]);
                        Some(mojito_checked::checked::StructConformance {
                            trait_name: trait_name?,
                            conditions: conditions?,
                        })
                    })
                    .collect()
            })
    }

    fn inline_level(&mut self, value: &Value) -> Option<mojito_checked::declaration::InlineLevel> {
        let spelling = self.atom(value)?;
        let level = mojito_checked::declaration::InlineLevel::from_spelling(spelling);
        if level.is_none() {
            let message = format!("unknown inline level `{spelling}`");
            self.error(value.span, message);
        }
        level
    }
}
