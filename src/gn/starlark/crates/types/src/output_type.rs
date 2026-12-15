// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use allocative::Allocative;
use strum::{Display, EnumIter, EnumString, IntoStaticStr, VariantArray};

#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    EnumString,
    Display,
    IntoStaticStr,
    VariantArray,
    Allocative,
)]
#[strum(serialize_all = "snake_case")]
/// Built-in GN rule / item output type.
///
/// Target variants match `Target::OutputType` in `target.h`;
/// `Config`, `Pool`, and `Toolchain` are Starlark-side extensions for
/// non-target `Item`s.
pub enum OutputType {
    // NOOP = 0
    Group = 1,
    Executable,
    SharedLibrary,
    LoadableModule,
    StaticLibrary,
    SourceSet,
    Copy,
    Action,
    ActionForeach,
    BundleData,
    CreateBundle,
    GeneratedFile,
    RustLibrary,
    RustProcMacro,

    // Non-target GN `Item` types (not in `Target::OutputType`).
    Config,
    Pool,
    Toolchain,
}

impl OutputType {
    pub(crate) const MAX: u8 = Self::Toolchain as u8;

    /// Converts a u8 discriminant from GN C++ Target::OutputType to
    /// `Option<OutputType>`.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => None,
            // Safety: OutputType is #[repr(u8)] and contiguous for discriminants 1..=Self::MAX.
            1..=Self::MAX => Some(unsafe { std::mem::transmute::<u8, Self>(value) }),
            _ => panic!("Invalid output type: {value}"),
        }
    }

    /// Returns `true` if rules of this output type can be inherited
    /// via `rule(parent = ...)`.
    pub const fn can_be_parent(self) -> bool {
        matches!(
            self,
            Self::Executable
                | Self::SharedLibrary
                | Self::StaticLibrary
                | Self::SourceSet
                | Self::RustLibrary
                | Self::RustProcMacro
                | Self::Config
        )
    }
}

impl From<OutputType> for usize {
    fn from(value: OutputType) -> Self {
        value as Self
    }
}
