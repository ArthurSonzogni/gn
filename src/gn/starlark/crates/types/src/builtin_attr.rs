// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use strum::{EnumCount, EnumIter, EnumString, IntoEnumIterator as _, IntoStaticStr, VariantArray};

use crate::OutputType;

/// Built-in GN target attributes (excluding `testonly` and `visibility`, which
/// are reserved for all rules).
///
/// Each `BuiltinAttr` populates *one of* `ctx.attr.*`, `ctx.files.*`, or
/// (eventually) `ctx.file.*` to avoid duplicating values across records. Unlike
/// custom rule attributes—where `ctx.attr.foo` holds labels/targets and
/// `ctx.files.foo` holds their files, built-in GN file attributes don't accept
/// arbitrary target labels, so they only populate `ctx.files`.
#[repr(u8)]
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Hash,
    EnumCount,
    EnumIter,
    EnumString,
    IntoStaticStr,
    VariantArray,
)]
#[strum(serialize_all = "snake_case")]
pub enum BuiltinAttr {
    AliasedDeps,
    AllDependentConfigs,
    AllowCircularIncludesFrom,
    Arflags,
    Args,
    Asmflags,
    AssertNoDeps,
    BridgeHeader,
    BundleContentsDir,
    BundleDepsFilter,
    BundleExecutableDir,
    BundleResourcesDir,
    BundleRootDir,
    CAdditionalOutputs,
    Cflags,
    CflagsC,
    CflagsCc,
    CflagsObjc,
    CflagsObjcc,
    CheckIncludes,
    CheckIncludesStrict,
    CollectValidationsMetadata,
    CompleteStaticLib,
    Configs,
    Contents,
    CrateName,
    CrateRoot,
    CrateType,
    Data,
    DataDeps,
    DataKeys,
    Datadeps,
    Defines,
    Depfile,
    Deps,
    Externs,
    FrameworkDirs,
    Frameworks,
    Friend,
    GenDeps,
    GenerateModulemap,
    IncludeDirs,
    Inputs,
    Ldflags,
    LibDirs,
    Libs,
    Metadata,
    Mnemonic,
    ModuleName,
    OutputConversion,
    OutputDir,
    OutputExtension,
    OutputName,
    OutputPrefixOverride,
    Outputs,
    PartialInfoPlist,
    Pool,
    PostProcessingArgs,
    PostProcessingManifest,
    PostProcessingOutputs,
    PostProcessingScript,
    PostProcessingSources,
    PrecompiledHeader,
    PrecompiledSource,
    ProductType,
    Public,
    PublicConfigs,
    PublicDeps,
    PublicInputs,
    Rebase,
    ResponseFileContents,
    Rustenv,
    Rustflags,
    Script,
    Sources,
    Swiftflags,
    Transparent,
    Validations,
    WalkKeys,
    WeakFrameworks,
    WeakLibraries,
    WriteRuntimeDeps,
    XcassetCompilerFlags,
    XcodeExtraAttributes,
    XcodeTestApplicationName,
}

impl BuiltinAttr {
    /// Returns `true` if this attribute is exposed on `ctx.files` instead of `ctx.attr`.
    pub const fn has_files(self) -> bool {
        matches!(
            self,
            Self::Sources
                | Self::Public
                | Self::Inputs
                | Self::Data
                | Self::Outputs
                | Self::PublicInputs
        )
    }
}

impl OutputType {
    const SLOT_TABLES: (
        [[Option<u8>; BuiltinAttr::COUNT]; Self::TABLE_SIZE],
        [usize; Self::TABLE_SIZE],
        [usize; Self::TABLE_SIZE],
    ) = {
        // slots[output_type as u8][attr as u8] => Option<Slot number in ctx.files or ctx.attr>
        let mut slots = [[None; BuiltinAttr::COUNT]; Self::TABLE_SIZE];
        // attrs_len[output_type as u8] => Number of slots required for ctx.attr
        let mut attrs_len = [0usize; Self::TABLE_SIZE];
        // files_len[output_type as u8] => Number of slots required for ctx.files
        let mut files_len = [0usize; Self::TABLE_SIZE];
        let mut ot_i = 0usize;
        while ot_i < Self::VARIANTS.len() {
            let ot = Self::VARIANTS[ot_i];
            let mut attr_count = 0usize;
            let mut files_count = 0usize;
            let mut attr_i = 0usize;
            while attr_i < BuiltinAttr::VARIANTS.len() {
                let attr = BuiltinAttr::VARIANTS[attr_i];
                if ot.supports_attr(attr) {
                    if attr.has_files() {
                        slots[ot as usize][attr as usize] = Some(files_count as u8);
                        files_count += 1;
                    } else {
                        slots[ot as usize][attr as usize] = Some(attr_count as u8);
                        attr_count += 1;
                    }
                }
                attr_i += 1;
            }
            attrs_len[ot as usize] = attr_count;
            files_len[ot as usize] = files_count;
            ot_i += 1;
        }
        (slots, attrs_len, files_len)
    };
    // table[Self::MAX] must be valid
    const TABLE_SIZE: usize = Self::MAX as usize + 1;

    /// Returns `true` if `attr` is exposed on `ctx` for this output type.
    const fn supports_attr(self, attr: BuiltinAttr) -> bool {
        match (self, attr) {
            // TargetGenerator attributes.
            (
                Self::Group
                | Self::Executable
                | Self::SharedLibrary
                | Self::LoadableModule
                | Self::StaticLibrary
                | Self::SourceSet
                | Self::Copy
                | Self::Action
                | Self::ActionForeach
                | Self::BundleData
                | Self::CreateBundle
                | Self::GeneratedFile
                | Self::RustLibrary
                | Self::RustProcMacro,
                BuiltinAttr::Deps | BuiltinAttr::PublicConfigs | BuiltinAttr::PublicDeps,
            ) => true,
            // ActionTargetGenerator attributes.
            (Self::Action | Self::ActionForeach, BuiltinAttr::Configs | BuiltinAttr::Sources) => {
                true
            },
            // BinaryTargetGenerator attributes.
            (
                Self::Executable
                | Self::SharedLibrary
                | Self::LoadableModule
                | Self::StaticLibrary
                | Self::SourceSet
                | Self::RustLibrary
                | Self::RustProcMacro,
                BuiltinAttr::Configs | BuiltinAttr::Public | BuiltinAttr::Sources,
            ) => true,
            // BundleDataTargetGenerator attributes.
            (Self::BundleData, BuiltinAttr::Sources) => true,
            // Config attributes.
            (Self::Config, BuiltinAttr::Configs) => true,
            // ConfigValuesGenerator attributes.
            (
                Self::Executable
                | Self::SharedLibrary
                | Self::LoadableModule
                | Self::StaticLibrary
                | Self::SourceSet
                | Self::Action
                | Self::ActionForeach
                | Self::RustLibrary
                | Self::RustProcMacro
                | Self::Config,
                BuiltinAttr::Arflags
                | BuiltinAttr::Asmflags
                | BuiltinAttr::Cflags
                | BuiltinAttr::CflagsC
                | BuiltinAttr::CflagsCc
                | BuiltinAttr::CflagsObjc
                | BuiltinAttr::CflagsObjcc
                | BuiltinAttr::Defines
                | BuiltinAttr::Frameworks
                | BuiltinAttr::WeakFrameworks
                | BuiltinAttr::WeakLibraries
                | BuiltinAttr::Ldflags
                | BuiltinAttr::Rustflags
                | BuiltinAttr::Rustenv
                | BuiltinAttr::Swiftflags,
            ) => true,
            // CopyTargetGenerator attributes.
            (Self::Copy, BuiltinAttr::Sources) => true,
            _ => false,
        }
    }

    /// Returns an iterator over the built-in slots for this output type.
    pub fn attrs(self) -> impl Iterator<Item = BuiltinAttr> {
        BuiltinAttr::iter().filter(move |&attr| self.supports_attr(attr))
    }

    /// Returns the slot index of `attr` in `ctx.files` (if `attr.has_files()`)
    /// or `ctx.attr` (otherwise) for this output type.
    pub const fn slot(self, attr: BuiltinAttr) -> Option<usize> {
        match Self::SLOT_TABLES.0[self as usize][attr as usize] {
            Some(i) => Some(i as usize),
            None => None,
        }
    }

    /// Returns the number of built-in attributes on `ctx.attr`.
    pub const fn attrs_len(self) -> usize {
        Self::SLOT_TABLES.1[self as usize]
    }

    /// Returns the number of built-in attributes on `ctx.files`.
    pub const fn files_len(self) -> usize {
        Self::SLOT_TABLES.2[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_has_capabilities() {
        assert!(OutputType::Executable.slot(BuiltinAttr::Deps).is_some());
        assert!(OutputType::Copy.slot(BuiltinAttr::Cflags).is_none());

        for &output_type in OutputType::VARIANTS {
            let attr_only: Vec<_> = output_type.attrs().filter(|a| !a.has_files()).collect();
            assert_eq!(attr_only.len(), output_type.attrs_len(), "{output_type}");
            for (i, attr) in attr_only.into_iter().enumerate() {
                assert_eq!(output_type.slot(attr), Some(i), "{output_type}.{attr:?}");
            }

            let files_attrs: Vec<_> = output_type.attrs().filter(|a| a.has_files()).collect();
            assert_eq!(files_attrs.len(), output_type.files_len(), "{output_type}");
            for (i, attr) in files_attrs.into_iter().enumerate() {
                assert_eq!(output_type.slot(attr), Some(i), "{output_type}.{attr:?}");
            }
        }
    }

    #[test]
    fn test_supports_attr() {
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::Configs));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::Deps));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::PublicConfigs));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::PublicDeps));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::Sources));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::Public));
        assert!(OutputType::Executable.supports_attr(BuiltinAttr::Cflags));
        assert!(!OutputType::Executable.supports_attr(BuiltinAttr::Datadeps));
        assert!(OutputType::Executable.slot(BuiltinAttr::Datadeps).is_none());

        assert!(OutputType::Action.supports_attr(BuiltinAttr::Configs));
        assert!(OutputType::Action.supports_attr(BuiltinAttr::PublicConfigs));

        assert!(OutputType::Config.supports_attr(BuiltinAttr::Configs));
        assert!(!OutputType::Config.supports_attr(BuiltinAttr::PublicConfigs));

        assert!(!OutputType::Group.supports_attr(BuiltinAttr::Configs));
        assert!(OutputType::Group.supports_attr(BuiltinAttr::Deps));
        assert!(OutputType::Group.supports_attr(BuiltinAttr::PublicConfigs));
        assert!(!OutputType::Group.supports_attr(BuiltinAttr::Public));
        assert!(!OutputType::Group.supports_attr(BuiltinAttr::Cflags));

        assert!(!OutputType::Copy.supports_attr(BuiltinAttr::Configs));
        assert!(OutputType::Copy.supports_attr(BuiltinAttr::PublicConfigs));
        assert!(OutputType::Copy.supports_attr(BuiltinAttr::Sources));
        assert!(!OutputType::Copy.supports_attr(BuiltinAttr::Public));

        assert!(OutputType::RustLibrary.supports_attr(BuiltinAttr::Sources));
        assert!(OutputType::RustLibrary.supports_attr(BuiltinAttr::Public));
    }
}
