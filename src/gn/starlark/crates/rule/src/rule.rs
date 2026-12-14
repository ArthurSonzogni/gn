// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::{cell::OnceCell, fmt, marker::PhantomData};

use allocative::Allocative;
use attr::{Attr, AttrSchema, CtxAttrSchema, traits::EvalContextAttrExt};
use providers::ProviderType;
use starlark::{
    any::ProvidesStaticType,
    collections::SmallMap,
    eval::{Arguments, Evaluator, ParametersSpec, ParametersSpecParam},
    values::{
        AllocFrozenValue, AllocValue, Freeze, FreezeResult, Freezer, FrozenHeap, Heap, HeapEdge,
        StarlarkValue, Trace, Value, ValueTyped,
    },
};
use starlark_derive::{NoSerialize, starlark_value};
pub use types::OutputType;
use types::{EvaluatorContextExt as _, Scope as _, util::uniquify_small_vec};

/// Representation of a Starlark rule object.
///
/// Rules represent target definitions in GN (e.g., `executable`, `source_set`,
/// or custom rules declared via `rule()`).
///
/// The generic parameter `C` represents the execution context. This is required
/// because although we don't store it in the rule object itself, `invoke`
/// requires a concrete execution context.
#[derive(Allocative, NoSerialize, ProvidesStaticType, Trace)]
#[trace(bound = "C: EvalContextAttrExt")]
pub struct Rule<'v, C: EvalContextAttrExt + 'static> {
    pub(crate) schema: CtxAttrSchema<'v>,
    // Filled after `export_as` is called (or at creation for builtins).
    // Contains the name of the rule, and the signature required to call it.
    #[trace(static)]
    pub(crate) once_named: OnceCell<(String, ParametersSpec<Value<'static>>)>,
    // output_type is set to the output type of the transitive parent.
    // Eg. if a rule's chain of parents eventually resolves to static_library, then this will be
    // static_library.
    pub(crate) output_type: Option<OutputType>,
    pub(crate) implementation: Value<'v>,
    pub(crate) parent: Option<ValueTyped<'v, Self>>,
    pub(crate) provides: Vec<ValueTyped<'v, ProviderType<'v>>>,
    pub(crate) _phantom: PhantomData<C>,
}

// Safety: Rule does not automatically derive Send because of C, but C is only in PhantomData.
unsafe impl<'v, C: EvalContextAttrExt> Send for Rule<'v, C> {}
// Safety: Rule does not automatically derive Sync because of C, but C is only in PhantomData.
unsafe impl<'v, C: EvalContextAttrExt> Sync for Rule<'v, C> {}

impl<'v, C: EvalContextAttrExt> fmt::Debug for Rule<'v, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Some reserved attributes are currently in use (eg. name).
/// Others are reserved for future use, so we disallow them in case we want to
/// support them in the future.
const RESERVED_ATTRS: &[&str] = &["name", "testonly", "visibility"];

fn merge_attrs<'v>(
    parent_attrs: &SmallMap<String, AttrSchema<'v>>,
    mut child_attrs: SmallMap<String, AttrSchema<'v>>,
) -> Result<SmallMap<String, AttrSchema<'v>>, starlark::Error> {
    let mut merged = SmallMap::with_capacity(parent_attrs.len() + child_attrs.len());

    // Order matters. Parent attributes need to be added first. This allows the
    // static_library builtin, for example, to declare attrs = `{"public": ...,
    // "sources": ...}`, then it can simply set `values = [target.public(),
    // target.sources(), starlark parameters]`
    for (name, parent_schema) in parent_attrs {
        if let Some(child_schema) = child_attrs.shift_remove(name) {
            parent_schema.check_override(name, &child_schema)?;
            merged.insert(name.clone(), child_schema);
        } else {
            merged.insert(name.clone(), parent_schema.clone());
        }
    }

    for (name, child_schema) in child_attrs {
        merged.insert(name, child_schema);
    }

    Ok(merged)
}

impl<'v, C: EvalContextAttrExt> Rule<'v, C> {
    /// Creates a new `Rule` with the given attributes, implementation, and
    /// parent.
    pub fn new<'fh>(
        attrs: SmallMap<String, AttrSchema<'v>>,
        parent: Option<ValueTyped<'v, Self>>,
        implementation: Value<'v>,
        mut provides: Vec<ValueTyped<'v, ProviderType<'v>>>,
        frozen_heap: &FrozenHeap<'fh>,
        edge: HeapEdge<'v, 'fh>,
    ) -> Result<Self, starlark::Error> {
        for name in attrs.keys() {
            if RESERVED_ATTRS.contains(&name.as_str()) {
                return Err(crate::Error::ReservedAttribute(name.clone()).into());
            }
        }

        let (output_type, attrs) = match parent {
            Some(p) => {
                let output_type = p.as_ref().output_type;
                if let Some(output_type) = output_type {
                    if !output_type.can_be_parent() {
                        return Err(crate::Error::InvalidParentRule(output_type).into());
                    }
                    let field_names = output_type.attrs();
                    for name in attrs.keys() {
                        if field_names.is_reserved(name) {
                            return Err(crate::Error::ReservedAttribute(name.clone()).into());
                        }
                    }
                }
                provides.extend_from_slice(&p.as_ref().provides);
                (output_type, merge_attrs(p.as_ref().schema.attrs(), attrs)?)
            },
            None => (None, attrs),
        };
        uniquify_small_vec(&mut provides);

        let schema = CtxAttrSchema::new(attrs, output_type, frozen_heap, edge);
        Ok(Self {
            schema,
            once_named: Default::default(),
            output_type,
            implementation,
            parent,
            provides,
            _phantom: PhantomData,
        })
    }

    /// Creates a new `Rule` for a built-in rule.
    pub fn new_builtin(
        builtin: OutputType,
        implementation: Value<'v>,
        frozen_heap: &FrozenHeap<'v>,
    ) -> Self {
        let schema = CtxAttrSchema::new(
            SmallMap::new(),
            Some(builtin),
            frozen_heap,
            HeapEdge::identity(),
        );
        let name: &str = builtin.into();
        let signature = build_signature(name, &schema, true);
        let once_named = OnceCell::new();
        drop(once_named.set((name.to_owned(), signature)));
        Self {
            schema,
            once_named,
            output_type: Some(builtin),
            implementation,
            parent: None,
            provides: Vec::new(),
            _phantom: PhantomData,
        }
    }

    /// Returns `true` if this rule is a built-in GN rule (e.g. `executable`, `source_set`).
    pub fn is_builtin(&self) -> bool {
        self.output_type.is_some() && self.parent.is_none()
    }

    /// If this rule is not a pure starlark rule, returns the underlying GN target type.
    pub fn output_type(&self) -> Option<OutputType> {
        self.output_type
    }

    /// Returns the name of the rule. Can only be called if it has been named already
    pub fn name(&self) -> &str {
        &self
            .once_named
            .get()
            .expect("calling rule.name() on an unnamed rule")
            .0
    }

    fn create_attr(
        &self,
        name: &str,
        schema: &attr::AttrSchema<'_>,
        value_opt: Option<Value<'_>>,
        package: &types::PackageRef,
        path_resolver: &types::PathResolver,
    ) -> starlark::Result<Attr> {
        let (rule_name, _) = self.once_named.get().ok_or(crate::Error::RuleMustBeNamed)?;
        Attr::create(schema, value_opt, package, path_resolver).map_err(|err| {
            if let starlark::ErrorKind::Other(anyhow_err) = err.kind()
                && anyhow_err
                    .downcast_ref::<attr::Error>()
                    .is_some_and(|e| matches!(e, attr::Error::MandatoryAttribute))
            {
                crate::Error::MissingParameter {
                    param: name.to_owned(),
                    rule: rule_name.to_owned(),
                }
                .into()
            } else {
                crate::Error::InvalidAttribute {
                    name: name.to_owned(),
                    rule: rule_name.to_owned(),
                    error: err.without_diagnostic().to_string(),
                }
                .into()
            }
        })
    }

    fn immortalize_me(me: Value<'v>) -> Value<'static> {
        // Safety: Because rules cannot be created and invoked in the same module (creation requires
        // a .bzl module and invocation requires a macro module), they must be frozen.
        debug_assert!(me.is_frozen(), "Rule must be frozen before invocation");
        // Safety: `me` is receiver of type `Rule`, stored in a frozen heap.
        // Because:
        // * The rule must be frozen in a .bzl module.
        // * .bzl modules are stored in the loader.
        // * The loader doesn't allow overwriting modules
        // * BuildSettings stores Session, which stores Loader, so the loader lives forever.
        // The module containing the rule must thus live forever.
        unsafe { std::mem::transmute(me) }
    }

    fn finish_invoke(
        &self,
        me: Value<'static>,
        target_name: &str,
        attrs: Vec<Attr>,
        scope: std::pin::Pin<&mut C::Scope>,
        context: &C,
    ) -> starlark::Result<()> {
        context.create_target(self.output_type, target_name, scope, me, attrs)
    }

    /// Invokes this rule directly from GN using an existing GN `Scope`.
    pub fn invoke_from_gn(
        &self,
        me: Value<'v>,
        target_name: &str,
        mut scope: std::pin::Pin<&mut C::Scope>,
        context: &C,
        heap: &Heap<'_>,
    ) -> starlark::Result<()> {
        context.require_macro()?;
        let _ = self.once_named.get().ok_or(crate::Error::RuleMustBeNamed)?;
        let me = Self::immortalize_me(me);
        let package = context.current_package();
        let path_resolver = context.path_resolver();

        let attrs = self
            .schema
            .attrs()
            .iter()
            .map(|(name, schema)| {
                let value_opt = scope.as_mut().get(name, heap);
                self.create_attr(name, schema, value_opt, package, path_resolver)
            })
            .collect::<Result<Vec<_>, _>>()?;

        self.finish_invoke(me, target_name, attrs, scope, context)
    }
}

pub(crate) fn build_signature(
    name: &str,
    schema: &CtxAttrSchema<'_>,
    is_builtin: bool,
) -> ParametersSpec<Value<'static>> {
    let named_only: Vec<_> = std::iter::once(("name", ParametersSpecParam::Required))
        .chain(
            schema
                .attrs()
                .iter()
                .map(|(k, attr)| (k.as_str(), attr.as_param_spec())),
        )
        .collect();

    ParametersSpec::new_parts(name, vec![], vec![], false, named_only, is_builtin)
}

#[starlark_value(type = "rule")]
impl<'v, C: EvalContextAttrExt> StarlarkValue<'v> for Rule<'v, C>
where
    Self: ProvidesStaticType<'v>,
{
    type Canonical = Self;

    fn export_as(
        &self,
        variable_name: &str,
        _eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<()> {
        let signature = build_signature(variable_name, &self.schema, self.output_type.is_some());
        drop(self.once_named.set((variable_name.to_owned(), signature)));
        Ok(())
    }

    /// Invoking a rule generates a target.
    /// Note: This is only used when calling my_rule(...) from *starlark*.
    /// When calling from GN directly, we use `invoke_from_gn` to handle
    /// scoping correctly.
    fn invoke(
        &self,
        me: Value<'v>,
        args: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let (name, signature) = self.once_named.get().ok_or(crate::Error::RuleMustBeNamed)?;

        // Rules can only be invoked in macro contexts.
        eval.context::<C>().require_macro()?;

        let me = Self::immortalize_me(me);
        let signature = HeapEdge::immortal().rebrand_ref(signature);

        signature.parser(args, eval, |param_parser, eval| {
            let target_name: &str = param_parser.next()?;

            let context = eval.context::<C>();
            let mut scope = context.require_macro()?;
            let package = context.current_package();
            let path_resolver = context.path_resolver();

            let attrs = self
                .schema
                .attrs()
                .iter()
                .map(|(name, schema)| {
                    let value_opt: Option<Value<'v>> = param_parser.next_opt()?;
                    self.create_attr(name, schema, value_opt, package, path_resolver)
                })
                .collect::<Result<Vec<_>, _>>()?;

            let mut child_scope = if self.output_type.is_some() {
                // Collect all the arguments we don't recognise and pass them to the native
                // implementation.
                let kwargs: SmallMap<String, Value<'v>> = param_parser.next()?;
                scope
                    .as_mut()
                    .copy_with(kwargs.iter().map(|(k, v)| (k.as_str(), *v)))?
            } else {
                scope.as_mut().copy_with(std::iter::empty())?
            };
            self.finish_invoke(
                me,
                target_name,
                attrs,
                C::Scope::as_pin_mut(&mut child_scope),
                context,
            )?;
            if self.output_type.is_some() {
                let mut params = child_scope.unused_vars();
                if !params.is_empty() {
                    // For determinism.
                    params.sort();
                    return Err(crate::Error::ExtraParameters {
                        params,
                        rule: name.to_owned(),
                    }
                    .into());
                }
            }

            Ok(Value::new_none())
        })
    }
}

impl<'v, C: EvalContextAttrExt> Freeze<'v> for Rule<'v, C> {
    type Frozen<'fv> = Rule<'fv, C>;

    fn freeze<'fv>(self, freezer: &Freezer<'v, 'fv>) -> FreezeResult<Self::Frozen<'fv>> {
        if self.once_named.get().is_none() {
            return Err(crate::Error::RuleMustBeNamed.into());
        }
        Ok(Rule {
            schema: self.schema.freeze(freezer)?,
            once_named: self.once_named,
            output_type: self.output_type,
            implementation: self.implementation.freeze(freezer)?,
            parent: self.parent.freeze(freezer)?,
            provides: self.provides.freeze(freezer)?,
            _phantom: PhantomData,
        })
    }
}

impl<'v, C: EvalContextAttrExt> AllocValue<'v> for Rule<'v, C> {
    #[inline]
    fn alloc_value(self, heap: Heap<'v>) -> Value<'v> {
        heap.alloc_complex(self)
    }
}

impl<'fv, C: EvalContextAttrExt> AllocFrozenValue<'fv> for Rule<'fv, C> {
    #[inline]
    fn alloc_frozen_value(self, heap: FrozenHeap<'fv>) -> Value<'fv> {
        heap.alloc_simple_typed(self).to_value()
    }
}

impl<'v, C: EvalContextAttrExt> fmt::Display for Rule<'v, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some((name, _)) = self.once_named.get() {
            write!(f, "<rule: {name}>")
        } else {
            write!(f, "<anonymous rule>")
        }
    }
}
