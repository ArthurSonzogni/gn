// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <stddef.h>
#include <stdint.h>

#include <vector>

#include "gn/err.h"
#include "gn/functions.h"
#include "gn/parse_tree.h"
#include "gn/value.h"

namespace functions {

Value RunRange(Scope* scope,
               const FunctionCallNode* function,
               const std::vector<Value>& args,
               Err* err) {
  if (args.size() != 1) {
    *err = Err(function->function(), "Expecting exactly one argument.");
    return Value();
  }

  const Value& value = args[0];
  if (!value.VerifyTypeIs(Value::INTEGER, err)) {
    return Value();
  }

  int64_t count = value.int_value();
  if (count < 0) {
    *err = Err(value, "Negative range count.",
               "You gave me " + value.ToString(true) + ".");
    return Value();
  }

  Value result(function, Value::LIST);
  std::vector<Value>& list = result.list_value();
  list.reserve(static_cast<size_t>(count));
  for (int64_t i = 0; i < count; ++i) {
    list.emplace_back(function, i);
  }
  return result;
}

const char kRange[] = "range";
const char kRange_HelpShort[] =
    "range: Returns a list of integers from 0 to N - 1.";
const char kRange_Help[] =
    R"(range: Returns a list of integers from 0 to N - 1.

  range(count)

  Returns a list of integers [0, 1, ..., count - 1] for a non-negative
  integer count.

Examples

  range(0)  # []
  range(3)  # [0, 1, 2]

  foreach(i, range(3)) {
    print(i)
  }
)";

}  // namespace functions
