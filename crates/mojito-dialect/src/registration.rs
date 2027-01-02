//! Registering what implements a Pliron interface, so a cast from a
//! `dyn Op`, a `dyn Attribute`, or a `dyn Type` finds it and the verifier
//! runs its checks.
//!
//! An `impl` alone is not enough: a cast to an interface nobody registered
//! answers `None`. These macros do what Pliron's `#[op_interface_impl]`,
//! `#[attr_interface_impl]`, and `#[type_interface_impl]` do for one `impl`,
//! over a file's whole table.

/// Register ops under the op interfaces they implement:
///
/// ```ignore
/// register_op_interfaces! {
///     ControlFlowNode => [IfOp, LoopOp],
///     ControlFlowTerminator => [YieldOp],
/// }
/// ```
macro_rules! register_op_interfaces {
    ($($interface:path => [$($op:ty),+ $(,)?]),+ $(,)?) => {
        $crate::registration::register_interfaces! {
            ::pliron::op::OP_INTERFACE_VERIFIERS, ::pliron::op::OpInterfaceAllVerifiers;
            $($interface => [$($op),+]),+
        }
    };
}
pub(crate) use register_op_interfaces;

/// Register attributes under the attribute interfaces they implement, as
/// [`register_op_interfaces`] does ops. A boxed attribute casts too.
macro_rules! register_attr_interfaces {
    ($($interface:path => [$($attr:ty),+ $(,)?]),+ $(,)?) => {
        $crate::registration::register_interfaces! {
            ::pliron::attribute::ATTR_INTERFACE_VERIFIERS,
            ::pliron::attribute::AttrInterfaceAllVerifiers;
            $($interface => [$($attr),+]),+
        }
        $($(::pliron::boxed_type_to_trait!($attr, $interface);)+)+
    };
}
pub(crate) use register_attr_interfaces;

/// Register types under the type interfaces they implement, as
/// [`register_op_interfaces`] does ops. A `TypedHandle` of one casts
/// without a check.
macro_rules! register_type_interfaces {
    ($($interface:path => [$($ty:ty),+ $(,)?]),+ $(,)?) => {
        $crate::registration::register_interfaces! {
            ::pliron::r#type::TYPE_INTERFACE_VERIFIERS,
            ::pliron::r#type::TypeInterfaceAllVerifiers;
            $($interface => [$($ty),+]),+
        }
        $($(impl ::pliron::r#type::TypeImplsInterface<dyn $interface> for $ty {})+)+
    };
}
pub(crate) use register_type_interfaces;

/// What the three kinds of entity share: the casts, and each interface's
/// verifiers in the slice `$verifiers`.
macro_rules! register_interfaces {
    (
        $verifiers:path, $all_verifiers:ty;
        $($interface:path => [$($entity:ty),+]),+
    ) => {
        ::pliron::type_to_trait!($($(($entity, $interface)),+),+);
        const _: () = {
            #[cfg_attr(
                not(target_family = "wasm"),
                ::pliron::linkme::distributed_slice($verifiers),
                linkme(crate = ::pliron::linkme)
            )]
            static INTERFACE_VERIFIERS: &[(::core::any::TypeId, $all_verifiers)] = &[$($((
                ::core::any::TypeId::of::<$entity>(),
                <$entity as $interface>::__all_verifiers,
            )),+),+];
            #[cfg(target_family = "wasm")]
            ::pliron::inventory::submit! {
                ::pliron::InventoryWrapper(&INTERFACE_VERIFIERS)
            }
        };
    };
}
pub(crate) use register_interfaces;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use pliron::attribute::{AttrObj, attr_cast};
    use pliron::builtin::attr_interfaces::TypedAttrInterface;
    use pliron::builtin::op_interfaces::NRegionsInterface;
    use pliron::context::Context;
    use pliron::derive::pliron_op;
    use pliron::op::{Op, op_cast};
    use pliron::operation::{Operation, verify_operation};
    use pliron::r#type::{TypeHandle, type_cast};
    use pliron::utils::trait_cast::boxed_any_to_trait;

    use crate::hlcf::ops::new_op;
    use crate::kgen::param::attrs::UnknownAttr;
    use crate::layout::DataLayoutInterface;
    use crate::mojito::IndexType;

    /// Pliron's interfaces whose names do not end in `Interface`.
    const PLIRON_INTERFACES: &[&str] = &[
        "AllOperandsImplsTy",
        "AllOperandsOfType",
        "AllResultsImplsTy",
        "AllResultsOfType",
        "BlockArgRemoval",
        "CloneAttributeIntoContext",
        "CloneTypeIntoContext",
        "FloatAttr",
        "MaterializableAttr",
        "OperandNImplsTy",
        "OperandNOfType",
        "OperandsMNImplsTy",
        "OperandsMNOfType",
        "OutlinedAttr",
        "PrintOnceAttr",
        "ResultNImplsTy",
        "ResultNOfType",
        "ResultsMNImplsTy",
        "ResultsMNOfType",
        "SameOperandsAndResultType",
        "SameOperandsType",
        "SameResultsType",
        "SegmentNImplsTy",
        "SegmentNOfType",
        "SideEffects",
    ];

    /// An op of no region, by an interface that takes a constant.
    #[pliron_op(name = "test.registered", format, verifier = "succ")]
    struct RegisteredOp;

    impl NRegionsInterface<0> for RegisteredOp {}

    register_op_interfaces! {
        NRegionsInterface<0> => [RegisteredOp],
    }

    #[test]
    fn a_registered_op_casts_to_its_interface_and_is_verified_by_it() {
        let ctx = &mut Context::new();
        let op = new_op::<RegisteredOp>(ctx, vec![], vec![], 0).get_operation();
        let dynamic = Operation::get_op_dyn(op, ctx);
        assert!(op_cast::<dyn NRegionsInterface<0>>(dynamic.as_ref()).is_some());
        assert!(op_cast::<dyn NRegionsInterface<1>>(dynamic.as_ref()).is_none());
        assert!(verify_operation(op, ctx).is_ok());
        let malformed = new_op::<RegisteredOp>(ctx, vec![], vec![], 1).get_operation();
        assert!(verify_operation(malformed, ctx).is_err());
    }

    #[test]
    fn a_registered_attribute_casts_boxed_and_by_reference() {
        let ctx = &Context::new();
        let ty: TypeHandle = IndexType::get(ctx).into();
        let attr: AttrObj = Box::new(UnknownAttr { ty });
        let typed = attr_cast::<dyn TypedAttrInterface>(attr.as_ref());
        assert_eq!(typed.map(|typed| typed.get_type(ctx)), Some(ty));
        assert!(boxed_any_to_trait::<dyn TypedAttrInterface>(attr).is_some());
    }

    #[test]
    fn a_registered_type_casts_to_its_interface() {
        let ctx = &Context::new();
        let ty: TypeHandle = IndexType::get(ctx).into();
        assert!(type_cast::<dyn DataLayoutInterface>(&*ty.deref(ctx)).is_some());
    }

    /// An `impl` nobody registers compiles, and a cast to it answers `None`.
    #[test]
    fn every_interface_implementation_is_registered() {
        let texts: Vec<(PathBuf, String)> =
            sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
                .into_iter()
                .map(|path| {
                    let text = code(&fs::read_to_string(&path).expect("a source file"));
                    (path, text)
                })
                .collect();
        let declared: Vec<&str> = (texts.iter())
            .flat_map(|(_, text)| declared_interfaces(text))
            .collect();
        assert!(declared.contains(&"ParameterAttr"), "{declared:?}");
        let unregistered: Vec<String> = (texts.iter())
            .flat_map(|(path, text)| {
                (unregistered(text, &declared).into_iter())
                    .map(move |found| format!("{}: {found}", path.display()))
            })
            .collect();
        assert_eq!(unregistered, Vec::<String>::new());
    }

    #[test]
    fn an_unregistered_implementation_is_found_however_it_is_spelled() {
        let found = |text: &str| unregistered(&code(text), &["Folds"]);
        for header in [
            "impl Folds for AddOp {",
            "impl crate::fold::Folds for AddOp {}",
            "impl Folds\n    for AddOp\n{",
            "// Folds => [AddOp]\nimpl Folds for AddOp {",
            "Folds => [SubOp, AddOpaque]; impl Folds for AddOp {",
        ] {
            assert_eq!(found(header), ["Folds for AddOp"], "{header}");
        }
        assert_eq!(
            found("Folds<1> => [IfOp]; impl Folds<0> for IfOp {}"),
            ["Folds<0> for IfOp"]
        );
        for registered in [
            "impl Folds for AddOp {} crate::fold::Folds => [SubOp,\n    AddOp],",
            "impl MemoryEffectsInterface for AddOp {} derive_side_effects!(AddOp);",
            "impl MemoryEffectsInterface for AddOp {} derive_side_effects! { SubOp, AddOp }",
            "impl Display for AddOp {",
        ] {
            assert_eq!(found(registered), Vec::<String>::new(), "{registered}");
        }
    }

    /// `text` without its line comments, each run of white space one space.
    fn code(text: &str) -> String {
        let words: Vec<&str> = (text.lines())
            .filter_map(|line| line.split("//").next())
            .flat_map(str::split_whitespace)
            .collect();
        words.join(" ")
    }

    /// The interfaces `text` declares.
    fn declared_interfaces(text: &str) -> Vec<&str> {
        ["#[op_interface]", "#[attr_interface]", "#[type_interface]"]
            .into_iter()
            .flat_map(|attribute| text.split(attribute).skip(1))
            .filter_map(|rest| rest.split_once("trait "))
            .filter_map(|(_, rest)| rest.split([' ', ':', '<']).next())
            .collect()
    }

    /// The `impl`s of `text` that no table of it lists, of `declared` interfaces
    /// and Pliron's.
    fn unregistered(text: &str, declared: &[&str]) -> Vec<String> {
        (text.split("impl").skip(1))
            .filter(|rest| rest.starts_with([' ', '<']))
            .filter_map(|rest| rest.split('{').next()?.rsplit_once(" for "))
            .filter_map(|(head, entity)| {
                let path = head.split(' ').next_back()?;
                let name = path.split('<').next()?.rsplit("::").next()?;
                let interface = &path[path.find(name)?..];
                let is_interface = name.ends_with("Interface")
                    || PLIRON_INTERFACES.contains(&name)
                    || declared.contains(&name);
                let entity = entity.trim_end();
                (is_interface && !is_registered(text, interface, entity))
                    .then(|| format!("{interface} for {entity}"))
            })
            .collect()
    }

    /// Whether a table of `text` lists `entity` under `interface`.
    fn is_registered(text: &str, interface: &str, entity: &str) -> bool {
        let lists = |opening: &str, closing: [char; 2]| {
            (text.split(opening).skip(1))
                .filter_map(|rest| rest.split(closing).next())
                .any(|listed| (listed.split([',', ' ', '(', ')'])).any(|name| name == entity))
        };
        lists(&format!("{interface} => ["), [']', ']'])
            || (interface == "MemoryEffectsInterface" && lists("derive_side_effects!", [';', '}']))
    }

    /// The Rust files below `directory`.
    fn sources(directory: &Path) -> Vec<PathBuf> {
        (fs::read_dir(directory).expect("a source directory"))
            .map(|entry| entry.expect("a directory entry").path())
            .flat_map(|path| {
                if path.is_dir() {
                    sources(&path)
                } else {
                    vec![path]
                }
            })
            .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
            .collect()
    }
}
