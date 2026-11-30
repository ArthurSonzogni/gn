// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
};

use attr::Session;
use types::{Label, LabelRef, PackageRef, TargetRef as _, util::extend_lifetime};

use crate::{FakeTarget, FakeTargetRef};

/// A fake implementation of the `Session` trait for testing.
pub struct FakeSession {
    /// The preconfigured default toolchain label.
    pub default_toolchain: Label,
    /// A set of fake targets populated for testing.
    pub targets: RwLock<HashSet<FakeTargetRef>>,
    /// Builtin rules registered for the session.
    builtin_rules: Vec<&'static rule::Rule<'static, crate::FakeEvalContext>>,
    /// The module associated with the default rules.
    /// Never used, just an RAII guard for builtin_rules.
    _module: starlark::environment::FrozenModule,
}

impl FakeSession {
    /// Creates a new `FakeSession` instance with empty targets and a
    /// preconfigured default toolchain.
    pub fn new() -> Arc<Self> {
        let module = rule::register_builtin_rules::<crate::FakeEvalContext>();
        Arc::new(Self {
            default_toolchain: Label::new(
                PackageRef::root().to_owned(),
                "default_toolchain".to_owned(),
            ),
            targets: RwLock::new(HashSet::new()),
            // Safety: The module lives as long as the session lasts, which is as long as the test
            // lasts, which is 'static.
            builtin_rules: rule::extract_builtin_rules(unsafe { extend_lifetime(&module) }),
            _module: module,
        })
    }

    /// Helper to insert a target.
    pub fn insert_target(&self, target: FakeTarget) -> FakeTargetRef {
        let target_ref = FakeTargetRef::new(target);
        let mut targets = self.targets.write().unwrap();
        assert!(
            targets.insert(target_ref.clone()),
            "Inserting an already existing target into the map"
        );
        target_ref
    }

    /// Returns the default rule used for testing.
    pub fn default_rule(&self) -> &'static rule::Rule<'static, crate::FakeEvalContext> {
        self.builtin_rules[types::OutputType::SourceSet as usize]
    }

    /// Helper to insert an empty target.
    pub fn insert_empty_target(
        self: &Arc<Self>,
        package: &PackageRef,
        name: &str,
    ) -> FakeTargetRef {
        self.insert_target(FakeTarget::empty(self, package, name))
    }

    /// Look up a target by its label and current toolchain.
    pub fn get_target(
        &self,
        label: LabelRef<'_>,
        current_toolchain: LabelRef<'_>,
    ) -> FakeTargetRef {
        let targets = self.targets.read().unwrap();
        if let Some(target) = targets
            .iter()
            .find(|target| target.label() == label && target.toolchain() == current_toolchain)
        {
            target.clone()
        } else {
            panic!(
                "get_target failed to find label: {label:?}, toolchain: {current_toolchain:?}. Available targets: {targets:?}"
            );
        }
    }
}

impl Session for FakeSession {
    type TargetRef = FakeTargetRef;

    fn run_builtin_rule<'v>(
        &self,
        heap: &starlark::values::Heap<'v>,
        _target: &Self::TargetRef,
        _state: &mut types::CtxState<Self::TargetRef>,
    ) -> starlark::values::Value<'v> {
        heap.alloc(Vec::<starlark::values::Value<'v>>::new())
    }
}
