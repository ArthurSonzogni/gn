// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <algorithm>
#include <string>
#include <string_view>
#include <vector>

#include "gn/err.h"
#include "gn/functions.h"
#include "gn/parse_tree.h"
#include "gn/scope.h"
#include "gn/value.h"

namespace functions {

// scope_keys ------------------------------------------------------------------

Value RunScopeKeys(Scope* scope,
                   const FunctionCallNode* function,
                   const ListNode* args_list,
                   Err* err) {
  const ParseNode* arg = nullptr;
  for (const auto& cur : args_list->contents()) {
    if (cur->AsBlockComment())
      continue;
    if (arg) {
      *err = Err(function->function(), "Expecting exactly one argument.");
      return Value();
    }
    arg = cur.get();
  }
  if (!arg) {
    *err = Err(function->function(), "Expecting exactly one argument.");
    return Value();
  }

  const Value* value = nullptr;
  Value evaluated;
  if (const IdentifierNode* identifier = arg->AsIdentifier()) {
    // Avoid copying a potentially large scope just to inspect its keys.
    const Scope* found_in_scope = nullptr;
    value = scope->GetValueWithScope(identifier->value().value(), true,
                                     &found_in_scope);
    if (!value) {
      *err = identifier->MakeErrorDescribing("Undefined identifier");
      return Value();
    }
    if (!EnsureNotReadingFromSameDeclareArgs(identifier, scope, found_in_scope,
                                             err)) {
      return Value();
    }
  } else {
    evaluated = arg->Execute(scope, err);
    if (err->has_error())
      return Value();
    value = &evaluated;
  }

  if (value->type() == Value::NONE) {
    *err = arg->MakeErrorDescribing("This does not evaluate to a value.",
                                    "I can't do something with nothing.");
    return Value();
  }
  if (!value->VerifyTypeIs(Value::SCOPE, err)) {
    *err = Err(arg, err->message(), err->help_text());
    return Value();
  }

  std::vector<std::string_view> keys;
  for (auto [key, unused_val] : value->scope_value()->GetCurrentScopeValues()) {
    keys.push_back(key);
  }
  std::sort(keys.begin(), keys.end());

  Value result(function, Value::LIST);
  std::vector<Value>& list = result.list_value();
  list.reserve(keys.size());
  for (std::string_view key : keys) {
    list.emplace_back(function, std::string(key));
  }
  return result;
}

const char kScopeKeys[] = "scope_keys";
const char kScopeKeys_HelpShort[] =
    "scope_keys: Returns a sorted list of a scope's variable names.";
const char kScopeKeys_Help[] =
    R"(scope_keys: Returns a sorted list of a scope's variable names.

  scope_keys(scope)

  Returns a list of strings containing the names of all variables defined
  directly in the given scope, sorted in lexicographical order. Variables
  inherited from enclosing scopes are not included.

  Enumerating keys does not mark the variables inside the scope as used.

Examples

  s = {
    b = 2
    a = 1
  }
  scope_keys(s)  # [ "a", "b" ]

  foreach(key, scope_keys(s)) {
    print("$key = ${s[key]}")
  }
)";

}  // namespace functions
