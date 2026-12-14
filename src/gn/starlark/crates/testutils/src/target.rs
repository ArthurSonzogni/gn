// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::{
    collections::{HashMap, HashSet},
    ops::Deref,
    sync::{Arc, OnceLock, Weak},
};

use allocative::Allocative;
use attr::Attr;
use starlark::{
    starlark_simple_value,
    values::{Heap, OwnedFrozen, ProvidesStaticType, StarlarkValue, Value, ValueTyped},
};
use starlark_derive::{NoSerialize, starlark_value};
use types::{
    File, IPromiseToImplementStarlarkEqAndHash, Label, LabelRef, OutputType, PackageRef, TargetRef,
};

use crate::FakeEvalContext;

/// A fake target struct for testing.
#[derive(Allocative, Debug)]
pub struct FakeTarget {
    pub label: Label,
    pub toolchain: Label,
    /// A list of fake files returned as outputs of the target.
    pub outputs: Vec<File>,
    /// A list of attributes.
    pub attrs: Vec<Attr>,
    pub output_type: Option<OutputType>,
    pub rule: &'static rule::Rule<'static, FakeEvalContext>,
    #[allocative(skip)]
    pub cxx_attrs: HashMap<String, Value<'static>>,
    /// Registered target dependencies.
    #[allocative(skip)]
    pub dependencies: HashSet<(Label, Label)>,
    /// Weak reference back to the owning session for lazy dependency resolution.
    #[allocative(skip)]
    pub session: Weak<crate::FakeSession>,
    /// Cached rule evaluation result containing returned providers.
    #[allocative(skip)]
    pub evaluated: OnceLock<OwnedFrozen<ValueTyped<'static, rule::EvaluatedTarget<'static>>>>,
}

impl FakeTarget {
    /// Creates an empty `FakeTarget` with the session's default toolchain and rule.
    pub fn empty(session: &Arc<crate::FakeSession>, package: &PackageRef, name: &str) -> Self {
        Self {
            label: LabelRef::new(package, name).to_owned(),
            toolchain: session.default_toolchain.clone(),
            outputs: Default::default(),
            attrs: Default::default(),
            output_type: Default::default(),
            rule: session.default_rule(),
            cxx_attrs: Default::default(),
            dependencies: Default::default(),
            session: Arc::downgrade(session),
            evaluated: Default::default(),
        }
    }
}

impl PartialEq for FakeTarget {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label
            && self.toolchain == other.toolchain
            && self.outputs == other.outputs
            && self.attrs == other.attrs
            && self.output_type == other.output_type
            && std::ptr::eq(self.rule, other.rule)
            && self.cxx_attrs.len() == other.cxx_attrs.len()
            && self.cxx_attrs.iter().all(|(k, v)| {
                other
                    .cxx_attrs
                    .get(k)
                    .is_some_and(|ov| v.equals(*ov).unwrap_or(false))
            })
            && self.dependencies == other.dependencies
    }
}

impl Eq for FakeTarget {}

/// A reference to a fake target.
#[derive(Debug, ProvidesStaticType, NoSerialize, Allocative, Clone)]
pub struct FakeTargetRef(#[allocative(skip)] Arc<FakeTarget>);

impl FakeTargetRef {
    /// Creates a new `FakeTargetRef` containing the given `FakeTarget`.
    pub fn new(target: FakeTarget) -> Self {
        Self(Arc::new(target))
    }

    /// Returns a shared reference to the underlying target.
    pub fn get(&self) -> &FakeTarget {
        &self.0
    }
}

impl PartialEq for FakeTargetRef {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && self.toolchain == other.toolchain
    }
}
impl Eq for FakeTargetRef {}

impl std::hash::Hash for FakeTargetRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.label.hash(state);
        self.toolchain.hash(state);
    }
}

starlark_simple_value!(FakeTargetRef);

impl std::fmt::Display for FakeTargetRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FakeTargetRef({})", self.label)
    }
}

impl IPromiseToImplementStarlarkEqAndHash for FakeTargetRef {}

#[starlark_value(type = "Target")]
impl<'v> StarlarkValue<'v> for FakeTargetRef {
    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        if let Some(other) = other.downcast_ref::<Self>() {
            Ok(self == other)
        } else {
            Ok(false)
        }
    }

    fn write_hash(
        &self,
        hasher: &mut starlark::collections::StarlarkHasher,
    ) -> starlark::Result<()> {
        use std::hash::Hash as _;
        self.hash(hasher);
        Ok(())
    }
}

impl Deref for FakeTargetRef {
    type Target = FakeTarget;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TargetRef for FakeTargetRef {
    type ProviderType<'v> = providers::ProviderType<'v>;
    type Rule = rule::Rule<'static, FakeEvalContext>;

    fn label(&self) -> LabelRef<'_> {
        self.get().label.as_ref()
    }

    fn toolchain(&self) -> LabelRef<'_> {
        self.get().toolchain.as_ref()
    }

    fn rule(&self) -> &'static Self::Rule {
        self.get().rule
    }

    fn output_type(&self) -> Option<OutputType> {
        self.get().output_type
    }

    fn outputs(&self) -> Vec<File> {
        self.get().outputs.clone()
    }

    fn is_default_toolchain(&self) -> bool {
        true
    }

    fn builtin_attrs<'v>(&self, _heap: &Heap<'v>) -> (Vec<Value<'v>>, Vec<Value<'v>>) {
        self.get()
            .output_type
            .map(|ot| {
                (
                    vec![Value::new_none(); ot.attrs_len()],
                    vec![Value::new_none(); ot.files_len()],
                )
            })
            .unwrap_or_default()
    }

    fn has_provider(&self, id: &providers::ProviderType<'_>) -> bool {
        self.get()
            .evaluated
            .get()
            .is_some_and(|evaluated| evaluated.by_ref(|e| e.providers.contains(id)))
    }
}

impl attr::TargetAttrExt for FakeTargetRef {
    fn attrs(&self) -> &[Attr] {
        &self.get().attrs
    }

    fn deps(&self) -> impl Iterator<Item = Self> + '_ {
        let session = self
            .get()
            .session
            .upgrade()
            .expect("FakeSession dropped before FakeTargetRef::deps");
        self.get()
            .attrs
            .iter()
            .flat_map(|attr| attr.dependencies(self.toolchain()))
            .map(move |(label, toolchain)| session.get_target(label, toolchain))
    }
}
