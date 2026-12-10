// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <stddef.h>
#include <stdint.h>

#include <vector>

#include "gn/functions.h"
#include "gn/test_with_scope.h"
#include "util/test/test.h"

TEST(RangeTest, ValidCounts) {
  TestWithScope setup;
  FunctionCallNode function_call;
  Err err;

  std::vector<Value> args = {Value(nullptr, int64_t{0})};
  Value result = functions::RunRange(setup.scope(), &function_call, args, &err);
  ASSERT_SUCCESS(err);
  ASSERT_EQ(result.type(), Value::LIST);
  EXPECT_TRUE(result.list_value().empty());

  constexpr int64_t kCount = 3;
  args = {Value(nullptr, kCount)};
  result = functions::RunRange(setup.scope(), &function_call, args, &err);
  ASSERT_SUCCESS(err);
  ASSERT_EQ(result.type(), Value::LIST);
  ASSERT_EQ(result.list_value().size(), static_cast<size_t>(kCount));
  for (int64_t i = 0; i < kCount; ++i) {
    EXPECT_EQ(result.list_value()[static_cast<size_t>(i)].type(),
              Value::INTEGER);
    EXPECT_EQ(result.list_value()[static_cast<size_t>(i)].int_value(), i);
  }
}

TEST(RangeTest, InForeach) {
  TestWithScope setup;
  TestParseInput input(
      "foreach(i, range(3)) {\n"
      "  print(i)\n"
      "}\n");
  ASSERT_FALSE(input.has_error());

  Err err;
  input.parsed()->Execute(setup.scope(), &err);
  ASSERT_SUCCESS(err);
  EXPECT_EQ("0\n1\n2\n", setup.print_output());
}

TEST(RangeTest, Errors) {
  TestWithScope setup;
  FunctionCallNode function_call;

  // Negative count.
  Err err;
  std::vector<Value> args = {Value(nullptr, int64_t{-1})};
  functions::RunRange(setup.scope(), &function_call, args, &err);
  EXPECT_TRUE(err.has_error());
  EXPECT_EQ("Negative range count.", err.message());

  // Invalid type.
  err = Err();
  args = {Value(nullptr, "3")};
  functions::RunRange(setup.scope(), &function_call, args, &err);
  EXPECT_TRUE(err.has_error());

  // Wrong argument count: 0 args.
  err = Err();
  args.clear();
  functions::RunRange(setup.scope(), &function_call, args, &err);
  EXPECT_TRUE(err.has_error());

  // Wrong argument count: 2 args.
  err = Err();
  args = {Value(nullptr, int64_t{1}), Value(nullptr, int64_t{2})};
  functions::RunRange(setup.scope(), &function_call, args, &err);
  EXPECT_TRUE(err.has_error());
}
