//! Named-call dispatch, reference-carry queries, slicing bounds, and
//! value formatting.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

/// The checked types a named call carries: the struct its result
/// declares, which a constructor call builds.
#[derive(Default)]
pub(super) struct CallTypes<'a> {
    pub(super) constructed: Option<&'a str>,
}

impl VmBackend {
    /// Copy `value` of the static type `ty` by running `constructor`, the
    /// `__copyinit__` the copy names, the copy keeping `value`'s own
    /// instance names and, for a held struct, its unboxed shape; a copy
    /// naming none copies by type, as [`Self::clone_value_as`].
    pub(super) fn copy_named(
        &mut self,
        prog: &Prog,
        value: &Value,
        ty: Option<&Ty>,
        constructor: Option<&str>,
    ) -> Result<Value, RuntimeError> {
        match constructor {
            Some(constructor)
                if matches!(value, Value::Struct { .. }) || holds_unboxed(prog, value, ty) =>
            {
                let source = static_struct_value(prog, value.clone(), ty);
                let copy = self.run_constructor(prog, constructor, source)?;
                Ok(with_names_of(value, reshaped_as(prog, value, copy, ty)))
            }
            _ => self.clone_value_as(prog, value, ty),
        }
    }

    /// Relocate `value` moved out of a slot of the static type `ty` by
    /// running `constructor`, the `__moveinit__` the move names, the moved
    /// value keeping `value`'s own instance names and, for a held struct,
    /// its unboxed shape; a move naming none moves by type, as
    /// [`Self::move_value_as`].
    pub(super) fn move_named(
        &mut self,
        prog: &Prog,
        value: Value,
        ty: Option<&Ty>,
        constructor: Option<&str>,
    ) -> Result<Value, RuntimeError> {
        match constructor {
            Some(constructor)
                if matches!(value, Value::Struct { .. }) || holds_unboxed(prog, &value, ty) =>
            {
                let names = value.clone();
                let source = static_struct_value(prog, value, ty);
                let moved = self.run_constructor(prog, constructor, source)?;
                Ok(with_names_of(&names, reshaped_as(prog, &names, moved, ty)))
            }
            _ => self.move_value_as(prog, value, ty),
        }
    }

    /// The payload a variant store takes `value` of the alternative `ty`
    /// as: moved in by `constructor`, the `__moveinit__` the store names,
    /// as upstream's `init_pointee_move`. The operand register is the
    /// store's to end, so no drop of it follows.
    pub(super) fn move_payload(
        &mut self,
        prog: &Prog,
        value: Value,
        ty: &Ty,
        constructor: Option<&str>,
    ) -> Result<Value, RuntimeError> {
        let value = crate::runtime::coerce_checked(value, ty);
        if self.has_moveinit {
            self.move_named(prog, value, Some(ty), constructor)
        } else {
            Ok(value)
        }
    }

    /// Copy `value` held in a slot or register of the static type `ty`: as
    /// [`Self::clone_value`], through `ty`'s members where it is an erased
    /// struct instance ([`erased_instance_value`]). The copy keeps `value`'s
    /// own instance names, as it is the same instance wherever it goes.
    pub(super) fn clone_value_as(
        &mut self,
        prog: &Prog,
        value: &Value,
        ty: Option<&Ty>,
    ) -> Result<Value, RuntimeError> {
        match ty.filter(|ty| mojito_types::types::erases_an_argument(ty)) {
            Some(erased) => {
                let source = erased_instance_value(prog, value.clone(), erased);
                let copy = self.clone_value(prog, &source, ty)?;
                Ok(with_names_of(value, copy))
            }
            None => self.clone_value(prog, value, ty),
        }
    }

    /// Relocate `value` moved out of a slot of the static type `ty`: as
    /// [`Self::move_typed_value`], through `ty`'s members where it is an
    /// erased struct instance ([`erased_instance_value`]), the moved value
    /// keeping `value`'s own instance names.
    pub(super) fn move_value_as(
        &mut self,
        prog: &Prog,
        value: Value,
        ty: Option<&Ty>,
    ) -> Result<Value, RuntimeError> {
        match ty.filter(|ty| mojito_types::types::erases_an_argument(ty)) {
            Some(erased) => {
                let names = value.clone();
                let source = erased_instance_value(prog, value, erased);
                let moved = self.move_typed_value(prog, source, ty)?;
                Ok(with_names_of(&names, moved))
            }
            None => self.move_typed_value(prog, value, ty),
        }
    }

    /// Normalize an `Indexer` to the VM's signed index representation. Int-like
    /// values take the intrinsic path; user conformers execute
    /// `__mlir_index__`, which is the source-level contract even though MIR
    /// represents its result as an `Int` rather than an MLIR index type.
    pub(super) fn normalize_index(
        &mut self,
        prog: &Prog,
        value: &Value,
    ) -> Result<i64, RuntimeError> {
        if let Value::Struct { name, .. } = value {
            let normalized = self.call_dunder(prog, name, "__mlir_index__", vec![value.clone()])?;
            value_as_index(&normalized)
        } else {
            value_as_index(value)
        }
    }

    /// Dispatch a call by name: a struct constructor or a program function,
    /// whose operands the call passes in its layout.
    pub(super) fn call_named(
        &mut self,
        prog: &Prog,
        name: &str,
        args: Vec<Value>,
        types: &CallTypes<'_>,
    ) -> Result<Value, RuntimeError> {
        let CallTypes { constructed } = *types;
        // A resolved constructor symbol — an overload, a closed instance's
        // own clone (`Box.__init__$y3:Int`), an owner-less instance, or the
        // copy or move constructor a copy or move calls — constructs the
        // call's result struct through that exact body.
        if let Some((struct_name, "__init__" | "__copyinit__" | "__moveinit__")) =
            prog.lifecycle_constructor(name, constructed)
        {
            return self.construct_via_init(prog, struct_name, name, args);
        }
        let Some(idx) = prog.index_of(name) else {
            return Err(RuntimeError::Unsupported(format!(
                "vm: the callee '{name}' is no program function"
            )));
        };
        // Bind the operands to the parameter slots (fill defaults) when a
        // signature is known; else a plain positional call.
        let bound = match prog.sigs.get(name) {
            Some(sig) => self.bind_for_call(prog, name, sig, &args)?,
            None => args,
        };
        // An initializer of a receiver the VM holds as a value (a `SIMD`)
        // enters with that value's unwritten storage.
        match prog.constructed(name, &prog.mir.functions[idx].1.param_types) {
            Some(Constructed::Value(skeleton)) => {
                self.construct_entered(prog, skeleton, name, bound)
            }
            _ => self.call_function(prog, idx, bound),
        }
    }

    /// Run the copy or move constructor `constructor` a copy or move names
    /// on `source`, a struct value, and return the value it initializes.
    fn run_constructor(
        &mut self,
        prog: &Prog,
        constructor: &str,
        source: Value,
    ) -> Result<Value, RuntimeError> {
        let Value::Struct { name, .. } = &source else {
            return Ok(source);
        };
        let index = prog.index_of(constructor).ok_or_else(|| {
            RuntimeError::Unsupported(format!(
                "vm: the constructor `{constructor}` a copy or move names is not defined"
            ))
        })?;
        let skeleton = Self::struct_skeleton(prog, name);
        let (_, frame_vars) = self.call_frame(prog, index, vec![skeleton, source])?;
        Ok(frame_vars.into_iter().next().unwrap_or(Value::None))
    }
}

/// Whether `value`, a value of the static type `ty`, is a held struct
/// ([`Prog::held_field`]) not in its box: what a slot or register of `ty`
/// holds below the MIR waist. A moved-out or uninitialized value is no
/// struct value at all.
pub(super) fn holds_unboxed(prog: &Prog, value: &Value, ty: Option<&Ty>) -> bool {
    let Some((name, _)) = prog.held_field(ty) else {
        return false;
    };
    match value {
        Value::Moved | Value::None | Value::Uninit => false,
        Value::Struct { name: held, .. } => {
            mojito_types::types::struct_template(held) != mojito_types::types::struct_template(name)
        }
        _ => true,
    }
}

/// `value`, a value of the static type `ty`, as the [`Value::Struct`] its
/// type's members dispatch on: an erased instance's value under that
/// instance's name ([`erased_instance_value`]), and a held struct in its box
/// ([`Prog::boxed`]). Any other value, and a moved-out or uninitialized one,
/// is returned as it is.
pub(super) fn static_struct_value(prog: &Prog, value: Value, ty: Option<&Ty>) -> Value {
    match ty {
        Some(ty) if !matches!(value, Value::Moved | Value::None | Value::Uninit) => {
            prog.boxed(erased_instance_value(prog, value, ty), Some(ty))
        }
        _ => value,
    }
}

/// `result`, a lifecycle member's result for `original` of the static type
/// `ty`, in `original`'s shape: unboxed where `original` is a held struct
/// out of its box ([`holds_unboxed`]), else as it is.
pub(super) fn reshaped_as(prog: &Prog, original: &Value, result: Value, ty: Option<&Ty>) -> Value {
    if holds_unboxed(prog, original, ty) {
        prog.unboxed(result, ty)
    } else {
        result
    }
}

/// The element types of `ty` where it is a tuple or pack of `len`
/// elements: what a [`Value::Tuple`] of that static type holds.
pub(super) fn element_types(ty: Option<&Ty>, len: usize) -> Option<&[Ty]> {
    match ty?.kind() {
        TyKind::Tuple(items) | TyKind::RuntimePack(items) if items.len() == len => {
            Some(items.as_slice())
        }
        _ => None,
    }
}

/// `value` as the erased struct instance `ty` its slot declares
/// (`Box$mono$V$REMOVED$ARG`, `List$mono$TBox$mono$V$REMOVED$ARG`), when it
/// is one: upstream calls a value's destructor, copy constructor, and move
/// constructor by its static type, and the erased instance lays out as every
/// instance of its template that agrees on the kept arguments, so the value
/// keeps its fields and takes the erased instance's name, and so its members.
/// Its fields of erased types follow. Any other value is returned as it is.
pub(super) fn erased_instance_value(prog: &Prog, value: Value, ty: &Ty) -> Value {
    let Some((erased, _)) = ty.kind().as_non_simd_struct() else {
        return value;
    };
    match value {
        Value::Struct { name, fields }
            if name != *erased
                && mojito_types::types::erases_an_argument(ty)
                && mojito_types::types::struct_template(&name)
                    == mojito_types::types::struct_template(erased) =>
        {
            let declared = prog.structs.get(erased.as_str());
            let fields = fields
                .into_iter()
                .map(|(field, value)| {
                    let declared = declared.and_then(|declared| {
                        declared.fields.iter().find(|(name, _)| *name == field)
                    });
                    let value = match declared {
                        Some((_, ty)) => erased_instance_value(prog, value, ty),
                        None => value,
                    };
                    (field, value)
                })
                .collect();
            Value::Struct {
                name: erased.to_string(),
                fields,
            }
        }
        value => value,
    }
}

/// `value` with the struct instance names of `original`, field by field:
/// the copy or move of `original` an erased instance's member made.
fn with_names_of(original: &Value, value: Value) -> Value {
    match (original, value) {
        (
            Value::Struct {
                name,
                fields: originals,
            },
            Value::Struct { fields, .. },
        ) => Value::Struct {
            name: name.clone(),
            fields: fields
                .into_iter()
                .map(|(field, value)| {
                    let value = match originals.iter().find(|(name, _)| *name == field) {
                        Some((_, original)) => with_names_of(original, value),
                        None => value,
                    };
                    (field, value)
                })
                .collect(),
        },
        (_, value) => value,
    }
}
