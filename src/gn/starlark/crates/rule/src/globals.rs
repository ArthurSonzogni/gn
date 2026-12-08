// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use attr::{TargetAttrExt, traits::EvalContextAttrExt};
use starlark::{
    environment::{FrozenModule, Module},
    values::{FrozenHeapName, HeapEdge},
};
use strum::IntoEnumIterator as _;

use crate::{OutputType, Rule};

/// Registers and returns the built-in target rules as a frozen module.
/// Usage:
/// load("//builtins:rules.scl", "static_library")
///
/// static_library(
///   name = "foo",
///   sources = [...],
///   ...
/// )
pub fn register_builtin_rules<C: EvalContextAttrExt + crate::CtxMethods>() -> FrozenModule
where
    <C::Session as types::Session>::TargetRef: TargetAttrExt,
{
    let builtin_impl = C::builtin_impl();
    Module::with_temp_heap(|module| {
        module.frozen_heap(|heap, edge| {
            for output_type in OutputType::iter() {
                let name = output_type.to_string();
                let rule = Rule::<C>::new_builtin(
                    output_type,
                    HeapEdge::immortal().rebrand(builtin_impl),
                    &heap,
                );
                let frozen_value = heap.alloc(rule);
                module.set(&name, edge.rebrand(frozen_value.to_value()));
            }
        });

        module
            .freeze_named(FrozenHeapName::user("//builtins:rules.scl"))
            .unwrap()
    })
}

/// Returns a vector such that `v[OutputType as usize]` is the builtin rule for that output type.
pub fn extract_builtin_rules<C: EvalContextAttrExt>(
    module: &'static FrozenModule,
) -> Vec<&'static Rule<'static, C>> {
    let mut rules = Vec::new();
    for output_type in OutputType::iter() {
        rules.push(
            module
                .get_option_ref(&output_type.to_string())
                .unwrap()
                .unwrap()
                .value()
                .downcast_ref::<Rule<'static, C>>()
                .unwrap(),
        );
        assert!(rules.len() == output_type as usize);
    }
    // Shift all elements one to the right by inserting a dummy element
    // Output types start at 1, while indexes start at 0
    rules.insert(0, rules[0]);
    rules
}

/// Registers standard target rules in the session.
#[macro_export]
macro_rules! register_rule_globals {
    ($builder:expr, $ctx_type:ty) => {
        #[starlark_derive::starlark_module]
        fn register_rule_globals(builder: &mut starlark::environment::GlobalsBuilder) {
            fn rule<'v>(
                #[starlark(require = named)] implementation: starlark::values::Value<'v>,
                #[starlark(require = named)] parent: Option<
                    starlark::values::ValueTyped<'v, $crate::Rule<'v, $ctx_type>>,
                >,
                #[starlark(require = named)] attrs: Option<
                    starlark::collections::SmallMap<&str, &'v attr::AttrSchema<'v>>,
                >,
                #[starlark(require = named)] provides: Option<
                    starlark::values::list::UnpackList<
                        starlark::values::ValueTyped<'v, $crate::providers::ProviderType<'v>>,
                    >,
                >,
                eval: &mut starlark::eval::Evaluator<'v, '_, '_>,
            ) -> starlark::Result<starlark::values::Value<'v>> {
                // Rules can only be created while loading scl files, not in macros or rule
                // implementations.
                use types::{EvalContext, EvaluatorContextExt};
                eval.context::<$ctx_type>().require_bzl()?;

                let attrs = attrs.unwrap_or_default();
                let attrs = attrs
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect();
                let provides = provides.map(|p| p.items).unwrap_or_default();
                let rule = eval.frozen_heap(|heap, edge| {
                    <$crate::Rule<'v, $ctx_type>>::new(
                        attrs,
                        parent,
                        implementation,
                        provides,
                        &heap,
                        edge,
                    )
                })?;
                Ok(eval.heap().alloc(rule))
            }
        }
        register_rule_globals($builder);
    };
}

#[cfg(test)]
pub(crate) mod tests {
    use starlark::values::list::UnpackList;

    pub(crate) fn new_assert() -> testutils::Assert {
        testutils::Assert::new_rule_assert()
    }

    #[test]
    fn test_rule_creation() {
        let mut a = new_assert();
        let rule_value = a.pass(
            r#"
my_rule = rule(implementation = None)
my_rule
"#,
        );
        a.modify_globals(move |b| {
            b.set("my_rule", rule_value.clone());
        });

        a.eq(
            r#"
my_rule2 = rule(implementation = None)
[str(my_rule), str(my_rule2), str(rule(implementation = None))]
"#,
            UnpackList {
                items: vec![
                    "<rule: my_rule>".to_owned(),
                    "<rule: my_rule2>".to_owned(),
                    "<anonymous rule>".to_owned(),
                ],
            },
        );

        a.fail(
            r#"
x = [rule(implementation = None)]
"#,
            "Rule must be assigned to a global variable to be used",
        );

        a.fail(
            "rule()",
            "Missing named-only parameter `implementation` for call to `rule`",
        );

        a.fail(
            r#"rule(implementation = lambda ctx: None, attrs = {"name": attr.string()})"#,
            "Attribute 'name' is reserved",
        );
    }

    #[test]
    fn test_reserved_attributes() {
        let mut a = new_assert();

        a.pass(
            r#"
my_rule = rule(
    implementation = lambda ctx: [],
    attrs = {
        "deps": attr.label_list(),
        "sources": attr.label_list(),
    },
)
"#,
        );

        a.fail(
            r#"
load("//builtins:rules.scl", "static_library")
rule(
    implementation = lambda ctx: [],
    parent = static_library,
    attrs = {"deps": attr.label_list()},
)
"#,
            "Attribute 'deps' is reserved",
        );

        a.fail(
            r#"
load("//builtins:rules.scl", "rust_library")
rule(
    implementation = lambda ctx: [],
    parent = rust_library,
    attrs = {"outputs": attr.string_list()},
)
"#,
            "Attribute 'outputs' is reserved",
        );
    }

    #[test]
    fn test_invalid_parent_rule() {
        let mut a = new_assert();

        a.fail(
            r#"
load("//builtins:rules.scl", "action")
rule(
    implementation = lambda ctx: [],
    parent = action,
)
"#,
            "Rule 'action' cannot be used as a parent rule",
        );
    }
}
