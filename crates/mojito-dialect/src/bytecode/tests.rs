use super::*;
use std::fmt::Debug;

use crate::kgen::param::{ParamKey, import_param};
use crate::kgen::pog::{ConstraintKey, ConstraintPayload};
use crate::kgen::types::{NoneType, ParamListType};
use crate::lit::origin::{OriginKey, import_origin};
use crate::registered_context;
use crate::types::import_type;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::TyKind;

/// Every type the dialects' tests sample reads back into another context as
/// the node an import there is. An overload set has no handle to write.
#[test]
fn each_sampled_type_reads_into_another_context() {
    let params = ParamContext::shared();
    let mut types = crate::types::tests::samples(&params);
    types.extend(crate::kgen::func::tests::samples(&params));
    types.retain(|ty| !matches!(ty.kind(), TyKind::Overload(_)));
    assert_reads_alike(|ctx| {
        let import = |ty| import_type(ctx, ty).unwrap_or_else(|error| panic!("`{ty}`: {error}"));
        types.iter().map(import).collect::<Vec<TypeHandle>>()
    });
}

#[test]
fn each_sampled_parameter_reads_into_another_context() {
    let params = ParamContext::shared();
    let samples = crate::kgen::param::tests::samples(&params);
    assert_reads_alike(|ctx| {
        let import =
            |expr| import_param(ctx, expr).unwrap_or_else(|error| panic!("`{expr}`: {error}"));
        let keys = samples.iter().map(|expr| import(expr).0);
        keys.collect::<Vec<ParamKey>>()
    });
}

#[test]
fn each_sampled_origin_reads_into_another_context() {
    let params = ParamContext::shared();
    let samples = crate::lit::origin::tests::samples(&params);
    assert_reads_alike(|ctx| {
        let import = |origin| import_origin(ctx, origin).unwrap_or_else(|error| panic!("{error}"));
        samples.iter().map(import).collect::<Vec<OriginKey>>()
    });
}

/// Each number reads back at its field's ends, and one past its field is
/// refused.
#[test]
fn a_number_reads_back_or_is_refused() {
    let ctx = registered_context();
    let numbers = (
        vec![0, 0x7f, 0x80, u64::MAX],
        vec![0, u32::MAX],
        vec![0, -1, i64::MIN, i64::MAX],
        vec![0, -1, i128::MIN, i128::MAX],
    );
    let (ctx, unsigned) = reread(&ctx, &numbers.0);
    assert_eq!(unsigned, numbers.0);
    assert_eq!(reread(&ctx, &numbers.1).1, numbers.1);
    assert_eq!(reread(&ctx, &numbers.2).1, numbers.2);
    assert_eq!(reread(&ctx, &numbers.3).1, numbers.3);
    let past = [0x80, 0x80, 0x80, 0x80, 0x10];
    assert!(refusal::<u32>(vec![], &past).contains("too large"));
    let endless = [0xff; 10];
    assert!(refusal::<u64>(vec![], &endless).contains("too large"));
}

/// A type no dialect here lists is refused by name when it is written.
#[test]
fn a_type_with_no_code_is_refused() {
    let ctx = registered_context();
    let unit = TypeHandle::from(pliron::builtin::types::UnitType::get(&ctx));
    let held = TypeHandle::from(ParamListType::get(&ctx, unit));
    let error = SectionWriter::default()
        .record(&ctx, &held)
        .expect_err("the unit type has no code");
    assert!(error.contains("`builtin.unit` has no bytecode"), "{error}");
}

#[test]
fn a_malformed_entry_is_refused() {
    let none = vec![1, 0];
    let list = |of| vec![1, 11, of];
    // Entry 0 names itself, then a later one.
    for of in [0, 1] {
        let error = refusal::<TypeHandle>(vec![list(of), none.clone()], &[0]);
        assert!(error.contains("not before it"), "{error}");
    }
    let error = refusal::<TypeHandle>(vec![none.clone()], &[1]);
    assert!(error.contains("no entry 1"), "{error}");
    let error = refusal::<TypeHandle>(vec![vec![1, 0, 0]], &[0]);
    assert!(error.contains("trail"), "{error}");
    let error = refusal::<TypeHandle>(vec![none.clone()], &[0, 0]);
    assert!(error.contains("trail"), "{error}");
    let error = refusal::<TypeHandle>(vec![vec![1, 11]], &[0]);
    assert!(error.contains("truncated"), "{error}");
    let error = refusal::<TypeHandle>(vec![vec![9, 0]], &[0]);
    assert!(error.contains("no dialect"), "{error}");
    let error = refusal::<TypeHandle>(vec![vec![1, 0x7f]], &[0]);
    assert!(error.contains("no type 127"), "{error}");
}

/// An entry of another class is refused, whether or not it was read as its
/// own first.
#[test]
fn an_entry_of_another_class_is_refused() {
    let ctx = registered_context();
    let none = TypeHandle::from(NoneType::get(&ctx));
    let clause = ConstraintKey::new(&ctx, ConstraintPayload::Bool(true));
    let mut section = SectionWriter::default();
    let ty = section.record(&ctx, &none).expect("writes");
    let constraint = section.record(&ctx, &clause).expect("writes");
    let (ctx, section) = opened(section, None);
    for _ in 0..2 {
        assert!(section.record::<ConstraintKey>(&ctx, &ty).is_err());
        assert!(section.record::<ParamKey>(&ctx, &constraint).is_err());
        assert!(section.record::<TypeHandle>(&ctx, &constraint).is_err());
        assert!(section.record::<TypeHandle>(&ctx, &ty).is_ok());
        assert!(section.record::<ConstraintKey>(&ctx, &constraint).is_ok());
    }
    assert_eq!(section.read_into(&ctx), 2);
}

/// A clause's location names its file relative to the library's root, and
/// reads under the root its importer reached the library by.
#[test]
fn a_location_reads_under_another_root() {
    let ctx = registered_context();
    let located = |ctx: &Context, file: &str| {
        let payload = ConstraintPayload::Located {
            clause: ConstraintKey::new(ctx, ConstraintPayload::Bool(true)),
            file: file.to_string(),
            start: 1,
            end: 2,
        };
        ConstraintKey::new(ctx, payload)
    };
    let root = |path: &str| LibraryRoot {
        stamped: path.to_string(),
        canonical: path.to_string(),
    };
    let mut section = SectionWriter::new(Some(&root("/a/stdlib")));
    let clauses = vec![located(&ctx, "/a/stdlib/std/x.mojo"), located(&ctx, "")];
    let record = section.record(&ctx, &clauses).expect("writes");
    assert!(section.record(&ctx, &located(&ctx, "/b/x.mojo")).is_err());
    let (ctx, section) = opened(section, Some(&root("/b/stdlib")));
    let read: Vec<ConstraintKey> = section.record(&ctx, &record).expect("reads");
    assert_eq!(
        read,
        [located(&ctx, "/b/stdlib/std/x.mojo"), located(&ctx, "")]
    );
}

/// A second reader of an entry in one context takes the node the first read,
/// and another context reads its own.
#[test]
fn each_context_reads_an_entry_once() {
    let source = registered_context();
    let none = TypeHandle::from(NoneType::get(&source));
    let mut section = SectionWriter::default();
    let index = section.type_index(&source, none).expect("writes");
    let (ctx, section) = opened(section, None);
    let mut other = registered_context();
    assert!(
        section.type_at(&other, index).is_err(),
        "it is not attached"
    );
    section.attach(&mut other);
    let read = section.type_at(&ctx, index).expect("reads");
    assert_eq!(section.type_at(&ctx, index), Ok(read));
    assert_eq!((section.read_into(&ctx), section.read_into(&other)), (1, 0));
    section.attach(&mut other);
    assert!(section.type_at(&other, index).is_ok());
    assert_eq!(section.read_into(&other), 1);
}

/// Each dialect's interface lists every type the dialect declares, under a
/// code of its own.
#[test]
fn every_declared_type_has_a_code() {
    let mut listed = [
        crate::kgen::bytecode::type_names(),
        crate::lit::bytecode::type_names(),
        crate::pop::bytecode::type_names(),
        crate::mojito::bytecode::type_names(),
    ]
    .concat();
    listed.sort();
    assert_eq!(listed, crate::inventory::tests::declared_types());
}

/// What `import` makes in one context reads into another as what it makes
/// there.
fn assert_reads_alike<T: Bytecode + PartialEq + Debug>(import: impl Fn(&Context) -> Vec<T>) {
    let source = registered_context();
    let (ctx, read) = reread(&source, &import(&source));
    let expected = import(&ctx);
    assert!(!read.is_empty());
    assert_eq!(read.len(), expected.len());
    for (position, (read, expected)) in read.iter().zip(&expected).enumerate() {
        assert_eq!(read, expected, "sample {position}");
    }
}

/// `value`, written from `ctx` and read into a new context.
fn reread<T: Bytecode>(ctx: &Context, value: &T) -> (Context, T) {
    let mut section = SectionWriter::default();
    let record = section.record(ctx, value).expect("the value writes");
    let (ctx, section) = opened(section, None);
    let read = section.record(&ctx, &record).expect("the value reads");
    (ctx, read)
}

/// Why the record `bytes` against a section of `entries` is refused.
fn refusal<T: Bytecode>(entries: Vec<Vec<u8>>, bytes: &[u8]) -> String {
    let section = SectionWriter {
        entries,
        ..SectionWriter::default()
    };
    let (ctx, section) = opened(section, None);
    match section.record::<T>(&ctx, bytes) {
        Ok(_) => panic!("the record reads"),
        Err(error) => error,
    }
}

/// `section` as its package reads it, and a new context that has attached it.
fn opened(section: SectionWriter, root: Option<&LibraryRoot>) -> (Context, Arc<Section>) {
    let bytes = section.finish();
    let length = bytes.len();
    let section = Section::new(Arc::new(bytes), 0..length, root).expect("a well-formed section");
    let section = Arc::new(section);
    let mut ctx = registered_context();
    section.attach(&mut ctx);
    (ctx, section)
}
