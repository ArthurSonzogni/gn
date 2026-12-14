// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use types::{Label, OutputType};

/// Errors returned by the GN Starlark rule system.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Rule must be assigned to a global variable to be used")]
    RuleMustBeNamed,
    #[error("Missing named-only parameter `{param}` for call to `{rule}`")]
    MissingParameter { param: String, rule: String },
    // Omitting backticks around `{rule}` matches starlark-rs's FunctionError::ExtraNamedArg.
    #[error("Found `{}` extra named parameter(s) for call to {rule}", params.join("` `"))]
    ExtraParameters { params: Vec<String>, rule: String },
    #[error("Invalid attribute `{name}` for call to `{rule}`: {error}")]
    InvalidAttribute {
        name: String,
        rule: String,
        error: String,
    },
    #[error("Parent must be a rule")]
    ParentMustBeARule,
    #[error("Rule '{0}' cannot be used as a parent rule")]
    InvalidParentRule(OutputType),
    #[error("Attribute '{0}' is reserved")]
    ReservedAttribute(String),
    #[error("Rule does not have a parent rule")]
    NoParentRule,
    #[error(
        "The '{0}' object is ephemeral and cannot be stored in providers or other long-lived \
         structures."
    )]
    ObjectUnfreezable(&'static str),
    #[error("ctx.actions.run: outputs cannot be empty")]
    OutputsCannotBeEmpty,
    #[error(
        "mnemonic must be an uppercase letter followed by uppercase letters or digits. Got '{0}'"
    )]
    InvalidMnemonic(String),
    #[error("Rule '{rule}' on target '{target}' did not return declared provider: {provider}")]
    MissingProvider {
        rule: String,
        target: Label,
        provider: String,
    },
}

impl From<Error> for starlark::Error {
    fn from(err: Error) -> Self {
        Self::new_other(err)
    }
}

impl From<Error> for starlark::values::FreezeError {
    fn from(err: Error) -> Self {
        Self::new(err.to_string())
    }
}
