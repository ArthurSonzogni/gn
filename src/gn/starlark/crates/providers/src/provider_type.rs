// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::{
    fmt,
    fmt::{Debug, Display},
    sync::OnceLock,
};

use allocative::Allocative;
use starlark::{
    any::ProvidesStaticType,
    collections::{SmallMap, StarlarkHasher},
    eval::{Arguments, Evaluator, ParametersSpec, ParametersSpecParam},
    starlark_complex_value,
    values::{
        Freeze, FreezeResult, Freezer, FrozenHeapName, HeapEdge, OwnedFrozen, StarlarkValue,
        StringValue, Value, ValueTyped,
    },
};
use starlark_derive::{NoSerialize, Trace, starlark_value};
use types::ProviderId;

use crate::{Error, ProviderInstance};

#[derive(Allocative, Debug, Trace)]
// Contains all the information we cannot know about a provider type until we
// actually know the name of it.
pub(crate) struct ProviderTypeData {
    pub(crate) name: OwnedFrozen<StringValue<'static>>,
    pub(crate) parameter_spec: ParametersSpec<Value<'static>>,
    pub(crate) custom_defaults: SmallMap<usize, OwnedFrozen<Value<'static>>>,
}

/// Represents the provider type constructor.
#[derive(Allocative, Debug, NoSerialize, ProvidesStaticType, Trace)]
pub struct ProviderType<'v> {
    /// The unique type identifier.
    pub(crate) id: ProviderId,
    /// The configured provider fields. This is set when starlark calls
    /// `export_as` when you assign the provider to a variable.
    /// If this is not set, you cannot construct the provider.
    pub(crate) data: OnceLock<ProviderTypeData>,
    /// A mapping from field name to index.
    /// This is akin to python's `__slots__`.
    pub(crate) fields: SmallMap<String, usize>,
    /// Optional custom initializer callback passed via `provider(init = ...)`.
    pub(crate) init: Option<Value<'v>>,
}

starlark_complex_value!(pub ProviderType);

impl<'v> PartialEq for ProviderType<'v> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<'v> Eq for ProviderType<'v> {}

impl<'v> Display for ProviderType<'v> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            self.data
                .get()
                .map(|data| data.name.as_ref().value().as_str())
                .unwrap_or("<provider>")
        )
    }
}

#[starlark_value(type = "provider")]
impl<'v> StarlarkValue<'v> for ProviderType<'v> {
    type Canonical = Self;

    fn invoke(
        &self,
        me: Value<'v>,
        args: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        if !me.is_frozen() {
            return Err(Error::ProviderNotFrozen.into());
        }

        let provider_type = ValueTyped::<Self>::new_err(me).unwrap();
        let data = self.data.get().expect("Frozen providers must be exported");
        let parameter_spec = HeapEdge::immortal().rebrand_ref(&data.parameter_spec);
        parameter_spec.parser(args, eval, |param_parser, eval| {
            let values: Box<[Option<Value<'v>>]> = (0..self.fields.len())
                .map(|idx| {
                    let val: Option<Value<'v>> = param_parser.next_opt()?;
                    Ok(match val {
                        Some(v) => Some(v),
                        None => data
                            .custom_defaults
                            .get(&idx)
                            .map(|default_val| default_val.as_ref().add_to_heap(eval.heap())),
                    })
                })
                .collect::<starlark::Result<_>>()?;
            Ok(eval.heap().alloc_complex(ProviderInstance {
                provider_type,
                values,
            }))
        })
    }

    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        Ok(Self::from_value(other).is_some_and(|o| o == self))
    }

    fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
        use std::hash::Hash as _;
        self.id.hash(hasher);
        Ok(())
    }

    fn export_as(&self, name: &str, _eval: &mut Evaluator<'v, '_, '_>) -> starlark::Result<()> {
        if self.data.get().is_some() {
            return Ok(());
        }

        if !name.ends_with("Info") {
            return Err(Error::InvalidProviderName(name.to_owned()).into());
        }

        self.data.get_or_init(|| ProviderTypeData {
            // Standard practice is to just `eval.heap().alloc_str(name). However, that produces a
            // Value tied to the brand of the evaluator's heap. This is incompatible
            // with `get_type_value_dyn`, as it cannot call rebrand because it takes no heap.
            name: OwnedFrozen::build(FrozenHeapName::user("//providers:name"), |heap| {
                heap.alloc_str(name)
            }),
            parameter_spec: ParametersSpec::new_named_only(
                name,
                self.fields
                    .keys()
                    .map(|f| (f.as_str(), ParametersSpecParam::Optional)),
            ),
            custom_defaults: SmallMap::new(),
        });
        Ok(())
    }
}

impl<'v> ProviderType<'v> {
    /// Returns the unique identifier for this provider type.
    pub fn id(&self) -> ProviderId {
        self.id
    }

    /// Creates a new provider type with the provided fields.
    /// This provider is not yet configured, and is unusable until `export_as`
    /// is called.
    pub fn new(fields: Vec<String>) -> starlark::Result<Self> {
        let mut field_map = SmallMap::with_capacity(fields.len());
        for (idx, field) in fields.into_iter().enumerate() {
            if field_map.insert(field.clone(), idx).is_some() {
                return Err(Error::DuplicateFieldName(field).into());
            }
        }
        Ok(Self {
            id: ProviderId::next(),
            data: OnceLock::new(),
            fields: field_map,
            init: None,
        })
    }

    /// Creates a new builtin provider type with a custom stable ProviderId.
    /// Unlike regular providers, these providers may have either Defaulted or
    /// Required parameters.
    pub fn new_builtin(
        id: ProviderId,
        name: &'static str,
        fields: &[(
            &'static str,
            ParametersSpecParam<Option<OwnedFrozen<Value<'static>>>>,
        )],
    ) -> Self {
        let field_map = fields
            .iter()
            .enumerate()
            .map(|(idx, (field_name, _))| (field_name.to_string(), idx))
            .collect();
        let mut custom_defaults = SmallMap::new();
        let param_specs: Vec<(&'static str, ParametersSpecParam<Value<'static>>)> = fields
            .iter()
            .enumerate()
            .map(|(idx, &(field_name, ref param))| {
                let spec = match param {
                    ParametersSpecParam::Required => ParametersSpecParam::Required,
                    ParametersSpecParam::Optional => ParametersSpecParam::Optional,
                    ParametersSpecParam::Defaulted(default_val) => {
                        if let Some(owned) = default_val {
                            custom_defaults.insert(idx, owned.clone());
                        }
                        ParametersSpecParam::Optional
                    },
                };
                (field_name, spec)
            })
            .collect();
        let data = OnceLock::new();
        // The provider name is allocated in a dedicated frozen heap once during builtin
        // registration, keeping it permanently frozen and thread-safe.
        data.set(ProviderTypeData {
            name: OwnedFrozen::build(FrozenHeapName::user("//providers:name"), |heap| {
                heap.alloc_str(name)
            }),
            parameter_spec: ParametersSpec::new_named_only(name, param_specs),
            custom_defaults,
        })
        .expect("newly created OnceLock is empty");
        Self {
            id,
            data,
            fields: field_map,
            init: None,
        }
    }
}

impl<'v> Freeze<'v> for ProviderType<'v> {
    type Frozen<'fv> = ProviderType<'fv>;

    fn freeze<'fv>(self, freezer: &Freezer<'v, 'fv>) -> FreezeResult<Self::Frozen<'fv>> {
        if self.data.get().is_none() {
            return Err(Error::ProviderNotExported.into());
        }
        Ok(ProviderType {
            id: self.id,
            data: self.data,
            fields: self.fields,
            init: self.init.freeze(freezer)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::globals::register_providers;

    fn new_assert() -> testutils::Assert {
        let mut a = testutils::Assert::default();
        a.modify_globals(|builder| {
            register_providers(builder);
        });
        a
    }

    #[test]
    fn test_provider_type() {
        let mut a = new_assert();
        a.fail(
            "provider()",
            "Missing named-only parameter `fields` for call to `provider`",
        );

        a.fail(
            "provider(fields=['a'])(a=1)",
            "Cannot construct values of non-frozen provider type",
        );

        a.fail(
            r#"
MyInfo = provider(fields=['a'])
MyInfo(a=1, b=2)
"#,
            "Cannot construct values of non-frozen provider type",
        );
        a.fail(
            "provider(fields = 1)",
            "Provider fields must be an iterable",
        );
        a.fail("provider(fields = ['a', 'a'])", "Duplicate field name: a");
        a.fail(
            r#"
p = provider(fields=['a'])
"#,
            "Provider name must end with 'Info' (got 'p')",
        );
    }

    #[test]
    fn test_provider_aliasing() {
        let mut a = new_assert();

        let p_info = a.pass("MyInfo = provider(fields = ['a']); foo = MyInfo; foo");
        a.modify_globals(move |builder| {
            builder.set("foo", p_info.clone());
        });

        let alias = a.pass("alias = foo; alias");
        a.modify_globals(move |builder| {
            builder.set("alias", alias.clone());
        });

        // The constructor should retain its canonical name "MyInfo"
        a.eq("str(alias(a = 1))", "MyInfo(a = 1)".to_string());
    }

    #[test]
    fn test_unexported_provider_fails_to_call() {
        let mut a = new_assert();
        a.fail(
            "x = [provider(fields=['a'])]; x",
            "The result of provider() must be assigned to a variable",
        );
    }

    #[test]
    fn test_provider_type_equals_and_hash() {
        let mut a = new_assert();
        a.module(
            "p.scl",
            "MyInfo = provider(fields = ['a'])\nOtherInfo = provider(fields = ['a'])",
        );
        a.pass(
            r#"
load("p.scl", "MyInfo", "OtherInfo")
alias = MyInfo
assert_eq(MyInfo, MyInfo)
assert_eq(alias, MyInfo)
assert_ne(MyInfo, OtherInfo)
assert_eq({MyInfo: "ok"}[alias], "ok")
assert_eq({MyInfo(a = 1): "ok"}[MyInfo(a = 1)], "ok")
"#,
        );
        a.fail(
            r#"
load("p.scl", "MyInfo")
{MyInfo(a = []): "bad"}
"#,
            "Value of type `list` is not hashable",
        );
    }
}
