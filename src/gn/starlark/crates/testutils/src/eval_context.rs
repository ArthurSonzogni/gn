// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
use std::{
    cell::{RefCell, UnsafeCell},
    collections::HashMap,
    sync::Arc,
};

use attr::{Attr, EvalContext as AttrEvalContext, EvalContextAttrExt};
use starlark::{
    Result,
    values::{FrozenValueTyped, Heap, ProvidesStaticType, Value},
};
use types::{
    CtxState, Label, LabelRef, OutputType, Package, PackageRef, PathResolver, Scope, Session,
    TargetRef as _,
};

use crate::{FakeSession, FakeTarget, FakeTargetRef};

#[derive(Clone, Default, Debug)]
pub struct FakeScope(HashMap<String, Value<'static>>);

impl Scope for FakeScope {
    type Owned = Box<Self>;

    fn copy_with<'a, 'v>(
        self: std::pin::Pin<&mut Self>,
        kv: impl Iterator<Item = (&'a str, Value<'v>)>,
    ) -> Result<Self::Owned> {
        let mut values = self.0.clone();
        for (k, v) in kv {
            // Safety: Transmuting 'v to 'static is safe because this mock scope
            // is only used in tests, where the Starlark heap outlives the evaluation
            // context.
            let static_val = unsafe { std::mem::transmute::<Value<'v>, Value<'static>>(v) };
            values.insert(k.to_owned(), static_val);
        }
        Ok(Box::new(Self(values)))
    }

    fn as_pin_mut(owned: &mut Self::Owned) -> std::pin::Pin<&mut Self> {
        std::pin::Pin::new(owned.as_mut())
    }

    fn get<'v>(self: std::pin::Pin<&mut Self>, key: &str, _heap: &Heap<'v>) -> Option<Value<'v>> {
        self.0.get(key).map(|v| {
            // Safety: Shortening the lifetime is always safe.
            unsafe { std::mem::transmute::<Value<'static>, Value<'v>>(*v) }
        })
    }

    fn unused_vars(&self) -> Vec<String> {
        Vec::new()
    }
}

/// A simple implementation of the evaluation context used in Starlark unit
/// tests.
#[derive(allocative::Allocative)]
pub struct FakeEvalContext {
    /// The current package being processed.
    pub package: Package,
    /// The current toolchain.
    pub current_toolchain: Label,
    /// The fake starlark session.
    #[allocative(skip)]
    pub session: Arc<FakeSession>,
    /// The fake path resolver.
    #[allocative(skip)]
    pub path_resolver: PathResolver,
    /// The fake rule state.
    #[allocative(skip)]
    pub rule_state: RefCell<CtxState<FakeTargetRef>>,
    /// The fake scope.
    #[allocative(skip)]
    pub scope: UnsafeCell<FakeScope>,
}

// Safety: FakeEvalContext is 'static and has no lifetime parameters.
unsafe impl<'v> ProvidesStaticType<'v> for FakeEvalContext {
    type StaticType = Self;
}

impl FakeEvalContext {
    /// Creates a new eval context for a given session.
    pub fn default_rule_impl(session: Arc<FakeSession>) -> Self {
        let target = FakeTargetRef::new(FakeTarget::empty(&session, PackageRef::root(), "default"));
        Self::rule_impl(session, target)
    }

    /// Creates a new `FakeEvalContext` for a given package name.
    pub fn new(package: &PackageRef, name: &str) -> Self {
        let session = FakeSession::new();
        let dummy_target = session.insert_empty_target(package, name);
        Self::rule_impl(session, dummy_target)
    }

    pub fn rule_impl(session: Arc<FakeSession>, target: FakeTargetRef) -> Self {
        Self {
            package: target.label().package().to_owned(),
            current_toolchain: target.toolchain().to_owned(),
            session,
            path_resolver: PathResolver::new_for_testing(),
            rule_state: RefCell::new(CtxState::new(target)),
            scope: FakeScope::default().into(),
        }
    }
}

impl AttrEvalContext for FakeEvalContext {
    type Scope = FakeScope;
    type Session = FakeSession;

    fn session(&self) -> &Self::Session {
        &self.session
    }

    fn current_package(&self) -> &PackageRef {
        &self.package
    }

    fn path_resolver(&self) -> &PathResolver {
        &self.path_resolver
    }

    fn current_toolchain(&self) -> LabelRef<'_> {
        self.current_toolchain.as_ref()
    }

    #[allow(clippy::mut_from_ref)]
    fn require_macro(&self) -> Result<std::pin::Pin<&mut FakeScope>> {
        // Safety: The Scope pointer is non-null and valid during macro evaluation.
        Ok(std::pin::Pin::new(unsafe { &mut (*self.scope.get()) }))
    }

    fn require_bzl(&self) -> Result<()> {
        Ok(())
    }

    fn require_rule_impl(
        &self,
    ) -> Result<&RefCell<CtxState<<Self::Session as Session>::TargetRef>>> {
        Ok(&self.rule_state)
    }
}

impl EvalContextAttrExt for FakeEvalContext {
    fn create_target(
        &self,
        target_type: Option<OutputType>,
        target_name: &str,
        scope: std::pin::Pin<&mut FakeScope>,
        rule: Value<'static>,
        attrs: Vec<Attr>,
    ) -> Result<()> {
        let typed = FrozenValueTyped::<'static, rule::Rule<'static, Self>>::new_err(rule)?;
        let toolchain = self.current_toolchain().to_owned();
        let dependencies = attrs
            .iter()
            .flat_map(|attr| attr.dependencies(toolchain.as_ref()))
            .map(|(dep_label, dep_toolchain)| (dep_label.to_owned(), dep_toolchain.to_owned()))
            .collect();
        self.session.insert_target(FakeTarget {
            dependencies,
            toolchain,
            output_type: target_type,
            rule: typed.as_ref(),
            cxx_attrs: scope.0.clone(),
            attrs,
            ..FakeTarget::empty(&self.session, &self.package, target_name)
        });
        Ok(())
    }
}

rule::impl_ctx_methods!(FakeEvalContext);
