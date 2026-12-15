// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use starlark::values::{AllocValue, Heap, ProvidesStaticType, StarlarkValue, Value};
use starlark_derive::{NoSerialize, starlark_value};
use types::{BuiltinAttr, LabelRef, TargetRef as _};

/// A reference to a GN target-like object (item) exposed to Starlark.
#[derive(Clone, Copy, ProvidesStaticType, NoSerialize)]
pub struct TargetRef(&'static crate::bridge::CxxItem);

impl TargetRef {
    /// Creates a new reference to a C++ item.
    pub fn new(item: &'static crate::bridge::CxxItem) -> Self {
        Self(item)
    }

    /// Returns the package directory of this target.
    pub fn package(self) -> &'static types::PackageRef {
        self.0.label().package()
    }

    /// Returns the settings for the target.
    pub fn settings(&self) -> &'static crate::Settings {
        // Safety: Settings pointer is always valid and non-null on constructed Items.
        unsafe { self.0.settings_cxx().as_ref() }.unwrap()
    }

    /// Returns the toolchain label for this item.
    pub fn toolchain(&self) -> LabelRef<'static> {
        self.settings().toolchain_label().as_ref()
    }

    /// Returns the underlying `CxxTarget` if this item is a target.
    pub fn as_target(&self) -> Option<&crate::bridge::CxxTarget> {
        // Safety: `AsTarget()` returns either null or a valid `Target*` with the
        // same lifetime as `self`.
        unsafe { self.as_target_cxx().as_ref() }
    }

    /// Returns the item's own `ConfigValues` if it is a target or config.
    fn get_own_config_values(&self) -> Option<&crate::bridge::ConfigValues> {
        // Safety: `GetOwnConfigValues()` returns either null or a valid
        // `ConfigValues*` with the same lifetime as `self`.
        unsafe { self.0.get_own_config_values_cxx().as_ref() }
    }

    /// Returns the item's `configs` list if it is a target or config.
    fn configs(&self) -> Option<&cxx::CxxVector<crate::bridge::LabelConfigPair>> {
        // Safety: `GetConfigs()` returns either null or a valid vector
        // pointer with the same lifetime as `self`.
        unsafe { self.0.get_configs_cxx().as_ref() }
    }

    /// Returns the evaluated rule result, lazily evaluating built-in targets on demand.
    pub fn evaluated(
        &self,
    ) -> &starlark::values::OwnedFrozen<
        starlark::values::ValueTyped<'static, rule::EvaluatedTarget<'static>>,
    > {
        self.rust_target().evaluated.get_or_init(|| {
            assert!(self.is_builtin(), "Non-builtin rules should be evaluated eagerly and thus should have no race conditions");
            let session = crate::bridge::item_session(self.0);
            rule::run(self, |t| {
                crate::eval_context::EvalContext::new_rule_impl(session, *t)
            })
            .expect("Built-in rule evaluation cannot fail")
        })
    }
}

impl allocative::Allocative for TargetRef {
    fn visit<'a, 'b: 'a>(&self, visitor: &'a mut allocative::Visitor<'b>) {
        let visitor = visitor.enter_self_sized::<Self>();
        visitor.exit();
    }
}

// Safety: Target pointers in GN are heap-allocated and thread-safe to transfer
// across evaluation boundaries.
unsafe impl Send for TargetRef {}
// Safety: Target pointers in GN are thread-safe to reference across evaluation
// boundaries.
unsafe impl Sync for TargetRef {}

impl PartialEq for TargetRef {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}
impl Eq for TargetRef {}

impl std::ops::Deref for TargetRef {
    type Target = crate::bridge::CxxItem;

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl std::hash::Hash for TargetRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

impl std::fmt::Debug for TargetRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Delegate to Display
        write!(f, "{self}")
    }
}

impl std::fmt::Display for TargetRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

impl types::IPromiseToImplementStarlarkEqAndHash for TargetRef {}

#[starlark_value(type = "Target")]
impl<'v> StarlarkValue<'v> for TargetRef {
    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        Ok(other
            .downcast_ref::<Self>()
            .is_some_and(|other| other == self))
    }

    fn write_hash(
        &self,
        hasher: &mut starlark::collections::StarlarkHasher,
    ) -> starlark::Result<()> {
        use std::hash::Hash as _;
        self.hash(hasher);
        Ok(())
    }

    fn at(&self, index: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let Some(provider) = providers::ProviderType::from_value(index) else {
            return starlark::values::ValueError::unsupported_with(self, "[]", index);
        };
        self.evaluated()
            .by_ref_with_reconstructor(|evaluated, reconstructor| {
                match evaluated.providers.get(provider) {
                    Some(val) => Ok(reconstructor.edge(heap).rebrand(val)),
                    None => {
                        if provider.is_defaultinfo() {
                            Ok(crate::bridge::item_session(self.0)
                                .builtin_providers()
                                .default_defaultinfo(&heap))
                        } else {
                            Err(
                                crate::errors::Error::MissingProvider(*self, index.to_string())
                                    .into(),
                            )
                        }
                    },
                }
            })
    }

    fn is_in(&self, index: Value<'v>) -> starlark::Result<bool> {
        let Some(provider) = providers::ProviderType::from_value(index) else {
            return starlark::values::ValueError::unsupported_with(self, "in", index);
        };
        Ok(self
            .evaluated()
            .by_ref(|evaluated| evaluated.providers.contains(provider)))
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["label".to_owned()]
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "label" => Some(heap.alloc(self.label().to_owned())),
            _ => None,
        }
    }
}

impl<'v> AllocValue<'v> for TargetRef {
    fn alloc_value(self, heap: Heap<'v>) -> Value<'v> {
        heap.alloc_simple(self)
    }
}

impl types::TargetRef for TargetRef {
    type ProviderType<'v> = providers::ProviderType<'v>;
    type Rule = rule::Rule<'static, crate::eval_context::EvalContext>;

    fn label(&self) -> LabelRef<'_> {
        self.0.label().as_ref()
    }

    fn toolchain(&self) -> LabelRef<'static> {
        self.toolchain()
    }

    fn rule(&self) -> &'static Self::Rule {
        self.rule
    }

    fn outputs(&self) -> Vec<types::File> {
        self.as_target()
            .map(|t| t.computed_outputs().iter().map(|f| f.to_rust()).collect())
            .unwrap_or_default()
    }

    fn output_type(&self) -> Option<types::OutputType> {
        self.rule.output_type()
    }

    fn is_default_toolchain(&self) -> bool {
        self.settings().is_default()
    }

    fn builtin_attrs<'v>(&self, heap: &Heap<'v>) -> (Vec<Value<'v>>, Vec<Value<'v>>) {
        let Some(output_type) = self.output_type() else {
            return (vec![], vec![]);
        };
        let mut slots = BuiltinSlots::new(output_type);
        let settings = self.settings();
        // In C++, OnResolved expands the depset of configs into the vector.
        // ctx.attr.[public_]configs should only contain the *direct* ones, so we limit it to only
        // the first $limit ones (since the local ones always come first)
        let alloc_configs = |configs: &cxx::CxxVector<crate::bridge::LabelConfigPair>,
                             limit: usize| {
            heap.alloc(
                configs
                    .iter()
                    .take(limit)
                    // Safety: Builder resolves configs before rule evaluation.
                    .map(|config| heap.alloc(unsafe { config.to_rust() }))
                    .collect::<Vec<_>>(),
            )
        };
        if let Some(cxx_target) = self.as_target() {
            slots.fill_files(BuiltinAttr::Sources, || {
                heap.alloc(if cxx_target.all_headers_public() {
                    cxx_target
                        .sources()
                        .iter()
                        .filter(|s| !s.is_header())
                        .map(|s| heap.alloc(s.to_rust(settings)))
                        .collect::<Vec<_>>()
                } else {
                    cxx_target
                        .sources()
                        .iter()
                        .map(|s| heap.alloc(s.to_rust(settings)))
                        .collect::<Vec<_>>()
                })
            });
            slots.fill_files(BuiltinAttr::Public, || {
                heap.alloc(if cxx_target.all_headers_public() {
                    cxx_target
                        .sources()
                        .iter()
                        .filter(|s| s.is_header())
                        .map(|s| heap.alloc(s.to_rust(settings)))
                        .collect::<Vec<_>>()
                } else {
                    cxx_target
                        .public_headers()
                        .iter()
                        .map(|s| heap.alloc(s.to_rust(settings)))
                        .collect::<Vec<_>>()
                })
            });
            slots.fill_attr(BuiltinAttr::Deps, || {
                heap.alloc(
                    cxx_target
                        .private_deps()
                        .iter()
                        // Safety: Builder resolves `private_deps` before rule evaluation.
                        .map(|target| heap.alloc(unsafe { target.to_rust() }))
                        .collect::<Vec<_>>(),
                )
            });
            slots.fill_attr(BuiltinAttr::PublicDeps, || {
                heap.alloc(
                    cxx_target
                        .public_deps()
                        .iter()
                        // Safety: Builder resolves `public_deps` before rule evaluation.
                        .map(|target| heap.alloc(unsafe { target.to_rust() }))
                        .collect::<Vec<_>>(),
                )
            });
            slots.fill_attr(BuiltinAttr::PublicConfigs, || {
                alloc_configs(
                    crate::bridge::target_public_configs(cxx_target),
                    cxx_target.direct_public_configs_size(),
                )
            });
        }
        if let Some(configs) = self.configs() {
            slots.fill_attr(BuiltinAttr::Configs, || {
                alloc_configs(
                    configs,
                    self.as_target()
                        .map_or_else(|| configs.len(), |t| t.direct_configs_size()),
                )
            });
        }
        if let Some(config_values) = self.get_own_config_values() {
            let mut string_list_field = |attr, field: &cxx::CxxVector<cxx::CxxString>| {
                slots.fill_attr(attr, || {
                    heap.alloc(
                        field
                            .iter()
                            .map(|s| {
                                heap.alloc(s.to_str().expect("GN config value must be valid UTF-8"))
                            })
                            .collect::<Vec<_>>(),
                    )
                });
            };
            string_list_field(BuiltinAttr::Arflags, config_values.arflags());
            string_list_field(BuiltinAttr::Asmflags, config_values.asmflags());
            string_list_field(BuiltinAttr::Cflags, config_values.cflags());
            string_list_field(BuiltinAttr::CflagsC, config_values.cflags_c());
            string_list_field(BuiltinAttr::CflagsCc, config_values.cflags_cc());
            string_list_field(BuiltinAttr::CflagsObjc, config_values.cflags_objc());
            string_list_field(BuiltinAttr::CflagsObjcc, config_values.cflags_objcc());
            string_list_field(BuiltinAttr::Defines, config_values.defines());
            string_list_field(BuiltinAttr::Frameworks, config_values.frameworks());
            string_list_field(BuiltinAttr::WeakFrameworks, config_values.weak_frameworks());
            string_list_field(BuiltinAttr::WeakLibraries, config_values.weak_libraries());
            string_list_field(BuiltinAttr::Ldflags, config_values.ldflags());
            string_list_field(BuiltinAttr::Rustflags, config_values.rustflags());
            string_list_field(BuiltinAttr::Rustenv, config_values.rustenv());
            string_list_field(BuiltinAttr::Swiftflags, config_values.swiftflags());
        }
        slots.finish()
    }

    fn has_provider(&self, id: &providers::ProviderType<'_>) -> bool {
        self.evaluated().by_ref(|e| e.providers.contains(id))
    }
}

impl attr::TargetAttrExt for TargetRef {
    fn attrs(&self) -> &[attr::Attr] {
        self.attrs.as_slice()
    }

    fn deps(&self) -> impl Iterator<Item = Self> + '_ {
        self.0
            .starlark_deps()
            .iter()
            // Safety: Builder resolves `starlark_deps` before rule evaluation.
            .map(|pair| unsafe { pair.to_rust() })
    }
}

struct BuiltinSlots<'v> {
    output_type: types::OutputType,
    attrs: Vec<Value<'v>>,
    files: Vec<Value<'v>>,
    attr_count: usize,
    file_count: usize,
}

impl<'v> BuiltinSlots<'v> {
    fn new(output_type: types::OutputType) -> Self {
        Self {
            output_type,
            attrs: vec![Value::new_none(); output_type.attrs_len()],
            files: vec![Value::new_none(); output_type.files_len()],
            attr_count: 0,
            file_count: 0,
        }
    }

    fn fill_attr(&mut self, attr: BuiltinAttr, f: impl FnOnce() -> Value<'v>) {
        debug_assert!(!attr.has_files());
        if let Some(idx) = self.output_type.slot(attr) {
            debug_assert!(
                self.attrs[idx].is_none(),
                "duplicate built-in attr {attr:?}"
            );
            self.attr_count += 1;
            self.attrs[idx] = f();
        }
    }

    fn fill_files(&mut self, attr: BuiltinAttr, f: impl FnOnce() -> Value<'v>) {
        debug_assert!(attr.has_files());
        if let Some(idx) = self.output_type.slot(attr) {
            debug_assert!(
                self.files[idx].is_none(),
                "duplicate built-in attr {attr:?}"
            );
            self.file_count += 1;
            self.files[idx] = f();
        }
    }

    fn finish(self) -> (Vec<Value<'v>>, Vec<Value<'v>>) {
        debug_assert_eq!(self.attr_count, self.attrs.len());
        debug_assert_eq!(self.file_count, self.files.len());
        (self.attrs, self.files)
    }
}

impl crate::bridge::LabelItemPair {
    /// Returns the resolved item as a `TargetRef`.
    ///
    /// # Safety
    /// Must only be called after `Builder` has resolved this dependency so
    /// `self.ptr` is non-null.
    pub(crate) unsafe fn to_rust(&self) -> TargetRef {
        // Safety: Caller guarantees this pair is resolved (`ptr` is non-null).
        TargetRef(unsafe { crate::bridge::label_item_pair_item(self) })
    }
}

impl crate::bridge::LabelTargetPair {
    /// Returns the resolved target as a `TargetRef`.
    ///
    /// # Safety
    /// Must only be called after `Builder` has resolved this dependency so
    /// `self.ptr` is non-null.
    pub(crate) unsafe fn to_rust(&self) -> TargetRef {
        // Safety: Caller guarantees this pair is resolved (`ptr` is non-null).
        TargetRef(unsafe { crate::bridge::label_target_pair_item(self) })
    }
}

impl crate::bridge::LabelConfigPair {
    /// Returns the resolved config as a `TargetRef`.
    ///
    /// # Safety
    /// Must only be called after `Builder` has resolved this config so
    /// `self.ptr` is non-null.
    pub(crate) unsafe fn to_rust(&self) -> TargetRef {
        // Safety: Caller guarantees this pair is resolved (`ptr` is non-null).
        TargetRef(unsafe { crate::bridge::label_config_pair_item(self) })
    }
}
