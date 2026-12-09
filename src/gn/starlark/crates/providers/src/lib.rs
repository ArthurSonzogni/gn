// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

pub mod builtins;
pub(crate) mod errors;
pub mod file_target;
pub mod globals;
pub mod provider_instance;
pub mod provider_type;
pub mod providers;

pub use builtins::{BuiltinProviders, builtin_providers_module};
pub(crate) use errors::Error;
pub use file_target::FileTarget;
pub use globals::register_providers;
pub use provider_instance::ProviderInstance;
pub use provider_type::ProviderType;
pub use providers::Providers;
pub use types::ProviderId;

/// A [`types::TargetRef`] whose `ProviderType` is [`ProviderType`].
pub trait TargetRef: for<'v> types::TargetRef<ProviderType<'v> = ProviderType<'v>> {}

impl<T: for<'v> types::TargetRef<ProviderType<'v> = ProviderType<'v>>> TargetRef for T {}
