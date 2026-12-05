//! Loading: the byte engine's `FunctionIRBytecode`. Each function is
//! loaded once, before it runs, fixing what upstream's interpreter fixes
//! when it compiles a function: each register's offset in the frame's
//! register block (at the native layout), each call's callee index, and
//! each op decoded into the [`Op`] the engine runs. An op the engine does
//! not run yet loads as [`Op::Unsupported`], which traps only when control
//! reaches it.

use super::lanes::Shape;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::{Const, MirBlock, MirFunction, MirInstr, MirProgram, Raises, Reg};
use mojito_native_core::layout::{Layout, LayoutCx};
use mojito_types::ct::{CtLane, CtValue};
use mojito_types::mlir::{Lane, PopOp};
use mojito_types::types::Ty;
use std::collections::HashMap;

/// A concrete program as the engine runs it: each function loaded, by the
/// index its calls name it by.
pub(super) struct LoadedProgram {
    pub(super) functions: Vec<LoadedFunction>,
    index: HashMap<String, usize>,
}

impl LoadedProgram {
    /// Load every function of `mir`, laying registers out by `layout`.
    pub(super) fn load(mir: &MirProgram, layout: LayoutCx<'_>) -> Self {
        let index = mir
            .functions
            .iter()
            .enumerate()
            .map(|(at, (name, _))| (name.clone(), at))
            .collect();
        let mut loaded = Self {
            functions: Vec::with_capacity(mir.functions.len()),
            index,
        };
        let functions = mir
            .functions
            .iter()
            .map(|(_, function)| {
                Loader {
                    program: &loaded,
                    mir,
                    function,
                    layout,
                }
                .load()
            })
            .collect();
        loaded.functions = functions;
        loaded
    }

    /// The index of the function `name`.
    pub(super) fn index_of(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }
}

/// One loaded function.
pub(super) struct LoadedFunction {
    /// Each register's place in the register block, or `None` for a
    /// register whose type has no native layout, which no op the engine
    /// runs reads or writes.
    pub(super) registers: Vec<Option<Slot>>,
    /// The register block's size in bytes.
    pub(super) block_size: usize,
    /// Each parameter's storage layout, or why it has none.
    pub(super) params: Vec<Result<Layout, String>>,
    /// Every op of the body, region by region in preorder.
    pub(super) ops: Vec<Op>,
    /// The index in `ops` of each block's first op, by the block's address
    /// in the program the function was loaded from.
    blocks: HashMap<*const MirBlock, usize>,
}

impl LoadedFunction {
    /// The index in `ops` of `block`'s first op.
    pub(super) fn block_base(&self, block: &MirBlock) -> Option<usize> {
        self.blocks.get(&std::ptr::from_ref(block)).copied()
    }
}

/// A register's bytes in its frame's register block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Slot {
    pub(super) offset: usize,
    pub(super) size: usize,
}

impl Slot {
    /// The byte range of the block it holds.
    pub(super) const fn range(self) -> std::ops::Range<usize> {
        self.offset..self.offset + self.size
    }
}

/// A register of a lane type, with the lanes it holds.
#[derive(Debug, Clone, Copy)]
pub(super) struct LaneSlot {
    pub(super) slot: Slot,
    pub(super) shape: Shape,
}

/// One decoded op.
#[derive(Debug)]
pub(super) enum Op {
    /// An `if`, `loop`, `match`, or `try`, which the region cursor runs.
    Region,
    /// An op that computes nothing the engine holds: a constant of a
    /// zero-sized register, whose meaning is its type, or one of
    /// `#interp.uninitmem`, which leaves its register unwritten.
    Nothing,
    /// A constant's bytes, encoded when loaded.
    Const { dest: Slot, bytes: Box<[u8]> },
    /// `binary` over lanes, by [`mojito_types::mlir::binary_lane`].
    Binary {
        op: InfixOp,
        a: LaneSlot,
        b: LaneSlot,
        dest: LaneSlot,
        flag: Option<Slot>,
    },
    /// `unary` over lanes, by [`mojito_types::mlir::unary_lane`].
    Unary {
        op: PrefixOp,
        a: LaneSlot,
        dest: LaneSlot,
        flag: Option<Slot>,
    },
    /// A `pop` op over lanes, by the `pop_*_lane` evaluators.
    Pop {
        op: PopOp,
        operands: Vec<LaneSlot>,
        dest: LaneSlot,
    },
    /// An op whose result is its operand's bytes: `pop.dtype.to_ui8` and
    /// `pop.dtype.from_ui8`, the identity on the one-byte code.
    Copy { src: Slot, dest: Slot },
    /// `select`: one operand's bytes, by the `Bool` condition.
    Select {
        condition: Slot,
        on_true: Slot,
        on_false: Slot,
        dest: Slot,
    },
    /// `call` of the function `callee`, each operand's bytes stored into
    /// its parameter's storage.
    Call {
        callee: usize,
        args: Vec<Slot>,
        dest: Option<Slot>,
        flag: Option<Slot>,
    },
    /// An op the engine does not run yet, with what it is.
    Unsupported(String),
}

/// The loading of one function.
struct Loader<'l> {
    program: &'l LoadedProgram,
    mir: &'l MirProgram,
    function: &'l MirFunction,
    layout: LayoutCx<'l>,
}

impl Loader<'_> {
    fn load(&self) -> LoadedFunction {
        let mut registers = vec![None; self.function.n_regs as usize];
        let mut block_size: usize = 0;
        for (reg, slot) in registers.iter_mut().enumerate() {
            let Some(layout) = self
                .function
                .reg_types
                .get(&(reg as u32))
                .and_then(|ty| self.layout.layout_of(ty).ok())
            else {
                continue;
            };
            let offset = block_size.next_multiple_of(layout.align as usize);
            *slot = Some(Slot {
                offset,
                size: layout.size as usize,
            });
            block_size = offset + layout.size as usize;
        }
        let params = self
            .function
            .param_types
            .iter()
            .map(|ty| {
                self.layout
                    .layout_of(ty)
                    .map_err(|error| format!("a parameter of type `{ty}` ({error:?})"))
            })
            .collect();
        let mut loaded = LoadedFunction {
            registers,
            block_size,
            params,
            ops: Vec::new(),
            blocks: HashMap::new(),
        };
        self.load_block(&self.function.body, &mut loaded);
        loaded
    }

    /// Load `block`'s ops, then each of its region ops' regions.
    fn load_block(&self, block: &MirBlock, loaded: &mut LoadedFunction) {
        loaded
            .blocks
            .insert(std::ptr::from_ref(block), loaded.ops.len());
        for instruction in &block.instrs {
            let op = self.decode(instruction, loaded);
            loaded.ops.push(op);
        }
        for instruction in &block.instrs {
            for region in regions(instruction) {
                self.load_block(region, loaded);
            }
        }
    }

    fn decode(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Op {
        self.try_decode(instruction, loaded).unwrap_or_else(|what| {
            Op::Unsupported(format!(
                "vm-bytes: {}{what}",
                instruction_mnemonic(instruction)
            ))
        })
    }

    /// The op `instruction` is, or what keeps the engine from running it.
    fn try_decode(&self, instruction: &MirInstr, loaded: &LoadedFunction) -> Result<Op, String> {
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" of {}", self.described(reg)))
        };
        let lanes = |reg: Reg| -> Result<LaneSlot, String> {
            let shape = self
                .reg_type(reg)
                .and_then(Shape::of)
                .ok_or_else(|| format!(" over {}", self.described(reg)))?;
            Ok(LaneSlot {
                slot: slot(reg)?,
                shape,
            })
        };
        let flag =
            |raises: &Option<Raises>| raises.as_ref().map(|raises| slot(raises.flag)).transpose();
        Ok(match instruction {
            MirInstr::If { .. }
            | MirInstr::Loop { .. }
            | MirInstr::Match { .. }
            | MirInstr::Try { .. } => Op::Region,
            MirInstr::Const {
                k: Const::UninitMem,
                ..
            } => Op::Nothing,
            MirInstr::Const { dest, k } => {
                let dest_slot = slot(*dest)?;
                if dest_slot.size == 0 {
                    Op::Nothing
                } else {
                    let bytes = self
                        .const_bytes(k, *dest, dest_slot)
                        .ok_or_else(|| format!(" into {}", self.described(*dest)))?;
                    Op::Const {
                        dest: dest_slot,
                        bytes,
                    }
                }
            }
            MirInstr::BinOp {
                op,
                dest,
                a,
                b,
                raises,
                ..
            } => Op::Binary {
                op: *op,
                a: lanes(*a)?,
                b: lanes(*b)?,
                dest: lanes(*dest)?,
                flag: flag(raises)?,
            },
            MirInstr::UnOp {
                op,
                dest,
                a,
                raises,
            } => Op::Unary {
                op: *op,
                a: lanes(*a)?,
                dest: lanes(*dest)?,
                flag: flag(raises)?,
            },
            MirInstr::Pop {
                dest, op, operands, ..
            } if op.is_dtype_code() => match operands.as_slice() {
                [src] => Op::Copy {
                    src: slot(*src)?,
                    dest: slot(*dest)?,
                },
                _ => return Err(format!(" `pop.{}` of no one operand", op.mnemonic())),
            },
            MirInstr::Pop { op, .. } if op.is_string_read() || op.is_pointer_op() => {
                return Err(format!(" `pop.{}`", op.mnemonic()));
            }
            MirInstr::Pop {
                dest, op, operands, ..
            } => Op::Pop {
                op: *op,
                operands: operands
                    .iter()
                    .map(|operand| lanes(*operand))
                    .collect::<Result<_, _>>()?,
                dest: lanes(*dest)?,
            },
            MirInstr::Select {
                dest,
                condition,
                on_true,
                on_false,
            } => Op::Select {
                condition: slot(*condition)?,
                on_true: slot(*on_true)?,
                on_false: slot(*on_false)?,
                dest: slot(*dest)?,
            },
            MirInstr::Call {
                dest,
                func,
                raises,
                args,
                ..
            } => self.decode_call(&func.0, args, *dest, raises.as_ref(), loaded)?,
            _ => return Err(String::new()),
        })
    }

    /// A direct call the engine binds operand by operand: one operand per
    /// parameter, each passed by value. A call passing an address (a
    /// receiver, a `mut` or `ref` argument, an initializer's `out self`)
    /// waits for the engine's places.
    fn decode_call(
        &self,
        name: &str,
        args: &[Reg],
        dest: Reg,
        raises: Option<&Raises>,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        let callee = self
            .program
            .index_of(name)
            .ok_or_else(|| format!(" of `{name}`, which the program does not define"))?;
        let function = &self.mir.functions[callee].1;
        let declarations = &self.mir.declarations;
        if declarations
            .function(name)
            .is_some_and(mojito_mir::mir::passes_receiver)
        {
            return Err(format!(" of `{name}`, passing its receiver's address"));
        }
        if mojito_symbol::symbol::is_initializer_symbol(name) {
            return Err(format!(" of the initializer `{name}`"));
        }
        if args.len() != function.n_params {
            return Err(format!(
                " of `{name}`, binding {} operands to {} parameters",
                args.len(),
                function.n_params
            ));
        }
        let by_address = mojito_mir::mir::address_parameters(function, declarations);
        if function.ref_params.iter().chain(&by_address).any(|by| *by) {
            return Err(format!(" of `{name}`, passing an address"));
        }
        let slot = |reg: Reg| {
            loaded
                .registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" passing {}", self.described(reg)))
        };
        let args = args
            .iter()
            .map(|arg| slot(*arg))
            .collect::<Result<Vec<_>, _>>()?;
        let dest = match self.reg_type(dest) {
            Some(_) => Some(slot(dest)?),
            None => None,
        };
        let flag = raises.map(|raises| slot(raises.flag)).transpose()?;
        Ok(Op::Call {
            callee,
            args,
            dest,
            flag,
        })
    }

    /// The bytes of the constant `k` held in `dest`, at its layout, when
    /// it is a scalar or a dtype code.
    fn const_bytes(&self, k: &Const, dest: Reg, slot: Slot) -> Option<Box<[u8]>> {
        if let Const::Dtype(dtype) = k {
            return (slot.size == 1).then(|| Box::from([dtype.code()]));
        }
        if let Const::Value(CtValue::Dtype(dtype)) = k {
            return (slot.size == 1).then(|| Box::from([dtype.code()]));
        }
        let shape = self.reg_type(dest).and_then(Shape::of)?;
        let lane = match k {
            Const::Int(value) => Lane::Int(i128::from(*value)),
            Const::Float(value) => Lane::Float(*value),
            Const::Bool(value) => Lane::Bool(*value),
            Const::Value(value) => return value_bytes(value, shape, slot),
            _ => return None,
        };
        let lane = fit(lane, shape)?;
        Some(shape.bytes(&vec![lane; shape.width], slot.size).into())
    }

    fn reg_type(&self, reg: Reg) -> Option<&Ty> {
        self.function.reg_types.get(&reg.0)
    }

    /// `reg` described by its type, for an unsupported op's report.
    fn described(&self, reg: Reg) -> String {
        self.reg_type(reg).map_or_else(
            || format!("the untyped register %r{}", reg.0),
            |ty| format!("`{ty}`"),
        )
    }
}

/// The regions of the region op `instruction`, in the order the cursor
/// names them.
fn regions(instruction: &MirInstr) -> Vec<&MirBlock> {
    match instruction {
        MirInstr::If {
            then,
            elifs,
            orelse,
            ..
        } => std::iter::once(&**then)
            .chain(elifs.iter().flat_map(|elif| [&elif.cond, &elif.then]))
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Loop { body, .. } => vec![body],
        MirInstr::Match { cases, orelse, .. } => cases
            .iter()
            .map(|case| &case.body)
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Try {
            body,
            handler,
            orelse,
            ..
        } => std::iter::once(&**body)
            .chain(handler.as_deref())
            .chain(orelse.as_deref())
            .collect(),
        _ => Vec::new(),
    }
}

/// The bytes of the closed scalar or vector `value` in `shape`.
fn value_bytes(value: &CtValue, shape: Shape, slot: Slot) -> Option<Box<[u8]>> {
    let lanes: Vec<Lane> = match value {
        CtValue::Int(value) | CtValue::Index(value) => vec![Lane::Int(i128::from(*value))],
        CtValue::UInt(value) => vec![Lane::Int(i128::from(*value))],
        CtValue::Float(bits) => vec![Lane::Float(f64::from_bits(*bits))],
        CtValue::Bool(value) => vec![Lane::Bool(*value)],
        CtValue::Simd { lanes, .. } => lanes
            .iter()
            .map(|lane| match lane {
                CtLane::Int(value) => Lane::Int(*value),
                CtLane::Float(bits) => Lane::Float(f64::from_bits(*bits)),
                CtLane::Bool(value) => Lane::Bool(*value),
            })
            .collect(),
        _ => return None,
    };
    let lanes = match lanes.as_slice() {
        [lane] => vec![*lane; shape.width],
        _ if lanes.len() == shape.width => lanes,
        _ => return None,
    };
    let lanes = lanes
        .into_iter()
        .map(|lane| fit(lane, shape))
        .collect::<Option<Vec<_>>>()?;
    Some(shape.bytes(&lanes, slot.size).into())
}

/// `lane` as a lane of `shape`'s dtype, when it is one of its kind: an
/// integer wraps to its width, and a float rounds to its format.
fn fit(lane: Lane, shape: Shape) -> Option<Lane> {
    let dtype = shape.dtype;
    match lane {
        Lane::Int(value) if dtype == mojito_ast::ast::Dtype::Bool => Some(Lane::Bool(value != 0)),
        Lane::Int(value) if !dtype.is_float() => {
            Some(Lane::Int(mojito_types::ct::wrap_lane(dtype, value)))
        }
        Lane::Float(value) if dtype.is_float() => Some(Lane::Float(dtype.round_lane(value))),
        Lane::Bool(value) if dtype == mojito_ast::ast::Dtype::Bool => Some(Lane::Bool(value)),
        _ => None,
    }
}
