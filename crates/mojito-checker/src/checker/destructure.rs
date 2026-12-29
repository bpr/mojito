//! Destructuring assignment: `a, b = t`, `var a, b = t`,
//! `(var a, (ref b, _)) = pair`, `var [a, b] = values`, nested places.
//!
//! A tuple target reads the value once and distributes its tuple elements to
//! the target's leaves through one extraction plan
//! ([`CheckedTupleUnpackElement`]), which the emitter lowers. A tuple display
//! is typed against the leaves' types, and a nominal subscript leaf with a
//! setter is upstream's `SubscriptDLValue`: its element is passed to
//! `__setitem__` after the value, its receiver and indices evaluated with the
//! other destinations before it. An owned rvalue tuple gives its elements up,
//! as upstream's `TupleDLValue::emitStore` steals them, at each level whose
//! target binds no reference: each element is taken into its target, a `_`
//! destroys its own, and nothing is copied.
//!
//! A sequence target is upstream's list-pattern store, a straight line of
//! ordinary calls and stores, so it is a checked desugar (`desugar.rs`)
//! rather than a plan: the value is anchored once
//! (`ref $seq<id> = place` made immutable, or `var $seq<id> = value`), its
//! type must declare `Sized`, the raising
//! `check_list_length($seq<id>, n, True)` runs before any store, and then
//! each element is read through `$seq<id>.__getitem__(i)` and stored into
//! its target in order, the target's own subexpressions evaluating after
//! that read. `_` still reads its element, an owned element moves into a
//! `var` leaf, and a nested tuple or sequence target destructures the
//! element read into a hidden `$elem<id>`.
//!
//! A star `[t0, *ts, t2, t3]` makes the check a minimum
//! (`check_list_length($seq<id>, 3, False)`). A suffix after it starts at
//! `var $suffix<id> = $seq<id>.__len__() - 2`, read once; the star's target
//! takes the subscript `$seq<id>[1:$suffix<id>]` (`$seq<id>[1:]` when the
//! star is last), `_` included, and the suffix's elements are read at
//! `$suffix<id>` and `$suffix<id> + k`.
//!
//! A `for` statement's or comprehension clause's destructuring target is
//! upstream's `Bind` pattern: the loop binds each element to a hidden,
//! immutable `$for<id>` (a reference to a yielded reference, never a copy) and
//! destructures it first thing in each iteration, through the statement
//! `target = $for<id>` (`p.x = $for<id>` for a place). A bare name in the
//! target is an immutable leaf: a reference to its piece when the piece is
//! read through one, else an immutable owned binding. A comprehension clause
//! is emitted as an expression, so it takes only a tuple target, whose
//! extraction plan the emitter lowers itself.

use super::desugar::{StatementDesugar, Synth};
use super::indexing::SubscriptLValue;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{BindingMode, DestructureTarget, DestructureTargetKind, SequenceTarget};
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{CheckedTupleUnpackElement, DeclaredLeaf};
use mojito_dialect::lit::origin::{TypedOrigin, owner_origin};
use mojito_dialect::lit::types::RefType;
use mojito_dialect::types::PayloadAddressSpace;

impl Checker<'_> {
    /// Check the statement `stmt`, `target = value`. For a tuple target the
    /// value must be a tuple of the target's arity at every tuple level,
    /// each leaf is declared, written, or discarded, the plan recording
    /// each element's read is attached to the value node, and the declared
    /// leaves' bindings to the statement's own; a sequence target
    /// is checked as its desugar (see the module docs).
    pub(super) fn check_destructure(
        &mut self,
        stmt: &Stmt,
        target: &DestructureTarget,
        value: &Expr,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let items = match &target.kind {
            DestructureTargetKind::Tuple(items) => items,
            DestructureTargetKind::Sequence(items) => {
                return self.check_sequence_destructure(stmt, items, value, ret, in_loop);
            }
            DestructureTargetKind::Discard
            | DestructureTargetKind::Declare { .. }
            | DestructureTargetKind::Place(_) => {
                return Err(TypeError::InvariantViolation(
                    "a destructuring target is a tuple or a sequence".into(),
                ));
            }
        };
        // A tuple display is typed against the target's tuple type, so each
        // element converts to its place's type where it is built.
        let vt = match self.display_target_ty(items, value) {
            Some(expected) => self.infer_in_context(value, self.type_handle(&expected)?, true)?,
            None => self.infer(value)?,
        };
        let vt = self.held_type(vt)?;
        // A place is read element by element through the reference it
        // yields; the Tuple's index accessor demands it.
        let place = is_place_expr(value);
        let served = self.tuple_index_accessor(&vt).is_some();
        let source = match place
            .then(|| self.materialized_reference_actual(value))
            .transpose()
        {
            Ok(source) => source,
            Err(error) if served => return Err(error),
            Err(_) => None,
        };
        // A temporary `Tuple` lives in a hidden slot for the statement, and
        // its elements are read through references into it, as a place's
        // are. The slot's owner is the root of each element reference the
        // plan records. An owned one whose target binds no reference at its
        // level gives its elements up instead (see `temporary_source`).
        let mut temporary = None;
        let mut consumed = false;
        let source = match source {
            None if served && !place => {
                let owner = self.fresh_owner()?;
                temporary = Some(owner);
                consumed = self.infer_reference_value(value).is_none() && !binds_reference(items);
                Some(temporary_source(
                    self.ctx,
                    owner,
                    self.type_handle(&vt)?,
                    consumed,
                ))
            }
            source => source,
        };
        let mut leaves = Vec::new();
        let mut plan =
            self.destructure_elements(items, &vt, source.as_ref(), consumed, value, &mut leaves)?;
        if let Some(owner) = temporary {
            for element in &mut plan {
                element.temporary = Some(owner);
            }
        }
        self.record_at(value.source_span()).tuple_unpack_plan = Some(plan);
        self.record_at(stmt.source_span()).declared_leaves = Some(leaves);
        Ok(())
    }

    /// The tuple type a display `value` assigned to the tuple target `items`
    /// is typed against, as upstream types an assignment's right-hand side
    /// with its target's type: a place leaf's element is the place's type, a
    /// nested tuple leaf over a nested display recurses, and any other leaf's
    /// element keeps its own default type. `None` when `value` is not a
    /// display of the target's arity, when no leaf is a place, or when a
    /// place's type is not known before its store is checked.
    fn display_target_ty(&self, items: &[DestructureTarget], value: &Expr) -> Option<Ty> {
        let ExprKind::TupleLit(values) = &value.kind else {
            return None;
        };
        if values.len() != items.len() {
            return None;
        }
        let mut placed = false;
        let elements = items
            .iter()
            .zip(values)
            .map(|(item, value)| {
                let element = match &item.kind {
                    DestructureTargetKind::Place(place) => {
                        Some(match self.subscript_lvalue(place).ok()? {
                            Some(SubscriptLValue::GetterSetter { element, .. }) => {
                                self.held_type(element).ok()?
                            }
                            _ => self.infer(place).and_then(|ty| self.held_type(ty)).ok()?,
                        })
                    }
                    DestructureTargetKind::Tuple(inner) => self.display_target_ty(inner, value),
                    _ => None,
                };
                placed |= element.is_some();
                element.or_else(|| {
                    self.infer(value)
                        .and_then(|ty| self.held_type(ty.default_literal(self.ctx)))
                        .ok()
                })
            })
            .collect::<Option<Vec<_>>>()?;
        placed.then(|| mojito_types::types::tuple_type(elements))
    }

    /// Check the destructuring loop target `target` of a `for` statement or
    /// (`comprehension`) a comprehension clause, whose loop has declared
    /// the hidden `binder` in the current scope, and record its desugar:
    /// the statements that store the binder into the target.
    pub(super) fn check_loop_target(
        &mut self,
        target: &DestructureTarget,
        binder: &str,
        ret: Option<&Ty>,
        comprehension: bool,
    ) -> Result<(), TypeError> {
        let synth = Synth::for_target(target, target.source.clone());
        let value = synth.identifier(binder);
        let statement = match &target.kind {
            DestructureTargetKind::Discard => None,
            DestructureTargetKind::Tuple(_) => Some(StmtKind::Destructure {
                target: target.clone(),
                value,
            }),
            DestructureTargetKind::Sequence(_) | DestructureTargetKind::Place(_)
                if comprehension =>
            {
                return Err(TypeError::Unsupported(
                    "a sequence or place target in a comprehension clause".into(),
                ));
            }
            DestructureTargetKind::Sequence(_) => Some(StmtKind::Destructure {
                target: target.clone(),
                value,
            }),
            DestructureTargetKind::Place(place) => Some(StmtKind::SetPlace {
                place: place.clone(),
                value,
            }),
            DestructureTargetKind::Declare { .. } => {
                return Err(TypeError::InvariantViolation(
                    "a one-leaf loop target binds without a desugar".into(),
                ));
            }
        };
        let statements = statement
            .map(|kind| {
                let statement = synth.stmt(kind);
                self.check_stmt(&statement, ret, !comprehension)
                    .map(|()| statement)
            })
            .transpose()?
            .into_iter()
            .collect();
        self.statement_desugars.borrow_mut().insert(
            target.source_span(),
            StatementDesugar {
                statements,
                binder: Some(binder.to_string()),
            },
        );
        Ok(())
    }

    /// Check `[t0, t1, ...] = value`, the statement `stmt`, as upstream's
    /// list-pattern store, and record the statements it desugars to: the
    /// anchor, the raising length check, then each element's read and
    /// store, each checked in the current scope so the leaves outlive it.
    fn check_sequence_destructure(
        &mut self,
        stmt: &Stmt,
        items: &[SequenceTarget],
        value: &Expr,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let count = items.len();
        let star = items
            .iter()
            .position(|item| matches!(item, SequenceTarget::Star(_)));
        let synth = Synth::for_statement(stmt, value.source.clone());
        let anchor_name = format!("$seq{}", synth.parent().0);
        let (anchor, ty, _) =
            self.anchor_subject(&synth, &anchor_name, value, true, ret, in_loop)?;
        self.require_sized(&ty)?;
        let check_list_length = LangItem::CheckListLength.linked();
        if !self.binds(check_list_length) {
            return Err(TypeError::Unsupported(format!(
                "sequence destructuring needs the bundled '{}' module",
                LangItem::CheckListLength.module()
            )));
        }
        if !self.raising_allowed() {
            return Err(TypeError::UnhandledRaise(
                "a sequence destructuring assignment".into(),
            ));
        }
        let length_check = synth.stmt(StmtKind::Expr(synth.expr(ExprKind::Call {
            name: check_list_length.to_string(),
            param_args: Vec::new(),
            args: vec![
                synth.identifier(&anchor_name),
                synth.int(count - usize::from(star.is_some())),
                synth.expr(ExprKind::Bool(star.is_none())),
            ],
            kwargs: Vec::new(),
        })));
        self.check_stmt(&length_check, ret, in_loop)?;
        let mut statements = vec![anchor, length_check];
        // A star before a suffix reads the length once more, for the
        // suffix's start: `var $suffix<id> = $seq<id>.__len__() - k`.
        let suffix = match star {
            Some(star) if star + 1 != count => {
                let name = format!("$suffix{}", synth.parent().0);
                let length = synth.expr(ExprKind::MethodCall {
                    object: Box::new(synth.identifier(&anchor_name)),
                    method: "__len__".to_string(),
                    args: Vec::new(),
                    kwargs: Vec::new(),
                });
                let declaration = synth.stmt(StmtKind::VarDecl {
                    name: name.clone(),
                    ty: None,
                    value: synth.expr(ExprKind::Infix(
                        InfixOp::Sub,
                        Box::new(length),
                        Box::new(synth.int(count - star - 1)),
                    )),
                });
                self.check_stmt(&declaration, ret, in_loop)?;
                statements.push(declaration);
                Some((star + 1, name))
            }
            _ => None,
        };
        for (index, item) in items.iter().enumerate() {
            let anchor = Box::new(synth.identifier(&anchor_name));
            let (read, target) = match (item, &suffix) {
                (SequenceTarget::Star(target), _) => (
                    synth.expr(ExprKind::Index {
                        object: anchor,
                        index: Box::new(
                            synth.expr(ExprKind::SliceLiteral {
                                lower: Some(Box::new(synth.int(index))),
                                upper: suffix
                                    .as_ref()
                                    .map(|(_, name)| Box::new(synth.identifier(name))),
                                step: None,
                            }),
                        ),
                    }),
                    target,
                ),
                (SequenceTarget::Element(target), Some((first, name))) if index >= *first => {
                    let start = synth.identifier(name);
                    let position = match index - first {
                        0 => start,
                        offset => synth.expr(ExprKind::Infix(
                            InfixOp::Add,
                            Box::new(start),
                            Box::new(synth.int(offset)),
                        )),
                    };
                    (getitem(&synth, anchor, position), target)
                }
                (SequenceTarget::Element(target), _) => {
                    (getitem(&synth, anchor, synth.int(index)), target)
                }
            };
            self.store_sequence_element(&synth, target, read, &mut statements, ret, in_loop)?;
        }
        self.statement_desugars.borrow_mut().insert(
            stmt.source_span(),
            StatementDesugar {
                statements,
                binder: None,
            },
        );
        Ok(())
    }

    /// Store the element `read` reads into the sequence target `item`,
    /// appending the checked statements that do it to `statements`: `_`
    /// discards the read, a `var` leaf declares it, a `ref` leaf binds it to
    /// read, a name is assigned it, and any other place, tuple, or sequence
    /// target takes the read through a hidden `$elem<id>` first, since its
    /// own subexpressions evaluate after the read.
    fn store_sequence_element(
        &mut self,
        synth: &Synth,
        item: &DestructureTarget,
        read: Expr,
        statements: &mut Vec<Stmt>,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let read_span = read.source_span();
        let store = match &item.kind {
            DestructureTargetKind::Discard => StmtKind::Assign {
                name: "_".to_string(),
                value: read,
            },
            DestructureTargetKind::Declare {
                name,
                mode: BindingMode::Var,
            } => StmtKind::VarDecl {
                name: name.clone(),
                ty: None,
                value: read,
            },
            DestructureTargetKind::Declare {
                name,
                mode: BindingMode::Ref,
            } => {
                let declaration = synth.stmt(StmtKind::RefDecl {
                    name: name.clone(),
                    value: read,
                });
                self.check_stmt(&declaration, ret, in_loop)?;
                self.make_reference_immutable(name, &declaration, read_span)?;
                statements.push(declaration);
                return Ok(());
            }
            DestructureTargetKind::Declare {
                name,
                mode: BindingMode::Immutable,
            } => {
                if self.bind_read(synth, name, read, statements, ret, in_loop)? {
                    self.set_binding_mutable(name, false);
                }
                return Ok(());
            }
            DestructureTargetKind::Place(place) => {
                if let ExprKind::Identifier(name) = &place.kind {
                    if !self.binds(name) {
                        return Err(TypeError::AssignToUndeclared(name.clone()));
                    }
                    StmtKind::Assign {
                        name: name.clone(),
                        value: read,
                    }
                } else {
                    self.require_mutable_subscript(place)?;
                    let (element, owned) =
                        self.read_into_hidden(synth, read, statements, ret, in_loop)?;
                    let element = if owned {
                        synth.expr(ExprKind::Transfer(Box::new(element)))
                    } else {
                        element
                    };
                    StmtKind::SetPlace {
                        place: place.clone(),
                        value: element,
                    }
                }
            }
            DestructureTargetKind::Tuple(_) | DestructureTargetKind::Sequence(_) => {
                let (element, _) = self.read_into_hidden(synth, read, statements, ret, in_loop)?;
                StmtKind::Destructure {
                    target: item.clone(),
                    value: element,
                }
            }
        };
        let store = synth.stmt(store);
        self.check_stmt(&store, ret, in_loop)?;
        statements.push(store);
        Ok(())
    }

    /// A nominal subscript target (`s[i]`) must name a mutable place, a
    /// getter's mutable reference: upstream stores into the subscript's
    /// reference and never calls `__setitem__`.
    fn require_mutable_subscript(&self, place: &Expr) -> Result<(), TypeError> {
        let ExprKind::Index { object, index } = &place.kind else {
            return Ok(());
        };
        if self.type_keyed_projection(object, index)
            || !self
                .infer(object)?
                .non_pointer_struct(self.ctx)
                .is_some_and(|applied| self.structs.contains_key(applied.symbol.as_str()))
        {
            return Ok(());
        }
        self.infer(place)?;
        if self
            .infer_reference_value(place)
            .is_some_and(|reference| reference.origin.is_mutable(self.ctx))
        {
            return Ok(());
        }
        Err(TypeError::NotMutableInCollectionLiteral(
            place_root_name(place).map_or_else(
                || "a subscript".to_string(),
                |root| format!("a subscript of '{root}'"),
            ),
        ))
    }

    /// Read `read` into a hidden `$elem<id>` (see [`Self::bind_read`]).
    /// The hidden name and whether the read is owned.
    fn read_into_hidden(
        &mut self,
        synth: &Synth,
        read: Expr,
        statements: &mut Vec<Stmt>,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(Expr, bool), TypeError> {
        let name = format!("$elem{}", read.syntax_id.0);
        let owned = self.bind_read(synth, &name, read, statements, ret, in_loop)?;
        Ok((synth.identifier(&name), owned))
    }

    /// Bind `name` to `read`, appending its checked declaration to
    /// `statements`: `ref` (to read) over a reference result, `var` over an
    /// owned one. Whether the read is owned.
    fn bind_read(
        &mut self,
        synth: &Synth,
        name: &str,
        read: Expr,
        statements: &mut Vec<Stmt>,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<bool, TypeError> {
        let read_span = read.source_span();
        self.infer(&read)?;
        let reference = self.infer_reference_value(&read).is_some();
        let declaration = synth.stmt(if reference {
            StmtKind::RefDecl {
                name: name.to_string(),
                value: read,
            }
        } else {
            StmtKind::VarDecl {
                name: name.to_string(),
                ty: None,
                value: read,
            }
        });
        self.check_stmt(&declaration, ret, in_loop)?;
        if reference {
            self.make_reference_immutable(name, &declaration, read_span)?;
        }
        statements.push(declaration);
        Ok(!reference)
    }

    /// The plan for the elements of a tuple-typed value `vt`, read through
    /// `source` when it has storage, with each of `items` applied to its
    /// element and each declared leaf's binding appended to `leaves` in the
    /// target's pre-order. `consumed` when the tuple is owned and `items`
    /// bind no reference, so each element is taken out of it rather than
    /// copied. `value` is the expression the tuple came from, for the
    /// outward-store check.
    fn destructure_elements(
        &mut self,
        items: &[DestructureTarget],
        vt: &Ty,
        source: Option<&RefType>,
        consumed: bool,
        value: &Expr,
        leaves: &mut Vec<DeclaredLeaf>,
    ) -> Result<Vec<CheckedTupleUnpackElement>, TypeError> {
        let Some(elems) = tuple_elements(vt) else {
            return Err(TypeError::TypeMismatch {
                expected: "a tuple".to_string(),
                found: vt.to_string(),
                context: "tuple unpacking".to_string(),
            });
        };
        if elems.len() != items.len() {
            return Err(TypeError::TypeMismatch {
                expected: format!("a {}-element tuple", items.len()),
                found: vt.to_string(),
                context: "tuple unpacking".to_string(),
            });
        }
        let elems = elems.into_iter().cloned().collect::<Vec<_>>();
        let mut plan = self.tuple_unpack_plan(vt, source)?;
        // A reference-valued element forwards its own handle, which owns
        // nothing to take.
        for (element, elem) in plan.iter_mut().zip(&elems) {
            element.consumed = consumed && !self.asked(elem).isa::<RefType>(self.ctx);
        }
        for (index, (item, (element, elem))) in
            items.iter().zip(plan.iter_mut().zip(&elems)).enumerate()
        {
            // The element's own expression, for the outward-store twin: the
            // display's item when the value spells one, else the value.
            let element_value = match &value.kind {
                ExprKind::TupleLit(values) if values.len() == items.len() => &values[index],
                _ => value,
            };
            match &item.kind {
                // `_` discards its element (no binding, no read).
                DestructureTargetKind::Discard => {}
                // A nested tuple is read through the element's reference (a
                // place's or the temporary's) when it has one. A taken
                // element is owned, so its own elements are taken in turn,
                // unless its level binds a reference: then it is held in a
                // temporary of its own, as upstream decays the stolen
                // element to a borrowed value, and read through that.
                DestructureTargetKind::Tuple(inner)
                    if element.consumed && binds_reference(inner) =>
                {
                    let owner = self.fresh_owner()?;
                    let held = self.held_type(element.ty)?;
                    let source = temporary_source(self.ctx, owner, element.ty, false);
                    element.elements = self.destructure_elements(
                        inner,
                        &held,
                        Some(&source),
                        false,
                        element_value,
                        leaves,
                    )?;
                    for inner in &mut element.elements {
                        inner.temporary = Some(owner);
                    }
                }
                DestructureTargetKind::Tuple(inner) => {
                    element.elements = self.destructure_elements(
                        inner,
                        &self.held_type(element.ty)?,
                        element.reference.as_ref(),
                        element.consumed,
                        element_value,
                        leaves,
                    )?;
                }
                DestructureTargetKind::Declare {
                    name,
                    mode: BindingMode::Var,
                } => {
                    self.require_element_copy(element)?;
                    let declared = self.inferred_binding_ty(self.type_handle(elem)?, name)?;
                    self.declare(name, declared)?;
                    leaves.push(self.declared_leaf(name));
                }
                // A `ref` leaf, or a loop target's bare name, which binds an
                // immutable reference to its piece, as on the pin, whatever
                // the source's mutability.
                DestructureTargetKind::Declare {
                    name,
                    mode: BindingMode::Ref | BindingMode::Immutable,
                } => {
                    let Some(mut reference) = element.reference.clone() else {
                        return Err(TypeError::Unsupported(format!(
                            "a 'ref' destructuring target ('{name}') over a value without \
                             tuple storage"
                        )));
                    };
                    reference.origin = TypedOrigin::new(
                        self.ctx,
                        reference.origin.origin,
                        OriginMutSlot::Known(false),
                    );
                    element.reference = Some(reference.clone());
                    self.declare_reference(name, &reference, false)?;
                    leaves.push(self.declared_leaf(name));
                }
                DestructureTargetKind::Place(place) => {
                    self.destructure_into_place(place, element, elem, element_value)?;
                }
                DestructureTargetKind::Sequence(_) => {
                    return Err(TypeError::Unsupported(
                        "a sequence target inside a tuple target".into(),
                    ));
                }
            }
        }
        Ok(plan)
    }

    /// A named target owns a copy of the element a place keeps, so the
    /// element must copy implicitly; a taken element is its own.
    fn require_element_copy(&self, element: &CheckedTupleUnpackElement) -> Result<(), TypeError> {
        if element.reference.is_none() || element.consumed {
            return Ok(());
        }
        let context = "unpacking a Tuple place copies each element".to_string();
        if !self.is_copyable(element.ty) {
            return Err(TypeError::NonCopyable {
                ty: element.ty.display(self.printer()).to_string(),
                context,
            });
        }
        if !self.is_implicitly_copyable(element.ty) {
            return Err(TypeError::ImplicitCopy {
                ty: element.ty.display(self.printer()).to_string(),
                context,
                transferable: false,
                copyable: true,
            });
        }
        Ok(())
    }

    /// A declared leaf's binding and storage type, which the checked target
    /// carries for the emitter.
    fn declared_leaf(&self, name: &str) -> DeclaredLeaf {
        DeclaredLeaf {
            binding: self.lookup_owner(name),
            binding_ty: self.lookup(name),
        }
    }

    /// Write element `elem` to `place`: a name re-assigns the binding in
    /// scope (keeping its type), any other place is written through the
    /// ordinary place rules.
    fn destructure_into_place(
        &self,
        place: &Expr,
        element: &CheckedTupleUnpackElement,
        elem: &Ty,
        element_value: &Expr,
    ) -> Result<(), TypeError> {
        if let ExprKind::Identifier(name) = &place.kind {
            return self.destructure_into_name(place, name, element, elem);
        }
        if let Some(root) = place_root_name(place) {
            self.check_capture_access(root, true)?;
        }
        if let Some(SubscriptLValue::GetterSetter {
            element,
            value_name,
            ..
        }) = self.subscript_lvalue(place)?
        {
            let element = self.held_type(element)?;
            return self.destructure_into_subscript(place, elem, &element, &value_name);
        }
        let target_ty = self.check_place(place)?;
        self.record_place_write_invalidation(&place.source_span(), place);
        if !self.converts_by_origins(self.asked(elem), target_ty) {
            if let Some(mismatch) = self.struct_origin_mismatch(self.asked(elem), target_ty) {
                return Err(mismatch);
            }
            return Err(TypeError::TypeMismatch {
                expected: target_ty.display(self.printer()).to_string(),
                found: elem.to_string(),
                context: "unpacking into a place".to_string(),
            });
        }
        // Store-outward twin for unpack-into-place. A loan-carrying element
        // cannot currently reach here (an rvalue unpack demands implicitly
        // copyable elements and place targets type-match exactly), so this is
        // defensive coverage that keeps the boundary closed if those
        // restrictions loosen.
        self.check_outward_store(place, element_value, self.type_handle(elem)?, None)
    }

    /// Write element `elem` through the setter of the nominal subscript
    /// `place`, as upstream's `SubscriptDLValue::emitStore` stores a
    /// destructured element: the element, of the getter's `element` type, is
    /// passed to `__setitem__` under `value_name`. The synthetic value stands
    /// for the element the emitter extracts, which it binds to the setter.
    fn destructure_into_subscript(
        &self,
        place: &Expr,
        elem: &Ty,
        element: &Ty,
        value_name: &str,
    ) -> Result<(), TypeError> {
        if !self.converts_by_origins(self.asked(elem), self.asked(element)) {
            return Err(TypeError::TypeMismatch {
                expected: element.to_string(),
                found: elem.to_string(),
                context: "unpacking into a place".to_string(),
            });
        }
        let value = self.synthetic_store_value(place, self.type_handle(element)?);
        let mut setter = self.store_through_subscript(place, value_name, &value)?;
        let site = place.source_span();
        self.release_synthetic_store_value(&site, &value, &mut setter);
        self.record_at(site.clone()).selected_call = Some(Box::new(setter));
        self.record_place_write_invalidation(&site, place);
        Ok(())
    }

    /// Write element `elem` to the binding `name` in scope, which keeps its
    /// type; a `ref` binding's referent is written through it.
    fn destructure_into_name(
        &self,
        place: &Expr,
        name: &str,
        element: &CheckedTupleUnpackElement,
        elem: &Ty,
    ) -> Result<(), TypeError> {
        self.require_element_copy(element)?;
        if !self.binds(name) {
            return Err(TypeError::AssignToUndeclared(name.to_string()));
        }
        self.check_capture_access(name, true)?;
        let Some(existing) = self.lookup(name).filter(|_| self.is_binding_mutable(name)) else {
            return Err(TypeError::ImmutableBinding(name.to_string()));
        };
        let reference = self.ref_binding(name);
        let target = self.lookup_referent(name).unwrap_or(existing);
        if !self.converts_by_origins(self.asked(elem), target) {
            return Err(TypeError::TypeMismatch {
                expected: target.display(self.printer()).to_string(),
                found: elem.to_string(),
                context: format!("unpacking into '{name}'"),
            });
        }
        if reference.is_some() {
            self.record_place_write_invalidation(&place.source_span(), place);
        } else if let Some(owner) = self.lookup_owner(name) {
            self.record_owner_invalidation(place.source_span(), owner, Vec::new());
        }
        if let Some(owner) = self.lookup_owner(name) {
            self.record_at(place.source_span()).binding = Some(owner);
            // A name target is binder/place syntax, not an ordinary inferred
            // expression, so its complete slot metadata is retained explicitly
            // for the emitter and for a nested closure that captures the
            // introduction.
            let referent = reference.map_or(existing, |reference| AstType(reference.referent));
            self.record_at(place.source_span()).ty = Some(referent);
            self.record_at(place.source_span()).place_ty = Some(existing);
            self.record_at(place.source_span()).binding_ty = Some(existing);
        }
        Ok(())
    }
}

/// Whether one of `items` binds a reference to its element (`ref r`, or a
/// loop target's bare name), which keeps the tuple's storage alive, so
/// upstream's `TupleDLValue::emitStore` takes no element out of it.
fn binds_reference(items: &[DestructureTarget]) -> bool {
    items.iter().any(|item| {
        matches!(
            item.kind,
            DestructureTargetKind::Declare {
                mode: BindingMode::Ref | BindingMode::Immutable,
                ..
            }
        )
    })
}

/// The reference a temporary tuple of type `vt` held under `owner` is read
/// through: mutable when its elements are `consumed`, taken out of the
/// owned value as upstream's subscript of an owned rvalue is.
fn temporary_source(ctx: &Context, owner: OwnerId, vt: AstType, consumed: bool) -> RefType {
    RefType {
        referent: vt.0,
        origin: TypedOrigin::new(
            ctx,
            owner_origin(ctx, owner),
            OriginMutSlot::Known(consumed),
        ),
        address_space: PayloadAddressSpace::Known(0),
    }
}

/// `object.__getitem__(index)`, the attribute call upstream's store makes
/// for an element, made by `synth`.
fn getitem(synth: &Synth, object: Box<Expr>, index: Expr) -> Expr {
    synth.expr(ExprKind::MethodCall {
        object,
        method: "__getitem__".to_string(),
        args: vec![index],
        kwargs: Vec::new(),
    })
}
