//! Constants and function values on the VM, decoded when a
//! function loads: a `const` the lane encoder does not cover, through the
//! shared materializer (`mojito_native_core::materialize`); the
//! `!kgen.string` reads; `param_list.address` and `pop.global_constant`;
//! and `closure.make`.
//!
//! A string literal's text is interned once into a read-only constant
//! allocation with a trailing NUL, and a `!kgen.string` is the `MjStrDesc`
//! over it, so `pop.string.size` and `pop.string.address` read its two
//! words. A function value is `{invoke, env}`: `invoke` the address of the
//! function's code, and `env` a record of one address per captured storage.

use super::load::{LoadedFunction, Loader, Op, Slot, register};
use mojito_mir::mir::{Const, Reg};
use mojito_native_core::materialize::{Image, Relocation, Target, materialize, materialize_array};
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::mlir::PopOp;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};
use std::cell::Cell;

impl Loader<'_> {
    /// The image of the constant `k` in `dest`, a register with a layout:
    /// a closed value, a `!kgen.string` or nominal `String` of a string
    /// constant, or a bare function's callable.
    pub(super) fn materialized(&self, k: &Const, dest: Reg) -> Result<Image, String> {
        let ty = self
            .reg_type(dest)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let value = match k {
            Const::Value(value) => value.clone(),
            Const::Str(text) if matches!(ty.kind(), TyKind::KgenString) => {
                CtValue::KgenString(text.clone())
            }
            Const::Str(text) => CtValue::Str(text.clone()),
            Const::Function(name) => CtValue::FuncSymbol(FuncSymbolRef::bare(name.to_string())),
            _ => return Err(format!(" into {}", self.described(dest))),
        };
        let image = materialize(self.layout, &value, ty)
            .map_err(|error| format!(" into {} ({error})", self.described(dest)))?;
        self.defined_functions(&image)?;
        Ok(image)
    }

    /// `param_list.address`: a constant allocation of the closed list's
    /// elements, each at the pointer's element type.
    pub(super) fn decode_param_list_address(
        &self,
        dest: Reg,
        values: &Const,
        slot: Slot,
    ) -> Result<Op, String> {
        let Const::Value(CtValue::Tuple(elements)) = values else {
            return Err(" of an unclosed parameter list".to_string());
        };
        let element = self
            .reg_type(dest)
            .and_then(Ty::pointer_element)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let image = materialize_array(self.layout, elements, element)
            .map_err(|error| format!(" of `{element}` elements ({error})"))?;
        self.defined_functions(&image)?;
        let align = self
            .layout
            .layout_of(element)
            .map_err(|error| format!(" of `{element}` elements ({error})"))?
            .align;
        if slot.size != 8 {
            return Err(format!(" into {}", self.described(dest)));
        }
        Ok(Op::ConstantAddress {
            dest: slot,
            image: Box::new(image),
            align,
            address: Cell::new(0),
        })
    }

    /// `pop.global_constant`: a constant allocation of the closed value,
    /// at the element type of `dest`'s `!kgen.pointer`.
    pub(super) fn decode_global_constant(
        &self,
        dest: Reg,
        value: &Const,
        slot: Slot,
    ) -> Result<Op, String> {
        let Const::Value(value) = value else {
            return Err(" of an unclosed global constant".to_string());
        };
        let element = self
            .reg_type(dest)
            .and_then(|ty| ty.kind().address_parts())
            .map(|(element, _)| element)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let image = materialize(self.layout, value, element)
            .map_err(|error| format!(" of `{element}` ({error})"))?;
        self.defined_functions(&image)?;
        let align = self
            .layout
            .layout_of(element)
            .map_err(|error| format!(" of `{element}` ({error})"))?
            .align;
        if slot.size != 8 {
            return Err(format!(" into {}", self.described(dest)));
        }
        Ok(Op::ConstantAddress {
            dest: slot,
            image: Box::new(image),
            align,
            address: Cell::new(0),
        })
    }

    /// `pop.string.size` and `pop.string.address` of `string`: the `len`
    /// and `data` words of a `!kgen.string`'s descriptor, or, of a string
    /// literal, whose text its type carries, the text's length and the
    /// address of its interned bytes.
    pub(super) fn decode_string_read(
        &self,
        op: PopOp,
        string: Reg,
        dest: Slot,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        if dest.size != 8 {
            return Err(format!(
                " `pop.{}` into a {}-byte register",
                op.mnemonic(),
                dest.size
            ));
        }
        let ty = self
            .reg_type(string)
            .ok_or_else(|| format!(" `pop.{}` of {}", op.mnemonic(), self.described(string)))?;
        if let Some(text) = ty.kind().string_literal_text() {
            return Ok(if op == PopOp::StringSize {
                Op::Const {
                    dest,
                    bytes: Box::new((text.len() as u64).to_le_bytes()),
                }
            } else {
                Op::Materialize {
                    dest,
                    image: Box::new(Image {
                        bytes: vec![0; 8],
                        init: vec![true; 8],
                        relocations: vec![Relocation {
                            offset: 0,
                            target: Target::Text(text.as_bytes().to_vec()),
                            addend: 0,
                        }],
                    }),
                }
            });
        }
        let descriptor = register(string, loaded)
            .filter(|slot| matches!(ty.kind(), TyKind::KgenString) && slot.size == 16)
            .ok_or_else(|| format!(" `pop.{}` of {}", op.mnemonic(), self.described(string)))?;
        let word = if op == PopOp::StringSize { 8 } else { 0 };
        Ok(Op::Extract {
            src: Slot {
                offset: descriptor.offset + word,
                size: 8,
            },
            dest,
        })
    }

    /// `closure.make`: the callable of `function` over the address each
    /// `captured` register holds.
    pub(super) fn decode_make_closure(
        &self,
        dest: Reg,
        function: &SymbolRef,
        captured: &[Reg],
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let function = self
            .program
            .index_of(function.as_str())
            .ok_or_else(|| format!(" of `{function}`, which the program does not define"))?;
        let slot = register(dest, loaded)
            .filter(|slot| slot.size == 16)
            .ok_or_else(|| format!(" into {}", self.described(dest)))?;
        let captures = captured
            .iter()
            .map(|reg| {
                register(*reg, loaded)
                    .filter(|slot| slot.size == 8)
                    .ok_or_else(|| format!(" capturing {}", self.described(*reg)))
            })
            .collect::<Result<_, String>>()?;
        Ok(Op::MakeClosure {
            dest: slot,
            function,
            captures,
        })
    }

    /// Whether every function `image` addresses is one the program
    /// defines.
    fn defined_functions(&self, image: &Image) -> Result<(), String> {
        image
            .relocations
            .iter()
            .try_for_each(|relocation| match &relocation.target {
                Target::Function(name) if self.program.index_of(name).is_none() => Err(format!(
                    " of a value of `{name}`, which the program does not define"
                )),
                Target::Memory { image, .. } | Target::Comptime { image, .. } => {
                    self.defined_functions(image)
                }
                _ => Ok(()),
            })
    }
}
