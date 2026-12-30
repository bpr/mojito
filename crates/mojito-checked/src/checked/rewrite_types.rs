//! A rewrite of every type the checked program records.
//!
//! Upstream's `liftClosure` replaces each reference to a closure's nested
//! storage struct throughout the front-end IR with one whole-IR type
//! replacement (MLIR's `AttrTypeReplacer`). [`RewriteTypes`] is that walk
//! over the checked tables and the program's own maps: every type, type
//! argument, compile-time value, binder, and parameter expression they
//! hold is rebuilt through one [`Rewrite`]. The walks destructure every
//! field and variant, so a new one must say whether it holds a type.
//!
//! The program's overload and constant tables, its trait declarations, and
//! its parameterized members are not walked: they hold declared signatures,
//! whose types are spelled and name no closure's storage.

use super::{
    AddressOp, CheckedCallArgument, CheckedCallArgumentBoundary, CheckedCallBoundary,
    CheckedCallContract, CheckedCallValueAdjustment, CheckedCallee, CheckedCapture,
    CheckedClosureStorage, CheckedClosureUses, CheckedCompareLink, CheckedComprehensionBinding,
    CheckedComprehensionClause, CheckedComprehensionUnpack, CheckedConstruction, CheckedDef,
    CheckedDefaultWrapper, CheckedExpr, CheckedField, CheckedIterationBinding, CheckedIteratorCall,
    CheckedMethod, CheckedOp, CheckedParamArg, CheckedParameter, CheckedProgram,
    CheckedSequenceTarget, CheckedSignature, CheckedStmt, CheckedStmtOp, CheckedStorageField,
    CheckedStruct, CheckedSubscriptLValue, CheckedSubscriptStore, CheckedSubscriptWriteBack,
    CheckedTables, CheckedTarget, CheckedTargetKind, CheckedTruthinessCall,
    CheckedTupleUnpackElement, ComptimeIteration, ConformanceFacts, ConversionMaterialization,
    DeclarationEffect, EffectFacts, FunctionReference, ImplicitConstruct, ImplicitOp,
    IterationProtocol, MlirOpKind, ReflectedFieldStep, VariantOp,
};
use crate::ast_type::{AstType, TableParam};
use mojito_dialect::kgen::memory::GepIndex;
use mojito_dialect::kgen::param::ParamAttr;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::error::ParamError;
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replacing};
use mojito_dialect::lit::types::RefType;
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use mojito_symbol::symbol_ref::SymbolRef;
use pliron::r#type::TypeHandle;
use std::collections::HashMap;

/// One rewrite of the types and values a program records: a
/// [`ParameterReplacer`] under way, whichever it is.
pub trait Rewrite {
    /// The type `ty` with its parts replaced.
    ///
    /// # Errors
    ///
    /// Parts that no longer make a type.
    fn ty(&mut self, ty: TypeHandle) -> Result<TypeHandle, ParamError>;

    /// The parameter argument `argument` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As [`Self::ty`].
    fn argument(&mut self, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError>;

    /// The reference type `reference` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As [`Self::ty`].
    fn reference(&mut self, reference: &RefType) -> Result<RefType, ParamError>;

    /// The parameter value `key` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As [`Self::ty`].
    fn param(&mut self, key: ParamKey) -> Result<ParamKey, ParamError>;

    /// The function reference `function` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As [`Self::ty`].
    fn function(&mut self, function: &FunctionReference) -> Result<FunctionReference, ParamError>;
}

impl<R: ParameterReplacer + ?Sized> Rewrite for Replacing<'_, R> {
    fn ty(&mut self, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        Replacing::ty(self, ty)
    }

    fn argument(&mut self, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError> {
        self.ty_arg(argument)
    }

    fn reference(&mut self, reference: &RefType) -> Result<RefType, ParamError> {
        let ctx = self.context();
        let rebuilt = Replacing::ty(self, reference.handle(ctx))?;
        Ok(
            dyn_cast::<RefType>(ctx, rebuilt)
                .map_or_else(|| reference.clone(), |held| held.clone()),
        )
    }

    fn param(&mut self, key: ParamKey) -> Result<ParamKey, ParamError> {
        Replacing::param(self, key)
    }

    fn function(&mut self, function: &FunctionReference) -> Result<FunctionReference, ParamError> {
        let (symbol, arguments) = self.symbol(function.symbol.as_str(), &function.arguments)?;
        Ok(FunctionReference {
            symbol: SymbolRef::new(symbol),
            arguments,
        })
    }
}

/// A checked value whose recorded types a [`Rewrite`] rebuilds in
/// place. A type the rewrite cannot rebuild stays as it was.
pub trait RewriteTypes {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite);
}

impl CheckedProgram {
    /// Rebuild every type the program records through `rewrite`
    /// ([`RewriteTypes`]). The check's tables must be unshared.
    pub(crate) fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            warnings: _,
            checked_types,
            generic_parameters,
            tables,
            explicit_destroy_types: _,
            struct_destructors: _,
            provided_defaults: _,
            struct_modules: _,
            conformances,
            declaration_effects,
            overloads: _,
            constants: _,
            default_wrappers,
            trait_members: _,
        } = self;
        checked_types.rewrite_types(rewrite);
        generic_parameters.rewrite_types(rewrite);
        std::sync::Arc::get_mut(tables)
            .expect("the check's tables are unshared while its types are rewritten")
            .rewrite_types(rewrite);
        conformances.rewrite_types(rewrite);
        declaration_effects.rewrite_types(rewrite);
        default_wrappers.rewrite_types(rewrite);
    }
}

impl RewriteTypes for AstType {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Ok(rebuilt) = rewrite.ty(self.0) {
            self.0 = rebuilt;
        }
    }
}

impl RewriteTypes for PayloadTyArg {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Ok(rebuilt) = rewrite.argument(self) {
            *self = rebuilt;
        }
    }
}

impl RewriteTypes for TableParam {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Ok(rebuilt) = rewrite.param(self.key()) {
            *self = rebuilt.into();
        }
    }
}

impl RewriteTypes for FunctionReference {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Ok(rebuilt) = rewrite.function(self) {
            *self = rebuilt;
        }
    }
}

/// A position closed to a number names no type.
impl RewriteTypes for GepIndex {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Self::Expr(ParamAttr(index)) = self
            && let Ok(rebuilt) = rewrite.param(*index)
        {
            *index = rebuilt;
        }
    }
}

impl RewriteTypes for RefType {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Ok(rebuilt) = rewrite.reference(self) {
            *self = rebuilt;
        }
    }
}

impl<T: RewriteTypes> RewriteTypes for Option<T> {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        if let Some(value) = self {
            value.rewrite_types(rewrite);
        }
    }
}

impl<T: RewriteTypes> RewriteTypes for Box<T> {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        T::rewrite_types(self, rewrite);
    }
}

impl<T: RewriteTypes> RewriteTypes for Vec<T> {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        for value in self {
            value.rewrite_types(rewrite);
        }
    }
}

impl<T: RewriteTypes, const N: usize> RewriteTypes for [T; N] {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        for value in self {
            value.rewrite_types(rewrite);
        }
    }
}

/// A map's keys name sites, never types.
impl<K, V: RewriteTypes, S> RewriteTypes for HashMap<K, V, S> {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        for value in self.values_mut() {
            value.rewrite_types(rewrite);
        }
    }
}

/// A named entry: an associated type or value.
impl<T: RewriteTypes> RewriteTypes for (String, T) {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        self.1.rewrite_types(rewrite);
    }
}

impl RewriteTypes for EffectFacts {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            raises,
            may_suspend: _,
            diverges: _,
            invalidations: _,
        } = self;
        raises.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCallArgument {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            source: _,
            parameter_ty,
            requires_place: _,
            convention: _,
            by_address: _,
        } = self;
        parameter_ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCallValueAdjustment {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::ImplicitConversion {
                target: _,
                instantiated_args,
                source_by_address: _,
            } => {
                instantiated_args.rewrite_types(rewrite);
            }
            Self::MaterializeLiteral { target } => {
                target.rewrite_types(rewrite);
            }
            Self::MaterializeSource(materialization) => {
                materialization.rewrite_types(rewrite);
            }
            Self::IndexNormalization { target: _ } => {}
        }
    }
}

impl RewriteTypes for ConversionMaterialization {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            constructor: _,
            ty,
            instantiated_args,
            reads: _,
            by_address: _,
        } = self;
        ty.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
    }
}

impl RewriteTypes for ImplicitConstruct {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            constructor: _,
            ty,
            instantiated_args,
            raises,
            source_literal,
            materialization,
            source: _,
            indirect_result: _,
        } = self;
        ty.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        raises.rewrite_types(rewrite);
        source_literal.rewrite_types(rewrite);
        materialization.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCallArgumentBoundary {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            source: _,
            value_source: _,
            adjustments,
            invalidations: _,
        } = self;
        adjustments.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCallBoundary {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            arguments,
            invalidations: _,
        } = self;
        arguments.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCallContract {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            target: _,
            raises,
            result_ty,
            result_adapter: _,
            receiver_requires_place: _,
            receiver_elided: _,
            receiver_convention: _,
            arguments,
            captures: _,
            reference_result,
            parameter_arguments: _,
            param_decls,
            instantiated_args,
            boundary,
            refined_bound: _,
        } = self;
        raises.rewrite_types(rewrite);
        result_ty.rewrite_types(rewrite);
        arguments.rewrite_types(rewrite);
        reference_result.rewrite_types(rewrite);
        param_decls.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        boundary.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedSubscriptStore {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            getter,
            setter,
            operand_ty,
            result_ty,
        } = self;
        getter.rewrite_types(rewrite);
        setter.rewrite_types(rewrite);
        operand_ty.rewrite_types(rewrite);
        result_ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedSubscriptLValue {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Store(store) => store.rewrite_types(rewrite),
            Self::WriteBack(write_back) => write_back.rewrite_types(rewrite),
            Self::Set { value_keyword: _ } => {}
        }
    }
}

impl RewriteTypes for CheckedSubscriptWriteBack {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            getter,
            setter,
            value_keyword: _,
            element,
        } = self;
        getter.rewrite_types(rewrite);
        setter.rewrite_types(rewrite);
        element.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedIterationBinding {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            mode: _,
            action: _,
            yielded_ty,
            binding_ty,
            mutable: _,
        } = self;
        yielded_ty.rewrite_types(rewrite);
        binding_ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedIteratorCall {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            target: _,
            result_ty,
            reference_result,
            raises,
            result_adapter: _,
            refined_bound: _,
            param_decls,
            instantiated_args,
        } = self;
        result_ty.rewrite_types(rewrite);
        reference_result.rewrite_types(rewrite);
        raises.rewrite_types(rewrite);
        param_decls.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
    }
}

impl RewriteTypes for IterationProtocol {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            mode: _,
            binding,
            borrowed_origin: _,
            yield_interior: _,
            source_retained: _,
            prepare: _,
            prepare_raises,
            prepare_receiver: _,
            prepare_refined_bound: _,
            prepare_param_decls,
            prepare_instantiated_args,
            iterator_ty,
            next,
            exhaustion,
        } = self;
        binding.rewrite_types(rewrite);
        prepare_raises.rewrite_types(rewrite);
        prepare_param_decls.rewrite_types(rewrite);
        prepare_instantiated_args.rewrite_types(rewrite);
        iterator_ty.rewrite_types(rewrite);
        next.rewrite_types(rewrite);
        exhaustion.rewrite_types(rewrite);
    }
}

impl RewriteTypes for ComptimeIteration {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            binder: _,
            initial,
            has_next,
            next_iter,
            next_value,
        } = self;
        initial.rewrite_types(rewrite);
        has_next.rewrite_types(rewrite);
        next_iter.rewrite_types(rewrite);
        next_value.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCompareLink {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            target: _,
            call,
            instantiated_args,
            reflected: _,
            receiver_by_value: _,
            left_adjustments,
            right_adjustments,
            interior_invalidations: _,
        } = self;
        call.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        left_adjustments.rewrite_types(rewrite);
        right_adjustments.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedTruthinessCall {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            call,
            instantiated_args,
            raise_conversion,
        } = self;
        call.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        raise_conversion.rewrite_types(rewrite);
    }
}

impl RewriteTypes for ImplicitOp {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Inflate { ty, signature }
            | Self::Rebind {
                operand: ty,
                dest: signature,
            } => {
                ty.rewrite_types(rewrite);
                signature.rewrite_types(rewrite);
            }
            Self::Materialize { target } => target.rewrite_types(rewrite),
            Self::Truthy(call) => call.rewrite_types(rewrite),
            Self::Construct(conversion) => conversion.rewrite_types(rewrite),
            Self::ReadReference { reference } => reference.rewrite_types(rewrite),
            Self::ParamAssert { value, message: _ } => value.rewrite_types(rewrite),
            Self::IndexOf { method: _ }
            | Self::MaterializeTemporary(_)
            | Self::Borrow { mutable: _ }
            | Self::Copy
            | Self::LoadNoCopy
            | Self::Read {
                in_place: _,
                by_address: _,
            }
            | Self::Retain
            | Self::Consume { by_address: _ } => {}
        }
    }
}

impl RewriteTypes for ReflectedFieldStep {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::At(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Named(_) => {}
        }
    }
}

impl RewriteTypes for CheckedTupleUnpackElement {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            ty,
            accessor: _,
            param_decls,
            instantiated_args,
            temporary: _,
            reference,
            carries_loans: _,
            consumed: _,
            elements: _,
        } = self;
        ty.rewrite_types(rewrite);
        param_decls.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        reference.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedExpr {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            id: _,
            op,
            span: _,
            source: _,
            syntax_id: _,
            ty,
            place_ty,
            binding_ty,
            category: _,
            binding: _,
            effects,
            comprehension_bindings,
            call_transfers: _,
        } = self;
        op.rewrite_types(rewrite);
        ty.rewrite_types(rewrite);
        place_ty.rewrite_types(rewrite);
        binding_ty.rewrite_types(rewrite);
        effects.rewrite_types(rewrite);
        comprehension_bindings.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedOp {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::TypeValue {
                ty,
                applications: _,
            } => {
                ty.rewrite_types(rewrite);
            }
            Self::ParamConstant {
                value,
                literal_target,
                applications: _,
                lifted: _,
            } => {
                value.rewrite_types(rewrite);
                literal_target.rewrite_types(rewrite);
            }
            Self::Call {
                name: _,
                param_args,
                args: _,
                kwargs: _,
                result: _,
                selected,
            }
            | Self::Invoke {
                callee: _,
                param_args,
                args: _,
                kwargs: _,
                result: _,
                selected,
            } => {
                param_args.rewrite_types(rewrite);
                selected.rewrite_types(rewrite);
            }
            Self::Comprehension {
                kind: _,
                key: _,
                value: _,
                clauses,
                result: _,
                selected,
            } => {
                clauses.rewrite_types(rewrite);
                selected.rewrite_types(rewrite);
            }
            Self::Implicit { op, operand: _ } => op.rewrite_types(rewrite),
            Self::Compare {
                first: _,
                rest: _,
                links,
            } => links.rewrite_types(rewrite),
            Self::FieldRef { base: _, step } => step.rewrite_types(rewrite),
            Self::Mlir {
                op,
                operands: _,
                result: _,
            } => op.rewrite_types(rewrite),
            Self::Address {
                op,
                operands: _,
                result: _,
            } => op.rewrite_types(rewrite),
            Self::Variant {
                op,
                operands: _,
                result: _,
            } => op.rewrite_types(rewrite),
            Self::Identifier(_, selected)
            | Self::Prefix(_, _, _, selected)
            | Self::Infix(_, _, _, _, selected)
            | Self::Reflected(_, _, _, _, selected)
            | Self::Member {
                object: _,
                field: _,
                selected,
            }
            | Self::MethodCall {
                object: _,
                method: _,
                args: _,
                kwargs: _,
                result: _,
                selected,
            }
            | Self::ListLit(_, _, selected)
            | Self::BraceLit(_, _, selected)
            | Self::TupleLit(_, _, selected) => selected.rewrite_types(rewrite),
            Self::Index {
                object: _,
                index: _,
                result: _,
                selected,
                lvalue,
            }
            | Self::MultiIndex {
                object: _,
                args: _,
                result: _,
                selected,
                lvalue,
            } => {
                selected.rewrite_types(rewrite);
                lvalue.rewrite_types(rewrite);
            }
            Self::SliceLiteral {
                lower: _,
                upper: _,
                step: _,
            }
            | Self::Int(_)
            | Self::Float(_)
            | Self::Bool(_)
            | Self::Str(_)
            | Self::None
            | Self::Uninitialized
            | Self::EmptySubscript
            | Self::IsRunInComptimeInterpreter
            | Self::Spread(_)
            | Self::Transfer {
                value: _,
                verdict: _,
            }
            | Self::InitializerList {
                args: _,
                kwargs: _,
                result: _,
            }
            | Self::Lambda { def: _ }
            | Self::Named {
                target: _,
                value: _,
                yields_value: _,
            }
            | Self::TString { parts: _, raw: _ } => {}
            Self::IfExpr {
                cond: _,
                then_branch: _,
                else_branch: _,
                result: _,
                comptime,
            } => {
                comptime.rewrite_types(rewrite);
            }
        }
    }
}

impl RewriteTypes for CheckedCallee {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            target: _,
            contract,
            instantiated_args,
            param_decls,
            callable_contract,
            callable_defaults,
            conventions: _,
            capture_accesses: _,
            raise_conversion,
            borrowed_arguments: _,
            view_result: _,
            receiver_value_result: _,
            display: _,
            interior_reference: _,
            construction,
        } = self;
        construction.rewrite_types(rewrite);
        contract.rewrite_types(rewrite);
        instantiated_args.rewrite_types(rewrite);
        param_decls.rewrite_types(rewrite);
        if let Some((contract, arguments)) = callable_contract {
            contract.rewrite_types(rewrite);
            arguments.rewrite_types(rewrite);
        }
        callable_defaults.rewrite_types(rewrite);
        raise_conversion.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedConstruction {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Collection(collection) => collection.target.rewrite_types(rewrite),
            Self::Initializer(initializer) => initializer.ty.rewrite_types(rewrite),
        }
    }
}

impl RewriteTypes for MlirOpKind {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Pop { op: _, fastmath } => fastmath.rewrite_types(rewrite),
            Self::Atomic {
                op: _,
                ordering,
                failure_ordering,
                syncscope,
            } => {
                ordering.rewrite_types(rewrite);
                failure_ordering.rewrite_types(rewrite);
                syncscope.rewrite_types(rewrite);
            }
            Self::LlvmIntrinsic {
                intrinsic,
                has_side_effect,
                spread: _,
            } => {
                intrinsic.rewrite_types(rewrite);
                has_side_effect.rewrite_types(rewrite);
            }
            Self::StructExtract { index }
            | Self::ArrayGet { index }
            | Self::ArrayReplace { index } => index.rewrite_types(rewrite),
            Self::SourceLoc { inline_count } => inline_count.rewrite_types(rewrite),
            Self::GlobalConstant { value } => value.rewrite_types(rewrite),
            Self::ParamMember { value } => value.rewrite_types(rewrite),
            Self::SimdShuffle { mask } => mask.rewrite_types(rewrite),
            Self::DtypeConstant { dtype } => dtype.rewrite_types(rewrite),
            Self::Pointer(_)
            | Self::StructLoadIndirect
            | Self::Rebind
            | Self::ArrayRepeat
            | Self::ArrayGep
            | Self::ExternalCall { symbol: _ }
            | Self::MarkInitialized
            | Self::MarkDestroyed => {}
        }
    }
}

impl RewriteTypes for VariantOp {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::MakeInitWith {
                alternatives,
                index,
                payload,
            } => {
                alternatives.rewrite_types(rewrite);
                index.rewrite_types(rewrite);
                payload.rewrite_types(rewrite);
            }
            Self::Tag { alternatives } => alternatives.rewrite_types(rewrite),
            Self::Make {
                alternatives,
                index,
            }
            | Self::Is {
                alternatives,
                index,
            }
            | Self::Project {
                alternatives,
                index,
                interior: _,
            }
            | Self::Get {
                alternatives,
                index,
            }
            | Self::Take {
                alternatives,
                index,
            } => {
                alternatives.rewrite_types(rewrite);
                index.rewrite_types(rewrite);
            }
        }
    }
}

impl RewriteTypes for AddressOp {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::OwnedValue { element }
            | Self::DestroyOwnedValue { element }
            | Self::UninitLvalue { element } => element.rewrite_types(rewrite),
            Self::MvalueAsLitRef { mutable: _ } | Self::LitRefAsMvalue => {}
        }
    }
}

impl RewriteTypes for CheckedParameter {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            declaration: _,
            arguments,
        } = self;
        arguments.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedParamArg {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Attribute {
                value,
                applications: _,
            } => {
                value.rewrite_types(rewrite);
            }
            Self::Value(_) | Self::Named { name: _, value: _ } => {}
        }
    }
}

impl RewriteTypes for CheckedComprehensionClause {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::For {
                var: _,
                binding: _,
                iter: _,
                unpack,
                protocol,
            } => {
                unpack.rewrite_types(rewrite);
                protocol.rewrite_types(rewrite);
            }
            Self::If(_) => {}
        }
    }
}

impl RewriteTypes for CheckedComprehensionUnpack {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            target,
            value: _,
            elements,
        } = self;
        target.rewrite_types(rewrite);
        elements.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedStmt {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            id: _,
            op,
            span: _,
            module: _,
            syntax_id: _,
            binding: _,
            binding_ty,
        } = self;
        op.rewrite_types(rewrite);
        binding_ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedStmtOp {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Destructure {
                target,
                value: _,
                elements,
            } => {
                target.rewrite_types(rewrite);
                elements.rewrite_types(rewrite);
            }
            Self::AugAssign {
                place: _,
                op: _,
                value: _,
                inplace,
            } => inplace.rewrite_types(rewrite),
            Self::For {
                var: _,
                binding: _,
                iter: _,
                body: _,
                orelse: _,
                protocol,
            } => protocol.rewrite_types(rewrite),
            Self::Def(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Struct(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Trait(declaration) => {
                for method in &mut declaration.methods {
                    method.signature.rewrite_types(rewrite);
                }
            }
            Self::Comptime {
                name: _,
                where_clauses: _,
                value: _,
                denotes,
                display,
            } => {
                denotes.rewrite_types(rewrite);
                display.rewrite_types(rewrite);
            }
            Self::ComptimeAssert {
                cond: _,
                message: _,
                value,
                denotes,
                fails: _,
            } => {
                value.rewrite_types(rewrite);
                denotes.rewrite_types(rewrite);
            }
            Self::ComptimeIf {
                branches: _,
                values,
                orelse: _,
            } => {
                values.rewrite_types(rewrite);
            }
            Self::ComptimeFor {
                var: _,
                iter: _,
                body: _,
                iteration,
            } => {
                iteration.rewrite_types(rewrite);
            }
            Self::Raise { value: _, raised } => raised.rewrite_types(rewrite),
            Self::Try {
                body: _,
                handlers,
                orelse: _,
                finalbody: _,
                routes,
                reraise_conversion,
            } => {
                for handler in handlers {
                    handler.error_ty.rewrite_types(rewrite);
                }
                for route in routes {
                    route.raised.rewrite_types(rewrite);
                }
                reraise_conversion.rewrite_types(rewrite);
            }
            Self::ComptimeMatch { anchor: _, cases } => {
                for case in cases {
                    case.condition_value.rewrite_types(rewrite);
                }
            }
            Self::VarDecl {
                name: _,
                applications: _,
                value: _,
            }
            | Self::RefDecl { name: _, value: _ }
            | Self::Assign {
                name: _,
                value: _,
                invalidations: _,
            }
            | Self::SetPlace { place: _, value: _ }
            | Self::If {
                branches: _,
                orelse: _,
            }
            | Self::While {
                cond: _,
                body: _,
                orelse: _,
            }
            | Self::Guard { cond: _, orelse: _ }
            | Self::Match {
                anchor: _,
                cases: _,
                emission: _,
            }
            | Self::Return(_)
            | Self::Import { path: _, alias: _ }
            | Self::FromImport {
                level: _,
                path: _,
                names: _,
            }
            | Self::With { items: _, body: _ }
            | Self::Scope(_)
            | Self::Pass
            | Self::Break
            | Self::Continue
            | Self::Expr(_) => {}
        }
    }
}

impl RewriteTypes for CheckedDef {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            symbol: _,
            signature,
            params: _,
            positional_only: _,
            keyword_only: _,
            raises: _,
            where_clauses: _,
            body: _,
            captures,
            capture_list: _,
            storage,
            inline: _,
            unavailable: _,
        } = self;
        signature.rewrite_types(rewrite);
        captures.rewrite_types(rewrite);
        storage.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedSignature {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            parameters,
            params,
            defaults,
            result,
            effect,
            receiver,
        } = self;
        parameters.rewrite_types(rewrite);
        params.rewrite_types(rewrite);
        defaults.rewrite_types(rewrite);
        result.rewrite_types(rewrite);
        effect.rewrite_types(rewrite);
        receiver.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedStruct {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            conforms: _,
            conformance_conditions: _,
            where_clauses: _,
            fields,
            associated: _,
            methods,
            fieldwise_init: _,
            transparent_wrapper: _,
        } = self;
        fields.rewrite_types(rewrite);
        methods.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedField {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            ty,
            fieldwise_convention: _,
        } = self;
        ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedMethod {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            registered: _,
            symbol: _,
            signature,
            has_self: _,
            self_convention: _,
            params: _,
            positional_only: _,
            keyword_only: _,
            raises: _,
            where_clauses: _,
            body: _,
            provenance: _,
            inline: _,
        } = self;
        signature.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedTarget {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            kind,
            span: _,
            syntax_id: _,
        } = self;
        kind.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedTargetKind {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Declare {
                name: _,
                mode: _,
                binding: _,
                binding_ty,
            } => {
                binding_ty.rewrite_types(rewrite);
            }
            Self::Tuple(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Sequence(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Discard | Self::Place(_) => {}
        }
    }
}

impl RewriteTypes for CheckedSequenceTarget {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        match self {
            Self::Element(f0) => {
                f0.rewrite_types(rewrite);
            }
            Self::Star(f0) => {
                f0.rewrite_types(rewrite);
            }
        }
    }
}

impl RewriteTypes for CheckedComprehensionBinding {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            owner: _,
            ty,
            plan,
            deinitable: _,
        } = self;
        ty.rewrite_types(rewrite);
        plan.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedClosureStorage {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            fields,
            origin_arguments: _,
            contract,
            collector: _,
            writes: _,
            copyable: _,
            passability: _,
            uses,
            parameters_by_address: _,
        } = self;
        fields.rewrite_types(rewrite);
        contract.rewrite_types(rewrite);
        uses.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedClosureUses {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            binders,
            parameters,
        } = self;
        binders.rewrite_types(rewrite);
        parameters.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedStorageField {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            ty,
            reference: _,
            by_address: _,
        } = self;
        ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedCapture {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            name: _,
            binding: _,
            ty,
            kind: _,
            origins: _,
            binds_reference: _,
        } = self;
        ty.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedTables {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            expressions,
            statements,
            roots: _,
            wrapper_roots: _,
        } = self;
        expressions.rewrite_types(rewrite);
        statements.rewrite_types(rewrite);
    }
}

impl RewriteTypes for CheckedDefaultWrapper {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            module: _,
            declaration: _,
            method: _,
            method_index: _,
            lowered_name: _,
            member: _,
            self_convention: _,
            params: _,
            positional_only: _,
            keyword_only: _,
            signature,
        } = self;
        signature.rewrite_types(rewrite);
    }
}

impl RewriteTypes for ConformanceFacts {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            traits: _,
            structs: _,
            declared: _,
            associated,
            parameterized_associated: _,
            associated_values,
            parameterized_values: _,
            fieldwise_conventions: _,
            witness_tables: _,
        } = self;
        associated.rewrite_types(rewrite);
        associated_values.rewrite_types(rewrite);
    }
}

impl RewriteTypes for DeclarationEffect {
    fn rewrite_types(&mut self, rewrite: &mut dyn Rewrite) {
        let Self {
            raises: _,
            error,
            ref_result,
            availability: _,
            ref_arguments,
            implicit_origins: _,
        } = self;
        error.rewrite_types(rewrite);
        ref_arguments.rewrite_types(rewrite);
        ref_result.rewrite_types(rewrite);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CheckedInitializer, CheckedNodeId, ValueCategory};
    use super::*;
    use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced};
    use pliron::context::Context;
    use pliron::r#type::TypeHandle;

    /// Rewrites `Int` to `Bool`.
    struct IntToBool;

    impl ParameterReplacer for IntToBool {
        fn try_replace_type(
            &self,
            walk: &mut Replacing<'_, Self>,
            ty: TypeHandle,
        ) -> Replaced<TypeHandle> {
            let ctx = walk.context();
            let is_int = AstType(ty).is_equal_canon(ctx, AstType::int(ctx));
            Ok(is_int.then(|| AstType::bool(ctx).0))
        }
    }

    /// `holder` with its `Int`s rewritten to `Bool`.
    fn rewritten(ctx: &Context, holder: &mut impl RewriteTypes) {
        holder.rewrite_types(&mut Replacing::new(ctx, &IntToBool));
    }

    #[test]
    fn rewrites_a_node_type_and_its_op() {
        let ctx = &Context::new();
        let mut node = CheckedExpr {
            id: CheckedNodeId::default(),
            op: CheckedOp::Implicit {
                op: ImplicitOp::Materialize {
                    target: AstType::int(ctx),
                },
                operand: CheckedNodeId::default(),
            },
            span: (3, 7),
            source: None,
            syntax_id: mojito_common::token::SyntaxId(0),
            ty: Some(AstType::int(ctx)),
            place_ty: None,
            binding_ty: Some(AstType::list_of(ctx, AstType::int(ctx))),
            category: ValueCategory::Place,
            binding: None,
            effects: EffectFacts::default(),
            comprehension_bindings: Vec::new(),
            call_transfers: Vec::new(),
        };
        rewritten(ctx, &mut node);
        let is_bool = |ty: AstType| ty.is_equal_canon(ctx, AstType::bool(ctx));
        assert!(node.ty.is_some_and(is_bool));
        let bools = AstType::list_of(ctx, AstType::bool(ctx));
        assert!(
            node.binding_ty
                .is_some_and(|ty| ty.is_equal_canon(ctx, bools))
        );
        assert!(matches!(
            &node.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { target, .. },
                ..
            } if is_bool(*target)
        ));
    }

    #[test]
    fn rewrites_the_type_a_callee_constructs() {
        let ctx = &Context::new();
        let mut callee = CheckedCallee {
            construction: Some(Box::new(CheckedConstruction::Initializer(Box::new(
                CheckedInitializer {
                    ty: AstType::int(ctx),
                    trait_name: "Defaultable".to_string(),
                    requirement: mojito_symbol::symbol_ref::SymbolRef::new(
                        "__trait_dispatch.__init__$ov$",
                    ),
                },
            )))),
            ..CheckedCallee::default()
        };
        rewritten(ctx, &mut callee);
        assert!(matches!(
            callee.construction.as_deref(),
            Some(CheckedConstruction::Initializer(initializer)) if initializer.ty.is_equal_canon(ctx, AstType::bool(ctx))
        ));
    }
}
