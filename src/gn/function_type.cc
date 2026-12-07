// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <vector>

#include "gn/err.h"
#include "gn/functions.h"
#include "gn/parse_tree.h"
#include "gn/value.h"

namespace functions {

Value RunType(Scope* scope,
              const FunctionCallNode* function,
              const std::vector<Value>& args,
              Err* err) {
  if (args.size() != 1) {
    *err = Err(function->function(), "Expecting exactly one argument.");
    return Value();
  }

  return Value(function, Value::DescribeType(args[0].type()));
}

const char kType[] = "type";
const char kType_HelpShort[] =
    "type: Returns a string describing the type of a value.";
const char kType_Help[] =
    R"(type: Returns a string describing the type of a value.

  type(value)

  Returns the type name of the given value as a string. Possible return
  values are:
    "boolean"
    "integer"
    "string"
    "list"
    "scope"

Examples

  type(true)      # "boolean"
  type(42)        # "integer"
  type("hello")   # "string"
  type([ 1, 2 ])  # "list"
  type({ a = 1 }) # "scope"

  # Distinguishing a simple string from a detailed scope argument:
  if (type(invoker.config) == "string") {
    config_name = invoker.config
  } else if (type(invoker.config) == "scope") {
    config = invoker.config
    config_name = config.name
  } else {
    assert(false, "config must be a string or a scope")
  }
)";

}  // namespace functions
