//! A program's module, as upstream's parser leaves it: its declarations, and
//! the generator of every function its lowering units and its module
//! initializer lower to, taken a step at a time as the check goes through each
//! body.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::printable::Printable;

use mojito_checked::checked::{CheckedDef, CheckedStmt, CheckedStmtId};
use mojito_checked::closure_uses::LiftedReferences;
use mojito_checked::steps::Reach;
use mojito_checked::unit::{CheckedBody, LoweringUnit};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::import::GeneratorModule;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::location::Locate;
use mojito_symbol::symbol::MODULE_INITIALIZER;

use crate::declare::{
    Added, BodyPlace, DeclaredPart, OpenDeclaration, Signatures, UnitFrame,
    address_unchecked_arguments,
};
use crate::emitter::{EmitInput, Emitted, OpenUnit, end_unit, open_module_initializer, open_unit};
use crate::suites::BodyStep;

/// A program's module as the emitter built it.
pub struct EmittedProgram {
    pub module: ModuleOp,
    /// The program's declarations: its signatures, and what each body
    /// declares.
    pub declarations: Declarations,
    /// The symbols of its generators, in the module's order.
    pub functions: Vec<String>,
    /// The functions each of the program's lowering units defined, as a
    /// range of [`Self::functions`], in unit order.
    pub units: Vec<Range<usize>>,
}

/// A body the program emitter is given a statement at a time
/// ([`ProgramEmitter::open`]).
pub struct OpenEmission {
    declaration: OpenDeclaration,
    /// Whether every part of it so far was declared.
    declared: bool,
    /// What the outermost open nested `def` declares begins here, which the
    /// module is told of once it ends.
    untold: Option<Added>,
}

impl OpenEmission {
    /// Close the compound statement `statement`, each of whose parts is
    /// declared.
    pub fn close(&mut self, statement: &CheckedStmt) {
        self.declaration.close(statement);
    }
}

/// The emission of a program, a body at a time, as upstream's parser emits
/// each body into the module it is reading.
///
/// A body the check takes a statement at a time is opened and begun
/// ([`Self::open`], [`Self::start`]), each part is declared as its nodes are
/// sealed ([`Self::declare`]), and each statement is then built
/// ([`Self::take`]), beside the signatures of the whole program. One whose nodes
/// are all sealed is emitted whole ([`Self::body`]). Bodies may come in any
/// order: [`Self::finish`] places each by its lowering unit's
/// position, and each module constant by its statement's.
pub struct ProgramEmitter<'a> {
    module: GeneratorModule<'a>,
    /// What the module declares, asked of a type.
    types: TypeDeclInfo,
    declared: Signatures,
    locate: Locate<'a>,
    /// The functions of each body, detached.
    bodies: BTreeMap<BodyPlace, Vec<Emitted>>,
    /// Each body whose own declarations were not made, in words.
    undeclared: Vec<String>,
}

impl<'a> ProgramEmitter<'a> {
    /// The emission of the program `signatures` declare into `ctx`, whose
    /// dialects are registered, each site of it placed by `locate`.
    ///
    /// # Errors
    ///
    /// A declaration that does not import, in words.
    pub fn new(
        ctx: &mut Context,
        signatures: Signatures,
        locate: Locate<'a>,
    ) -> Result<Self, Vec<String>> {
        let module = GeneratorModule::declaring_types(ctx, signatures.declarations())
            .map_err(|error| vec![error.disp(ctx).to_string()])?;
        let types = TypeDeclInfo::new(Rc::clone(module.symbols()));
        let mut emitter = Self {
            module,
            types,
            declared: signatures,
            locate,
            bodies: BTreeMap::new(),
            undeclared: Vec::new(),
        };
        emitter
            .declare_functions(ctx, 0)
            .map_err(|error| vec![error])?;
        Ok(emitter)
    }

    /// Declare and emit the whole body of the lowering `unit`, no constant,
    /// whose nodes `checked` holds. Nothing is emitted for one that is not among
    /// the program's.
    pub fn body(&mut self, ctx: &mut Context, checked: CheckedBody<'_>, unit: LoweringUnit<'_>) {
        if let Some((body, unit)) = self.begin(ctx, checked, unit) {
            self.run(ctx, checked, &body, unit);
        }
    }

    /// Declare the whole body of the lowering `unit` ([`Self::body`]), and begin
    /// it ([`Self::start`]).
    pub fn begin(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        unit: LoweringUnit<'_>,
    ) -> Option<(OpenEmission, OpenUnit)> {
        let mut body = self.open(ctx, checked, unit)?;
        let frame = UnitFrame::of(unit, checked);
        let statements = frame.as_ref().map_or(&[][..], UnitFrame::statements);
        self.declare_statements(ctx, checked, &mut body, statements);
        let started = self.start(ctx, checked, &body, unit)?;
        Some((body, started))
    }

    /// Open the body of the lowering `unit`, no constant, none of whose
    /// statements is declared. `checked` holds its declaration. `None` for a
    /// unit that is not among the program's.
    pub fn open(
        &self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        unit: LoweringUnit<'_>,
    ) -> Option<OpenEmission> {
        let place = self.declared.place_of(unit)?;
        Some(OpenEmission {
            declaration: Signatures::open_body(ctx, place, checked, unit),
            declared: true,
            untold: None,
        })
    }

    /// Open the module initializer.
    pub fn open_initializer(ctx: &Context) -> OpenEmission {
        Self::open_module(ctx, BodyPlace::Lifted)
    }

    /// Open the value of the module constant the program's statement at
    /// `position` declares.
    pub fn open_constant(ctx: &Context, position: usize) -> OpenEmission {
        Self::open_module(ctx, BodyPlace::Constant(position))
    }

    /// Declare what `part` of `body`, reached as `reach`, nests.
    pub fn declare(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &mut OpenEmission,
        (part, reach): (DeclaredPart<'_>, Reach),
    ) {
        let declaration = &mut body.declaration;
        let added = (self.declared).declare(ctx, checked, declaration, (part, reach));
        let added = match (added, body.untold) {
            (Ok(_), Some(_)) => return,
            (added, _) => added,
        };
        body.declared &= self.declares(ctx, added);
    }

    /// Open the nested `def` `def`, the next statement of `body`, whose lifted
    /// body is `symbol`.
    pub fn enter_def(&self, ctx: &Context, body: &mut OpenEmission, def: (&CheckedDef, &str)) {
        body.untold.get_or_insert_with(|| self.declared.added());
        self.declared.enter_def(ctx, &mut body.declaration, def);
    }

    /// Declare the nested `def` at statement `id`, the innermost open one of
    /// `body`, whose node is closed. The module is told once none is open.
    pub fn close_def(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &mut OpenEmission,
        def: (CheckedStmtId, &LiftedReferences, bool),
    ) {
        let closed = (self.declared).close_def(ctx, checked, &mut body.declaration, def);
        let ended = !body.declaration.is_nested();
        let untold = if ended { body.untold.take() } else { None };
        let added = match (closed, untold) {
            (Err(errors), _) => Err(errors),
            (Ok(()), Some(added)) => Ok(added),
            (Ok(()), None) => return,
        };
        body.declared &= self.declares(ctx, added);
    }

    /// Emit `body`, each of whose statements is declared: the functions of the
    /// lowering `unit`, or what a module constant's value lifts.
    pub fn emit(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        unit: LoweringUnit<'_>,
    ) {
        if let Some(unit) = self.start(ctx, checked, body, unit) {
            self.run(ctx, checked, body, unit);
        }
    }

    /// Emit the module initializer `body`, whose statements are `statements`,
    /// nodes `checked` holds.
    pub fn emit_initializer(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        statements: &[CheckedStmtId],
    ) {
        if let Some(unit) = self.start_initializer(ctx, checked, body, statements) {
            self.run(ctx, checked, body, unit);
        }
    }

    /// Begin the functions of `body` ([`Self::emit`]), none of whose steps is
    /// taken. `None` for a body whose declarations were not made.
    pub fn start(
        &self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        unit: LoweringUnit<'_>,
    ) -> Option<OpenUnit> {
        (body.declared).then(|| open_unit(ctx, &self.input(checked), unit))
    }

    /// Begin the module initializer `body` ([`Self::emit_initializer`]), as
    /// [`Self::start`] begins any other.
    pub fn start_initializer(
        &self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        statements: &[CheckedStmtId],
    ) -> Option<OpenUnit> {
        (body.declared).then(|| open_module_initializer(ctx, &self.input(checked), statements))
    }

    /// Take the next step of `unit`, over the nodes `checked` holds; whether
    /// there was one.
    pub fn advance(
        &self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        unit: &mut OpenUnit,
    ) -> bool {
        unit.advance(ctx, &self.input(checked))
    }

    /// Take `step` of `unit`, the functions of `body`, over the nodes `checked`
    /// holds ([`OpenUnit::take`]). None is taken once a part of the body was not
    /// declared.
    pub fn take(
        &self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        (body, unit): (&OpenEmission, &mut OpenUnit),
        step: BodyStep,
    ) {
        if body.declared {
            unit.take(ctx, &self.input(checked), step);
        }
    }

    /// Take every step left of `unit`, the functions of `body`, and end it.
    pub fn run(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        mut unit: OpenUnit,
    ) {
        while body.declared && self.advance(ctx, checked, &mut unit) {}
        self.end(ctx, checked, body, unit);
    }

    /// Keep the functions of `body`, each step of whose `unit` is taken, for
    /// the module. Those of a body not declared whole are erased.
    pub fn end(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &OpenEmission,
        unit: OpenUnit,
    ) {
        if !body.declared {
            return unit.erase(ctx);
        }
        let emitted = end_unit(ctx, &self.input(checked), unit);
        match body.declaration.place() {
            BodyPlace::Lifted => {
                let (initializer, lifted) = emitted
                    .into_iter()
                    .partition(|(name, _)| name == MODULE_INITIALIZER);
                self.bodies.insert(BodyPlace::Lifted, lifted);
                self.bodies.insert(BodyPlace::Initializer, initializer);
            }
            place => {
                self.bodies.insert(place, emitted);
            }
        }
    }

    /// Declare `statements`, the closed nodes of the whole of `body`.
    pub fn declare_statements(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        body: &mut OpenEmission,
        statements: &[CheckedStmtId],
    ) {
        let mut reach = Reach::BODY;
        for id in statements {
            self.declare(ctx, checked, body, (DeclaredPart::Statement(*id), reach));
            reach = reach.past(ctx, checked.tables(), *id);
        }
    }

    /// The module: the program's declarations, then each function its bodies
    /// lower to, in unit order, the functions the module initializer lifts
    /// before the module constants', and the initializer last. A function two
    /// bodies lift is the first one's.
    ///
    /// # Errors
    ///
    /// Every body that was not emitted, in module order, each in words; or,
    /// when a body's own declarations were not made, why.
    pub fn finish(self, ctx: &mut Context) -> Result<EmittedProgram, Vec<String>> {
        let Self {
            mut module,
            declared,
            bodies,
            undeclared,
            ..
        } = self;
        if !undeclared.is_empty() {
            return Err(undeclared);
        }
        let declarations = declared.ordered();
        module.place_types(ctx, &declarations);
        let mut defined = HashSet::new();
        let mut functions = Vec::new();
        let mut units = Vec::new();
        let mut errors = Vec::new();
        for (place, emitted) in bodies {
            let start = functions.len();
            for (name, body) in emitted {
                match body {
                    Err(error) => errors.push(error.to_string()),
                    Ok(op) if defined.insert(name.clone()) => match module.define(ctx, &name, op) {
                        Ok(()) => functions.push(name),
                        Err(error) => errors.push(error.disp(ctx).to_string()),
                    },
                    Ok(op) => pliron::operation::Operation::erase(op, ctx),
                }
            }
            if matches!(place, BodyPlace::Unit(_) | BodyPlace::Constant(_)) {
                units.push(start..functions.len());
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        module.place_bodiless(ctx, &declarations);
        Ok(EmittedProgram {
            module: module.module(),
            declarations,
            functions,
            units,
        })
    }

    fn open_module(ctx: &Context, place: BodyPlace) -> OpenEmission {
        OpenEmission {
            declaration: Signatures::open_module(ctx, place),
            declared: true,
            untold: None,
        }
    }

    /// What a body `checked` holds is emitted from.
    const fn input<'b>(&'b self, checked: CheckedBody<'b>) -> EmitInput<'b> {
        EmitInput {
            checked,
            declarations: self.declared.declarations(),
            types: &self.types,
            locate: self.locate,
        }
    }

    /// Give the module what a body declares, from `added` on; whether it takes
    /// it, and otherwise the finding is kept for [`Self::finish`].
    fn declares(&mut self, ctx: &mut Context, added: Result<Added, Vec<String>>) -> bool {
        let declared = added.and_then(|added| {
            if added == self.declared.added() {
                return Ok(());
            }
            let structs = &self.declared.declarations().structs[added.structs..];
            self.module
                .declare_more_structs(ctx, structs)
                .map_err(|error| error.disp(ctx).to_string())
                .and_then(|()| self.declare_functions(ctx, added.functions))
                .map_err(|error| vec![error])
        });
        match declared {
            Ok(()) => true,
            Err(errors) => {
                self.undeclared.extend(errors);
                false
            }
        }
    }

    /// Give the module the functions declared from `start` on, whose types it
    /// declares already.
    fn declare_functions(&mut self, ctx: &mut Context, start: usize) -> Result<(), String> {
        let functions = self.declared.functions_from(start);
        address_unchecked_arguments(ctx, &self.types, functions).map_err(|error| {
            let error = error.err.to_string();
            format!("the by-address arguments no check typed: {error}")
        })?;
        self.module
            .declare_functions(ctx, functions)
            .map_err(|error| error.disp(ctx).to_string())
    }
}
