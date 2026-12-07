// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/functions.h"
#include "gn/test_with_scope.h"
#include "util/test/test.h"

TEST(TypeTest, AllTypes) {
  TestWithScope setup;
  TestParseInput input(R"(
    b = true
    i = 42
    s = "hello"
    l = [ 1, 2 ]
    sc = {
      a = 1
    }
    print(type(false))
    print(type(b))
    print(type(0))
    print(type(i))
    print(type(""))
    print(type(s))
    print(type([]))
    print(type(l))
    print(type({}))
    print(type(sc))
    print(type(sc.a))
    print(type(sc["a"]))
    print(type(l[0]))
  )");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ(
      "boolean\n"
      "boolean\n"
      "integer\n"
      "integer\n"
      "string\n"
      "string\n"
      "list\n"
      "list\n"
      "scope\n"
      "scope\n"
      "integer\n"
      "integer\n"
      "integer\n",
      setup.print_output());
}

TEST(TypeTest, VariableNamedTypeDoesNotConflict) {
  TestWithScope setup;
  TestParseInput input(R"(
    type = "shared_library"
    print(type(type))
  )");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ("string\n", setup.print_output());
}

TEST(TypeTest, MarksVariableUsedButNotScopeMembers) {
  TestWithScope setup;
  TestParseInput input(R"(
    template("t") {
      not_needed([ "target_name" ])
      assert(type(invoker) == "scope")
    }
    t("ok") {}
    t("foo") {
      unused_member = 1
    }
  )");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  // Checking type(invoker) should not mark invoker's members as used.
  ASSERT_TRUE(err.has_error());
  EXPECT_EQ("Assignment had no effect.", err.message());
  EXPECT_NE(std::string::npos, err.help_text().find("unused_member"));
}

TEST(TypeTest, BlockCommentInArgs) {
  TestWithScope setup;
  TestParseInput input(R"(
    print(type(
      # comment
      "abc"
    ))
  )");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ("string\n", setup.print_output());
}

TEST(TypeTest, Errors) {
  auto run_expect_error = [](const char* code) {
    TestWithScope setup;
    TestParseInput input(code);
    ASSERT_FALSE(input.has_error());
    Err err;
    input.parsed()->Execute(setup.scope(), &err);
    EXPECT_TRUE(err.has_error()) << code;
  };

  // Wrong argument counts.
  run_expect_error("x = type()");
  run_expect_error("x = type(1, 2)");

  // Undefined identifier.
  run_expect_error("x = type(undefined_var)");

  // Void expression.
  run_expect_error("x = type(print(\"hi\"))");

  // Unexpected block.
  run_expect_error("type(1) {}");

  // Reading variable from same declare_args block.
  run_expect_error(R"(
    declare_args() {
      a = 1
      b = type(a)
    }
  )");
}
