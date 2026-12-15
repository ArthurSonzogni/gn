// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::sync::atomic::{AtomicU64, Ordering};

use allocative::Allocative;
use starlark::{
    any::ProvidesStaticType,
    collections::SmallMap,
    values::{
        Freeze, FrozenHeap, FrozenValueTyped, Heap, HeapEdge, Trace, Value,
        record::{Field, FrozenRecordType, Record},
        typing::{TypeIdDomain, TypeInstanceId},
    },
};
use types::OutputType;

#[derive(Copy, Clone, Debug)]
struct GnCtxDomain;

impl TypeIdDomain for GnCtxDomain {
    fn tag(&self) -> &'static str {
        "gn.ctx"
    }
}

use crate::{
    Attr,
    schema::{AllowFilesSchema, AttrKind, AttrSchema},
    value::AttrValue,
};

/// Contains ctx.attr, ctx.files, and ctx.file.
///
/// See https://bazel.build/rules/lib/builtins/ctx for more info on what they are.
#[derive(Allocative, Clone, Copy, Debug, Trace)]
pub struct CtxAttr<'v> {
    pub attr: Value<'v>,
    pub files: Value<'v>,
    pub file: Value<'v>,
}

/// The rule attr schema.
///
/// This, roughly speaking, corresponds to the following starlark code:
/// {
///   "foo": attr.label_list(...),
///   "bar": attr.string(...),
/// }
#[derive(Allocative, Clone, Debug, Freeze, ProvidesStaticType, Trace)]
pub struct CtxAttrSchema<'v> {
    attrs: SmallMap<String, AttrSchema<'v>>,
    attr: FrozenValueTyped<'v, FrozenRecordType<'v>>,
    files: FrozenValueTyped<'v, FrozenRecordType<'v>>,
    file: FrozenValueTyped<'v, FrozenRecordType<'v>>,
}

impl<'v> CtxAttrSchema<'v> {
    /// Creates a new `CtxAttrSchema`.
    pub fn new<'fh>(
        attrs: SmallMap<String, AttrSchema<'v>>,
        builtin: Option<OutputType>,
        heap: &FrozenHeap<'fh>,
        edge: HeapEdge<'v, 'fh>,
    ) -> Self {
        let builtin_len = builtin.map(OutputType::attrs_len).unwrap_or(0);
        let mut attrs_fields = SmallMap::with_capacity(attrs.len() + builtin_len);
        let mut file_fields = SmallMap::new();
        let mut files_fields =
            SmallMap::with_capacity(builtin.map(OutputType::files_len).unwrap_or(0));

        let any = || Field::new(starlark::values::typing::TypeCompiled::any(), None);

        // Builtin attrs populate *one of* ctx.files or ctx.attr (see BuiltinAttr).
        for attr in builtin.into_iter().flat_map(OutputType::attrs) {
            let name: &'static str = attr.into();
            if attr.has_files() {
                files_fields.insert(name.to_string(), any());
            } else {
                attrs_fields.insert(name.to_string(), any());
            }
        }

        for (name, attr) in &attrs {
            attrs_fields.insert(name.clone(), any());

            if matches!(attr.kind, AttrKind::Label | AttrKind::LabelList) {
                files_fields.insert(name.clone(), any());
            }
            if matches!(attr.allow_files, AllowFilesSchema::Single(_)) {
                file_fields.insert(name.clone(), any());
            }
        }

        // A process-wide counter is fine here because all we care about is that these type IDs are
        // distinct within the GnCtxDomain. Type IDs are also not persisted anywhere so we
        // don't have nondeterminism concerns.
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(3, Ordering::Relaxed);
        let alloc_record = |name, fields, type_id| {
            edge.rebrand(
                FrozenValueTyped::from_typed(heap.alloc_simple_typed(FrozenRecordType::new(
                    name,
                    fields,
                    TypeInstanceId::from_identity(GnCtxDomain, &type_id),
                )))
                .unwrap(),
            )
        };
        Self {
            attrs,
            attr: alloc_record("rule_attr", attrs_fields, id),
            files: alloc_record("rule_files", files_fields, id + 1),
            file: alloc_record("rule_file", file_fields, id + 2),
        }
    }

    /// Constructs the record values for `ctx.attr`, `ctx.file`, and `ctx.files`
    /// from the resolved attribute values.
    pub fn create_ctx_fields<T: providers::TargetRef>(
        &self,
        fields: &[Attr],
        mut deps: impl Iterator<Item = T>,
        mut ctx_attr: Vec<Value<'v>>,
        mut ctx_files: Vec<Value<'v>>,
        heap: &Heap<'v>,
    ) -> starlark::Result<CtxAttr<'v>> {
        debug_assert_eq!(ctx_attr.len() + self.attrs.len(), self.attr.len());
        debug_assert!(ctx_files.len() <= self.files.len());
        ctx_attr.reserve_exact(self.attr.len() - ctx_attr.len());
        ctx_files.reserve_exact(self.files.len() - ctx_files.len());
        let mut ctx_file = Vec::with_capacity(self.file.len());

        debug_assert!(fields.len() == self.attrs.len());
        for ((name, schema), attr) in self.attrs.iter().zip(fields.iter()) {
            let AttrValue { attr, file, files } = attr
                .to_value_from(schema, &mut deps, heap)
                .map_err(|e| e.with_context(format!("for attribute `{name}`")))?;

            ctx_attr.push(attr);

            if let Some(files) = files {
                ctx_files.push(files);
            }

            if let Some(file) = file {
                ctx_file.push(file);
            }
        }

        debug_assert!(deps.next().is_none());
        debug_assert!(ctx_file.len() == self.file.len());
        debug_assert!(ctx_files.len() == self.files.len());

        Ok(CtxAttr {
            attr: Record::alloc(*heap, self.attr.to_value_typed(), &ctx_attr)?,
            files: Record::alloc(*heap, self.files.to_value_typed(), &ctx_files)?,
            file: Record::alloc(*heap, self.file.to_value_typed(), &ctx_file)?,
        })
    }

    pub fn attrs(&self) -> &SmallMap<String, AttrSchema<'v>> {
        &self.attrs
    }
}

#[cfg(test)]
mod tests {
    use starlark::{environment::GlobalsBuilder, eval::Evaluator, values::list::UnpackList};
    use starlark_derive::starlark_module;
    use testutils::{FakeEvalContext, FakeTarget};
    use types::{EvaluatorContextExt as _, File, Label, PackageRef};

    use super::*;
    use crate::globals::{AttrModule, AttrSpecArgs};

    fn make_attr_schema<'v>(
        kind: crate::AttrKind,
        args: AttrSpecArgs<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<starlark::values::Value<'v>> {
        crate::schema::AttrSchema::create(
            kind,
            args,
            types::PackageRef::root(),
            &types::PathResolver::new_for_testing(),
            &eval.heap(),
        )
    }

    #[starlark_module]
    fn register_ctx_test_globals(builder: &mut GlobalsBuilder) {
        fn to_attrs<'v>(
            schema: SmallMap<String, &'v AttrSchema<'v>>,
            values: UnpackList<Value<'v>>,
            output_type: Option<&str>,
            builtin_attrs: Option<UnpackList<Value<'v>>>,
            builtin_files: Option<UnpackList<Value<'v>>>,
            eval: &mut Evaluator<'v, '_, '_>,
        ) -> starlark::Result<Value<'v>> {
            let builtin = output_type
                .map(|s| s.parse::<OutputType>().map_err(starlark::Error::new_other))
                .transpose()?;
            let context: &FakeEvalContext = eval.context();
            let fields: Vec<Attr> = schema
                .values()
                .zip(values.items)
                .map(|(attr_schema, val)| {
                    Attr::create(
                        attr_schema,
                        Some(val),
                        context.package.as_ref(),
                        &context.path_resolver,
                    )
                })
                .collect::<Result<_, _>>()?;

            let schema = eval.frozen_heap(|heap, edge| {
                CtxAttrSchema::new(
                    schema.into_iter().map(|(k, v)| (k, (*v).clone())).collect(),
                    builtin,
                    &heap,
                    edge,
                )
            });
            let deps = fields
                .iter()
                .flat_map(|field| field.dependencies(context.current_toolchain.as_ref()))
                .map(|(lbl, tc)| context.session.get_target(lbl, tc));
            let ctx = schema.create_ctx_fields(
                &fields,
                deps,
                builtin_attrs.map(|l| l.items).unwrap_or_default(),
                builtin_files.map(|l| l.items).unwrap_or_default(),
                &eval.heap(),
            )?;

            Ok(eval.heap().alloc((ctx.attr, ctx.files, ctx.file)))
        }
    }

    #[test]
    fn test_create_ctx_fields() {
        let mut a = testutils::Assert::default();

        let target_label = Label::new(PackageRef::root().to_owned(), "bar".to_owned());
        let file1 = File::intern("out.cc");
        a.session().insert_target(FakeTarget {
            outputs: vec![file1],
            ..FakeTarget::empty(&a.session(), target_label.package(), target_label.name())
        });

        a.modify_globals(|builder| {
            builder.set("attr", AttrModule { make_attr_schema });
            register_ctx_test_globals(builder);
        });

        a.pass(
            r#"
attrs, files, file = to_attrs(
    schema = {
        "srcs": attr.label_list(),
        "hdr": attr.label(allow_single_file = True),
        "bool_attr": attr.bool(),
    },
    values = [
        [":bar"],
        ":bar",
        True,
    ],
)

def assert_eq(a, b):
    if a != b:
        fail("expected %s, got %s" % (b, a))

assert_eq(attrs.bool_attr, True)
assert_eq(files.srcs, [make_file("out.cc")])
assert_eq(files.hdr, [make_file("out.cc")])
assert_eq(file.hdr, make_file("out.cc"))

if hasattr(files, "bool_attr"):
    fail("files should not have bool_attr")

if hasattr(file, "bool_attr"):
    fail("file should not have bool_attr")
"#,
        );
    }

    #[test]
    fn test_create_ctx_fields_with_builtin_attrs() {
        let mut a = testutils::Assert::default();

        let target_label = Label::new(PackageRef::root().to_owned(), "bar".to_owned());
        a.session().insert_target(FakeTarget {
            outputs: vec![File::intern("out.cc")],
            ..FakeTarget::empty(&a.session(), target_label.package(), target_label.name())
        });

        a.modify_globals(|builder| {
            builder.set("attr", AttrModule { make_attr_schema });
            register_ctx_test_globals(builder);
        });

        a.pass(
            r#"
got_attrs, got_files, got_file = to_attrs(
    schema = {
        "srcs": attr.label_list(),
        "bool_attr": attr.bool(),
    },
    values = [
        [":bar"],
        True,
    ],
    output_type = "executable",
    builtin_attrs = [
        ["arflag"],
        ["asmflag"],
        ["cflag"],
        ["cflag_c"],
        ["cflag_cc"],
        ["cflag_objc"],
        ["cflag_objcc"],
        ["config"],
        ["define"],
        ["dep"],
        ["framework"],
        ["ldflag"],
        ["public_config"],
        ["public_dep"],
        ["rustenv"],
        ["rustflag"],
        ["swiftflag"],
        ["weak_framework"],
        ["weak_library"],
    ],
    builtin_files = [
        [make_file("pub.h")],
        [make_file("src.cc")],
    ],
)

def assert_eq(a, b):
    if a != b:
        fail("expected %s, got %s" % (b, a))

# We use the string "empty" to distinguish attr.foo == None vs attr does not actually have the field foo.
def assert_field(field, attrs = "empty", files = "empty", file = "empty"):
    assert_eq(
        {
            "attrs": getattr(got_attrs, field, "empty"),
            "files": getattr(got_files, field, "empty"),
            "file": getattr(got_file, field, "empty"),
        },
        {"attrs": attrs, "files": files, "file": file},
    )

# Builtin objects should have their fields filled.
assert_field("deps", attrs = ["dep"])
assert_field("public_deps", attrs = ["public_dep"])
assert_field("bool_attr", attrs = True)
assert_field("public", files = [make_file("pub.h")])
assert_field("sources", files = [make_file("src.cc")])

assert_field("srcs", attrs = got_attrs.srcs, files = [make_file("out.cc")])
assert_eq(repr(got_attrs.srcs), "[FakeTargetRef(//:bar)]")
"#,
        );
    }
}
