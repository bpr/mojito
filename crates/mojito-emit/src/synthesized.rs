//! The members the compiler synthesizes for a struct, built field by field
//! as upstream's `StructEmitter` builds them: the fieldwise `__init__`
//! (`synthesizeFieldwiseInit`), and the memberwise copy and move
//! constructors and destructor.
//!
//! None has checked statements, so the frame carries what each field takes
//! ([`SynthesizedBody`]) and the body is built from that.

use std::collections::{HashMap, HashSet};

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::declaration::StructDeclaration;
use mojito_common::token::SourceSpan;
use mojito_dialect::hlcf::ReturnOp;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{Cfg, VarId};
use mojito_ir::call_contract::owned_convention;
use mojito_ir::closures::CaptureSlots;
use mojito_ir::declare::{FieldwiseParameter, SynthesizedMember, SynthesizedStruct};
use mojito_ir::lifecycle_rules::use_constructor_member;
use mojito_ir::{MirPlace, Proj, UseMode};
use mojito_types::types::{Ty, trivially_register_passable_leaf};

use crate::closures::ClosureScope;
use crate::emitter::{BodySource, EmitError, EmitInput, Emitter, Frame, NamedResult};

/// The body of a synthesized member: the fields it initializes in its
/// `out self`, in declaration order, and the struct's location, which its
/// ops take. A destructor initializes none: its `deinit self` ends each
/// field at its exit.
pub struct SynthesizedBody {
    fields: Vec<(String, Ty, FieldStep)>,
    location: SourceSpan,
}

/// The frame of the fieldwise `__init__` synthesized for `structure`: one
/// parameter per field, then the `out self` it stores each argument into.
/// An owned argument moves in by its type's move constructor, and a `read`
/// one is copied as the value itself.
pub fn fieldwise_frame(input: &EmitInput<'_>, structure: &SynthesizedStruct<'_>) -> Frame {
    let parameters = structure.fieldwise_parameters();
    let fields = parameters
        .iter()
        .enumerate()
        .map(|(slot, parameter)| {
            let mode = if owned_convention(parameter.convention) {
                UseMode::Move
            } else {
                UseMode::Copy
            };
            let step = FieldStep::Argument(slot as VarId, mode);
            (parameter.field.to_string(), parameter.ty.clone(), step)
        })
        .collect();
    let names = parameters
        .iter()
        .map(|parameter| parameter.parameter.to_string())
        .collect();
    let types = parameters.iter().map(FieldwiseParameter::slot_ty).collect();
    let symbol = format!("{}.__init__", structure.declaration.name);
    synthesized_frame(input, structure, (symbol, true), (names, types), fields)
}

/// The frame of the lifecycle `member` synthesized for `structure`: the
/// source an initializer copies or moves each field of, or the destructor's
/// `deinit self`.
pub fn lifecycle_frame(
    input: &EmitInput<'_>,
    structure: &SynthesizedStruct<'_>,
    member: SynthesizedMember,
) -> Frame {
    let step = match member {
        SynthesizedMember::Copy => Some(FieldStep::Copied),
        SynthesizedMember::Move => Some(FieldStep::Moved),
        SynthesizedMember::Destroy => None,
    };
    let fields = step.map_or_else(Vec::new, |step| {
        structure
            .fields()
            .into_iter()
            .map(|(name, ty)| (name, ty, step))
            .collect()
    });
    let source = member.source_parameter().map_or("self", |(name, _)| name);
    let self_type =
        StructDeclaration::self_type(&structure.declaration.name, &structure.parameters);
    let symbol = member.symbol(&structure.declaration.name);
    synthesized_frame(
        input,
        structure,
        (symbol, member.is_initializer()),
        (vec![source.to_string()], vec![self_type]),
        fields,
    )
}

/// How a synthesized member initializes one field of its struct.
#[derive(Clone, Copy)]
enum FieldStep {
    /// From the caller's parameter in this slot, taken in this mode.
    Argument(VarId, UseMode),
    /// By copying the field of the source in slot 0.
    Copied,
    /// By moving the field out of the source in slot 0.
    Moved,
}

impl Emitter<'_> {
    /// Build `body`: each field stored into the `out self` in `result`, and
    /// the member's exit. An initializer whose result is not passed in
    /// memory returns its slot's value, handed over with no move
    /// constructor, as upstream's result slot is the result; any other
    /// member returns nothing.
    pub fn synthesized_member(
        &mut self,
        ctx: &mut Context,
        body: &SynthesizedBody,
        result: Option<&NamedResult>,
    ) -> Result<(), EmitError> {
        self.at(Some(body.location.clone()), |this| {
            let mut returned = None;
            if let Some(result) = result {
                for (name, ty, step) in &body.fields {
                    let place = |root| field_place(root, &result.ty, (name, ty));
                    let value = match *step {
                        FieldStep::Argument(slot, mode) => this.take_slot(ctx, slot, ty, mode)?,
                        FieldStep::Copied => {
                            let read = this.take_field(ctx, &place(0), ty, UseMode::Copy)?;
                            if trivially_register_passable_leaf(ty.kind()) {
                                read
                            } else {
                                this.copy_field(ctx, read, ty)?
                            }
                        }
                        FieldStep::Moved => this.take_field(ctx, &place(0), ty, UseMode::Move)?,
                    };
                    this.store_into(ctx, &place(result.slot), value)?;
                }
                if !result.in_memory {
                    let value = this.take_slot(ctx, result.slot, &result.ty, UseMode::Forward)?;
                    returned = Some(value);
                }
            }
            let exit = ReturnOp::new(ctx, returned).get_operation();
            this.terminate(ctx, exit);
            Ok(())
        })
    }

    /// The value of slot `var`, of type `ty`, taken in `mode`.
    fn take_slot(
        &mut self,
        ctx: &mut Context,
        var: VarId,
        ty: &Ty,
        mode: UseMode,
    ) -> Result<Value, EmitError> {
        let constructor = use_constructor_member(mode)
            .and_then(|member| self.declarations.struct_member(ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(mode),
            constructor: optional_name(constructor),
        });
        let reference = self.slot(var)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = if mode == UseMode::Copy {
            RefLoadOp::new(ctx, reference, Some(access), handle).get_operation()
        } else {
            LoadConsumeOp::new(ctx, reference, access, handle).get_operation()
        };
        Ok(self.unspanned(ctx, Vec::new(), op))
    }

    /// The value of the field `place`, of type `ty`: moved out of it, or
    /// read for its copy.
    fn take_field(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        ty: &Ty,
        mode: UseMode,
    ) -> Result<Value, EmitError> {
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Place(attr);
        let op = if mode == UseMode::Move {
            LoadConsumeOp::new(ctx, reference, access, handle).get_operation()
        } else {
            RefLoadOp::new(ctx, reference, Some(access), handle).get_operation()
        };
        Ok(self.unspanned(ctx, steps, op))
    }

    /// The copy of `value`, of type `ty`, by its type's constructor.
    fn copy_field(&mut self, ctx: &mut Context, value: Value, ty: &Ty) -> Result<Value, EmitError> {
        let constructor = self.constructor(ctx, ty, UseMode::Copy)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = ValueCopyOp::named(ctx, value, handle, constructor).get_operation();
        Ok(self.unspanned(ctx, Vec::new(), op))
    }

    /// The value `op` defines after its place's `steps`, a register with no
    /// span.
    fn unspanned(
        &mut self,
        ctx: &Context,
        steps: Vec<Ptr<Operation>>,
        op: Ptr<Operation>,
    ) -> Value {
        self.place_steps(ctx, steps);
        let reg = self.next_register();
        self.define_unspanned(ctx, op, reg);
        op.deref(ctx).get_result(0)
    }
}

/// The frame of the synthesized member `symbol` of `structure`, over its
/// caller's parameters `(names, types)`. An initializer's `out self`
/// follows them, as its result.
fn synthesized_frame(
    input: &EmitInput<'_>,
    structure: &SynthesizedStruct<'_>,
    (symbol, initializer): (String, bool),
    (mut names, mut types): (Vec<String>, Vec<Ty>),
    fields: Vec<(String, Ty, FieldStep)>,
) -> Frame {
    let name = &structure.declaration.name;
    let named_result = initializer.then(|| {
        let result = NamedResult {
            slot: names.len() as VarId,
            ty: StructDeclaration::self_type(name, &structure.parameters),
            in_memory: input.declarations.initializer_byref_result(name, false),
            receiver: true,
        };
        names.push("self".to_string());
        if result.in_memory {
            types.push(result.ty.clone());
        }
        result
    });
    Frame {
        name: symbol,
        cfg: Cfg::build_checked_fn(input.checked, &names, &[]),
        params: types,
        scope: ClosureScope::default(),
        error: None,
        reference_params: HashSet::new(),
        read_params: HashSet::new(),
        handle_binders: HashMap::new(),
        named_result,
        captures: CaptureSlots::default(),
        returns_reference: false,
        source: BodySource::Synthesized(SynthesizedBody {
            fields,
            location: structure.location.clone(),
        }),
    }
}

/// The place of field `(name, ty)` of the value of type `owner` in slot
/// `root`.
fn field_place(root: VarId, owner: &Ty, (name, ty): (&str, &Ty)) -> MirPlace {
    MirPlace {
        root,
        root_ty: Some(owner.clone()),
        proj: vec![Proj::Field(name.to_string())],
        projection_tys: vec![ty.clone()],
        ty: Some(ty.clone()),
        through: None,
    }
}
