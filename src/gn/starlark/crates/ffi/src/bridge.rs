// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use types::EvaluatorContextExt as _;

/// The consolidated cxx FFI bridge defining all shared C++ classes, structs,
/// methods, and constructors utilized by the high-level Rust wrappers.
///
/// This file does several things:
/// * It generates types usable by rust.
/// * The `cxxbridge --header` command can be ran to re-generate the C++ headers.
///   * This allows for C++ code to #include rust types
/// * The `cxxbridge` command generates shims to allow us to use C++ types in rust.
use crate::{
    session::Session,
    target::{Target, drop_ffi_target, execute_rule_impl},
};

pub struct OwnedFrozenValue(pub starlark::values::OwnedFrozen<starlark::values::Value<'static>>);

impl OwnedFrozenValue {
    pub fn clone_cxx(&self) -> Box<Self> {
        Box::new(Self(self.0.clone()))
    }

    pub fn to_string_cxx(&self) -> String {
        self.0.as_ref().value().to_string()
    }

    pub fn eq_cxx(&self, other: &Self) -> bool {
        let v1 = self.0.as_ref().value();
        let v2 = other.0.as_ref().value();
        if v1.ptr_eq(v2) {
            return true;
        }
        v1.equals(v2).unwrap_or(false)
    }

    pub fn invoke(
        &self,
        session: &'static Session,
        args: &cxx::CxxVector<Value>,
        mut kwargs: std::pin::Pin<&mut Scope>,
        mut out_val: std::pin::Pin<&mut Value>,
        scope: std::pin::Pin<&mut Scope>,
        origin: ParseNodePtr,
        err: std::pin::Pin<&mut Err>,
    ) {
        // Safety: The Scope reference is valid and non-null for the duration of the
        // invocation.
        let scope_ptr = unsafe { std::ptr::NonNull::new_unchecked(scope.get_unchecked_mut()) };
        // Safety: The Err reference is valid and non-null for the duration of the
        // invocation.
        let mut err_ptr = unsafe { std::ptr::NonNull::new_unchecked(err.get_unchecked_mut()) };
        // Safety: The Scope pointer is valid and non-null.
        let settings = unsafe { scope_ptr.as_ref() }.settings();
        let eval_context =
            crate::eval_context::EvalContext::new_macro(session, scope_ptr, origin, err_ptr);
        let res = (|| {
            let val = starlark::environment::Module::with_temp_heap(
                |module| -> starlark::Result<Self> {
                    let heap = module.heap();
                    let func_val = self.0.as_ref().add_to_heap(heap);
                    let args: Vec<_> = args.iter().map(|arg| arg.to_rust(&heap)).collect();
                    let res = if let Some(rule) = func_val.downcast_ref::<rule::Rule<_>>() {
                        // Rules require the parameter name, but GN uses rule(name, **kwargs).
                        if let [name] = args.as_slice()
                            && let Some(target_name) = name.unpack_str()
                        {
                            rule.invoke_from_gn(func_val, target_name, kwargs, &eval_context, &heap)
                                .map(|()| starlark::values::Value::new_none())
                        } else {
                            Err(crate::errors::Error::RuleRequiresTargetName.into())
                        }
                    } else {
                        kwargs.as_mut().mark_all_used();
                        let kwargs: Vec<_> = kwargs
                            .items()
                            .as_slice()
                            .iter()
                            .map(|kw| (kw.key, kw.value.to_rust(&heap)))
                            .collect();
                        let mut eval = starlark::eval::Evaluator::new(&module);
                        eval.set_context(&eval_context);
                        eval.eval_function(func_val, &args, &kwargs)
                    };

                    module.set_extra_value(res?);
                    let frozen_module = module.freeze().map_err(starlark::Error::new_other)?;
                    Ok(Self(frozen_module.extra_value().unwrap()))
                },
            )?;

            let owner = val.0.owner().to_owned();
            out_val
                .as_mut()
                .assign(val.0.as_ref().value(), Some(&owner), settings, origin)?;
            Ok(())
        })();
        // Safety: The Err pointer is valid, non-null, and pinned.
        let err_pin = unsafe { std::pin::Pin::new_unchecked(err_ptr.as_mut()) };
        err_pin.handle(res);
    }
}

#[cxx::bridge]
// Allow let_underscore_drop because the cxx::bridge generated code has non-binding
// lets on C++ types with destructors.
#[allow(let_underscore_drop)]
// CxxBridge requires a module, but we don't want one. So we make a private one
// and re-export all fields.
mod dummy {
    struct Any {
        _private: u8,
    }

    // A &[T] compatible with both opaque and non-opaque types.
    #[derive(Clone, Copy)]
    struct SliceAny {
        len: usize,
        ptr: *mut Any,
    }

    struct KeyValue<'a> {
        key: &'a str,
        value: &'a Value,
    }

    // cxxbridge marks any function that takes a raw pointer unsafe.
    // By providing a thin wrapper around the pointer, we can remove the unsafe.
    #[derive(Clone, Copy, Default)]
    struct ParseNodePtr {
        ptr: *const ParseNode,
    }

    #[derive(Clone, Copy)]
    enum ValueType {
        None = 0,
        Boolean = 1,
        Integer = 2,
        String = 3,
        List = 4,
        Scope = 5,
        StarlarkValue = 6,
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    #[repr(u8)]
    enum EscapingPlatform {
        #[cxx_name = "ESCAPE_PLATFORM_POSIX"]
        Posix,
        #[cxx_name = "ESCAPE_PLATFORM_WIN"]
        Win,
    }
    unsafe extern "C++" {
        // include! simply tells cxxbridge to put the #include in the generated C++
        // source code. It does not do anything on the rust side.
        include!("gn/config_values.h");
        include!("gn/err.h");
        include!("gn/escape.h");
        include!("gn/ffi/err.h");
        include!("gn/ffi/escape.h");
        include!("gn/ffi/scope.h");
        include!("gn/ffi/source_file.h");
        include!("gn/ffi/string_output_buffer.h");
        include!("gn/ffi/target.h");
        include!("gn/ffi/test_with_scope.h");
        include!("gn/ffi/value.h");
        include!("gn/item.h");
        include!("gn/label.h");
        include!("gn/label_ptr.h");
        include!("gn/output_file.h");
        include!("gn/scope.h");
        include!("gn/settings.h");
        include!("gn/source_dir.h");
        include!("gn/source_file.h");
        include!("gn/string_output_buffer.h");
        include!("gn/target.h");
        include!("gn/test_with_scope.h");
        include!("gn/value.h");

        pub unsafe fn free_vector_buffer(ptr: *mut Any);

        type Err;
        fn has_error(self: &Err) -> bool;
        // Dead code for production, used in tests only
        #[allow(dead_code)]
        fn NewErr() -> UniquePtr<Err>;
        fn ErrToString(err: &Err) -> String;

        fn PopulateErrWithLocation(
            err: Pin<&mut Err>,
            message: &str,
            help: &str,
            file: &InputFile,
            start_line: i32,
            start_column: i32,
            end_line: i32,
            end_column: i32,
        );
        fn PopulateErrWithMessage(err: Pin<&mut Err>, message: &str, help: &str);
        fn AppendSubErr(
            err: Pin<&mut Err>,
            message: &str,
            file: &InputFile,
            start_line: i32,
            start_column: i32,
            end_line: i32,
            end_column: i32,
        );

        type InputFile;
        fn NewInputFile<'a, 'b>(name: &'a str, code: &'a str) -> &'b InputFile;

        type OutputFile;
        #[cxx_return_type = "std::string_view"]
        fn value(self: &OutputFile) -> &str;

        type SourceDir;
        #[cxx_return_type = "std::string_view"]
        fn SourceWithNoTrailingSlash(self: &SourceDir) -> &str;

        type Label;
        fn dir(self: &Label) -> &SourceDir;
        #[cxx_return_type = "const std::string&"]
        fn name(self: &Label) -> &str;

        type SourceFile;
        #[cxx_name = "IsHeaderType"]
        fn is_header(self: &SourceFile) -> bool;
        fn source_file_to_output_path<'a>(settings: &'a Settings, file: &'a SourceFile) -> &'a str;

        type LabelItemPair;
        /// # Safety
        /// `pair.ptr` must be non-null (the dependency must already be resolved).
        unsafe fn label_item_pair_item(pair: &LabelItemPair) -> &'static CxxItem;

        type LabelTargetPair;
        /// # Safety
        /// `pair.ptr` must be non-null (the dependency must already be resolved).
        unsafe fn label_target_pair_item(pair: &LabelTargetPair) -> &'static CxxItem;

        type LabelConfigPair;
        /// # Safety
        /// `pair.ptr` must be non-null (the config must already be resolved).
        unsafe fn label_config_pair_item(pair: &LabelConfigPair) -> &'static CxxItem;

        type ConfigValues;
        fn arflags(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn asmflags(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn cflags(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn cflags_c(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn cflags_cc(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn cflags_objc(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn cflags_objcc(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn defines(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn frameworks(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn weak_frameworks(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn weak_libraries(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn ldflags(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn rustflags(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn rustenv(self: &ConfigValues) -> &CxxVector<CxxString>;
        fn swiftflags(self: &ConfigValues) -> &CxxVector<CxxString>;

        #[rust_name = "CxxItem"]
        type Item;
        fn label(self: &CxxItem) -> &Label;
        fn item_session(item: &CxxItem) -> &Session;
        #[rust_name = "get_own_config_values_cxx"]
        fn GetOwnConfigValues(self: &CxxItem) -> *const ConfigValues;
        #[rust_name = "get_configs_cxx"]
        fn GetConfigs(self: &CxxItem) -> *const CxxVector<LabelConfigPair>;
        #[rust_name = "as_target_cxx"]
        fn AsTarget(self: &CxxItem) -> *const CxxTarget;
        fn rust_target(self: &CxxItem) -> &'static Target;
        #[rust_name = "settings_cxx"]
        fn settings(self: &CxxItem) -> *const Settings;
        fn starlark_deps(self: &CxxItem) -> &CxxVector<LabelItemPair>;

        // Safety comment is dropped in cxx macro expansion.
        #[allow(clippy::missing_safety_doc)]
        /// Safety: must be called at most once per item, and the caller must
        /// immediately initialize the returned storage before `~Item()` runs.
        unsafe fn claim_rust_target_storage(self: Pin<&mut CxxItem>) -> *mut Target;
        fn create_item(
            scope: Pin<&mut Scope>,
            origin: ParseNodePtr,
            name: &str,
            output_type: &str,
            err: Pin<&mut Err>,
        ) -> *mut CxxItem;
        fn register_dependency(
            item: Pin<&mut CxxItem>,
            package: &str,
            name: &str,
            toolchain_package: &str,
            toolchain_name: &str,
        );

        #[rust_name = "CxxTarget"]
        type Target;
        fn private_deps(self: &CxxTarget) -> &CxxVector<LabelTargetPair>;
        fn public_deps(self: &CxxTarget) -> &CxxVector<LabelTargetPair>;
        fn target_public_configs(target: &CxxTarget) -> &CxxVector<LabelConfigPair>;
        fn direct_configs_size(self: &CxxTarget) -> usize;
        fn direct_public_configs_size(self: &CxxTarget) -> usize;
        fn all_headers_public(self: &CxxTarget) -> bool;
        fn sources(self: &CxxTarget) -> &CxxVector<SourceFile>;
        fn public_headers(self: &CxxTarget) -> &CxxVector<SourceFile>;
        fn computed_outputs(self: &CxxTarget) -> &CxxVector<OutputFile>;
        fn rust_target_storage_size() -> usize;

        type Settings;
        fn toolchain_label(self: &Settings) -> &Label;
        fn is_default(self: &Settings) -> bool;

        type StringOutputBuffer;
        // We allow dead code because this isn't used in production and we
        // can't tag things in the bridge with cfg(test).
        #[allow(dead_code)]
        fn NewStringOutputBuffer() -> UniquePtr<StringOutputBuffer>;
        fn StringOutputBufferToString(buffer: &StringOutputBuffer) -> String;
        unsafe fn Reserve(buffer: Pin<&mut StringOutputBuffer>, n: usize) -> *mut *mut c_char;

        type EscapingPlatform;
        unsafe fn EscapeNinja(str: &str, out: *mut u8) -> *mut u8;
        unsafe fn EscapeNinjaCommandPosix(str: &str, out: *mut u8) -> *mut u8;
        unsafe fn EscapeNinjaCommandWindows(str: &str, out: *mut u8) -> *mut u8;

        type Scope;
        // Constructs a new child Scope, populates placeholder Values for the given
        // keys, and returns an owned slice of references to the placeholders.
        // For example, NewScope(&scope, ["foo", "bar"]) would return
        // [scope["foo"], scope["bar"]].
        // The caller is then responsible for filling in the values as needed.
        fn NewScope(
            parent_scope: Pin<&mut Scope>,
            keys: &[&str],
            out_scope: &mut UniquePtr<Scope>,
        ) -> SliceAny;
        fn NewStruct(
            settings: &Settings,
            keys: &[&str],
            out_scope: &mut UniquePtr<Scope>,
        ) -> SliceAny;
        // Returns an OwnedSlice<KeyValue> corresponding to references to each element.
        fn GetScopeItems(scope: &Scope) -> SliceAny;
        fn GetValue(scope: Pin<&mut Scope>, ident: &str) -> *const Value;
        fn SetValue<'a>(
            scope: Pin<&'a mut Scope>,
            ident: &str,
            origin: ParseNodePtr,
        ) -> Pin<&'a mut Value>;
        fn GetUnusedVars(scope: &Scope) -> Vec<String>;
        #[rust_name = "settings_cxx"]
        fn settings(self: &Scope) -> *const Settings;
        #[cxx_name = "GetSourceDir"]
        fn package_cxx(self: &Scope) -> &SourceDir;
        #[rust_name = "mark_all_used"]
        fn MarkAllUsed(self: Pin<&mut Scope>);

        type TestWithScope;
        fn NewTestWithScope() -> UniquePtr<TestWithScope>;
        #[rust_name = "scope_cxx"]
        fn scope(self: Pin<&mut TestWithScope>) -> *mut Scope;

        type Value;
        type ParseNode;
        // We allow dead code because this isn't used in production and we
        // can't tag things in the bridge with cfg(test).
        #[allow(dead_code)]
        fn NewValueForTesting() -> UniquePtr<Value>;
        fn ValueSize() -> usize;
        #[cxx_return_type = "Value::Type"]
        #[cxx_name = "type"]
        // We can't call this "type" in rust since it's a keyword.
        fn kind(self: &Value) -> ValueType;
        fn boolean_value(self: &Value) -> &bool;
        fn int_value(self: &Value) -> &i64;
        #[cxx_return_type = "const std::string&"]
        fn string_value(self: &Value) -> &str;
        #[cxx_name = "GetValueList"]
        fn list_value_cxx(val: &Value) -> SliceAny;
        fn scope_value(self: &Value) -> *const Scope;
        fn SetValueNone(val: Pin<&mut Value>, origin: ParseNodePtr);
        fn SetValueBool(val: Pin<&mut Value>, origin: ParseNodePtr, b: bool);
        fn SetValueInt(val: Pin<&mut Value>, origin: ParseNodePtr, i: i64);
        fn SetValueString(val: Pin<&mut Value>, origin: ParseNodePtr, s: &str);
        // Initialises self as a list of `size` elements and returns a pointer to the
        // start.
        fn SetValueList(val: Pin<&mut Value>, origin: ParseNodePtr, size: usize) -> *mut Any;
        fn SetValueScope(val: Pin<&mut Value>, origin: ParseNodePtr, scope: UniquePtr<Scope>);
        fn SetValueStarlark(
            val: Pin<&mut Value>,
            origin: ParseNodePtr,
            starlark_val: Box<OwnedFrozenValue>,
        );
        fn starlark_value(self: &Value) -> &OwnedFrozenValue;
    }

    #[repr(u8)]
    enum NonTargetOutputType {
        Config = 15,
        Pool = 16,
        Toolchain = 17,
    }

    extern "Rust" {
        #[cxx_name = "FfiTarget"]
        type Target;
        #[Self = "Target"]
        unsafe fn new_builtin(session: &Session, storage: *mut Target, output_type: u8);
        unsafe fn drop_ffi_target(ptr: *mut Target);
        fn execute_rule_impl(
            item: &'static CxxItem,
            session: &'static Session,
            err: Pin<&mut Err>,
        ) -> &'static str;
        fn is_builtin(self: &Target) -> bool;
        fn write_phonies(self: &Target, buffer: Pin<&mut StringOutputBuffer>);
        fn write_ninja(
            self: &Target,
            buffer: Pin<&mut StringOutputBuffer>,
            platform: EscapingPlatform,
            err: Pin<&mut Err>,
        );
        fn write_inputs(
            self: &Target,
            outputs: &CxxVector<OutputFile>,
            has_inputs: bool,
            buffer: Pin<&mut StringOutputBuffer>,
        ) -> bool;

        type Session;

        #[Self = "Session"]
        #[cxx_name = "new_cxx"]
        fn new(source_root: &str, build_root: &str, source_root_rel: &str) -> Box<Session>;

        #[Self = "Session"]
        fn new_for_testing() -> Box<Session>;

        fn load_values(
            self: &'static Session,
            label: &str,
            relative_to: &str,
            keys: &[&str],
            scope: Pin<&mut Scope>,
            settings: &Settings,
            origin: ParseNodePtr,
            err: Pin<&mut Err>,
        );

        fn loaded(self: &Session) -> Vec<&'static str>;
        fn write_all_rules(self: &Session, buffer: Pin<&mut StringOutputBuffer>);

        type OwnedFrozenValue;
        #[rust_name = "clone_cxx"]
        fn clone(self: &OwnedFrozenValue) -> Box<OwnedFrozenValue>;
        #[rust_name = "to_string_cxx"]
        fn to_string(self: &OwnedFrozenValue) -> String;
        #[rust_name = "eq_cxx"]
        fn eq(self: &OwnedFrozenValue, other: &OwnedFrozenValue) -> bool;
        fn invoke(
            self: &OwnedFrozenValue,
            session: &'static Session,
            args: &CxxVector<Value>,
            kwargs: Pin<&mut Scope>,
            out_val: Pin<&mut Value>,
            scope: Pin<&mut Scope>,
            origin: ParseNodePtr,
            err: Pin<&mut Err>,
        );
    }
}

pub use dummy::*;

const _: () = {
    assert!(NonTargetOutputType::Config.repr == types::OutputType::Config as u8);
    assert!(NonTargetOutputType::Pool.repr == types::OutputType::Pool as u8);
    assert!(NonTargetOutputType::Toolchain.repr == types::OutputType::Toolchain as u8);
};
