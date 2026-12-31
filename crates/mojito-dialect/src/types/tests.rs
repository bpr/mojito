use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;

use super::*;
use crate::kgen::param::domain::spelled_type;
use crate::lit;
use crate::mojito;
use crate::registered_context;
use crate::samples::{self, applied, binder, traits, type_read};

/// Each sample prints to a text that parses, in another context, to the type
/// the sample is there.
#[test]
fn every_type_round_trips_through_print_and_parse() {
    let mut source = registered_context();
    let mut target = registered_context();
    let samples = samples::every_type(&mut source);
    let kept = samples::every_type(&mut target);
    for (sample, kept) in samples.iter().zip(kept) {
        let text = sample.node.disp(&source).to_string();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        assert_eq!(parsed, kept.node);
        assert_eq!(spelled_type(&target, parsed), sample.spelling, "{text}");
    }
}

/// A binder's spelling is kept apart, though `ParamRef` equality leaves it
/// out.
#[test]
fn binder_spellings_are_two_types() {
    let ctx = &registered_context();
    let [t, u] = ["T", "U"].map(|name| binder("g", 0, name));
    assert_eq!(t, u);
    let [t, u] = [t, u].map(|binder| type_read(ctx, &binder, &["Copyable"]));
    assert_ne!(t, u);
    assert_eq!(spelled_type(ctx, u), "U");
}

/// A cast borrows: a type's guard, its argument's guard, and a new type live
/// together, and a type is no other than its own.
#[test]
fn a_cast_borrows_the_type() {
    let ctx = &registered_context();
    let element = traits(ctx, &["Copyable"]);
    let outer = applied(ctx, "P", vec![PayloadTyArg::Ty(element)]);
    let held = dyn_cast::<lit::types::StructType>(ctx, outer).expect("a struct");
    let [PayloadTyArg::Ty(argument)] = held.args.as_slice() else {
        panic!("one type argument");
    };
    let bounds = dyn_cast::<lit::types::TraitType>(ctx, *argument).expect("a trait");
    let nested = mojito::VariadicPackType::get(ctx, outer).into();
    assert_eq!(bounds.0, ["Copyable"]);
    assert_eq!(held.symbol, "P");
    assert!(isa::<mojito::VariadicPackType>(ctx, nested));
    assert!(!isa::<lit::types::StructType>(ctx, nested));
    assert!(dyn_cast::<lit::types::TraitType>(ctx, outer).is_none());
}
