//! Constant and literal materialization plus unary operators.

use super::module_env::StaticImage;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_native_core::materialize::{Image, Relocation, Target, materialize, materialize_array};
use mojito_types::types::TyKind;
use mojito_types::types::storage_simd;

impl FnLowering<'_> {
    pub(super) fn lower_const(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        k: &MirConst,
    ) -> Result<(), PlironError> {
        match k {
            MirConst::Int(value) => {
                let constant = self.int_constant(ctx, *value);
                self.reg_values.insert(dest.0, constant);
                self.int_consts.insert(dest.0, *value);
                Ok(())
            }
            MirConst::Float(value) => {
                let constant = self.float_constant(ctx, *value);
                self.reg_values.insert(dest.0, constant);
                Ok(())
            }
            MirConst::Bool(value) => {
                let constant = self.bool_constant(ctx, *value);
                self.reg_values.insert(dest.0, constant);
                Ok(())
            }
            MirConst::Dtype(dtype) => {
                let constant = self.dtype_constant(ctx, *dtype);
                self.reg_values.insert(dest.0, constant);
                Ok(())
            }
            // A numeric literal is zero-sized: its readers take the number
            // from the register's type ([`Self::register_literal`]).
            MirConst::IntLiteral(_) | MirConst::FloatLiteral(_) => {
                self.erased.insert(dest.0);
                Ok(())
            }
            // A string literal is zero-sized: its readers take the text
            // from the register's type ([`Self::string_constant`]).
            MirConst::Str(_) if self.register_string_literal(dest).is_some() => {
                self.erased.insert(dest.0);
                Ok(())
            }
            MirConst::Str(text) => {
                self.str_consts.insert(dest.0, text.as_bytes().to_vec());
                Ok(())
            }
            // The unit constant is zero-sized: consumers type it `None` and
            // never read a materialized value (`print` writes its constant
            // text, stores are no-ops).
            MirConst::None => {
                self.erased.insert(dest.0);
                Ok(())
            }
            // A bare function value is the two-word callable with a null
            // environment; its thunk ignores the environment argument.
            MirConst::Function(name) => self.lower_make_closure(ctx, dest, name, &[]),
            // The elaborator folds every parameter constant; concrete MIR
            // has none.
            MirConst::Param(value) => Err(self.unsupported_reg(
                format!("parameter constant `{value}` reached native lowering"),
                dest,
            )),
            // The elaborator names every function value's instance.
            MirConst::FunctionInstance { function, .. } => Err(self.unsupported_reg(
                format!("unelaborated instance of `{function}` reached native lowering"),
                dest,
            )),
            MirConst::Value(value) => self.lower_parameter_value(ctx, dest, value),
            MirConst::UninitMem => self.lower_uninit_mem(ctx, dest),
        }
    }

    /// `#interp.uninitmem` of the register's type, as `KGENToLLVM` lowers
    /// it: a scalar's `llvm.undef`, an aggregate's storage left unwritten,
    /// and nothing for a zero-sized value.
    fn lower_uninit_mem(&mut self, ctx: &mut Context, dest: Reg) -> Result<(), PlironError> {
        let ty = self
            .func
            .reg_types
            .get(&dest.0)
            .cloned()
            .ok_or_else(|| self.unsupported_reg("untyped `uninitmem`".to_string(), dest))?;
        // A vector is the poison vector its lanes are inserted into, as an
        // element list builds it, held in its own typed storage: a load of
        // never-written bytes would be a poison byte.
        if let Some((dtype, width)) = simd_dims(&ty).filter(|&(_, width)| width > 1) {
            let width = width as usize;
            let vector_ty = self.simd_vector_ty(ctx, dtype, width);
            let poison = PoisonOp::new(ctx, vector_ty);
            self.append(ctx, poison.get_operation(), Some(dest));
            self.simd_store_vector(ctx, dest, dtype, width, poison.get_result(ctx));
            return Ok(());
        }
        match lower_ty(
            self.name,
            &ty,
            &self.layout,
            self.mir_declarations,
            self.reg_span(dest),
        )? {
            LowerTy::Scalar(scalar) => {
                let undef = UndefOp::new(ctx, scalar.handle(ctx));
                self.append(ctx, undef.get_operation(), Some(dest));
                self.reg_values.insert(dest.0, undef.get_result(ctx));
            }
            LowerTy::Aggregate { layout, .. } => {
                let storage = self.entry_alloca(ctx, layout.size, layout.align);
                self.reg_values.insert(dest.0, storage);
            }
            LowerTy::ZeroSized => {
                self.erased.insert(dest.0);
            }
        }
        Ok(())
    }

    /// The static address of a closed parameter list's elements: a private
    /// constant global holding the elements' image at their native layout
    /// ([`materialize_array`]).
    pub(super) fn lower_param_list_address(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        values: &MirConst,
    ) -> Result<(), PlironError> {
        use mojito_types::ct::CtValue;
        let MirConst::Value(CtValue::Tuple(elements)) = values else {
            return Err(self.unsupported_reg(
                format!("parameter list `{values:?}` reached native lowering unclosed"),
                dest,
            ));
        };
        let register_ty = self.func.reg_types.get(&dest.0).cloned();
        let Some(element) = register_ty.as_ref().and_then(Ty::pointer_element) else {
            return Err(self.unsupported_reg(
                "a parameter list's address needs a pointer register".to_string(),
                dest,
            ));
        };
        let unsupported = |error: String| {
            self.unsupported_reg(
                format!("a static parameter list of `{element}` elements ({error})"),
                dest,
            )
        };
        let image = materialize_array(self.layout, elements, element)
            .map_err(|error| unsupported(error.to_string()))?;
        let align = self
            .layout
            .layout_of(element)
            .map_err(|error| unsupported(error.to_string()))?
            .align;
        let global = self.image_symbol(ctx, &image, align, true, dest)?;
        let address = self.global_address(ctx, &global, dest);
        self.reg_values.insert(dest.0, address);
        Ok(())
    }

    /// `pop.global_constant`: the address of a read-only global holding
    /// the closed value's image at the element type of `dest`'s
    /// `!kgen.pointer`.
    pub(super) fn lower_global_constant(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: &MirConst,
    ) -> Result<(), PlironError> {
        let MirConst::Value(value) = value else {
            return Err(self.unsupported_reg(
                format!("global constant `{value:?}` reached native lowering unclosed"),
                dest,
            ));
        };
        let register_ty = self.func.reg_types.get(&dest.0).cloned();
        let Some((element, _)) = register_ty
            .as_ref()
            .and_then(|ty| ty.kind().address_parts())
        else {
            return Err(self.unsupported_reg(
                "a global constant's address needs a `!kgen.pointer` register".to_string(),
                dest,
            ));
        };
        let unsupported = |error: String| {
            self.unsupported_reg(format!("a global constant of `{element}` ({error})"), dest)
        };
        let image = materialize(self.layout, value, element)
            .map_err(|error| unsupported(error.to_string()))?;
        let align = self
            .layout
            .layout_of(element)
            .map_err(|error| unsupported(error.to_string()))?
            .align;
        let global = self.image_symbol(ctx, &image, align, true, dest)?;
        let address = self.global_address(ctx, &global, dest);
        self.reg_values.insert(dest.0, address);
        Ok(())
    }

    /// A parameter value constant (`Self.key`, `Self.e`, a `comptime for`
    /// variable over pairs): a `UInt` as its scalar, a vector built lane by
    /// lane as its explicit construction is (a one-lane vector is its lane
    /// scalar), a pointer as the address its image holds, and an aggregate
    /// — or a string read at the nominal `String` — as its image written
    /// into fresh storage ([`Self::store_image`]).
    fn lower_parameter_value(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: &mojito_types::ct::CtValue,
    ) -> Result<(), PlironError> {
        use mojito_types::ct::CtValue;
        if self.held_parameter_value(ctx, dest, value)? {
            return Ok(());
        }
        match value {
            // The `NoneType` value is zero-sized, as `MirConst::None` is,
            // and so is a generator's.
            CtValue::None | CtValue::Generator(_) => {
                self.erased.insert(dest.0);
                Ok(())
            }
            CtValue::UInt(bits) => {
                let constant = self.parameter_scalar(ctx, value, ScalarTy::UInt, dest)?;
                self.reg_values.insert(dest.0, constant);
                self.int_consts.insert(dest.0, *bits as i64);
                Ok(())
            }
            CtValue::Int(n) | CtValue::Index(n) => {
                let constant = self.parameter_scalar(ctx, value, ScalarTy::Int, dest)?;
                self.reg_values.insert(dest.0, constant);
                self.int_consts.insert(dest.0, *n);
                Ok(())
            }
            CtValue::Simd { dtype, lanes } => {
                let vector = self.parameter_vector(ctx, *dtype, lanes, dest)?;
                // A width-1 SIMD register, or its storage, is its lane
                // scalar, as `lower_ty` lays it out.
                match self
                    .func
                    .reg_types
                    .get(&dest.0)
                    .map(mojito_types::types::storage_value_ty)
                {
                    Some(ty) if scalar_simd_dtype(ty.kind()).is_some() => {
                        self.reg_values.insert(dest.0, vector);
                    }
                    _ => self.simd_store_vector(ctx, dest, *dtype, lanes.len(), vector),
                }
                Ok(())
            }
            // A `!kgen.string` constant is its interned literal bytes.
            CtValue::KgenString(text) => {
                self.str_consts.insert(dest.0, text.as_bytes().to_vec());
                Ok(())
            }
            CtValue::Struct { .. }
            | CtValue::Tuple(_)
            | CtValue::Str(_)
            | CtValue::PopArray { .. }
            | CtValue::Pointer { .. }
            | CtValue::StoreToMem(_) => {
                // A struct value is typed by its own name, a `#pop.array` by
                // its attribute type; a tuple, a string, a pointer, and a
                // pack's `{}` (whose name is the `ParameterList`/`TypeList`
                // template, its list carried by the type) by the nominal
                // instance their register names.
                let ty = match value {
                    CtValue::Struct { name, .. }
                        if !mojito_types::types::ParamDecl::is_pack_value(value) =>
                    {
                        TyKind::Struct(name.clone(), Vec::new()).into()
                    }
                    CtValue::PopArray { .. } => value.pop_array_type().ok_or_else(|| {
                        self.unsupported_reg(format!("parameter value `{value}`"), dest)
                    })?,
                    _ => self.func.reg_types.get(&dest.0).cloned().ok_or_else(|| {
                        self.unsupported_reg(format!("untyped parameter value `{value}`"), dest)
                    })?,
                };
                // A value of no storage (a `ParameterList` pack's `{}`, its
                // list carried by the type) is the erased register, as
                // upstream's `kgen.struct.create` of no fields is no storage.
                match lower_ty(
                    self.name,
                    &ty,
                    &self.layout,
                    self.mir_declarations,
                    self.reg_span(dest),
                )? {
                    LowerTy::Aggregate { layout, .. } => {
                        let image = self.materialized(value, &ty, dest)?;
                        let storage = self.entry_alloca(ctx, layout.size, layout.align);
                        self.store_image(ctx, storage, &image, layout.align, dest)?;
                        self.reg_values.insert(dest.0, storage);
                        Ok(())
                    }
                    LowerTy::ZeroSized => {
                        self.erased.insert(dest.0);
                        Ok(())
                    }
                    LowerTy::Scalar(ScalarTy::Ptr(space)) => {
                        let pointer = self.parameter_pointer(ctx, value, &ty, dest)?;
                        let pointer = if space == 0 {
                            pointer
                        } else {
                            let pointer_ty = ScalarTy::Ptr(space).handle(ctx);
                            let cast = AddrSpaceCastOp::new(ctx, pointer, pointer_ty);
                            self.append(ctx, cast.get_operation(), Some(dest));
                            cast.get_result(ctx)
                        };
                        self.reg_values.insert(dest.0, pointer);
                        Ok(())
                    }
                    LowerTy::Scalar(_) => {
                        Err(self.unsupported_reg(format!("parameter value `{value}`"), dest))
                    }
                }
            }
            _ => Err(self.unsupported_reg(
                format!("parameter value `{value}` reached native lowering"),
                dest,
            )),
        }
    }

    /// A frozen held struct (one field, `TrivialRegisterPassable`) lowered
    /// as its innermost field's value when its type classifies as a scalar
    /// or as zero-sized, as `lower_ty` holds it; `false` for any other value,
    /// which keeps its storage.
    fn held_parameter_value(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: &mojito_types::ct::CtValue,
    ) -> Result<bool, PlironError> {
        use mojito_types::ct::CtValue;
        let CtValue::Struct { name, .. } = value else {
            return Ok(false);
        };
        let mut leaf = value;
        while let CtValue::Struct { name, fields } = leaf
            && self.mir_declarations.register_field(name).is_some()
            && let [(_, field)] = fields.as_slice()
        {
            leaf = field;
        }
        if std::ptr::eq(leaf, value) {
            return Ok(false);
        }
        let ty: Ty = TyKind::Struct(name.clone(), Vec::new()).into();
        match lower_ty(
            self.name,
            &ty,
            &self.layout,
            self.mir_declarations,
            self.reg_span(dest),
        )? {
            LowerTy::Scalar(ScalarTy::Ptr(_)) => {
                let pointer = self.parameter_pointer(ctx, value, &ty, dest)?;
                self.reg_values.insert(dest.0, pointer);
                Ok(true)
            }
            LowerTy::Scalar(scalar) => {
                let constant = self.parameter_scalar(ctx, leaf, scalar, dest)?;
                self.reg_values.insert(dest.0, constant);
                Ok(true)
            }
            LowerTy::ZeroSized => {
                self.erased.insert(dest.0);
                Ok(true)
            }
            LowerTy::Aggregate { .. } => Ok(false),
        }
    }

    /// The image of the frozen `value` at `ty` ([`materialize`]).
    fn materialized(
        &self,
        value: &mojito_types::ct::CtValue,
        ty: &Ty,
        dest: Reg,
    ) -> Result<Image, PlironError> {
        materialize(self.layout, value, ty).map_err(|error| {
            self.unsupported_reg(
                format!("parameter value `{value}` at `{ty}` ({error})"),
                dest,
            )
        })
    }

    /// The generic-space address a frozen pointer of `ty` holds: the
    /// address its image's one relocation names, or null.
    fn parameter_pointer(
        &mut self,
        ctx: &mut Context,
        value: &mojito_types::ct::CtValue,
        ty: &Ty,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let image = self.materialized(value, ty, dest)?;
        match image.relocations.as_slice() {
            [] => {
                let null = ZeroOp::new(ctx, ScalarTy::PTR.handle(ctx));
                self.append(ctx, null.get_operation(), Some(dest));
                Ok(null.get_result(ctx))
            }
            [relocation] if relocation.offset == 0 => {
                self.relocation_address(ctx, relocation, dest)
            }
            _ => Err(self.unsupported_reg(format!("parameter pointer `{value}`"), dest)),
        }
    }

    /// Write `image` at `address`: its bytes and every address a symbol
    /// holds copied from its interned constant, then each address into
    /// owned memory, or past a symbol's start, stored over it.
    fn store_image(
        &mut self,
        ctx: &mut Context,
        address: Value,
        image: &Image,
        align: u64,
        dest: Reg,
    ) -> Result<(), PlironError> {
        let mut fixed = Vec::new();
        let mut patched = Vec::new();
        for relocation in &image.relocations {
            match &relocation.target {
                Target::Memory { .. } => patched.push(relocation),
                _ if relocation.addend != 0 => patched.push(relocation),
                target => {
                    fixed.push((
                        relocation.offset,
                        self.relocation_symbol(ctx, target, dest)?,
                    ));
                }
            }
        }
        let global = self.shared.intern_image(
            ctx,
            StaticImage {
                bytes: &image.bytes,
                relocations: &fixed,
                pointer_size: self.layout.target.triple.pointer_size(),
            },
            align,
        );
        let source = self.global_address(ctx, &global, dest);
        let size = self.uint_constant(ctx, image.bytes.len() as u64);
        self.mem_copy_dynamic(ctx, address, source, size, dest);
        for relocation in patched {
            let target = self.relocation_address(ctx, relocation, dest)?;
            let slot = self.gep_byte(ctx, address, relocation.offset, dest);
            let store = StoreOp::new(ctx, target, slot);
            self.append(ctx, store.get_operation(), Some(dest));
        }
        Ok(())
    }

    /// The address `relocation` holds, `addend` bytes into its target: a
    /// symbol's, or a fresh allocation its image writes, which the program
    /// owns.
    fn relocation_address(
        &mut self,
        ctx: &mut Context,
        relocation: &Relocation,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let base = match &relocation.target {
            Target::Memory { image, align } => {
                let size = self.uint_constant(ctx, image.bytes.len() as u64);
                let memory = self.emit_alloc(ctx, size, *align, dest);
                self.store_image(ctx, memory, image, *align, dest)?;
                memory
            }
            target => {
                let symbol = self.relocation_symbol(ctx, target, dest)?;
                self.global_address(ctx, &symbol, dest)
            }
        };
        if relocation.addend == 0 {
            return Ok(base);
        }
        let addend = self.int_constant(ctx, relocation.addend);
        let byte_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
        let gep = GetElementPtrOp::new(ctx, base, vec![GepIndex::Value(addend)], byte_ty);
        self.append(ctx, gep.get_operation(), Some(dest));
        Ok(gep.get_result(ctx))
    }

    /// The private global holding `image` with every address a symbol's:
    /// a constant, or compile-time memory the program may write. An
    /// address into owned memory, or past a symbol's start, has no such
    /// form.
    fn image_symbol(
        &mut self,
        ctx: &mut Context,
        image: &Image,
        align: u64,
        constant: bool,
        dest: Reg,
    ) -> Result<Identifier, PlironError> {
        let mut relocations = Vec::with_capacity(image.relocations.len());
        for relocation in &image.relocations {
            if relocation.addend != 0 {
                return Err(self.unsupported_reg(
                    "a static constant addressing past a symbol's start".to_string(),
                    dest,
                ));
            }
            let symbol = self.relocation_symbol(ctx, &relocation.target, dest)?;
            relocations.push((relocation.offset, symbol));
        }
        let image = StaticImage {
            bytes: &image.bytes,
            relocations: &relocations,
            pointer_size: self.layout.target.triple.pointer_size(),
        };
        Ok(if constant {
            self.shared.intern_image(ctx, image, align)
        } else {
            self.shared.comptime_image(ctx, image, align)
        })
    }

    /// The symbol a relocation's target is: interned text, the `invoke`
    /// thunk of a function's value, or the global holding compile-time
    /// memory. Owned memory is a fresh allocation, never a symbol.
    fn relocation_symbol(
        &mut self,
        ctx: &mut Context,
        target: &Target,
        dest: Reg,
    ) -> Result<Identifier, PlironError> {
        match target {
            Target::Text(bytes) => Ok(self.shared.intern_string(ctx, bytes)),
            Target::Function(symbol) => {
                let Some(signature) = self.signatures.get(symbol.as_str()) else {
                    return Err(self.unsupported_reg(
                        format!("a function value of uncompiled `{symbol}`"),
                        dest,
                    ));
                };
                Ok(self.shared.ensure_thunk(ctx, signature, 0))
            }
            Target::Comptime { image, align } => self.image_symbol(ctx, image, *align, false, dest),
            Target::Memory { .. } => Err(self.unsupported_reg(
                "a static constant addressing owned memory".to_string(),
                dest,
            )),
        }
    }

    fn parameter_vector(
        &mut self,
        ctx: &mut Context,
        dtype: Dtype,
        lanes: &[mojito_types::ct::CtLane],
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let lanes = self.parameter_lanes(ctx, dtype, lanes, dest)?;
        if let [lane] = lanes.as_slice() {
            return Ok(*lane);
        }
        let vector_ty = self.simd_vector_ty(ctx, dtype, lanes.len());
        let poison = PoisonOp::new(ctx, vector_ty);
        self.append(ctx, poison.get_operation(), Some(dest));
        let mut vector = poison.get_result(ctx);
        for (index, lane) in lanes.iter().enumerate() {
            let position = self.int_constant(ctx, index as i64);
            let insert = InsertElementOp::new(ctx, vector, *lane, position);
            self.append(ctx, insert.get_operation(), Some(dest));
            vector = insert.get_result(ctx);
        }
        Ok(vector)
    }

    /// One closed scalar of a parameter value at its storage type.
    fn parameter_scalar(
        &mut self,
        ctx: &mut Context,
        value: &mojito_types::ct::CtValue,
        scalar: ScalarTy,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        use mojito_types::ct::CtValue;
        match value {
            CtValue::Int(value) | CtValue::Index(value) => {
                self.materialize_exact(ctx, &ExactNum::Int((*value).into()), scalar, dest)
            }
            CtValue::UInt(value) => {
                self.materialize_exact(ctx, &ExactNum::Int((*value).into()), scalar, dest)
            }
            CtValue::IntLiteral(value) => {
                self.materialize_exact(ctx, &ExactNum::Int(value.clone()), scalar, dest)
            }
            CtValue::Float(bits) => self.materialize_exact(
                ctx,
                &ExactNum::Float(f64::from_bits(*bits).into()),
                scalar,
                dest,
            ),
            CtValue::FloatLiteral(value) => {
                self.materialize_exact(ctx, &ExactNum::Float(value.clone()), scalar, dest)
            }
            CtValue::Bool(value) => Ok(self.bool_constant(ctx, *value)),
            CtValue::Dtype(dtype) => Ok(self.dtype_constant(ctx, *dtype)),
            CtValue::Simd { dtype, lanes } if lanes.len() == 1 => self
                .parameter_lanes(ctx, *dtype, lanes, dest)
                .map(|lanes| lanes[0]),
            other => Err(self.unsupported_reg(format!("parameter value `{other}`"), dest)),
        }
    }

    /// The lanes of a closed vector parameter value at its dtype.
    fn parameter_lanes(
        &mut self,
        ctx: &mut Context,
        dtype: Dtype,
        lanes: &[mojito_types::ct::CtLane],
        dest: Reg,
    ) -> Result<Vec<Value>, PlironError> {
        use mojito_types::ct::CtLane;
        let target = ScalarTy::of_dtype(dtype);
        lanes
            .iter()
            .map(|lane| match lane {
                CtLane::Int(lane) => {
                    self.materialize_exact(ctx, &ExactNum::Int((*lane).into()), target, dest)
                }
                // A float lane is already rounded to its dtype, and may be
                // an infinity or a NaN a folded operator produced.
                CtLane::Float(bits) if dtype.is_narrow_float() => {
                    Ok(self.narrow_float_constant(ctx, dtype, f64::from_bits(*bits)))
                }
                CtLane::Float(bits) => Ok(self.float_constant(ctx, f64::from_bits(*bits))),
                CtLane::Bool(lane) => Ok(self.bool_constant(ctx, *lane)),
            })
            .collect()
    }

    pub(super) fn lower_materialize(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: Reg,
        target_ty: &Ty,
    ) -> Result<(), PlironError> {
        // A vector storage converts the literal at its lane and splats it,
        // as `#pop.int_literal_convert` at a `!kgen.simd<w, dt>` folds.
        let vector = simd_dims(target_ty).and_then(|(dtype, width)| {
            usize::try_from(width)
                .ok()
                .filter(|width| *width > 1)
                .map(|width| (dtype, width))
        });
        let target = match (vector, storage_simd(target_ty).as_ref().map(Ty::kind)) {
            (Some((dtype, _)), _) => ScalarTy::of_dtype(dtype),
            (None, Some(kind)) if kind.is_int() => ScalarTy::Int,
            (None, Some(kind)) if kind.is_uint() => ScalarTy::UInt,
            (None, Some(kind)) if kind.is_float64() => ScalarTy::Float64,
            (None, Some(ty)) if let Some(dtype) = scalar_simd_dtype(ty) => {
                ScalarTy::of_dtype(dtype)
            }
            _ => {
                return Err(
                    self.unsupported_reg(format!("literal materialization to `{target_ty}`"), dest)
                );
            }
        };
        let literal = self.register_literal(value).ok_or_else(|| {
            self.unsupported_reg(
                "literal materialization of a non-literal register".into(),
                dest,
            )
        })?;
        let constant = self.materialize_exact(ctx, &literal, target, dest)?;
        match vector {
            Some((dtype, width)) => {
                let splat = self.simd_splat_value(ctx, constant, width, dest);
                self.simd_store_vector(ctx, dest, dtype, width, splat);
            }
            None => {
                self.reg_values.insert(dest.0, constant);
            }
        }
        Ok(())
    }

    /// The number the numeric literal register `reg` holds, which its
    /// closed `IntLiteral[v]` or `FloatLiteral[v]` type carries: the
    /// register itself is zero-sized, as upstream's literal struct is.
    /// `None` for a register of any other type.
    pub(super) fn register_literal(&self, reg: Reg) -> Option<ExactNum> {
        self.func
            .reg_types
            .get(&reg.0)
            .and_then(mojito_vm::runtime::literal_of)
    }

    /// The text the string literal register `reg` holds, which its closed
    /// `StringLiteral[v]` type carries: the register itself is zero-sized,
    /// as upstream's literal struct is. `None` for a register of any other
    /// type.
    pub(super) fn register_string_literal(&self, reg: Reg) -> Option<&str> {
        self.func
            .reg_types
            .get(&reg.0)
            .and_then(|ty| ty.kind().string_literal_text())
    }

    /// The bytes of the string constant `reg` is: a string literal's text,
    /// which its type carries ([`Self::register_string_literal`]), or a
    /// `!kgen.string` constant's. Its readers intern the bytes only where
    /// they use them.
    pub(super) fn string_constant(&self, reg: Reg) -> Option<Vec<u8>> {
        self.register_string_literal(reg)
            .map(|text| text.as_bytes().to_vec())
            .or_else(|| self.str_consts.get(&reg.0).cloned())
    }

    /// Whether `reg` is a string constant ([`Self::string_constant`]).
    pub(super) fn is_string_constant(&self, reg: Reg) -> bool {
        self.register_string_literal(reg).is_some() || self.str_consts.contains_key(&reg.0)
    }

    /// Whether `reg` is a numeric literal register, closed or not.
    pub(super) fn is_literal_register(&self, reg: Reg) -> bool {
        self.func
            .reg_types
            .get(&reg.0)
            .is_some_and(Ty::is_numeric_literal)
    }

    /// An operator over two numeric literals: the zero-sized literal its
    /// result type carries, or the `Bool` its operands' types decide, as
    /// upstream's literal dunders read their `value` parameters.
    pub(super) fn lower_literal_binop(
        &mut self,
        ctx: &mut Context,
        op: InfixOp,
        dest: Reg,
        a: Reg,
        b: Reg,
    ) -> Result<(), PlironError> {
        if self.is_literal_register(dest) {
            self.erased.insert(dest.0);
            return Ok(());
        }
        let decided = self
            .register_literal(a)
            .zip(self.register_literal(b))
            .and_then(|(left, right)| left.compare_by(op, &right))
            .ok_or_else(|| {
                self.unsupported_reg(format!("operator `{op:?}` over literals"), dest)
            })?;
        let value = self.bool_constant(ctx, decided);
        self.reg_values.insert(dest.0, value);
        Ok(())
    }

    pub(super) fn lower_unop(
        &mut self,
        ctx: &mut Context,
        op: PrefixOp,
        dest: Reg,
        a: Reg,
    ) -> Result<(), PlironError> {
        if let Some((dtype, width)) = self.func.reg_types.get(&a.0).and_then(simd_dims)
            && width > 1
        {
            return self.lower_simd_unop(ctx, op, dest, a, dtype, width as usize);
        }
        // An operator over a numeric literal yields the literal its result
        // type carries, or the `Bool` of its `not`.
        if let Some(literal) = self.register_literal(a) {
            if self.is_literal_register(dest) {
                self.erased.insert(dest.0);
                return Ok(());
            }
            if op == PrefixOp::Not {
                let value = self.bool_constant(ctx, !literal.is_nonzero());
                self.reg_values.insert(dest.0, value);
                return Ok(());
            }
            return Err(self.unsupported_reg(format!("operator `{op:?}` on a literal"), dest));
        }
        let operand_ty = self.binop_operand_ty(a, a)?;
        let value = self.operand_value(ctx, a, operand_ty)?;
        match (op, operand_ty) {
            (PrefixOp::Neg, ScalarTy::Int) => {
                let zero = self.int_constant(ctx, 0);
                let neg = SubOp::new_with_overflow_flag(ctx, zero, value, no_overflow_flags());
                self.define(ctx, dest, neg.get_operation(), neg.get_result(ctx))
            }
            (PrefixOp::Neg, ScalarTy::Float64) => {
                let neg =
                    FNegOp::new_with_fast_math_flags(ctx, value, FastmathFlagsAttr::default());
                self.define(ctx, dest, neg.get_operation(), neg.get_result(ctx))
            }
            (PrefixOp::Not | PrefixOp::Invert, ScalarTy::Bool) => {
                let one = self.bool_constant(ctx, true);
                let not = XorOp::new(ctx, value, one);
                self.define(ctx, dest, not.get_operation(), not.get_result(ctx))
            }
            // Sized-lane negation: `0 - x` wraps at the lane width for
            // integers; narrow float negation is exact, so no widen/round
            // dance.
            (PrefixOp::Neg, ScalarTy::Sized(dtype)) if dtype.is_narrow_float() => {
                let neg =
                    FNegOp::new_with_fast_math_flags(ctx, value, FastmathFlagsAttr::default());
                self.define(ctx, dest, neg.get_operation(), neg.get_result(ctx))
            }
            (PrefixOp::Neg, ScalarTy::Sized(dtype)) => {
                let zero = self.sized_int_constant(ctx, dtype, 0);
                let neg = SubOp::new_with_overflow_flag(ctx, zero, value, no_overflow_flags());
                self.define(ctx, dest, neg.get_operation(), neg.get_result(ctx))
            }
            (op, other) => Err(self.unsupported_reg(
                format!("operator `{op:?}` on `{}` operand", other.name()),
                dest,
            )),
        }
    }
}
