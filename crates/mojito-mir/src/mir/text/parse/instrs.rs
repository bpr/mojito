//! Function body decoding: blocks, instructions, terminators, and
//! region blocks.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::{
    ErrorSlot, LoopLabel, MirCase, MirElif, MirFunctionDeclaration, MirHandler, MirOp,
    MirRefinedBound, MirResultAdapter, MirWitness, Signature, TryLabel,
};
use mojito_hir::hir::VarId;
use mojito_types::types::{ScalarKind, TyKind};

/// The fields of the signature copy a `fn` record kept before 1.285.
const SIGNATURE_COPY_FIELDS: [&str; 8] = [
    "param_types",
    "owned_params",
    "deinit_params",
    "ref_params",
    "returns_reference",
    "return_type",
    "raises",
    "error_type",
];

impl Decoder {
    /// The `fn` record `value`, whose signature is its declaration's among
    /// `declarations`.
    pub(super) fn function(
        &mut self,
        value: &Value,
        declarations: &[MirFunctionDeclaration],
    ) -> Option<(String, MirFunction)> {
        self.legacy_calls.clear();
        let fields = self.record(value, "fn").ok()?;
        let name = self.symbol(self.field(fields, "name").ok()?)?;
        self.mark(format!("function/{name}"), value.span);
        let n_regs = self
            .uint(self.field(fields, "registers").ok()?)?
            .try_into()
            .ok()?;
        let n_vars = self.uint(self.field(fields, "vars").ok()?)?;
        let var_names = self.strings(self.field(fields, "var_names").ok()?);
        let n_params = self.uint(self.field(fields, "params").ok()?)?;
        let var_type_rows = self.field(fields, "var_types").ok()?;
        let var_tys = self.type_map(var_type_rows, "var_type", "var", "$v");
        // Before 1.224 a slot bound a reference exactly when its type was
        // written as a `ref` record; a `lit_ref` one bound nothing.
        let ref_bindings = match self.field(fields, "ref_bindings").ok() {
            Some(value) => self.list(value).ok().map_or_default(|values| {
                values.iter().filter_map(|value| self.var(value)).collect()
            }),
            None if self.minor < 224 => self.slots_written_as_ref(var_type_rows),
            None => std::collections::BTreeSet::new(),
        };
        let error_slot = self
            .field(fields, "error_slot")
            .ok()
            .and_then(|slot| self.error_slot(slot));
        let register_rows = self.field(fields, "register_types").ok()?;
        let bare_literals = self.bare_literal_registers(register_rows);
        self.bare_literal_rows = !bare_literals.is_empty();
        let reg_types_raw = self.type_map(register_rows, "reg_type", "reg", "%r");
        self.bare_literal_rows = false;
        let reg_types: HashMap<u32, Ty> = reg_types_raw
            .into_iter()
            .map(|(id, ty)| (id as u32, ty))
            .collect();
        self.register_binders = reg_types
            .iter()
            .filter_map(|(register, ty)| match ty.kind() {
                TyKind::Param { binder, .. } => Some((*register, binder.clone())),
                _ => None,
            })
            .collect();
        let spans = self.locations(self.field(fields, "locations").ok()?);
        self.unlabeled_tries = false;
        self.legacy_raises = false;
        self.legacy_edge_errors.clear();
        let mut body = self.body(self.field(fields, "blocks").ok()?, &name)?;
        let unlabeled = std::mem::take(&mut self.unlabeled_tries);
        if unlabeled {
            infer_try_labels(&mut body, &mut 0, None);
        }
        let legacy_raises = std::mem::take(&mut self.legacy_raises) || unlabeled;
        let removed_params = self
            .field(fields, "removed_params")
            .ok()
            .map_or_default(|value| self.param_ids(value));
        let callee_removed_params = self
            .field(fields, "callee_removed_params")
            .ok()
            .map_or_default(|value| self.callee_params(value));
        let removed_args = self
            .field(fields, "removed_args")
            .ok()
            .and_then(|value| self.list(value).ok())
            .map_or_default(|values| values.iter().filter_map(|value| self.var(value)).collect());
        let callee_removed_args = self
            .field(fields, "callee_removed_args")
            .ok()
            .map_or_default(|value| self.callee_args(value));
        if var_names.len() != n_vars {
            self.error(
                value.span,
                format!(
                    "function `{name}` declares {n_vars} vars but has {} names",
                    var_names.len()
                ),
            );
        }
        // Before 1.285 a body kept a copy of its declaration's signature,
        // which it reads from its declaration since.
        let copy: &[&str] = if self.minor < 285 {
            &SIGNATURE_COPY_FIELDS
        } else {
            &[]
        };
        self.unknown(
            fields,
            &[
                &[
                    "name",
                    "registers",
                    "vars",
                    "var_names",
                    "params",
                    "entry_registers",
                    "ref_bindings",
                    "var_types",
                    "error_slot",
                    "register_types",
                    "locations",
                    "blocks",
                    "removed_params",
                    "callee_removed_params",
                    "removed_args",
                    "callee_removed_args",
                ][..],
                copy,
            ]
            .concat(),
        );
        let mut function = MirFunction {
            body,
            n_regs,
            n_vars,
            var_names,
            n_params,
            entry_regs: self
                .field(fields, "entry_registers")
                .ok()
                .map_or_default(|regs| self.regs(regs)),
            ref_bindings,
            var_tys: var_tys
                .into_iter()
                .map(|(id, ty)| (id as u32, ty))
                .collect(),
            error_slot,
            spans,
            reg_types,
            removed_params,
            callee_removed_params,
            removed_args,
            callee_removed_args,
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
        };
        if legacy_raises {
            upgrade_error_slots(&mut function);
        }
        if function.error_slot.is_none() {
            let declaration = declarations
                .iter()
                .find(|declaration| declaration.lowered_name == name);
            upgrade_function_error_slot(&mut function, Signature::of(declaration));
        }
        let edge_errors = std::mem::take(&mut self.legacy_edge_errors);
        if !edge_errors.is_empty() {
            upgrade_edge_errors(&mut function, &edge_errors);
        }
        if self.minor < 170 {
            upgrade_struct_literal_targets(&mut function);
        }
        if self.minor < 194 {
            upgrade_load_indirect_operands(&mut function);
        }
        if self.minor < 280 {
            upgrade_none_results(&mut function);
        }
        for register in upgrade_bare_literals(&mut function, &bare_literals) {
            self.error(
                value.span,
                format!(
                    "function `{name}` types %r{register} a bare literal, \
                     but no literal `const` defines it"
                ),
            );
        }
        Some((name, function))
    }

    /// The registers whose row in `rows` spells the bare `IntLiteral` or
    /// `FloatLiteral` atom, the value-less literal type MIR text before
    /// 1.172 wrote, or the bare `StringLiteral` one it wrote before 1.174.
    fn bare_literal_registers(&mut self, rows: &Value) -> Vec<u32> {
        let minor = self.minor;
        let Ok(rows) = self.list(rows) else {
            return Vec::new();
        };
        rows.iter()
            .filter_map(|row| {
                let fields = self.record(row, "reg_type").ok()?;
                let ty = self.field(fields, "type").ok()?;
                let bare = match &ty.kind {
                    ValueKind::Atom(tag) => match ScalarKind::named(tag) {
                        Some(ScalarKind::IntLiteral | ScalarKind::FloatLiteral) => minor < 172,
                        Some(ScalarKind::StringLiteral) => minor < 174,
                        _ => false,
                    },
                    _ => false,
                };
                if !bare {
                    return None;
                }
                let register = self.identity(self.field(fields, "reg").ok(), "%r")?;
                u32::try_from(register).ok()
            })
            .collect()
    }

    /// A function's `removed_params` (schema 1.60): its own binders the
    /// pre-elaboration pipeline removed.
    fn param_ids(&mut self, value: &Value) -> Vec<mojito_types::param_expr::ParamId> {
        let Ok(values) = self.list(value) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|value| {
                let fields = self.record(value, "param_id").ok()?;
                let owner = self.req(value, fields, "owner", Self::string)?;
                let slot = self.req(value, fields, "slot", Self::uint)?;
                self.unknown(fields, &["owner", "slot"]);
                Some(self.upgraded_id(&owner, slot))
            })
            .collect()
    }

    /// A function's `callee_removed_params` (schema 1.62): each callee whose
    /// removed parameters its `removed_params` discounted a forward to.
    fn callee_params(
        &mut self,
        value: &Value,
    ) -> Vec<(String, Vec<mojito_types::param_expr::ParamId>)> {
        let Ok(values) = self.list(value) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|value| {
                let fields = self.record(value, "callee_params").ok()?;
                let callee = self.req(value, fields, "callee", Self::string)?;
                let params = self.param_ids(self.field(fields, "params").ok()?);
                self.unknown(fields, &["callee", "params"]);
                Some((callee, params))
            })
            .collect()
    }

    /// A function's `callee_removed_args` (schema 1.66): each callee whose
    /// removed arguments its `removed_args` relied on dropping a forward to.
    fn callee_args(&mut self, value: &Value) -> Vec<(String, Vec<VarId>)> {
        let Ok(values) = self.list(value) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|value| {
                let fields = self.record(value, "callee_args").ok()?;
                let callee = self.req(value, fields, "callee", Self::string)?;
                let args = self
                    .list(self.field(fields, "args").ok()?)
                    .ok()?
                    .iter()
                    .filter_map(|value| self.var(value))
                    .collect();
                self.unknown(fields, &["callee", "args"]);
                Some((callee, args))
            })
            .collect()
    }

    /// A function body: one block, spelled as a one-entry block list.
    pub(super) fn body(&mut self, value: &Value, function: &str) -> Option<MirBlock> {
        let value = self.sole_block(value, &format!("function `{function}` body"))?;
        let fields = self.record(value, "bb0").ok()?;
        self.mark(format!("function/{function}/bb0"), value.span);
        let instrs = self
            .list(self.field(fields, "instructions").ok()?)
            .ok()?
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                self.mark(
                    format!("function/{function}/bb0/instruction/{index}"),
                    value.span,
                );
                self.instruction(value)
            })
            .collect();
        let term_value = self.field(fields, "terminator").ok()?;
        self.mark(
            format!("function/{function}/bb0/terminator"),
            term_value.span,
        );
        let term = self.term(term_value)?;
        Some(self.block_of(instrs, term))
    }

    /// The one entry of a block list, upstream's `SizedRegion<1>`; a list
    /// of any other length is an error naming `what`.
    fn sole_block<'v>(&mut self, value: &'v Value, what: &str) -> Option<&'v Value> {
        let values = self.list(value).ok()?;
        if let [block] = values {
            Some(block)
        } else {
            self.error(
                value.span,
                format!("{what} holds {} blocks, not one", values.len()),
            );
            None
        }
    }

    pub(super) fn instruction(&mut self, value: &Value) -> Option<MirOp> {
        let (value, loc) = match &value.kind {
            ValueKind::Record(tag, fields) if fields.iter().any(|field| field.name == "loc") => {
                let loc = fields
                    .iter()
                    .find(|field| field.name == "loc")
                    .and_then(|field| self.op_loc(&field.value));
                let fields = fields
                    .iter()
                    .filter(|field| field.name != "loc")
                    .cloned()
                    .collect();
                let value = Value {
                    kind: ValueKind::Record(tag.clone(), fields),
                    span: value.span,
                };
                (std::borrow::Cow::Owned(value), loc)
            }
            _ => (std::borrow::Cow::Borrowed(value), None),
        };
        let value = value.as_ref();
        let instruction = self.bare_instruction(value)?;
        Some(MirOp::new(instruction, loc))
    }

    /// The instruction `value` spells, its location aside.
    fn bare_instruction(&mut self, value: &Value) -> Option<MirInstr> {
        let mut instruction = self.decoded_instruction(value)?;
        if instruction.is_call_shaped() {
            let places = self.legacy_call_places(value, &instruction)?;
            if self.minor < 202 {
                self.legacy_calls.push(places);
            }
        }
        self.upgrade_contract_arguments(&mut instruction);
        Some(instruction)
    }

    /// The operand places MIR text before 1.202 writes on a call-shaped
    /// `instruction`, kept for the load-time upgrades alone, as upstream's
    /// `lit.call` names no storage beside its operands. An artifact of
    /// 1.202 or later writes none, and one it does write is an error.
    fn legacy_call_places(
        &mut self,
        value: &Value,
        instruction: &MirInstr,
    ) -> Option<LegacyCallPlaces> {
        let (_, fields) = self.any_record(value)?;
        let (receiver, positional, keyword, trailing) = match instruction {
            MirInstr::Call { .. } => (None, true, true, None),
            MirInstr::CallIndirect { .. } => (Some("callee_place"), true, true, None),
            MirInstr::MethodCall { .. } => (Some("recv_place"), true, true, None),
            MirInstr::Index { .. } => (Some("base_place"), false, false, Some("index_place")),
            MirInstr::MultiIndex { .. } => (Some("object_place"), true, true, None),
            MirInstr::MultiSet { .. } => (Some("receiver_place"), true, false, Some("value_place")),
            _ => (None, false, false, None),
        };
        if self.minor >= 202 {
            for field in fields {
                if LEGACY_PLACE_FIELDS.contains(&field.name.as_str()) {
                    self.error(field.name_span, format!("unknown field `{}`", field.name));
                }
            }
            return Some(LegacyCallPlaces::default());
        }
        let mut places = LegacyCallPlaces::default();
        if let Some(name) = receiver {
            let place = self.req(value, fields, name, |d, v| Some(d.option_place(v)))?;
            // A `call.indirect` takes its callee as the operand alone since
            // 1.201; no upgrade reads an older callee's place.
            if !matches!(instruction, MirInstr::CallIndirect { .. }) {
                places.receiver = place;
            }
        }
        if positional {
            places.positional =
                self.req(value, fields, "arg_places", |d, v| Some(d.places_option(v)))?;
        }
        if keyword {
            places.keyword = self.req(value, fields, "kwarg_places", |d, v| {
                Some(d.places_option(v))
            })?;
        } else if matches!(instruction, MirInstr::CallParam { recv: None, .. }) {
            // A type-parameter construction older than schema 1.19 passes
            // no keyword argument and writes no keyword places.
            places.keyword = self
                .field(fields, "kwarg_places")
                .ok()
                .map_or_default(|found| self.places_option(found));
        }
        if let Some(name) = trailing {
            places.trailing = self.req(value, fields, name, |d, v| Some(d.option_place(v)))?;
        }
        Some(places)
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "TODO: split this pass"
    )]
    fn decoded_instruction(&mut self, value: &Value) -> Option<MirInstr> {
        let (tag, fields) = self.any_record(value)?;
        match tag {
            "loans.establish" => Some(MirInstr::EstablishLoans {
                reference: self.req(value, fields, "reference", Self::var)?,
                loans: self.req(value, fields, "loans", |d, v| Some(d.loans(v)))?,
                marker: self.req(value, fields, "marker", Self::reg)?,
                dest_interior: self.req(value, fields, "dest_interior", |d, v| {
                    Some(
                        d.option_value(Some(v))
                            .and_then(|v| d.mir_interior_origin(v)),
                    )
                })?,
            }),
            "interiors.invalidate" => Some(MirInstr::InvalidateInteriors {
                base: self.req(value, fields, "base", Self::mir_interior_origin)?,
                except: self.req(value, fields, "except", |d, v| Some(d.option_var(v)))?,
                include_base_generation: self.req(
                    value,
                    fields,
                    "include_base_generation",
                    Self::boolean,
                )?,
                marker: self.req(value, fields, "marker", Self::reg)?,
            }),
            "ref.make" => Some(MirInstr::MakeRef {
                dest: self.req(value, fields, "dest", Self::reg)?,
                place: self.req(value, fields, "place", Self::place)?,
            }),
            "ref.read" => Some(MirInstr::ReadRef {
                dest: self.req(value, fields, "dest", Self::reg)?,
                reference: self.req(value, fields, "reference", Self::reg)?,
            }),
            "value.copy" => Some(MirInstr::CopyValue {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                constructor: self.lifecycle_symbol(fields, "constructor"),
            }),
            "value.move" => Some(MirInstr::MoveValue {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                constructor: self.lifecycle_symbol(fields, "constructor"),
            }),
            "value.rebind" => Some(MirInstr::Rebind {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "ref.write" => Some(MirInstr::WriteRef {
                reference: self.req(value, fields, "reference", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "closure.make" => Some(MirInstr::MakeClosure {
                dest: self.req(value, fields, "dest", Self::reg)?,
                function: self.req(value, fields, "function", Self::symbol_ref)?,
                captures: self.req(value, fields, "captures", |d, v| {
                    Some(d.closure_captures(v))
                })?,
                captured: self
                    .field(fields, "captured")
                    .ok()
                    .map_or_default(|captured| self.regs(captured)),
                // Schema 1.189 records the arguments a bracket bound to a
                // generic nested `def`; an older artifact carries none.
                arguments: self
                    .field(fields, "arguments")
                    .ok()
                    .map_or_default(|found| self.ty_args(found)),
            }),
            "lifetime.keep_alive" => Some(MirInstr::KeepAlive {
                var: self.req(value, fields, "var", Self::var)?,
            }),
            "const" => Some(MirInstr::Const {
                dest: self.req(value, fields, "dest", Self::reg)?,
                k: self.req(value, fields, "value", Self::constant)?,
            }),
            "store_to_mem" => Some(MirInstr::StoreToMem {
                dest: self.req(value, fields, "dest", Self::reg)?,
                src: self.req(value, fields, "src", Self::reg)?,
            }),
            "is_run_in_comptime_interpreter" => Some(MirInstr::IsRunInComptimeInterpreter {
                dest: self.req(value, fields, "dest", Self::reg)?,
            }),
            "kgen.source_loc" => Some(MirInstr::SourceLoc {
                dest: self.req(value, fields, "dest", Self::reg)?,
                inline_count: self.req(value, fields, "inline_count", Self::constant)?,
                location: self.req(value, fields, "location", Self::sites)?,
            }),
            // Schema 1.278 builds a construction through its initializer's
            // witness (`call.param` with no receiver); an older artifact's
            // `type.construct_expr` and `type.construct` name the type
            // alone, and the load-time upgrade names the witness's trait
            // (`upgrade_initializer_witnesses`).
            "type.construct_expr" if self.minor < 278 => {
                let dest = self.req(value, fields, "dest", Self::reg)?;
                let ty = self.req(value, fields, "type", Self::ty)?;
                Some(crate::mir::initializer_witness_call(
                    dest,
                    legacy_initializer_witness(ty, false),
                    Vec::new(),
                ))
            }
            "type.construct" if self.minor < 278 => {
                let dest = self.req(value, fields, "dest", Self::reg)?;
                // The writer spells the parameter with `symbol` (a bare atom
                // for identifier-safe names), so accept both spellings here.
                self.req(value, fields, "param", Self::symbol)?;
                // Schema 1.19 records the bound initializer's keyword
                // arguments; an older artifact constructs with none.
                let kwargs = self
                    .field(fields, "kwargs")
                    .ok()
                    .map_or_default(|found| self.kwargs(found));
                let source = match kwargs.as_slice() {
                    [] => Vec::new(),
                    [(keyword, source)] if keyword == "copy" => vec![*source],
                    _ => {
                        self.error(
                            value.span,
                            "`type.construct` passes an initializer keyword other than `copy`",
                        );
                        return None;
                    }
                };
                // The destination's type is the constructed one, a pack
                // element's selection among them, which the upgrade reads.
                let witness = legacy_initializer_witness(Ty::error(), !source.is_empty());
                Some(crate::mir::initializer_witness_call(dest, witness, source))
            }
            "literal.materialize" => Some(MirInstr::MaterializeLiteral {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                target: self.req(value, fields, "target", Self::ty)?,
            }),
            "scalar.cast" => Some(MirInstr::ScalarCast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                target: self.req(value, fields, "target", Self::scalar_conversion)?,
            }),
            "builtin.cast" => Some(MirInstr::BuiltinCast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "pointer.convert" => Some(MirInstr::PointerConvert {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "pointer.bitcast" => Some(MirInstr::PointerBitcast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "pop" => Some(MirInstr::Pop {
                dest: self.req(value, fields, "dest", Self::reg)?,
                op: self.req(value, fields, "op", Self::pop_op)?,
                operands: self.req(value, fields, "operands", |d, v| Some(d.regs(v)))?,
                fastmath: self.fastmath(fields),
            }),
            "llvm.intrinsic" => Some(MirInstr::CallLlvmIntrinsic {
                dest: self.optional_dest(value, fields),
                intrinsic: self.req(value, fields, "intrinsic", Self::constant)?,
                has_side_effect: self.req(value, fields, "has_side_effect", Self::constant)?,
                args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
                spread: self
                    .field(fields, "spread")
                    .ok()
                    .and_then(|found| self.option_uint(found)),
            }),
            "external_call" => Some(MirInstr::ExternalCall {
                dest: self.optional_dest(value, fields),
                symbol: self.req(value, fields, "symbol", Self::symbol)?,
                args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
            }),
            "atomic" => Some(MirInstr::Atomic {
                dest: self.optional_dest(value, fields),
                op: self.req(value, fields, "op", Self::atomic_op)?,
                reference: self.req(value, fields, "reference", |d, v| Some(d.option_reg(v)))?,
                operands: self.req(value, fields, "operands", |d, v| Some(d.regs(v)))?,
                ordering: self.req(value, fields, "ordering", Self::constant)?,
                failure_ordering: self.req(value, fields, "failure_ordering", |d, v| {
                    Some(d.option_constant(v))
                })?,
                syncscope: self.req(value, fields, "syncscope", |d, v| {
                    Some(d.option_constant(v))
                })?,
            }),
            "var.use" => Some(MirInstr::UseVar {
                dest: self.req(value, fields, "dest", Self::reg)?,
                var: self.req(value, fields, "var", Self::var)?,
                mode: self.req(value, fields, "mode", Self::use_mode)?,
                constructor: self.lifecycle_symbol(fields, "constructor"),
            }),
            "place.move" => Some(MirInstr::MovePlace {
                dest: self.req(value, fields, "dest", Self::reg)?,
                place: self.req(value, fields, "place", Self::place)?,
            }),
            "var.store" => Some(MirInstr::DefVar {
                var: self.req(value, fields, "var", Self::var)?,
                src: self.req(value, fields, "src", Self::reg)?,
                binding_ty: self.req(value, fields, "binding_type", |d, v| {
                    Some(d.option_ty(Some(v)))
                })?,
                in_place: self.req(value, fields, "in_place", Self::boolean)?,
            }),
            "unary" => Some(MirInstr::UnOp {
                op: self.req(value, fields, "op", Self::prefix_op)?,
                dest: self.req(value, fields, "dest", Self::reg)?,
                a: self.req(value, fields, "a", Self::reg)?,
                raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
            }),
            "binary" => Some(MirInstr::BinOp {
                op: self.req(value, fields, "op", Self::infix_op)?,
                dest: self.req(value, fields, "dest", Self::reg)?,
                a: self.req(value, fields, "a", Self::reg)?,
                b: self.req(value, fields, "b", Self::reg)?,
                resolved: self.req(value, fields, "resolved", |d, v| {
                    Some(d.option_symbol_ref(v))
                })?,
                raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
                refined_bound: self.refined_bound(fields).map(MirRefinedBound::boxed),
                fastmath: self.fastmath(fields),
            }),
            "call" => {
                let func_name = self.req(value, fields, "func", Self::symbol_ref);
                self.reject_argument_conventions(fields);
                self.reject_call_keywords(fields);
                let call = MirInstr::Call {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    func: FuncRef(func_name.clone()?),
                    raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
                    args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
                    capture_accesses: self.req(value, fields, "capture_accesses", |d, v| {
                        Some(d.mir_capture_accesses(v))
                    })?,
                    param_arg_regs: self.req(value, fields, "param_arg_regs", |d, v| {
                        Some(d.mir_param_args(v))
                    })?,
                    // Schema 1.8 records the spelled receiver of a static call; an
                    // older artifact carries none.
                    receiver: (self
                        .field(fields, "receiver")
                        .ok()
                        .and_then(|found| self.option_ty(Some(found)))),
                    // Schema 1.13 records the solved arguments of a generic
                    // `def` call; an older artifact carries none.
                    instantiated_args: self
                        .field(fields, "instantiated_args")
                        .ok()
                        .map(|found| self.ty_args(found))
                        .map_or_default(|args| match &func_name {
                            Some(name) => self.upgraded_named_arguments(name, args),
                            None => args,
                        }),
                    // Schema 1.17 records the position of a whole pack spread
                    // into the callee's collector; an older artifact carries
                    // none.
                    spread: self
                        .field(fields, "spread")
                        .ok()
                        .and_then(|found| self.option_uint(found)),
                    // Schema 1.288 records the result slot a lowered call passes;
                    // an older artifact's calls pass none.
                    result: self
                        .field(fields, "result")
                        .ok()
                        .and_then(|found| self.reg(found)),
                };
                // Before schema 1.252 the FFI call was a `call` of the name
                // `external_call` carrying its callee as the first solved
                // argument; it reads as the `external_call` op.
                Some(if self.minor < 252 {
                    legacy_external_call(call)
                } else {
                    call
                })
            }
            "call.indirect" => {
                self.reject_call_keywords(fields);
                Some(MirInstr::CallIndirect {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    callee: self.req(value, fields, "callee", Self::reg)?,
                    resolved: self.req(value, fields, "resolved", |d, v| {
                        Some(d.option_symbol_ref(v))
                    })?,
                    raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
                    args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
                    capture_accesses: self.req(value, fields, "capture_accesses", |d, v| {
                        Some(d.mir_capture_accesses(v))
                    })?,
                    param_arg_regs: self.req(value, fields, "param_arg_regs", |d, v| {
                        Some(d.mir_param_args(v))
                    })?,
                    param_decls: self
                        .req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?,
                    instantiated_contract: (self.req(
                        value,
                        fields,
                        "instantiated_contract",
                        |d, v| Some(d.option_ty(Some(v))),
                    )?),
                    instantiated_args: self.req(value, fields, "instantiated_args", |d, v| {
                        Some(d.ty_args(v))
                    })?,
                    // Schema 1.40 records the position of a whole pack spread
                    // into a nested `def`'s collector; an older artifact carries
                    // none.
                    spread: self
                        .field(fields, "spread")
                        .ok()
                        .and_then(|found| self.option_uint(found)),
                })
            }
            "call.method" => {
                self.reject_argument_conventions(fields);
                self.reject_call_keywords(fields);
                Some(MirInstr::MethodCall {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    recv: self.req(value, fields, "recv", Self::reg)?,
                    method: self.req(value, fields, "method", Self::symbol)?,
                    resolved: self.req(value, fields, "resolved", |d, v| {
                        Some(d.option_symbol_ref(v))
                    })?,
                    raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
                    reference_result: (self.req(value, fields, "reference_result", |d, v| {
                        Some(d.option_value(Some(v)).and_then(|v| d.ref_ty(v)))
                    })?)
                    .map(Box::new),
                    result_adapter: self
                        .req(value, fields, "result_adapter", |d, v| {
                            Some(d.option_value(Some(v)).and_then(|v| d.result_adapter(v)))
                        })?
                        .map(|kind| {
                            Box::new(MirResultAdapter {
                                kind,
                                constructor: self.lifecycle_symbol(fields, "adapter_constructor"),
                            })
                        }),
                    args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
                    recv_writes: self.req(value, fields, "recv_writes", Self::boolean)?,
                    // Schema 1.100 records the callee's receiver convention;
                    // 1.98 and 1.99 record only whether it is `deinit`, and an
                    // older artifact neither, which the verifier refuses for a
                    // callee whose receiver takes ownership.
                    receiver_convention: match self.field(fields, "receiver_convention") {
                        Ok(found) => self
                            .option_value(Some(found))
                            .and_then(|v| self.convention(v)),
                        Err(()) => self
                            .field(fields, "deinit_receiver")
                            .ok()
                            .and_then(|found| self.boolean(found))
                            .and_then(|deinit| deinit.then_some(ArgConvention::Deinit)),
                    },
                    capture_accesses: self.req(value, fields, "capture_accesses", |d, v| {
                        Some(d.mir_capture_accesses(v))
                    })?,
                    param_arg_regs: self.req(value, fields, "param_arg_regs", |d, v| {
                        Some(d.mir_param_args(v))
                    })?,
                    param_decls: self
                        .req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?,
                    // Schema 1.22 records a method's own solved arguments; an
                    // older artifact carries none.
                    instantiated_args: self
                        .field(fields, "instantiated_args")
                        .ok()
                        .map_or_default(|found| self.ty_args(found)),
                    // Schema 1.24 records the position of a whole pack spread
                    // into the method's collector; an older artifact carries
                    // none.
                    spread: self
                        .field(fields, "spread")
                        .ok()
                        .and_then(|found| self.option_uint(found)),
                    // Schema 1.114 records the refined bound a requirement call
                    // was selected through; a call recording none omits it.
                    refined_bound: self.refined_bound(fields).map(MirRefinedBound::boxed),
                })
            }
            // Schema 1.277 calls a requirement through a trait bound by
            // its witness.
            "call.param" => {
                self.reject_argument_conventions(fields);
                self.reject_call_keywords(fields);
                Some(MirInstr::CallParam {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    callee: Box::new(self.req(value, fields, "callee", Self::witness)?),
                    // Schema 1.278 lets an initializer's witness call take
                    // no receiver; an older call always names one.
                    recv: if self.minor < 278 {
                        Some(self.req(value, fields, "recv", Self::reg)?)
                    } else {
                        self.req(value, fields, "recv", |d, v| Some(d.option_reg(v)))?
                    },
                    raises: self.req(value, fields, "raises", |d, v| Some(d.option_raises(v)))?,
                    reference_result: (self.req(value, fields, "reference_result", |d, v| {
                        Some(d.option_value(Some(v)).and_then(|v| d.ref_ty(v)))
                    })?)
                    .map(Box::new),
                    result_adapter: self
                        .req(value, fields, "result_adapter", |d, v| {
                            Some(d.option_value(Some(v)).and_then(|v| d.result_adapter(v)))
                        })?
                        .map(|kind| {
                            Box::new(MirResultAdapter {
                                kind,
                                constructor: self.lifecycle_symbol(fields, "adapter_constructor"),
                            })
                        }),
                    args: self.req(value, fields, "args", |d, v| Some(d.regs(v)))?,
                    recv_writes: self.req(value, fields, "recv_writes", Self::boolean)?,
                    receiver_convention: self.req(
                        value,
                        fields,
                        "receiver_convention",
                        |d, v| Some(d.option_value(Some(v)).and_then(|v| d.convention(v))),
                    )?,
                    capture_accesses: self.req(value, fields, "capture_accesses", |d, v| {
                        Some(d.mir_capture_accesses(v))
                    })?,
                    param_arg_regs: self.req(value, fields, "param_arg_regs", |d, v| {
                        Some(d.mir_param_args(v))
                    })?,
                    param_decls: self
                        .req(value, fields, "param_decls", |d, v| Some(d.param_decls(v)))?,
                    instantiated_args: self.req(value, fields, "instantiated_args", |d, v| {
                        Some(d.ty_args(v))
                    })?,
                    spread: self.req(value, fields, "spread", |d, v| Some(d.option_uint(v)))?,
                })
            }
            "pointer.take" | "pointer.destroy" => {
                let dest = self.req(value, fields, "dest", Self::reg)?;
                let pointer = self.req(value, fields, "pointer", Self::reg)?;
                let index = self.req(value, fields, "index", Self::reg)?;
                let element = self.req(value, fields, "element", Self::ty)?;
                Some(if tag == "pointer.take" {
                    MirInstr::PointerStorageTake {
                        dest,
                        pointer,
                        index,
                        element,
                    }
                } else {
                    MirInstr::PointerStorageDestroy {
                        dest,
                        pointer,
                        index,
                        element,
                        destructor: self.lifecycle_symbol(fields, "destructor"),
                    }
                })
            }
            "field.get" => Some(MirInstr::GetField {
                dest: self.req(value, fields, "dest", Self::reg)?,
                base: self.req(value, fields, "base", Self::reg)?,
                field: self.req(value, fields, "field", Self::symbol)?,
            }),
            "index.get" => Some(MirInstr::Index {
                dest: self.req(value, fields, "dest", Self::reg)?,
                base: self.req(value, fields, "base", Self::reg)?,
                index: self.req(value, fields, "index", Self::reg)?,
                call: (self.req(value, fields, "call", |d, v| {
                    Some(d.option_value(Some(v)).and_then(|v| d.subscript_call(v)))
                })?)
                .map(Box::new),
                intrinsic: self.req(value, fields, "intrinsic", |d, v| {
                    Some(
                        d.option_value(Some(v))
                            .and_then(|v| d.intrinsic_subscript(v)),
                    )
                })?,
            }),
            "index.multi" => {
                self.reject_subscript_keywords(fields);
                Some(MirInstr::MultiIndex {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    object: self.req(value, fields, "object", Self::reg)?,
                    args: self.req(value, fields, "args", |d, v| Some(d.subscript_args(v)))?,
                    call: (self.req(value, fields, "call", |d, v| {
                        Some(d.option_value(Some(v)).and_then(|v| d.subscript_call(v)))
                    })?)
                    .map(Box::new),
                })
            }
            "index.multi_set" => {
                self.reject_subscript_keywords(fields);
                let args = self.req(value, fields, "args", |d, v| Some(d.subscript_args(v)))?;
                let mut call = self.req(value, fields, "call", Self::subscript_call)?;
                // Before 1.244 a store passed its value by keyword, the
                // contract's one keyword source once no index is passed by
                // keyword: it is the operand after the indexes.
                if self.minor < 244 {
                    for argument in &mut call.arguments {
                        if argument.source == CheckedCallArgumentSource::Keyword(0) {
                            argument.source = CheckedCallArgumentSource::Positional(args.len());
                        }
                    }
                }
                Some(MirInstr::MultiSet {
                    receiver: self.req(value, fields, "receiver", Self::reg)?,
                    args,
                    value: self.req(value, fields, "value", Self::reg)?,
                    call: Box::new(call),
                    // Schema 1.261 places a value an index follows; an
                    // older store's value is its last operand.
                    value_slot: self
                        .field(fields, "value_slot")
                        .ok()
                        .and_then(|found| self.uint(found)),
                })
            }
            "place.store" => Some(MirInstr::Store {
                place: self.req(value, fields, "place", Self::place)?,
                src: self.req(value, fields, "src", Self::reg)?,
            }),
            "place.store_ref" => Some(MirInstr::StoreRef {
                place: self.req(value, fields, "place", Self::place)?,
                reference: self.req(value, fields, "reference", Self::reg)?,
            }),
            "place.load" => Some(MirInstr::LoadPlace {
                dest: self.req(value, fields, "dest", Self::reg)?,
                place: self.req(value, fields, "place", Self::place)?,
            }),
            "tuple.make" => Some(MirInstr::MakeTuple {
                dest: self.req(value, fields, "dest", Self::reg)?,
                elems: self.req(value, fields, "elems", |d, v| Some(d.regs(v)))?,
                element_types: self.req(value, fields, "element_types", |d, v| {
                    Some(d.option_value(Some(v)).map(|v| d.types(v)))
                })?,
            }),
            "struct.create" => Some(MirInstr::MakeStruct {
                dest: self.req(value, fields, "dest", Self::reg)?,
                fields: self.req(value, fields, "fields", |d, v| Some(d.regs(v)))?,
            }),
            "array.create" => Some(MirInstr::MakeArray {
                dest: self.req(value, fields, "dest", Self::reg)?,
                elems: self.req(value, fields, "elems", |d, v| Some(d.regs(v)))?,
            }),
            "kgen.struct.load_indirect" => Some(MirInstr::LoadIndirect {
                dest: self.req(value, fields, "dest", Self::reg)?,
                pack: self.req(value, fields, "pack", Self::reg)?,
            }),
            "lit.ref.pack.create" => Some(MirInstr::MakeRefPack {
                dest: self.req(value, fields, "dest", Self::reg)?,
                elems: self.req(value, fields, "elems", |d, v| Some(d.regs(v)))?,
            }),
            "lit.ref.pack.concat" | "kgen.struct.concat" if self.minor < 268 => {
                self.error(
                    value.span,
                    "a concatenation of packs is MIR only since 1.268",
                );
                None
            }
            "lit.ref.pack.concat" => Some(MirInstr::ConcatRefPack {
                dest: self.req(value, fields, "dest", Self::reg)?,
                packs: self.req(value, fields, "packs", |d, v| Some(d.regs(v)))?,
            }),
            "kgen.struct.concat" => Some(MirInstr::StructConcat {
                dest: self.req(value, fields, "dest", Self::reg)?,
                structs: self.req(value, fields, "structs", |d, v| Some(d.regs(v)))?,
            }),
            "array.repeat" => Some(MirInstr::ArrayRepeat {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
            }),
            "struct.extract" => Some(MirInstr::StructExtract {
                dest: self.req(value, fields, "dest", Self::reg)?,
                base: self.req(value, fields, "base", Self::reg)?,
                index: self.req(value, fields, "index", Self::constant)?,
            }),
            "array.get" => Some(MirInstr::ArrayGet {
                dest: self.req(value, fields, "dest", Self::reg)?,
                array: self.req(value, fields, "array", Self::reg)?,
                index: self.req(value, fields, "index", Self::constant)?,
            }),
            "array.replace" => Some(MirInstr::ArrayReplace {
                dest: self.req(value, fields, "dest", Self::reg)?,
                array: self.req(value, fields, "array", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                index: self.req(value, fields, "index", Self::constant)?,
            }),
            "array.gep" => Some(MirInstr::ArrayGep {
                dest: self.req(value, fields, "dest", Self::reg)?,
                array: self.req(value, fields, "array", Self::reg)?,
                index: self.req(value, fields, "index", Self::reg)?,
            }),
            "pop.global_constant" if self.minor < 269 => {
                self.error(value.span, "a global constant is MIR only since 1.269");
                None
            }
            "pop.global_constant" => Some(MirInstr::GlobalConstant {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::constant)?,
            }),
            // An artifact before 1.279 counts the allocation's lifetimes in
            // `lifetimes` and `ends`, which mark nothing and are read past.
            "pop.stack_allocation" => Some(MirInstr::StackAllocation {
                dest: self.req(value, fields, "dest", Self::reg)?,
                name: self
                    .field(fields, "name")
                    .ok()
                    .and_then(|name| self.symbol(name)),
            }),
            "pop.stack_alloc.lifetime.start" | "pop.stack_alloc.lifetime.end"
                if self.minor < 279 =>
            {
                self.error(value.span, "a lifetime marker is MIR only since 1.279");
                None
            }
            "pop.stack_alloc.lifetime.start" => Some(MirInstr::StackAllocLifetimeStart {
                values: self.req(value, fields, "values", |d, v| Some(d.regs(v)))?,
            }),
            "pop.stack_alloc.lifetime.end" => Some(MirInstr::StackAllocLifetimeEnd {
                values: self.req(value, fields, "values", |d, v| Some(d.regs(v)))?,
            }),
            "kgen.struct.gep" => Some(MirInstr::StructGep {
                dest: self.req(value, fields, "dest", Self::reg)?,
                container: self.req(value, fields, "container", Self::reg)?,
                index: self.req(value, fields, "index", Self::index_attr)?,
            }),
            "pop.load" => Some(MirInstr::PopLoad {
                dest: self.req(value, fields, "dest", Self::reg)?,
                pointer: self.req(value, fields, "pointer", Self::reg)?,
            }),
            "pop.store" => Some(MirInstr::PopStore {
                value: self.req(value, fields, "value", Self::reg)?,
                pointer: self.req(value, fields, "pointer", Self::reg)?,
            }),
            "pop.variant.bitcast" => Some(MirInstr::VariantBitcast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                variant: self.req(value, fields, "variant", Self::reg)?,
                index: self.req(value, fields, "index", Self::index_attr)?,
            }),
            "pop.variant.discr_gep" => Some(MirInstr::VariantDiscrGep {
                dest: self.req(value, fields, "dest", Self::reg)?,
                variant: self.req(value, fields, "variant", Self::reg)?,
            }),
            "variant.make" => Some(MirInstr::MakeVariant {
                dest: self.req(value, fields, "dest", Self::reg)?,
                alternatives: self.req(value, fields, "alternatives", |d, v| Some(d.types(v)))?,
                index: self.req(value, fields, "index", Self::index_attr)?,
                value: self.req(value, fields, "value", Self::reg)?,
                constructor: self.lifecycle_symbol(fields, "constructor"),
            }),
            "variant.tag" => Some(MirInstr::VariantTag {
                dest: self.req(value, fields, "dest", Self::reg)?,
                variant: self.req(value, fields, "variant", Self::reg)?,
            }),
            "variant.is" | "variant.get" => {
                let dest = self.req(value, fields, "dest", Self::reg)?;
                let variant = self.req(value, fields, "variant", Self::reg)?;
                let index = self.req(value, fields, "index", Self::index_attr)?;
                Some(if tag == "variant.is" {
                    MirInstr::VariantIs {
                        dest,
                        variant,
                        index,
                    }
                } else {
                    MirInstr::VariantGet {
                        dest,
                        variant,
                        index,
                    }
                })
            }
            "variant.take" => {
                // Before schema 1.254 a take carried `checked`, a trap on
                // a tag mismatch that `Variant.unwrap`'s body now tests;
                // a checked one no longer loads.
                if self.minor < 254 && self.req(value, fields, "checked", Self::boolean)? {
                    self.error(
                        value.span,
                        "a checked `variant.take` older than schema 1.254 no longer loads",
                    );
                    return None;
                }
                Some(MirInstr::VariantTake {
                    dest: self.req(value, fields, "dest", Self::reg)?,
                    variant: self.req(value, fields, "variant", Self::reg)?,
                    index: self.req(value, fields, "index", Self::index_attr)?,
                })
            }
            "variant.copy" => Some(MirInstr::VariantCopy {
                dest: self.req(value, fields, "dest", Self::reg)?,
                variant: self.req(value, fields, "variant", Self::reg)?,
                index: self.req(value, fields, "index", Self::index_attr)?,
                constructor: self.lifecycle_symbol(fields, "constructor"),
            }),
            "simd.make" => Some(MirInstr::MakeSimd {
                dest: self.req(value, fields, "dest", Self::reg)?,
                dtype: self.req(value, fields, "dtype", Self::simd_dtype_slot)?,
                width: self.req(value, fields, "width", Self::simd_width_slot)?,
                elems: self.req(value, fields, "elems", |d, v| Some(d.regs(v)))?,
            }),
            "simd.cast" => Some(MirInstr::SimdCast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                dtype: self.req(value, fields, "dtype", Self::simd_dtype_slot)?,
                width: self.req(value, fields, "width", Self::simd_width_slot)?,
                fastmath: self.fastmath(fields),
            }),
            "simd.bitcast" => Some(MirInstr::SimdBitcast {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                dtype: self.req(value, fields, "dtype", Self::simd_dtype_slot)?,
                width: self.req(value, fields, "width", Self::simd_width_slot)?,
            }),
            "simd.shuffle" => Some(MirInstr::SimdShuffle {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                other: self.req(value, fields, "other", |d, v| Some(d.option_reg(v)))?,
                mask: self.req(value, fields, "mask", Self::lane_mask)?,
            }),
            "select" => Some(MirInstr::Select {
                dest: self.req(value, fields, "dest", Self::reg)?,
                condition: self.req(value, fields, "condition", Self::reg)?,
                on_true: self.req(value, fields, "on_true", Self::reg)?,
                on_false: self.req(value, fields, "on_false", Self::reg)?,
            }),
            "simd.select" => Some(MirInstr::SimdSelect {
                dest: self.req(value, fields, "dest", Self::reg)?,
                mask: self.req(value, fields, "mask", Self::reg)?,
                on_true: self.req(value, fields, "on_true", Self::reg)?,
                on_false: self.req(value, fields, "on_false", Self::reg)?,
            }),
            "simd.extract" => Some(MirInstr::SimdExtract {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                index: self.req(value, fields, "index", Self::reg)?,
            }),
            "simd.insert" => Some(MirInstr::SimdInsert {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                element: self.req(value, fields, "element", Self::reg)?,
                index: self.req(value, fields, "index", Self::reg)?,
            }),
            "simd.reduce" => Some(MirInstr::SimdReduce {
                dest: self.req(value, fields, "dest", Self::reg)?,
                value: self.req(value, fields, "value", Self::reg)?,
                op: self.req(value, fields, "op", Self::simd_reduction)?,
            }),
            "try" => {
                let body = Box::new(self.req(value, fields, "body", Self::region)?);
                let mut error = self
                    .field(fields, "error")
                    .ok()
                    .and_then(|error| self.option_error_slot(error));
                // A `handler: absent`, which MIR before 1.267 writes for a
                // `try` nothing raises to, reads as upstream's stub.
                let block = {
                    let field = self.required(value, fields, "handler")?;
                    match self.option_value(Some(field)) {
                        None => None,
                        // MIR older than 1.107 binds the caught error in
                        // the handler, the slot the `try` now names.
                        Some(inner) if matches!(&inner.kind, ValueKind::Record(..)) => {
                            let handler_fields = self.record(inner, "handler").ok()?;
                            error = self.req(inner, handler_fields, "error_var", |d, v| {
                                Some(d.option_var(v).map(ErrorSlot::Var))
                            })?;
                            let block = self.req(inner, handler_fields, "blocks", Self::region)?;
                            self.unknown(handler_fields, &["error_var", "blocks"]);
                            Some(block)
                        }
                        Some(inner) => Some(self.region(inner)?),
                    }
                };
                let args = self.added_regs(fields, "handler_arguments");
                let mut handlers = vec![MirHandler {
                    args,
                    ..block.map_or_else(
                        || MirHandler::unreachable(error),
                        |block| MirHandler {
                            error,
                            args: Vec::new(),
                            block,
                        },
                    )
                }];
                if let Ok(extra) = self.field(fields, "extra_handlers") {
                    if self.minor < 267 {
                        self.error(
                            extra.span,
                            "a `try` holds more than one handler only since MIR 1.267",
                        );
                        return None;
                    }
                    for handler in self.list(extra).ok()? {
                        handlers.push(self.extra_handler(handler)?);
                    }
                }
                let orelse = {
                    let field = self.required(value, fields, "orelse")?;
                    match self.option_value(Some(field)) {
                        Some(v) => Some(Box::new(self.region(v)?)),
                        None => None,
                    }
                };
                self.no_legacy_finally(fields)?;
                let finally = match self.field(fields, "finalbody") {
                    Ok(field) => match self.option_value(Some(field)) {
                        Some(region) => Some(Box::new(self.region(region)?)),
                        None => None,
                    },
                    Err(()) => None,
                };
                let label = if let Ok(label) = self.field(fields, "label") {
                    self.try_label(label)?
                } else {
                    self.unlabeled_tries = true;
                    TryLabel(0)
                };
                Some(MirInstr::Try {
                    label,
                    results: self.added_regs(fields, "results"),
                    body,
                    handlers,
                    else_args: self.added_regs(fields, "else_arguments"),
                    orelse,
                    finally,
                })
            }
            "if" => Some(MirInstr::If {
                results: self.req(value, fields, "results", |d, v| Some(d.regs(v)))?,
                cond: self.req(value, fields, "condition", Self::reg)?,
                then: Box::new(self.req(value, fields, "then", Self::region)?),
                elifs: self.req(value, fields, "elifs", |d, v| Some(d.elifs(v)))?,
                else_args: self.added_regs(fields, "else_arguments"),
                orelse: Box::new(self.req(value, fields, "else", Self::region)?),
            }),
            "loop" => Some(MirInstr::Loop {
                label: self.req(value, fields, "label", |d, v| Some(d.option_loop_label(v)))?,
                operands: self.added_regs(fields, "operands"),
                args: self.added_regs(fields, "arguments"),
                results: self.added_regs(fields, "results"),
                body: Box::new(self.req(value, fields, "body", Self::region)?),
            }),
            "comptime.if" => {
                let values = if self.minor <= 166 {
                    self.legacy_comptime_if_values(value, fields)?
                } else {
                    self.unknown(fields, &["results", "values", "arms", "else"]);
                    self.req(value, fields, "values", |d, v| {
                        let values = d.list(v).ok()?;
                        values.iter().map(|v| d.constant(v)).collect()
                    })?
                };
                Some(MirInstr::ComptimeIf {
                    results: self.req(value, fields, "results", |d, v| Some(d.regs(v)))?,
                    values,
                    arms: self.req(value, fields, "arms", |d, v| {
                        let arms = d.list(v).ok()?;
                        arms.iter().map(|arm| d.region(arm)).collect()
                    })?,
                    orelse: Box::new(self.req(value, fields, "else", Self::region)?),
                })
            }
            "comptime.for" => Some(MirInstr::ComptimeFor {
                binder: self.req(value, fields, "binder", Self::binder_ref)?,
                source: self.comptime_sequence(value, fields)?,
                operands: self.added_regs(fields, "operands"),
                args: self.added_regs(fields, "arguments"),
                results: self.added_regs(fields, "results"),
                body: Box::new(self.req(value, fields, "body", Self::region)?),
                orelse: Box::new(self.req(value, fields, "else", Self::region)?),
            }),
            "comptime.assert" => {
                if self.minor <= 166 {
                    return self.legacy_comptime_assert(value, fields);
                }
                self.unknown(fields, &["value", "message", "spliced"]);
                Some(MirInstr::ComptimeAssert {
                    value: self.req(value, fields, "value", Self::constant)?,
                    message: self.req(value, fields, "message", |d, v| {
                        Some(d.option_value(Some(v)).and_then(|v| d.constant(v)))
                    })?,
                    spliced: self
                        .field(fields, "spliced")
                        .ok()
                        .and_then(|found| self.boolean(found))
                        .unwrap_or(false),
                })
            }
            "match" => Some(MirInstr::Match {
                results: self.added_regs(fields, "results"),
                cases: self.req(value, fields, "cases", |d, v| Some(d.cases(v)))?,
                else_args: self.added_regs(fields, "else_arguments"),
                orelse: Box::new(self.req(value, fields, "else", Self::region)?),
            }),
            "drop.reg" => Some(MirInstr::Drop {
                reg: self.req(value, fields, "reg", Self::reg)?,
                destructor: self.lifecycle_symbol(fields, "destructor"),
            }),
            "var.declare" => Some(MirInstr::DeclareVar {
                var: self.req(value, fields, "var", Self::var)?,
            }),
            "drop.var" => Some(MirInstr::DropVar {
                var: self.req(value, fields, "var", Self::var)?,
                destructor: self.lifecycle_symbol(fields, "destructor"),
            }),
            "consume.var" => Some(MirInstr::ConsumeVar {
                var: self.req(value, fields, "var", Self::var)?,
            }),
            "drop.place" => Some(MirInstr::DropPlace {
                place: self.req(value, fields, "place", Self::place)?,
                destructor: self.lifecycle_symbol(fields, "destructor"),
            }),
            "ownership.mark_initialized" => Some(MirInstr::MarkInitialized {
                place: self.req(value, fields, "place", Self::place)?,
            }),
            "ownership.mark_destroyed" => Some(MirInstr::MarkDestroyed {
                place: self.req(value, fields, "place", Self::place)?,
            }),
            "unsupported" => Some(MirInstr::Unsupported(self.req(
                value,
                fields,
                "message",
                Self::string,
            )?)),
            other => {
                self.error(value.span, format!("unknown instruction `{other}`"));
                None
            }
        }
    }

    pub(super) fn term(&mut self, value: &Value) -> Option<MirTerm> {
        let (tag, fields) = self.any_record(value)?;
        match tag {
            "return" => Some(MirTerm::Return(self.req(
                value,
                fields,
                "value",
                |d, v| Some(d.option_reg(v)),
            )?)),
            "return.cleanup" => {
                self.error(
                    value.span,
                    "`return.cleanup` is gone since MIR 1.92: MIR lowering copies each \
                     `finally` before the return that crosses it (R884)",
                );
                None
            }
            "try.yield" => Some(MirTerm::TryYield(self.added_regs(fields, "values"))),
            "yield" => Some(MirTerm::Yield(self.req(
                value,
                fields,
                "values",
                |d, v| Some(d.regs(v)),
            )?)),
            "if.elifcond.yield" => Some(MirTerm::ElifCond {
                cond: self.req(value, fields, "condition", Self::reg)?,
                values: self.added_regs(fields, "values"),
            }),
            "break" => Some(MirTerm::Break {
                label: self.req(value, fields, "label", |d, v| Some(d.option_loop_label(v)))?,
                values: self.added_regs(fields, "values"),
            }),
            "continue" => Some(MirTerm::Continue {
                label: self.req(value, fields, "label", |d, v| Some(d.option_loop_label(v)))?,
                values: self.added_regs(fields, "values"),
            }),
            "comptime.yield" => Some(MirTerm::ComptimeYield(self.req(
                value,
                fields,
                "values",
                |d, v| Some(d.regs(v)),
            )?)),
            "comptime.for.break" => Some(MirTerm::ComptimeBreak(self.added_regs(fields, "values"))),
            "comptime.for.continue" => {
                Some(MirTerm::ComptimeContinue(self.added_regs(fields, "values")))
            }
            "match.next" => Some(MirTerm::MatchNext(self.added_regs(fields, "values"))),
            "match.complete" => Some(MirTerm::MatchComplete(self.added_regs(fields, "values"))),
            "try.raise" => Some(MirTerm::TryRaise {
                label: self.req(value, fields, "label", Self::try_label)?,
                handler: match self.field(fields, "handler") {
                    Ok(handler) => self.uint32(handler)?,
                    Err(()) => 0,
                },
                values: self.added_regs(fields, "values"),
            }),
            // MIR older than 1.108 raises its operand out of the function,
            // through the function's error slot.
            "error_return" => {
                if let Ok(src) = self.field(fields, "src") {
                    let src = self.reg(src)?;
                    self.legacy_raise = Some((LEGACY_FUNCTION_ERROR_SLOT, src));
                    self.legacy_raises = true;
                }
                Some(MirTerm::ErrorReturn)
            }
            // MIR older than 1.107 raises its operand: to the `try` it
            // names, through that `try`'s slot, or out of the function,
            // through the function's.
            "raise" => {
                let src = self.req(value, fields, "src", Self::reg)?;
                let label = if let Ok(label) = self.field(fields, "label") {
                    self.option_value(Some(label))
                        .map(|label| self.try_label(label))
                        .map_or(Some(None), |label| label.map(Some))?
                } else {
                    self.unlabeled_tries = true;
                    None
                };
                let (slot, term) = label.map_or(
                    (LEGACY_FUNCTION_ERROR_SLOT, MirTerm::ErrorReturn),
                    |label| {
                        let values = self.added_regs(fields, "values");
                        (
                            LEGACY_ERROR_SLOT,
                            MirTerm::TryRaise {
                                label,
                                handler: 0,
                                values,
                            },
                        )
                    },
                );
                self.legacy_raise = Some((slot, src));
                self.legacy_raises = true;
                Some(term)
            }
            "unreachable" => Some(MirTerm::Unreachable),
            other => {
                self.error(value.span, format!("unknown terminator `{other}`"));
                None
            }
        }
    }

    /// The lifecycle member a drop (`destructor`, schema 1.67) or a copy or
    /// move (`constructor`, schema 1.68) names, absent when it names none.
    /// A `call.param`'s callee, `get_witness { type, trait, requirement }`.
    pub(super) fn witness(&mut self, value: &Value) -> Option<MirWitness> {
        let fields = self.record(value, "get_witness").ok()?;
        let ty = self.req(value, fields, "type", Self::ty);
        let trait_name = self.req(value, fields, "trait", Self::symbol);
        let requirement = self.req(value, fields, "requirement", Self::symbol);
        self.unknown(fields, &["type", "trait", "requirement"]);
        Some(MirWitness {
            ty: ty?,
            trait_name: trait_name?,
            requirement: SymbolRef::new(requirement?),
        })
    }

    /// The `refined_bound` a call records (schema 1.114), absent when it
    /// records none.
    pub(super) fn refined_bound(&mut self, fields: &[Field]) -> Option<Vec<String>> {
        self.field(fields, "refined_bound")
            .ok()
            .map(|value| self.strings(value))
    }

    /// Reject a call's `conventions` list, which MIR 1.242 removed: a
    /// call's conventions are its callee's declaration's. An older
    /// artifact's list (schema 1.196 to 1.241) is skipped, since that
    /// declaration answers for it.
    fn reject_argument_conventions(&mut self, fields: &[Field]) {
        if self.minor >= 242
            && let Some(field) = fields.iter().find(|field| field.name == "conventions")
        {
            self.error(
                field.name_span,
                "call records `conventions`, which MIR 1.242 removed: a call's conventions are \
                 its callee's declaration's",
            );
        }
    }

    /// Reject a call's `kwargs`. MIR 1.243 removed the field, as upstream's
    /// call has no keyword operand: a call passes its operands in its
    /// callee's layout. An older call's empty list is skipped, and an
    /// older call passing a keyword has no positional reading without
    /// binding it against its callee, so it is rejected.
    fn reject_call_keywords(&mut self, fields: &[Field]) {
        let Some(field) = fields.iter().find(|field| field.name == "kwargs") else {
            return;
        };
        if self.minor >= 243 {
            self.error(
                field.name_span,
                "call records `kwargs`, which MIR 1.243 removed: a call passes its operands in \
                 its callee's layout",
            );
            return;
        }
        let keywords = self.kwargs(&field.value);
        if !keywords.is_empty() {
            let names: Vec<&str> = keywords.iter().map(|(name, _)| name.as_str()).collect();
            self.error(
                field.name_span,
                format!(
                    "an older call passes keyword operands ({}), which MIR 1.243 removed and \
                     no positional reading places; re-emit the artifact",
                    names.join(", ")
                ),
            );
        }
    }

    /// Reject a subscript's `kwargs` and `value_keyword`. MIR 1.244 removed
    /// both, as upstream's `s[byte=i]` is the positional `__getitem__`
    /// call: a subscript passes its operands in its accessor's layout. An
    /// older subscript's empty list and value name are skipped, and an
    /// older one passing a keyword index has no positional reading without
    /// binding it against its accessor, so it is rejected.
    fn reject_subscript_keywords(&mut self, fields: &[Field]) {
        for name in ["kwargs", "value_keyword"] {
            let Some(field) = fields.iter().find(|field| field.name == name) else {
                continue;
            };
            if self.minor >= 244 {
                self.error(
                    field.name_span,
                    format!(
                        "subscript records `{name}`, which MIR 1.244 removed: a subscript passes \
                         its operands in its accessor's layout"
                    ),
                );
            } else if name == "kwargs" && !self.subscript_kwargs(&field.value).is_empty() {
                self.error(
                    field.name_span,
                    "an older subscript passes keyword indexes, which MIR 1.244 removed and no \
                     positional reading places; re-emit the artifact",
                );
            }
        }
    }

    /// The `fastmath` flag constant a `binary`, `pop`, or `simd.cast`
    /// records (schema 1.181), absent when it records none.
    fn fastmath(&mut self, fields: &[Field]) -> Option<Const> {
        self.field(fields, "fastmath")
            .ok()
            .and_then(|value| self.constant(value))
    }

    fn lifecycle_symbol(&mut self, fields: &[Field], key: &str) -> Option<SymbolRef> {
        self.field(fields, key)
            .ok()
            .and_then(|value| self.symbol_ref(value))
    }

    /// The `elif` arms of an `if`: each a condition region and the arm it
    /// selects, with their arguments.
    fn elifs(&mut self, value: &Value) -> Vec<MirElif> {
        let Ok(values) = self.list(value) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|value| {
                let fields = self.record(value, "elif").ok()?;
                let cond_args = self.added_regs(fields, "condition_arguments");
                let cond = self.req(value, fields, "condition", Self::region)?;
                let then_args = self.added_regs(fields, "then_arguments");
                let then = self.req(value, fields, "then", Self::region)?;
                self.unknown(
                    fields,
                    &["condition_arguments", "condition", "then_arguments", "then"],
                );
                Some(MirElif {
                    cond_args,
                    cond,
                    then_args,
                    then,
                })
            })
            .collect()
    }

    /// The case regions of a `match`: each a `case` record with its
    /// arguments, or a bare region carrying none before 1.84.
    fn cases(&mut self, value: &Value) -> Vec<MirCase> {
        let Ok(values) = self.list(value) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|value| {
                if matches!(value.kind, ValueKind::List(_)) {
                    return Some(MirCase {
                        args: Vec::new(),
                        body: self.region(value)?,
                    });
                }
                let fields = self.record(value, "case").ok()?;
                let args = self.added_regs(fields, "arguments");
                let body = self.req(value, fields, "body", Self::region)?;
                self.unknown(fields, &["arguments", "body"]);
                Some(MirCase { args, body })
            })
            .collect()
    }

    /// A `comptime for` header's source: its `initial`/`has_next`/
    /// `next_iter`/`next_value` fields.
    fn comptime_sequence(
        &mut self,
        value: &Value,
        fields: &[Field],
    ) -> Option<mojito_checked::checked::ComptimeSequence> {
        Some(mojito_checked::checked::ComptimeSequence {
            initial: self.req(value, fields, "initial", Self::param_expr)?,
            has_next: self.req(value, fields, "has_next", Self::param_expr)?,
            next_iter: self.req(value, fields, "next_iter", Self::param_expr)?,
            next_value: self.req(value, fields, "next_value", Self::param_expr)?,
        })
    }

    /// The block `instrs` ended by `term`, a raise read from text older
    /// than MIR 1.108 first storing its error into the slot
    /// [`upgrade_error_slots`] names.
    fn block_of(&mut self, mut instrs: Vec<MirOp>, term: MirTerm) -> MirBlock {
        if let Some((slot, src)) = self.legacy_raise.take() {
            instrs.push(legacy_error_store(slot, src).into());
        }
        MirBlock { instrs, term }
    }

    /// One of a `try`'s `extra_handlers` (schema 1.267): a handler record
    /// naming its error slot, arguments, and region.
    fn extra_handler(&mut self, value: &Value) -> Option<MirHandler> {
        let fields = self.record(value, "handler").ok()?;
        let error = self.req(value, fields, "error", |d, v| Some(d.option_error_slot(v)))?;
        let args = self.req(value, fields, "arguments", |d, v| Some(d.regs(v)))?;
        let block = self.req(value, fields, "region", Self::region)?;
        self.unknown(fields, &["error", "arguments", "region"]);
        Some(MirHandler { error, args, block })
    }

    fn try_label(&mut self, value: &Value) -> Option<TryLabel> {
        let id = self.identity(Some(value), "try")?;
        u32::try_from(id).ok().map(TryLabel)
    }

    /// Reject what a `try` may no longer carry: a non-empty raise-edge
    /// `cleanup` list, and a `finally` region at a minor older than 1.291,
    /// whose `try` holds none, MIR lowering having copied it (R884); such
    /// a `try` may spell `finalbody: absent`. From 1.291 a `try` holding a
    /// `finally` writes it as `finalbody: present(region)`: `lit.try`'s
    /// region before the dialects' `lower-semantic-cf` copies it.
    fn no_legacy_finally(&mut self, fields: &[Field]) -> Option<()> {
        if let Ok(cleanup) = self.field(fields, "cleanup")
            && !self.list(cleanup).is_ok_and(<[Value]>::is_empty)
        {
            self.error(
                cleanup.span,
                "a `try` lists no raise-edge cleanup since MIR 1.92: each raise destroys \
                 what it holds before it leaves (R884)",
            );
            return None;
        }
        if self.minor < 291
            && let Ok(finalbody) = self.field(fields, "finalbody")
            && self.option_value(Some(finalbody)).is_some()
        {
            self.error(
                finalbody.span,
                "a `try` older than MIR 1.291 holds no `finally`: MIR lowering copied it \
                 before each exit that crosses it (R884)",
            );
            return None;
        }
        Some(())
    }

    fn loop_label(&mut self, value: &Value) -> Option<LoopLabel> {
        let id = self.identity(Some(value), "loop")?;
        u32::try_from(id).ok().map(LoopLabel)
    }

    fn option_loop_label(&mut self, value: &Value) -> Option<LoopLabel> {
        self.option_value(Some(value))
            .and_then(|value| self.loop_label(value))
    }

    /// The one block of a region, spelled as a one-entry block list (see
    /// `docs/mir-text-format.md`); it is deliberately absent from the
    /// artifact source map — the enclosing instruction's path already
    /// brackets it.
    pub(super) fn region(&mut self, value: &Value) -> Option<MirBlock> {
        let value = self.sole_block(value, "region")?;
        let fields = self.record(value, "bb0").ok()?;
        let instrs = {
            let field = self.required(value, fields, "instructions")?;
            self.list(field)
                .ok()?
                .iter()
                .filter_map(|v| self.instruction(v))
                .collect()
        };
        let term = self.req(value, fields, "terminator", Self::term)?;
        self.unknown(fields, &["instructions", "terminator"]);
        Some(self.block_of(instrs, term))
    }
}

/// Give the `try`s and `raise`s of `blocks`, read from text older than MIR
/// 1.92, the labels their old meaning implies: each `try` the next number
/// in preorder from `next`, and each `raise` the label of the nearest `try`
/// whose body holds it and which has a handler, `target` here, as the old
/// raise reached the nearest such handler.
fn infer_try_labels(block: &mut MirBlock, next: &mut u32, target: Option<TryLabel>) {
    for instruction in &mut block.instrs {
        if let MirInstr::Try {
            label,
            body,
            handlers,
            orelse,
            ..
        } = &mut **instruction
        {
            *label = TryLabel(*next);
            *next += 1;
            let inner = if handlers.iter().all(MirHandler::is_unreachable) {
                target
            } else {
                Some(*label)
            };
            infer_try_labels(body, next, inner);
            for region in handlers
                .iter_mut()
                .map(|handler| &mut handler.block)
                .chain(orelse.as_deref_mut())
            {
                infer_try_labels(region, next, target);
            }
            continue;
        }
        for region in crate::mir::instruction_regions_mut(instruction) {
            infer_try_labels(region, next, target);
        }
    }
    if let (MirTerm::ErrorReturn, Some(label)) = (&block.term, target)
        && let Some(MirInstr::DefVar { var, .. }) = block.instrs.last_mut().map(|op| &mut op.instr)
        && *var == LEGACY_FUNCTION_ERROR_SLOT
    {
        *var = LEGACY_ERROR_SLOT;
        block.term = MirTerm::TryRaise {
            label,
            handler: 0,
            values: Vec::new(),
        };
    }
}

/// The operand place fields MIR text before 1.202 writes on a call-shaped
/// instruction ([`Decoder::legacy_call_places`]).
const LEGACY_PLACE_FIELDS: [&str; 9] = [
    "arg_places",
    "kwarg_places",
    "callee_place",
    "recv_place",
    "base_place",
    "index_place",
    "object_place",
    "receiver_place",
    "value_place",
];

/// The slot a store [`legacy_error_store`] makes before a raise naming a
/// `try` names until [`upgrade_error_slots`] names the `try`'s.
const LEGACY_ERROR_SLOT: VarId = VarId::MAX;

/// The slot a store [`legacy_error_store`] makes before a raise out of the
/// function names until [`upgrade_function_error_slot`] names the
/// function's.
const LEGACY_FUNCTION_ERROR_SLOT: VarId = VarId::MAX - 1;

/// The store of the error `src` of a raise older than MIR 1.108 into the
/// placeholder `slot`, which [`upgrade_error_slots`] and
/// [`upgrade_function_error_slot`] fill in.
const fn legacy_error_store(slot: VarId, src: crate::mir::Reg) -> MirInstr {
    MirInstr::DefVar {
        var: slot,
        src,
        binding_ty: None,
        in_place: false,
    }
}

/// Name each `try`'s error slot in `function`, read from text older than
/// MIR 1.107, where a raise carried its error to the handler as an
/// operand: the stores [`legacy_error_store`] made before each raise
/// naming a `try` store into that `try`'s slot, its handler's old binding
/// or a fresh `$try_error<N>` typed as the first raise's error, declared
/// before the `try`.
pub(super) fn upgrade_error_slots(function: &mut MirFunction) {
    let mut blocks = std::mem::take(&mut function.body);
    upgrade_blocks(&mut blocks, function);
    function.body = blocks;
}

/// Give `function`, read from text older than MIR 1.108, the error slot it
/// raises out through when it raises or holds a raise out of it, a fresh
/// `$error` typed as its error: the stores [`legacy_error_store`] made
/// before each raise out of it store into the slot. `signature` is the
/// function's.
pub(super) fn upgrade_function_error_slot(function: &mut MirFunction, signature: Signature) {
    let slot = VarId::try_from(function.n_vars).unwrap_or(VarId::MAX);
    let ty = signature.error_ty().cloned().unwrap_or_else(Ty::error);
    if !name_function_error_slot(&mut function.body, slot, &ty) && !signature.raises() {
        return;
    }
    function.n_vars += 1;
    function.var_names.push("$error".to_string());
    function.var_tys.insert(slot, ty);
    function.error_slot = Some(ErrorSlot::Var(slot));
}

/// The placeholder slot the raise edge older than MIR 1.193 read
/// `index`-th in its function names until [`upgrade_edge_errors`] gives it
/// a slot.
pub(super) fn legacy_edge_slot(index: usize) -> VarId {
    LEGACY_FUNCTION_ERROR_SLOT - 1 - VarId::try_from(index).unwrap_or(0)
}

/// Give each raise edge of `function`, read from text older than MIR
/// 1.193, where the edge defined its error in the register `errors` holds
/// at its index, the slot the edge writes: a fresh `$edge_error<N>` typed
/// as its error, which its error region marks initialized and moves into
/// that register before the region's old body stores it on.
pub(super) fn upgrade_edge_errors(function: &mut MirFunction, errors: &[crate::mir::Reg]) {
    let mut blocks = std::mem::take(&mut function.body);
    edge_error_slots(&mut blocks, function, errors);
    function.body = blocks;
}

/// Convert each literal `function`, read from text older than MIR 1.170,
/// materializes at a `SIMD` struct at that struct's `!kgen.simd` storage,
/// as upstream's `#pop.int_literal_convert` is typed, into a fresh storage
/// register the struct is then created over (`struct.create`).
pub(super) fn upgrade_struct_literal_targets(function: &mut MirFunction) {
    let mut blocks = std::mem::take(&mut function.body);
    storage_literal_targets(&mut blocks, function);
    function.body = blocks;
}

/// Rebind the reference pack each `kgen.struct.load_indirect` of
/// `function`, read from text older than MIR 1.194, loads to the
/// `!kgen.struct` of pointers it lowers to, as upstream's
/// `VariadicPack.get_as_kgen_pack` does before the load.
pub(super) fn upgrade_load_indirect_operands(function: &mut MirFunction) {
    let mut blocks = std::mem::take(&mut function.body);
    load_indirect_operands(&mut blocks, function);
    function.body = blocks;
}

/// Give each op of `function` that yields nothing, read from text older
/// than MIR 1.280, no destination, as upstream's op has no result: an
/// atomic store or fence, an `external_call` of a `void` callee, and an
/// `llvm.intrinsic` with `_type=None`. Its old `NoneType` register, typed
/// and located as before, is defined by a `const none` right after it.
pub(super) fn upgrade_none_results(function: &mut MirFunction) {
    let mut blocks = std::mem::take(&mut function.body);
    none_results(&mut blocks, &function.reg_types);
    function.body = blocks;
}

/// Give each register of `registers`, typed by a bare literal atom older
/// than MIR 1.172 (1.174 for `StringLiteral`), the literal type carrying the value of the `const`
/// defining it; the registers no literal `const` defines.
pub(super) fn upgrade_bare_literals(function: &mut MirFunction, registers: &[u32]) -> Vec<u32> {
    let mut undefined = Vec::new();
    for &register in registers {
        match literal_definition(&function.body, register) {
            Some(ty) => {
                function.reg_types.insert(register, ty);
            }
            None => undefined.push(register),
        }
    }
    undefined
}

fn none_results(block: &mut MirBlock, reg_types: &HashMap<u32, Ty>) {
    use mojito_types::mlir::AtomicOp;
    let mut instrs = Vec::with_capacity(block.instrs.len());
    for mut instruction in std::mem::take(&mut block.instrs) {
        for region in crate::mir::instruction_regions_mut(&mut instruction) {
            none_results(region, reg_types);
        }
        let yields_nothing = match &*instruction {
            MirInstr::Atomic { op, .. } => matches!(op, AtomicOp::Store | AtomicOp::Fence),
            MirInstr::ExternalCall { symbol, .. } => mojito_types::ffi::callee(symbol)
                .is_some_and(|row| row.ret == mojito_types::ffi::CType::Void),
            MirInstr::CallLlvmIntrinsic { dest, .. } => dest
                .and_then(|dest| reg_types.get(&dest.0))
                .is_some_and(|ty| ty.kind().is_none_or_none_type()),
            _ => false,
        };
        let taken = match &mut *instruction {
            MirInstr::Atomic { dest, .. }
            | MirInstr::ExternalCall { dest, .. }
            | MirInstr::CallLlvmIntrinsic { dest, .. }
                if yields_nothing =>
            {
                dest.take()
            }
            _ => None,
        };
        instrs.push(instruction);
        if let Some(dest) = taken {
            instrs.push(
                MirInstr::Const {
                    dest,
                    k: Const::None,
                }
                .into(),
            );
        }
    }
    block.instrs = instrs;
}

fn literal_definition(block: &MirBlock, register: u32) -> Option<Ty> {
    block
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            MirInstr::Const {
                dest,
                k: Const::IntLiteral(value),
            } if dest.0 == register => Some(Ty::int_literal_of(value)),
            MirInstr::Const {
                dest,
                k: Const::FloatLiteral(value),
            } if dest.0 == register => Some(Ty::float_literal_of(value)),
            MirInstr::Const {
                dest,
                k: Const::Str(text),
            } if dest.0 == register => Some(Ty::string_literal_of(text)),
            _ => crate::mir::instruction_regions(instruction)
                .into_iter()
                .find_map(|region| literal_definition(region, register)),
        })
}

/// Name `slot` in each store [`legacy_error_store`] made before a raise
/// out of the function in `blocks`, typing it `ty`; whether there was one.
fn name_function_error_slot(block: &mut MirBlock, slot: VarId, ty: &Ty) -> bool {
    let mut named = false;
    for instruction in &mut block.instrs {
        if let MirInstr::DefVar {
            var, binding_ty, ..
        } = &mut **instruction
            && *var == LEGACY_FUNCTION_ERROR_SLOT
        {
            *var = slot;
            *binding_ty = Some(ty.clone());
            named = true;
        }
        for region in crate::mir::instruction_regions_mut(instruction) {
            named |= name_function_error_slot(region, slot, ty);
        }
    }
    named
}

fn storage_literal_targets(block: &mut MirBlock, function: &mut MirFunction) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in crate::mir::instruction_regions_mut(&mut block.instrs[index]) {
            storage_literal_targets(region, function);
        }
        if let MirInstr::MaterializeLiteral { dest, target, .. } = &mut *block.instrs[index]
            && let Some(storage_ty) = mojito_types::types::simd_storage(target)
        {
            let storage = crate::mir::Reg(function.n_regs);
            function.n_regs += 1;
            function.reg_types.insert(storage.0, storage_ty.clone());
            if let Some(span) = function.spans.0.get(&dest.0).cloned() {
                function.spans.0.insert(storage.0, span);
            }
            let created = std::mem::replace(dest, storage);
            *target = storage_ty;
            block.instrs.insert(
                index + 1,
                MirInstr::MakeStruct {
                    dest: created,
                    fields: vec![storage],
                }
                .into(),
            );
            index += 1;
        }
        index += 1;
    }
}

fn load_indirect_operands(block: &mut MirBlock, function: &mut MirFunction) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in crate::mir::instruction_regions_mut(&mut block.instrs[index]) {
            load_indirect_operands(region, function);
        }
        if let MirInstr::LoadIndirect { dest, pack } = &mut *block.instrs[index]
            && let Some(pointers) = function
                .reg_types
                .get(&pack.0)
                .and_then(mojito_types::types::ref_pack_pointers)
        {
            let rebound = crate::mir::Reg(function.n_regs);
            function.n_regs += 1;
            function.reg_types.insert(rebound.0, pointers);
            if let Some(span) = function.spans.0.get(&dest.0).cloned() {
                function.spans.0.insert(rebound.0, span);
            }
            let value = std::mem::replace(pack, rebound);
            block.instrs.insert(
                index,
                MirInstr::Rebind {
                    dest: rebound,
                    value,
                }
                .into(),
            );
            index += 1;
        }
        index += 1;
    }
}

fn upgrade_blocks(block: &mut MirBlock, function: &mut MirFunction) {
    let mut index = 0;
    while index < block.instrs.len() {
        let mut declare = None;
        if let MirInstr::Try {
            label,
            handlers,
            body,
            ..
        } = &mut *block.instrs[index]
            && let Some(MirHandler { error, .. }) = handlers.first_mut()
        {
            let mut slot = error.and_then(ErrorSlot::var);
            let mut fresh = false;
            legacy_stores(body, *label, &mut |var, binding_ty, src| {
                let slot = *slot.get_or_insert_with(|| {
                    fresh = true;
                    let var = VarId::try_from(function.n_vars).unwrap_or(VarId::MAX);
                    function.n_vars += 1;
                    function.var_names.push(format!("$try_error{}", label.0));
                    if let Some(ty) = function.reg_types.get(&src.0).cloned() {
                        function.var_tys.insert(var, ty);
                    }
                    var
                });
                *var = slot;
                *binding_ty = function.var_tys.get(&slot).cloned();
            });
            if fresh {
                *error = slot.map(ErrorSlot::Var);
                declare = slot;
            }
        }
        for region in crate::mir::instruction_regions_mut(&mut block.instrs[index]) {
            upgrade_blocks(region, function);
        }
        if let Some(var) = declare {
            block
                .instrs
                .insert(index, MirInstr::DeclareVar { var }.into());
            index += 1;
        }
        index += 1;
    }
}

/// Visit each store [`legacy_error_store`] made before a raise in `body`
/// naming the `try` labeled `label`, resolved as
/// [`crate::mir::try_raises_mut`] resolves the raise.
fn legacy_stores(
    block: &mut MirBlock,
    label: TryLabel,
    visit: &mut impl FnMut(&mut VarId, &mut Option<Ty>, crate::mir::Reg),
) {
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::Try {
                label: inner,
                handlers,
                orelse,
                ..
            } if *inner == label => {
                for region in handlers
                    .iter_mut()
                    .map(|handler| &mut handler.block)
                    .chain(orelse.as_deref_mut())
                {
                    legacy_stores(region, label, visit);
                }
            }
            instruction => {
                for region in crate::mir::instruction_regions_mut(instruction) {
                    legacy_stores(region, label, visit);
                }
            }
        }
    }
    if matches!(block.term, MirTerm::TryRaise { label: found, .. } if found == label)
        && let Some(MirInstr::DefVar {
            var,
            src,
            binding_ty,
            ..
        }) = block.instrs.last_mut().map(|op| &mut op.instr)
        && *var == LEGACY_ERROR_SLOT
    {
        visit(var, binding_ty, *src);
    }
}

/// Reading compile-time tests written before MIR 1.167, which carried a
/// constraint beside (or, before 1.158, in place of) each `Bool` value.
impl Decoder {
    /// A `comptime.if`'s values before MIR 1.167: each written `values`
    /// entry, else its condition's value ([`Self::legacy_condition_value`]).
    fn legacy_comptime_if_values(&mut self, value: &Value, fields: &[Field]) -> Option<Vec<Const>> {
        let conds = self.req(value, fields, "conditions", |d, v| Some(d.constraints(v)))?;
        let written: Vec<Option<Const>> = match self.field(fields, "values") {
            Ok(values) => {
                let values = self.list(values).ok()?;
                values
                    .iter()
                    .map(|v| self.option_value(Some(v)).and_then(|v| self.constant(v)))
                    .collect()
            }
            Err(()) => vec![None; conds.len()],
        };
        conds
            .iter()
            .zip(written)
            .map(|(cond, written)| {
                written.or_else(|| self.legacy_condition_const(value.span, cond))
            })
            .collect()
    }

    /// A `comptime.assert` before MIR 1.167: its `value`, else its
    /// `condition`'s; before 1.139 a message rode as `with_message` around
    /// the condition.
    fn legacy_comptime_assert(&mut self, value: &Value, fields: &[Field]) -> Option<MirInstr> {
        let cond = self.req(value, fields, "condition", Self::constraint)?;
        let (cond, message) = match self.field(fields, "message") {
            Ok(message) => (
                cond,
                self.option_value(Some(message))
                    .and_then(|v| self.constant(v)),
            ),
            Err(()) => match cond {
                GenericConstraint::WithMessage(cond, message) => (*cond, Some(Const::Str(message))),
                cond => (cond, None),
            },
        };
        let written = self
            .field(fields, "value")
            .ok()
            .and_then(|v| self.constant(v));
        let value = written.or_else(|| self.legacy_condition_const(value.span, &cond))?;
        Some(MirInstr::ComptimeAssert {
            value,
            message,
            spliced: false,
        })
    }

    /// The `Bool` value constant of the legacy condition `cond`, or an
    /// error at `span` when no parameter expression spells it.
    fn legacy_condition_const(
        &mut self,
        span: (usize, usize),
        cond: &GenericConstraint,
    ) -> Option<Const> {
        let Some(value) = self.legacy_condition_value(cond) else {
            self.error(span, "a compile-time test condition with no `Bool` value");
            return None;
        };
        Some(match value.as_constant() {
            Some(CtValue::Bool(value)) => Const::Bool(*value),
            _ => Const::Param(value),
        })
    }

    /// The `Bool` parameter value a legacy compile-time test condition
    /// spells: each connective and proposition its parameter-expression
    /// node, as the checker builds the value today.
    fn legacy_condition_value(&self, cond: &GenericConstraint) -> Option<ParamExpr> {
        use GenericConstraint::{
            And, Bool, Conforms, Eq, Ge, Gt, Le, Lt, Ne, Not, Or, PackContains, PackPredicate,
            Trivial, WithMessage,
        };
        let context = &self.context;
        match cond {
            WithMessage(inner, _) => self.legacy_condition_value(inner),
            Bool(value) => Some(context.boolean(*value)),
            Not(inner) => context.not(&self.legacy_condition_value(inner)?).ok(),
            And(left, right) | Or(left, right) => context
                .short_circuit(
                    matches!(cond, And(..)),
                    &self.legacy_condition_value(left)?,
                    &self.legacy_condition_value(right)?,
                )
                .ok(),
            Eq(left, right)
            | Ne(left, right)
            | Lt(left, right)
            | Le(left, right)
            | Gt(left, right)
            | Ge(left, right) => {
                let op = match cond {
                    Eq(..) => InfixOp::Eq,
                    Ne(..) => InfixOp::Ne,
                    Lt(..) => InfixOp::Lt,
                    Le(..) => InfixOp::Le,
                    Gt(..) => InfixOp::Gt,
                    _ => InfixOp::Ge,
                };
                let left = self.legacy_operand(left, MetaTy::int())?;
                let right = self.legacy_operand(right, MetaTy::int())?;
                // `x == True` is the `Bool` value `x`.
                match (op, right.as_constant()) {
                    (InfixOp::Eq, Some(CtValue::Bool(true))) if *left.meta() == MetaTy::bool() => {
                        Some(left)
                    }
                    _ => context.infix(op, &left, &right).ok(),
                }
            }
            Conforms {
                operand: ConstraintOperand::Values(list),
                trait_name,
            } => Some(context.pack_query(
                &self.legacy_operand(list, MetaTy::type_list())?,
                PackQuery::Conforms(trait_name.clone()),
            )),
            Conforms {
                operand,
                trait_name,
            } => context
                .conforms(&self.legacy_operand(operand, MetaTy::Type)?, trait_name)
                .ok(),
            Trivial(lifecycle, operand) => context
                .trivial(*lifecycle, &self.legacy_operand(operand, MetaTy::Type)?)
                .ok(),
            PackPredicate {
                operand,
                predicate,
                all,
            } => Some(context.pack_query(
                &self.legacy_operand(operand, MetaTy::type_list())?,
                PackQuery::Predicate {
                    predicate: predicate.clone(),
                    all: *all,
                },
            )),
            PackContains { operand, element } => Some(context.pack_query(
                &self.legacy_operand(operand, MetaTy::type_list())?,
                PackQuery::Contains(self.legacy_operand(element, MetaTy::Type)?),
            )),
        }
    }

    /// A legacy constraint operand as a parameter expression: a binder its
    /// reference, of the meta it was declared with (`meta` when the
    /// artifact declares it later).
    fn legacy_operand(&self, operand: &ConstraintOperand, meta: MetaTy) -> Option<ParamExpr> {
        let context = &self.context;
        match operand {
            ConstraintOperand::Param(binder) => Some(context.decl_ref(
                binder.id.clone(),
                &binder.name,
                self.binder_metas.get(&binder.id).cloned().unwrap_or(meta),
            )),
            ConstraintOperand::Value(value) => context.constant(value.clone()).ok(),
            ConstraintOperand::Type(ty) => Some(context.type_shape(ty.clone())),
            ConstraintOperand::Expr(expression) => Some(context.intern(expression)),
            ConstraintOperand::PackLength(pack) => Some(context.pack_query(
                &self.legacy_operand(pack, MetaTy::type_list())?,
                PackQuery::Length,
            )),
            ConstraintOperand::Values(list) => self.legacy_operand(list, MetaTy::type_list()),
        }
    }
}

/// [`upgrade_edge_errors`] over `block` and its regions.
fn edge_error_slots(block: &mut MirBlock, function: &mut MirFunction, errors: &[crate::mir::Reg]) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in crate::mir::instruction_regions_mut(&mut block.instrs[index]) {
            edge_error_slots(region, function, errors);
        }
        let legacy = block.instrs[index].raise_edge().and_then(|raises| {
            let placeholder = LEGACY_FUNCTION_ERROR_SLOT - 1 - raises.error.var()?;
            errors
                .get(usize::try_from(placeholder).ok()?)
                .map(|error| (*error, raises.flag, raises.ty.clone()))
        });
        if let Some((error, flag, ty)) = legacy {
            let slot = VarId::try_from(function.n_vars).unwrap_or(VarId::MAX);
            function.n_vars += 1;
            function
                .var_names
                .push(format!("$edge_error{error}", error = error.0));
            function.var_tys.insert(slot, ty.clone());
            if let Some(raises) = block.instrs[index].raise_edge_mut() {
                raises.error = ErrorSlot::Var(slot);
            }
            if let Some(MirInstr::If { cond, then, .. }) =
                block.instrs.get_mut(index + 1).map(|op| &mut op.instr)
                && *cond == flag
            {
                then.splice_for(
                    0..0,
                    0,
                    [
                        MirInstr::MarkInitialized {
                            place: crate::mir::MirPlace::root(slot, Some(ty)),
                        },
                        MirInstr::UseVar {
                            dest: error,
                            var: slot,
                            mode: crate::mir::UseMode::Move,
                            constructor: None,
                        },
                    ],
                );
            }
        }
        index += 1;
    }
}

/// A pre-1.252 `call` of the name `external_call` as the `external_call`
/// op its first solved argument names the callee of; any other
/// instruction unchanged.
fn legacy_external_call(call: MirInstr) -> MirInstr {
    let MirInstr::Call {
        dest,
        func,
        args,
        instantiated_args,
        ..
    } = &call
    else {
        return call;
    };
    match instantiated_args
        .first()
        .and_then(mojito_types::types::TyArg::as_value)
    {
        Some(mojito_types::ct::CtValue::Str(symbol)) if func.0 == "external_call" => {
            MirInstr::ExternalCall {
                dest: Some(*dest),
                symbol: symbol.clone(),
                args: args.clone(),
            }
        }
        _ => call,
    }
}

/// The witness of a construction MIR text older than 1.278 spells as
/// `type.construct` or `type.construct_expr`, of `ty` (the error type while
/// the destination register's type is unread), through `Copyable`'s
/// initializer for a `copy=` construction and the nullary `__init__`
/// otherwise; its trait stays unnamed for
/// [`crate::mir::upgrade_initializer_witnesses`].
fn legacy_initializer_witness(ty: Ty, copy: bool) -> MirWitness {
    let requirement = if copy {
        crate::mir::TraitDeclaration::copy_initializer()
            .dispatch
            .clone()
    } else {
        mojito_symbol::symbol::method_symbol(
            mojito_symbol::symbol::TRAIT_DISPATCH,
            "__init__",
            &mojito_symbol::symbol::SignatureKey::from_tys([]),
        )
    };
    MirWitness {
        ty,
        trait_name: if copy {
            "Copyable".to_string()
        } else {
            String::new()
        },
        requirement: SymbolRef::new(requirement),
    }
}
