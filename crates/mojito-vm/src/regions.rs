//! The region cursor the VM steps a frame with: where a frame executes
//! next inside the `hlcf` and `lit.try` region ops it is in, and each region
//! op's `interpret` and each region terminator's transfer, as upstream's
//! interpreter moves a frame's `pc` with
//! `InterpreterState::transferControlFlowTo` rather than recursing. It reads
//! and binds registers through [`RegisterFile`], so it touches no value.
//! See `docs/symbol-map.md`.

use crate::runtime::RuntimeError;
use mojito_mir::mir::{
    LoopLabel, MirBlock, MirInstr, MirTerm, Reg, RegionFrame, TryLabel, region_exit,
};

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
            levels: vec![RegionLevel::entry(RegionRef::Root)],
        }
    }
}

impl RegionCursor {
    /// The block, `root` or one of its regions at any depth, the cursor is
    /// in.
    pub fn block<'p>(&self, root: &'p MirBlock) -> Result<&'p MirBlock, RuntimeError> {
        self.region_block(root, self.levels.len() - 1)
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
    /// first, binding that region's arguments. `false` when `op` is no
    /// `if`, `loop`, `match`, or `try`.
    pub fn enter<R: RegisterFile + ?Sized>(
        &mut self,
        op: &MirInstr,
        regs: &mut R,
    ) -> Result<bool, RuntimeError> {
        let region = match op {
            MirInstr::If { cond, elifs, .. } => {
                if regs.holds_true(*cond)? {
                    RegionRef::Then
                } else if elifs.is_empty() {
                    RegionRef::Else
                } else {
                    RegionRef::ElifCond(0)
                }
            }
            MirInstr::Loop {
                label,
                operands,
                args,
                ..
            } => {
                let values = read(regs, operands);
                store(regs, args, values);
                RegionRef::Body(*label)
            }
            MirInstr::Match { cases, .. } if cases.is_empty() => RegionRef::Else,
            MirInstr::Match { .. } => RegionRef::Case(0),
            MirInstr::Try { label, .. } => RegionRef::TryBody(*label),
            _ => return Ok(false),
        };
        self.levels.push(RegionLevel::entry(region));
        Ok(true)
    }

    /// The transfer of the terminator `term` the cursor is at in `root`:
    /// into a sibling region, or out to the op it names, binding the values
    /// it carries. A `return` or `raise` comes back for the driver to run.
    pub fn transfer<R: RegisterFile + ?Sized>(
        &mut self,
        root: &MirBlock,
        term: &MirTerm,
        regs: &mut R,
    ) -> Result<Transfer<R::Value>, RuntimeError> {
        match term {
            MirTerm::Yield(values) => {
                let values = read(regs, values);
                self.complete(root, values, regs)?;
            }
            MirTerm::ElifCond { cond, values } => {
                let holds = regs.holds_true(*cond)?;
                let values = read(regs, values);
                self.elif(root, holds, values, regs)?;
            }
            MirTerm::Break { values, .. }
            | MirTerm::Continue { values, .. }
            | MirTerm::MatchNext(values)
            | MirTerm::MatchComplete(values) => {
                let (frame, resume) = region_exit(term).ok_or_else(lost_position)?;
                let values = read(regs, values);
                self.resolve_leave(root, frame, resume, values, regs)?;
            }
            MirTerm::TryYield(values) => {
                let values = read(regs, values);
                self.try_yield(root, values, regs)?;
            }
            MirTerm::Return(value) => return Ok(Transfer::Return(*value)),
            MirTerm::TryRaise {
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
            MirTerm::ErrorReturn => return Ok(Transfer::ErrorReturn),
            MirTerm::Unreachable => {
                return Err(RuntimeError::Unsupported(
                    "vm: control reached `hlcf.unreachable`".to_string(),
                ));
            }
            MirTerm::ComptimeYield(_)
            | MirTerm::ComptimeBreak(_)
            | MirTerm::ComptimeContinue(_) => {
                return Err(RuntimeError::Unsupported(format!(
                    "concrete MIR carries no the region terminator `{}`",
                    mojito_mir::mir::text::terminator_mnemonic(term)
                )));
            }
        }
        Ok(Transfer::Moved)
    }

    /// `lit.try.raise`: unwind to the body of the `try` labelled `label`
    /// around the cursor and enter its `except` region `handler`, `values`
    /// defining its arguments. The raise stored the error into that
    /// handler's slot.
    pub fn catch<R: RegisterFile + ?Sized>(
        &mut self,
        root: &MirBlock,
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
        let MirInstr::Try { handlers, .. } = self.op(root, depth)? else {
            return Err(lost_position());
        };
        let entered = handlers.get(handler as usize).ok_or_else(|| {
            RuntimeError::Unsupported(format!(
                "vm: a raise named handler {handler} of try{}, which has {} handlers",
                label.0,
                handlers.len()
            ))
        })?;
        self.levels.truncate(depth + 1);
        self.levels[depth] = RegionLevel::entry(RegionRef::TryHandler(handler));
        store(regs, &entered.args, values);
        Ok(())
    }

    /// Resolve a region exit leaving to `frame` to the innermost op the
    /// cursor is inside that it names: resume that op (the next iteration
    /// of a loop, the next case of a `match`) or leave it, binding the
    /// values it carries.
    fn resolve_leave<R: RegisterFile + ?Sized>(
        &mut self,
        root: &MirBlock,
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
        let op = self.op(root, depth)?;
        self.levels.truncate(depth + 1);
        if !resume {
            self.levels.pop();
            store(regs, results(op)?, values);
            self.advance();
            return Ok(());
        }
        let (region, args) = match (op, self.levels[depth].region) {
            (MirInstr::Loop { args, .. }, region @ RegionRef::Body(_)) => (region, args),
            (
                MirInstr::Match {
                    cases, else_args, ..
                },
                RegionRef::Case(index),
            ) => cases
                .get(index + 1)
                .map_or((RegionRef::Else, else_args), |next| {
                    (RegionRef::Case(index + 1), &next.args)
                }),
            _ => return Err(lost_position()),
        };
        self.levels[depth] = RegionLevel::entry(region);
        store(regs, args, values);
        Ok(())
    }

    /// `lit.try.yield`: end the innermost `try` part, entering the `try`'s
    /// `else` region from its body when it has one, else leaving the `try`,
    /// `values` defining the `else`'s arguments or the `try`'s results.
    fn try_yield<R: RegisterFile + ?Sized>(
        &mut self,
        root: &MirBlock,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        let MirInstr::Try {
            results,
            else_args,
            orelse,
            ..
        } = self.op(root, depth)?
        else {
            return Err(lost_position());
        };
        match self.levels[depth].region {
            RegionRef::TryBody(_) if orelse.is_some() => {
                self.levels[depth] = RegionLevel::entry(RegionRef::TryElse);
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
        root: &MirBlock,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        if depth == 0 {
            return Err(lost_position());
        }
        let op = self.op(root, depth)?;
        self.levels.pop();
        store(regs, results(op)?, values);
        self.advance();
        Ok(())
    }

    /// End the innermost elif condition region: enter its arm when `holds`,
    /// else the next elif's condition, or the `if`'s else region after the
    /// last, `values` defining that region's arguments.
    fn elif<R: RegisterFile + ?Sized>(
        &mut self,
        root: &MirBlock,
        holds: bool,
        values: Vec<R::Value>,
        regs: &mut R,
    ) -> Result<(), RuntimeError> {
        let depth = self.levels.len() - 1;
        let RegionRef::ElifCond(index) = self.levels[depth].region else {
            return Err(lost_position());
        };
        let MirInstr::If {
            elifs, else_args, ..
        } = self.op(root, depth)?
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
        self.levels[depth] = RegionLevel::entry(region);
        store(regs, args, values);
        Ok(())
    }

    /// The region op level `depth` (at least 1) is a region of.
    fn op<'p>(&self, root: &'p MirBlock, depth: usize) -> Result<&'p MirInstr, RuntimeError> {
        op_at(self.region_block(root, depth - 1)?, &self.levels[depth - 1])
    }

    /// The block level `depth` is in.
    fn region_block<'p>(
        &self,
        root: &'p MirBlock,
        depth: usize,
    ) -> Result<&'p MirBlock, RuntimeError> {
        let mut block = root;
        for pair in self.levels[..=depth].windows(2) {
            block = region(op_at(block, &pair[0])?, pair[1].region).ok_or_else(lost_position)?;
        }
        Ok(block)
    }
}

/// Where a terminator sent control.
pub enum Transfer<V> {
    /// The cursor moved to the terminator's target.
    Moved,
    /// A `return` of the register it names: the driver's to run.
    Return(Option<Reg>),
    /// A `try.raise` to handler `handler` of the `try` labelled `label`,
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

/// One region's position: an instruction in its block, and which region
/// of the enclosing level's op it is.
#[derive(Clone, Copy)]
struct RegionLevel {
    region: RegionRef,
    instruction: usize,
}

impl RegionLevel {
    const fn entry(region: RegionRef) -> Self {
        Self {
            region,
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

/// The instruction `level` is at in `block`.
fn op_at<'p>(block: &'p MirBlock, level: &RegionLevel) -> Result<&'p MirInstr, RuntimeError> {
    block
        .instrs
        .get(level.instruction)
        .map(|op| &op.instr)
        .ok_or_else(lost_position)
}

/// The region `region` of the op `op`.
fn region(op: &MirInstr, region: RegionRef) -> Option<&MirBlock> {
    match (op, region) {
        (MirInstr::If { then, .. }, RegionRef::Then) => Some(then),
        (MirInstr::If { elifs, .. }, RegionRef::ElifCond(index)) => {
            elifs.get(index).map(|elif| &elif.cond)
        }
        (MirInstr::If { elifs, .. }, RegionRef::ElifThen(index)) => {
            elifs.get(index).map(|elif| &elif.then)
        }
        (MirInstr::If { orelse, .. } | MirInstr::Match { orelse, .. }, RegionRef::Else) => {
            Some(orelse)
        }
        (MirInstr::Loop { body, .. }, RegionRef::Body(_)) => Some(body),
        (MirInstr::Match { cases, .. }, RegionRef::Case(index)) => {
            cases.get(index).map(|case| &case.body)
        }
        (MirInstr::Try { body, .. }, RegionRef::TryBody(_)) => Some(body),
        (MirInstr::Try { handlers, .. }, RegionRef::TryHandler(index)) => {
            handlers.get(index as usize).map(|handler| &handler.block)
        }
        (MirInstr::Try { orelse, .. }, RegionRef::TryElse) => orelse.as_deref(),
        _ => None,
    }
}

/// The results of the region op `op`.
fn results(op: &MirInstr) -> Result<&[Reg], RuntimeError> {
    match op {
        MirInstr::If { results, .. }
        | MirInstr::Loop { results, .. }
        | MirInstr::Match { results, .. }
        | MirInstr::Try { results, .. } => Ok(results),
        _ => Err(lost_position()),
    }
}
