// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::{cell::RefCell, ptr::NonNull};

use allocative::Allocative;
use starlark::values::ProvidesStaticType;
use types::{CtxState, LabelRef, OutputType, PackageRef, PathResolver};

use crate::{Scope, TargetRef, errors::Error, target::Target};

enum EvalContextKind {
    BzlFile,
    Macro {
        scope: NonNull<Scope>,
        origin: crate::bridge::ParseNodePtr,
        err: NonNull<crate::bridge::Err>,
    },
    RuleImpl {
        state: RefCell<CtxState<TargetRef>>,
    },
}

#[derive(Allocative, ProvidesStaticType)]
pub struct EvalContext {
    #[allocative(skip)]
    session: &'static crate::session::Session,
    #[allocative(skip)]
    package: &'static PackageRef,
    #[allocative(skip)]
    kind: EvalContextKind,
}

impl EvalContext {
    /// Creates a new `EvalContext` for evaluating a .bzl file.
    pub fn new_bzl_file(
        session: &'static crate::session::Session,
        package: &'static PackageRef,
    ) -> Self {
        Self {
            session,
            package,
            kind: EvalContextKind::BzlFile,
        }
    }

    /// Creates a new `EvalContext` for macro evaluation within a GN scope.
    pub fn new_macro(
        session: &'static crate::session::Session,
        scope: NonNull<Scope>,
        origin: crate::bridge::ParseNodePtr,
        err: NonNull<crate::bridge::Err>,
    ) -> Self {
        // Safety: The Scope pointer is valid and non-null for the duration of macro
        // evaluation.
        let scope_ref = unsafe { scope.as_ref() };
        // Safety: Package paths in GN scopes are interned and valid for the build
        // session.
        let package: &'static types::PackageRef =
            unsafe { types::util::extend_lifetime(scope_ref.package()) };

        Self {
            session,
            package,
            kind: EvalContextKind::Macro { scope, origin, err },
        }
    }

    /// Creates a new `EvalContext` for rule implementation execution.
    pub fn new_rule_impl(session: &'static crate::session::Session, target: TargetRef) -> Self {
        Self {
            session,
            package: target.package(),
            kind: EvalContextKind::RuleImpl {
                state: RefCell::new(CtxState::new(target)),
            },
        }
    }
}

impl types::EvalContext for EvalContext {
    type Scope = crate::Scope;
    type Session = crate::session::Session;

    fn current_package(&self) -> &types::PackageRef {
        self.package
    }

    fn path_resolver(&self) -> &PathResolver {
        &self.session.path_resolver
    }

    fn session(&self) -> &Self::Session {
        self.session
    }

    fn current_toolchain(&self) -> LabelRef<'_> {
        match &self.kind {
            EvalContextKind::Macro { scope, .. } => {
                // Safety: The eval context is single-threaded, so we cannot have multiple
                // references at the same time.
                unsafe { scope.as_ref() }.settings().toolchain()
            },
            EvalContextKind::BzlFile => {
                unreachable!("There is no current file during bzl file evaluation")
            },
            EvalContextKind::RuleImpl { state, .. } => {
                let target = state.borrow().target;
                target.toolchain()
            },
        }
    }

    // EvalContext uses interior mutability to provide access to the mutable scope.
    #[allow(clippy::mut_from_ref)]
    fn require_macro(&self) -> starlark::Result<std::pin::Pin<&mut Self::Scope>> {
        match &self.kind {
            &EvalContextKind::Macro { mut scope, .. } => {
                // Safety: The eval context is single-threaded, so we cannot have multiple
                // references at the same time.
                Ok(unsafe { std::pin::Pin::new_unchecked(scope.as_mut()) })
            },
            _ => Err(Error::RequiresMacro.into()),
        }
    }

    fn require_bzl(&self) -> starlark::Result<()> {
        matches!(self.kind, EvalContextKind::BzlFile)
            .then_some(())
            .ok_or_else(|| Error::RequiresBzlFile.into())
    }

    fn require_rule_impl(&self) -> starlark::Result<&RefCell<CtxState<TargetRef>>> {
        match &self.kind {
            EvalContextKind::RuleImpl { state, .. } => Ok(state),
            _ => Err(Error::RequiresRuleImpl.into()),
        }
    }
}

impl attr::traits::EvalContextAttrExt for EvalContext {
    fn create_target(
        &self,
        target_type: Option<OutputType>,
        target_name: &str,
        scope: std::pin::Pin<&mut Scope>,
        rule: starlark::values::Value<'static>,
        attrs: Vec<attr::Attr>,
    ) -> starlark::Result<()> {
        let typed_rule =
            starlark::values::FrozenValueTyped::<'static, rule::Rule<'static, Self>>::new_err(
                rule,
            )?;
        let disallow = |t, reason| Err(Error::RuleCannotBeCalled(t, reason).into());
        let output_type = match target_type {
            None => "noop",
            // We technically *can* call many more rules from starlark.
            // But whether it's a good idea is another question, and adding to an
            // allowlist is much easier than removing what was previously allowed.
            Some(
                t @ (OutputType::Group
                | OutputType::Executable
                | OutputType::SharedLibrary
                | OutputType::StaticLibrary
                | OutputType::SourceSet
                | OutputType::RustLibrary
                | OutputType::RustProcMacro),
            ) => t.into(),
            Some(t @ OutputType::Copy) => {
                return disallow(
                    t,
                    "Use a custom starlark rule, but also consider whether you really need this. Providers mostly make this redundant",
                );
            },
            Some(t @ OutputType::Action) => {
                return disallow(t, "Use a custom starlark rule with ctx.actions.run instead");
            },
            Some(t @ OutputType::ActionForeach) => {
                return disallow(
                    t,
                    "Use a custom starlark rule calling ctx.actions.run per input instead",
                );
            },
            Some(t @ OutputType::GeneratedFile) => {
                return disallow(
                    t,
                    "Prefer creating a custom starlark rule that calls ctx.actions.write",
                );
            },
            Some(t @ (OutputType::CreateBundle | OutputType::BundleData)) => {
                return disallow(
                    t,
                    "Bundles are redundant in starlark. Use providers instead",
                );
            },
            Some(t @ OutputType::Config) => {
                // We will likely support this in the future. But this will require a different FFI
                // function, since GenerateTarget does not work on configs.
                return disallow(
                    t,
                    "Configs are not yet supported to be called from starlark",
                );
            },
            Some(other) => {
                return disallow(
                    other,
                    "Unclear what the use case is for calling this from starlark; if you want it, file a bug and describe your use case",
                );
            },
        };
        let (mut err_ptr, origin) = match &self.kind {
            EvalContextKind::Macro { err, origin, .. } => (*err, *origin),
            _ => return Err(Error::RequiresMacro.into()),
        };
        // Safety: err_ptr is valid and pinned for evaluation duration.
        let err_pin = unsafe { std::pin::Pin::new_unchecked(err_ptr.as_mut()) };
        let target_ptr =
            crate::bridge::create_target(scope, origin, target_name, output_type, err_pin);
        // Safety: err_ptr is valid for evaluation duration.
        unsafe { err_ptr.as_ref() }.into_result()?;
        let mut target_non_null =
            NonNull::new(target_ptr).expect("Target pointer is null but no error was set");
        // Safety: Target created in GN Scope item collector is heap-allocated, pinned,
        // and lives for session.
        let mut cxx = unsafe { std::pin::Pin::new_unchecked(target_non_null.as_mut()) };
        let current_toolchain = types::EvalContext::current_toolchain(self);
        for attr in &attrs {
            for (label, toolchain) in attr.dependencies(current_toolchain) {
                crate::bridge::register_dependency(
                    cxx.as_mut(),
                    label.package().as_str(),
                    label.name(),
                    toolchain.package().as_str(),
                    toolchain.name(),
                );
            }
        }
        // Safety: `create_target` was called with `init_rust = false`, leaving
        // `rust_target_storage_` uninitialized after already pushing the
        // `Target` into the scope's item collector. There must be no early
        // returns between `create_target()` and `std::ptr::write()`, or `~Item()` would drop
        // uninitialized storage.
        unsafe {
            std::ptr::write(
                cxx.as_mut().claim_rust_target_storage(),
                Target {
                    rule: typed_rule.as_ref(),
                    attrs,
                    evaluated: Default::default(),
                },
            );
        }
        Ok(())
    }
}

rule::impl_ctx_methods!(EvalContext);
