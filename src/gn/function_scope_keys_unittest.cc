// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/functions.h"
#include "gn/test_with_scope.h"
#include "util/test/test.h"

TEST(ScopeKeysTest, BasicAndSorted) {
  TestWithScope setup;
  TestParseInput input(R"(
    empty = {}
    s = {
      z = 1
      a = "hello"
      m = [ 1, 2 ]
      _private = true
    }
    print(scope_keys(empty))
    print(scope_keys(s))
    print(scope_keys({ b = 2  a = 1 }))
  )");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ(
      "[]\n"
      "[\"_private\", \"a\", \"m\", \"z\"]\n"
      "[\"a\", \"b\"]\n",
      setup.print_output());
}

TEST(ScopeKeysTest, InvokerDirectKeysOnlyAndUnusedTracking) {
  // Reading each key via invoker[k] marks invoker's members as used and does
  // not include variables from the enclosing file scope.
  {
    TestWithScope setup;
    TestParseInput input(R"(
      outer_var = 99
      template("t") {
        not_needed([ "target_name" ])
        assert(outer_var == 99)
        foreach(k, scope_keys(invoker)) {
          print("$k=${invoker[k]}")
        }
      }
      t("foo") {
        b = 2
        a = 1
      }
    )");
    ASSERT_FALSE(input.has_error());

    Err err;
    input.parsed()->Execute(setup.scope(), &err);
    ASSERT_SUCCESS(err);
    EXPECT_EQ("a=1\nb=2\ntarget_name=foo\n", setup.print_output());
  }

  // Calling scope_keys(invoker) alone must not silence unused-variable errors.
  {
    TestWithScope setup;
    TestParseInput input(R"(
      template("t") {
        not_needed([ "target_name" ])
        keys = scope_keys(invoker)
        assert(keys == [ "a", "target_name" ])
      }
      t("foo") {
        a = 1
      }
    )");
    ASSERT_FALSE(input.has_error());

    Err err;
    input.parsed()->Execute(setup.scope(), &err);
    EXPECT_TRUE(err.has_error());
    EXPECT_EQ("Assignment had no effect.", err.message());
    EXPECT_NE(std::string::npos, err.help_text().find("\"a\""));
  }
}

TEST(ScopeKeysTest, ReadOnlyScope) {
  TestWithScope setup;
  Scope const_parent(setup.settings());
  auto inner = std::make_unique<Scope>(setup.settings());
  inner->SetValue("b", Value(nullptr, int64_t{2}), nullptr);
  inner->SetValue("a", Value(nullptr, int64_t{1}), nullptr);
  const_parent.SetValue("ro_scope", Value(nullptr, std::move(inner)), nullptr);

  Scope child(static_cast<const Scope*>(&const_parent));
  TestParseInput input("print(scope_keys(ro_scope))\n");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(&child, &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ("[\"a\", \"b\"]\n", setup.print_output());
  EXPECT_TRUE(const_parent.IsSetButUnused("ro_scope"));
  const Scope* ro_scope = const_parent.GetValue("ro_scope")->scope_value();
  EXPECT_TRUE(ro_scope->IsSetButUnused("a"));
  EXPECT_TRUE(ro_scope->IsSetButUnused("b"));
}

TEST(ScopeKeysTest, Errors) {
  auto run_expect_error = [](const char* code) {
    TestWithScope setup;
    TestParseInput input(code);
    ASSERT_FALSE(input.has_error());
    Err err;
    input.parsed()->Execute(setup.scope(), &err);
    EXPECT_TRUE(err.has_error()) << code;
  };

  run_expect_error("x = scope_keys()");
  run_expect_error("x = scope_keys({}, {})");
  run_expect_error("x = scope_keys(undefined_var)");
  run_expect_error("x = scope_keys(123)");
  run_expect_error("x = scope_keys(\"abc\")");
  run_expect_error("x = scope_keys([])");
  run_expect_error("x = scope_keys(print(\"hi\"))");
  run_expect_error("scope_keys({}) {}");
  run_expect_error(R"(
    declare_args() {
      a = {}
      b = scope_keys(a)
    }
  )");
}
