//! A program's module, as upstream's parser leaves it: its declarations, and
//! the generator of every function its lowering units and its module
//! initializer lower to, taken a body at a time as the check ends each.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::printable::Printable;

use mojito_checked::checked::CheckedStmtId;
use mojito_checked::unit::{CheckedBody, LoweringUnit};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::import::GeneratorModule;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::location::Locate;
use mojito_symbol::symbol::MODULE_INITIALIZER;

use crate::declare::{Added, BodyPlace, Signatures, address_unchecked_arguments};
use crate::emitter::{EmitInput, Emitted, emit_module_initializer, emit_unit};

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

/// The emission of a program, a body at a time, as upstream's parser emits
/// each body into the module it is reading.
///
/// It reads one body's checked nodes when it is given that body
/// ([`Self::body`]), beside the signatures of the whole program. Its bodies
/// may come in any order: [`Self::finish`] places each by its lowering unit's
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

    /// Emit the lowering `unit`, no constant, whose nodes `checked` holds: what
    /// its body declares, then its functions. Nothing is emitted for one that
    /// is not among the program's.
    pub fn body(&mut self, ctx: &mut Context, checked: CheckedBody<'_>, unit: LoweringUnit<'_>) {
        let Some(place) = self.declared.place_of(unit) else {
            return;
        };
        let added = self.declared.declare_unit(ctx, place, checked, unit);
        if self.declares(ctx, added) {
            let emitted = emit_unit(ctx, &self.input(checked), unit);
            self.bodies.insert(place, emitted);
        }
    }

    /// Emit what the value of the module constant whose statement is `root`,
    /// the program's statement at `position`, lifts.
    pub fn constant(
        &mut self,
        ctx: &mut Context,
        position: usize,
        checked: CheckedBody<'_>,
        root: CheckedStmtId,
    ) {
        let added = self.declared.declare_constant(ctx, position, checked, root);
        if self.declares(ctx, added) {
            let unit = LoweringUnit::Constant { root };
            let emitted = emit_unit(ctx, &self.input(checked), unit);
            self.bodies.insert(BodyPlace::Constant(position), emitted);
        }
    }

    /// Emit the module initializer, whose statements are `statements`, nodes
    /// `checked` holds.
    pub fn initializer(
        &mut self,
        ctx: &mut Context,
        checked: CheckedBody<'_>,
        statements: &[CheckedStmtId],
    ) {
        let added = self.declared.declare_initializer(ctx, checked, statements);
        if self.declares(ctx, added) {
            let emitted = emit_module_initializer(ctx, &self.input(checked), statements);
            let (initializer, lifted) = emitted
                .into_iter()
                .partition(|(name, _)| name == MODULE_INITIALIZER);
            self.bodies.insert(BodyPlace::Lifted, lifted);
            self.bodies.insert(BodyPlace::Initializer, initializer);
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
