//! The region cursor the VM steps a frame with: where a frame executes
//! next inside the `hlcf` and `lit.try` region ops it is in, and each region
//! op's `interpret` and each region terminator's transfer, as upstream's
//! interpreter moves a frame's `pc` with
//! `InterpreterState::transferControlFlowTo` rather than recursing. It walks
//! the blocks and region ops the loader laid out ([`LoadedFunction`]), and
//! reads and binds registers through [`RegisterFile`], so it touches no
//! value. See `docs/symbol-map.md`.

use super::load::{BlockId, LoadedFunction, Op, RegionOp, Term};
use crate::runtime::RuntimeError;
use mojito_dialect::place::{LoopLabel, TryLabel};
use mojito_dialect::value::Reg;

/// A frame's registers as the cursor reads and binds them: the values a
/// region transfer carries, and the condition an `if` or elif tests.
pub trait RegisterFile {
    /// What one register holds, as a transfer carries it.
    type Value;

    /// The value register `reg` holds.
    fn get(&self, reg: Reg) -> Self::Value;

    /// Bind register `reg` to `value`.
    fn set(&mut self, reg: Reg, value: Self::Value);

    /// Whether the `Bool` register `reg` holds `True`: an error when it
    /// holds no value, as a branch on poison is undefined.
    fn holds_true(&self, reg: Reg) -> Result<bool, RuntimeError>;
}

/// Where a frame executes next: upstream's interpreter `pc`, as the path
/// from the function's block through each region op it is inside.
pub struct RegionCursor {
    /// One position per region, the function's block first. Every level
    /// but the innermost is at the region op the next level is a region of.
    levels: Vec<RegionLevel>,
}

impl Default for RegionCursor {
    fn default() -> Self {
        Self {
            levels: vec![RegionLevel::entry(RegionRef::Root, 0)],
        }
    }
}

impl RegionCursor {
    /// The block, the function's own or one of its regions at any depth,
    /// the cursor is in.
    pub fn block(&self) -> BlockId {
        self.levels.last().map_or(0, |level| level.block)
    }

    /// The index of the instruction the cursor is at in its
    /// [`Self::block`]: the terminator once past its last instruction.
    pub fn instruction(&self) -> usize {
        self.levels.last().map_or(0, |level| level.instruction)
    }

    /// Step past the instruction the cursor is at.
    pub fn advance(&mut self) {
        if let Some(level) = self.levels.last_mut() {
            level.instruction += 1;
        }
    }

    /// The `interpret` of the region op `op`: enter the region it runs
    /// first, binding that region's arguments.
    pub fn enter<R: RegisterFile + ?Sized>(
        &mut self,
        op: &RegionOp,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let region = match op {
            RegionOp::If { cond, elifs, .. } => {
                if regs.holds_true(*cond)? {
                    RegionRef::Then
                } else if elifs.is_empty() {
                    RegionRef::Else
                } else {
                    RegionRef::ElifCond(0)
                }
            }
            RegionOp::Loop {
                label,
                operands,
                args,
                ..
            } => {
                let values = read(regs, operands);
                store(regs, args, values);
                RegionRef::Body(*label)
            }
            RegionOp::Match { cases, .. } if cases.is_empty() => RegionRef::Else,
            RegionOp::Match { .. } => RegionRef::Case(0),
            RegionOp::Try { label, .. } => RegionRef::TryBody(*label),
        };
        let block = region_of(op, region).ok_or_else(lost_position)?;
        self.levels.push(RegionLevel::entry(region, block));
        Ok(())
    }

    /// The transfer of the terminator `term` the cursor is at in a frame of
    /// `function`: into a sibling region, or out to the op it names,
    /// binding the values it carries. A `return` or `raise` comes back for
    /// the driver to run.
    pub fn transfer<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        term: &Term,
        regs: &mut R,
    ) -> Result<Transfer<R::Value>, RuntimeError> {
        match term {
            Term::Yield(values) => {
                let values = read(regs, values);
                self.complete(function, values, regs)?;
            }
            Term::ElifCond { cond, values } => {
                let holds = regs.holds_true(*cond)?;
                let values = read(regs, values);
                self.elif(function, holds, values, regs)?;
            }
            Term::Break { label, values } => {
                let values = read(regs, values);
                self.resolve_leave(function, RegionFrame::Loop(*label), false, values, regs)?;
            }
            Term::Continue { label, values } => {
                let values = read(regs, values);
                self.resolve_leave(function, RegionFrame::Loop(*label), true, values, regs)?;
            }
            Term::MatchNext(values) => {
                let values = read(regs, values);
                self.resolve_leave(function, RegionFrame::MatchCase, true, values, regs)?;
            }
            Term::MatchComplete(values) => {
                let values = read(regs, values);
                self.resolve_leave(function, RegionFrame::MatchCase, false, values, regs)?;
            }
            Term::TryYield(values) => {
                let values = read(regs, values);
                self.try_yield(function, values, regs)?;
            }
            Term::Return(value) => return Ok(Transfer::Return(*value)),
            Term::TryRaise {
                label,
                handler,
                values,
            } => {
                return Ok(Transfer::TryRaise {
                    label: *label,
                    handler: *handler,
                    values: read(regs, values),
                });
            }
            Term::ErrorReturn => return Ok(Transfer::ErrorReturn),
            Term::Unreachable => {
                return Err(RuntimeError::Unsupported(
                    "vm: control reached `hlcf.unreachable`".to_string(),
                ));
            }
            Term::Unsupported(what) => return Err(RuntimeError::Unsupported(what.clone())),
        }
        Ok(Transfer::Moved)
    }

    /// `lit.try.raise`: unwind to the body of the `try` labeled `label`
    /// around the cursor and enter its `except` region `handler`, `values`
    /// defining its arguments. The raise stored the error into that
    /// handler's slot.
    pub fn catch<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        label: TryLabel,
        handler: u32,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = (1..self.levels.len())
            .rev()
            .find(|&depth| matches!(self.levels[depth].region, RegionRef::TryBody(found) if found == label))
            .ok_or_else(|| {
                RuntimeError::Unsupported(format!(
                    "vm: a raise named try{}, which does not enclose it",
                    label.0
                ))
            })?;
        let RegionOp::Try { handlers, .. } = self.op(function, depth)? else {
            return Err(lost_position());
        };
        let (args, block) = handlers.get(handler as usize).ok_or_else(|| {
            RuntimeError::Unsupported(format!(
                "vm: a raise named handler {handler} of try{}, which has {} handlers",
                label.0,
                handlers.len()
            ))
        })?;
        self.levels.truncate(depth + 1);
        self.levels[depth] = RegionLevel::entry(RegionRef::TryHandler(handler), *block);
        store(regs, args, values);
        Ok(())
    }

    /// Resolve a region exit leaving to `frame` to the innermost op the
    /// cursor is inside that it names: resume that op (the next iteration
    /// of a loop, the next case of a `match`) or leave it, binding the
    /// values it carries.
    fn resolve_leave<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        frame: RegionFrame,
        resume: bool,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = (1..self.levels.len())
            .rev()
            .find(|&depth| {
                self.levels[depth]
                    .region
                    .frame()
                    .is_some_and(|found| frame.names(found))
            })
            .ok_or_else(|| {
                RuntimeError::Unsupported("vm: a region exit left its function".to_string())
            })?;
        let op = self.op(function, depth)?;
        self.levels.truncate(depth + 1);
        if !resume {
            self.levels.pop();
            store(regs, op.results(), values);
            self.advance();
            return Ok(());
        }
        let (region, args) = match (op, self.levels[depth].region) {
            (RegionOp::Loop { args, .. }, region @ RegionRef::Body(_)) => (region, args),
            (
                RegionOp::Match {
                    cases, else_args, ..
                },
                RegionRef::Case(index),
            ) => cases
                .get(index + 1)
                .map_or((RegionRef::Else, else_args), |(args, _)| {
                    (RegionRef::Case(index + 1), args)
                }),
            _ => return Err(lost_position()),
        };
        let block = region_of(op, region).ok_or_else(lost_position)?;
        self.levels[depth] = RegionLevel::entry(region, block);
        store(regs, args, values);
        Ok(())
    }

    /// `lit.try.yield`: end the innermost `try` part, entering the `try`'s
    /// `else` region from its body when it has one, else leaving the `try`,
    /// `values` defining the `else`'s arguments or the `try`'s results.
    fn try_yield<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        let RegionOp::Try {
            results,
            else_args,
            orelse,
            ..
        } = self.op(function, depth)?
        else {
            return Err(lost_position());
        };
        match self.levels[depth].region {
            RegionRef::TryBody(_) if let Some(orelse) = orelse => {
                self.levels[depth] = RegionLevel::entry(RegionRef::TryElse, *orelse);
                store(regs, else_args, values);
            }
            RegionRef::TryBody(_) | RegionRef::TryHandler(_) | RegionRef::TryElse => {
                self.levels.pop();
                store(regs, results, values);
                self.advance();
            }
            _ => return Err(lost_position()),
        }
        Ok(())
    }

    /// Leave the innermost region to its op, `values` defining the op's
    /// results: `hlcf.yield`.
    fn complete<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        if depth == 0 {
            return Err(lost_position());
        }
        let op = self.op(function, depth)?;
        self.levels.pop();
        store(regs, op.results(), values);
        self.advance();
        Ok(())
    }

    /// End the innermost elif condition region: enter its arm when `holds`,
    /// else the next elif's condition, or the `if`'s else region after the
    /// last, `values` defining that region's arguments.
    fn elif<R: RegisterFile + ?Sized>(
        &mut self,
        function: &LoadedFunction,
        holds: bool,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        let RegionRef::ElifCond(index) = self.levels[depth].region else {
            return Err(lost_position());
        };
        let op = self.op(function, depth)?;
        let RegionOp::If {
            elifs, else_args, ..
        } = op
        else {
            return Err(lost_position());
        };
        let (region, args) = if holds {
            let elif = elifs.get(index).ok_or_else(lost_position)?;
            (RegionRef::ElifThen(index), &elif.then_args)
        } else {
            elifs
                .get(index + 1)
                .map_or((RegionRef::Else, else_args), |next| {
                    (RegionRef::ElifCond(index + 1), &next.cond_args)
                })
        };
        let block = region_of(op, region).ok_or_else(lost_position)?;
        self.levels[depth] = RegionLevel::entry(region, block);
        store(regs, args, values);
        Ok(())
    }

    /// The region op level `depth` (at least 1) is a region of: the op
    /// the level above it is at.
    fn op<'f>(
        &self,
        function: &'f LoadedFunction,
        depth: usize,
    ) -> Result<&'f RegionOp, RuntimeError> {
        let level = &self.levels[depth - 1];
        let block = function.blocks.get(level.block).ok_or_else(lost_position)?;
        match function.ops.get(block.first + level.instruction) {
            Some(Op::Region(op)) if level.instruction < block.len => Ok(op),
            _ => Err(lost_position()),
        }
    }
}

/// Where a terminator sent control.
pub enum Transfer<V> {
    /// The cursor moved to the terminator's target.
    Moved,
    /// A `return` of the register it names: the driver's to run.
    Return(Option<Reg>),
    /// A `try.raise` to handler `handler` of the `try` labeled `label`,
    /// with the values it carries into that handler: the driver's to run.
    TryRaise {
        label: TryLabel,
        handler: u32,
        values: Vec<V>,
    },
    /// A `lit.error_return` of the error the function's error slot holds:
    /// the driver's to run.
    ErrorReturn,
}

/// One region's position: which region of the enclosing level's op it
/// is, its block, and an instruction in that block.
#[derive(Clone, Copy)]
struct RegionLevel {
    region: RegionRef,
    block: BlockId,
    instruction: usize,
}

impl RegionLevel {
    const fn entry(region: RegionRef, block: BlockId) -> Self {
        Self {
            region,
            block,
            instruction: 0,
        }
    }
}

/// A region of a region op: an `if`'s `then`, an elif's condition or arm,
/// an `if`'s or `match`'s else region, a loop's body, a `match` case, or a
/// `try`'s body, one of its `except` regions, or its `else`.
#[derive(Clone, Copy)]
enum RegionRef {
    Root,
    Then,
    ElifCond(usize),
    ElifThen(usize),
    Else,
    Body(Option<LoopLabel>),
    Case(usize),
    TryBody(TryLabel),
    TryHandler(u32),
    TryElse,
}

/// The kind of region op a region exit leaves to: a `break` or `continue`
/// names the nearest loop carrying its label, any loop when it has none,
/// and `hlcf.match_next` or `hlcf.match_complete` the nearest `match` case.
#[derive(Clone, Copy)]
enum RegionFrame {
    Loop(Option<LoopLabel>),
    MatchCase,
}

impl RegionFrame {
    /// Whether an exit naming `self` resolves to the enclosing frame
    /// `frame`.
    fn names(self, frame: Self) -> bool {
        match (self, frame) {
            (Self::Loop(label), Self::Loop(found)) => label.is_none() || found == label,
            (Self::MatchCase, Self::MatchCase) => true,
            _ => false,
        }
    }
}

impl RegionRef {
    /// The frame a region exit names this region's op by.
    const fn frame(self) -> Option<RegionFrame> {
        match self {
            Self::Body(label) => Some(RegionFrame::Loop(label)),
            Self::Case(_) => Some(RegionFrame::MatchCase),
            Self::Root
            | Self::Then
            | Self::ElifCond(_)
            | Self::ElifThen(_)
            | Self::Else
            | Self::TryBody(_)
            | Self::TryHandler(_)
            | Self::TryElse => None,
        }
    }
}

/// The error of a cursor naming no position: the verifier admits only
/// region terminators whose region and op exist.
fn lost_position() -> RuntimeError {
    RuntimeError::Unsupported("vm: a region transfer named no enclosing region".to_string())
}

/// The values of `sources`, all read before any is bound, since a
/// `continue` may permute its loop's own arguments.
fn read<R: RegisterFile + ?Sized>(regs: &R, sources: &[Reg]) -> Vec<R::Value> {
    sources.iter().map(|source| regs.get(*source)).collect()
}

/// Bind each of `targets` to its value of `values`.
fn store<R: RegisterFile + ?Sized>(regs: &mut R, targets: &[Reg], values: Vec<R::Value>) {
    for (target, value) in targets.iter().zip(values) {
        regs.set(*target, value);
    }
}

/// The block of the region `region` of the op `op`.
fn region_of(op: &RegionOp, region: RegionRef) -> Option<BlockId> {
    match (op, region) {
        (RegionOp::If { then, .. }, RegionRef::Then) => Some(*then),
        (RegionOp::If { elifs, .. }, RegionRef::ElifCond(index)) => {
            elifs.get(index).map(|elif| elif.cond)
        }
        (RegionOp::If { elifs, .. }, RegionRef::ElifThen(index)) => {
            elifs.get(index).map(|elif| elif.then)
        }
        (RegionOp::If { orelse, .. } | RegionOp::Match { orelse, .. }, RegionRef::Else) => {
            Some(*orelse)
        }
        (RegionOp::Loop { body, .. }, RegionRef::Body(_)) => Some(*body),
        (RegionOp::Match { cases, .. }, RegionRef::Case(index)) => {
            cases.get(index).map(|(_, block)| *block)
        }
        (RegionOp::Try { body, .. }, RegionRef::TryBody(_)) => Some(*body),
        (RegionOp::Try { handlers, .. }, RegionRef::TryHandler(index)) => {
            handlers.get(index as usize).map(|(_, block)| *block)
        }
        (RegionOp::Try { orelse, .. }, RegionRef::TryElse) => *orelse,
        _ => None,
    }
}
