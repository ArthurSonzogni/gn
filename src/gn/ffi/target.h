// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#ifndef TOOLS_GN_FFI_TARGET_H_
#define TOOLS_GN_FFI_TARGET_H_

#include <stddef.h>

#include <vector>

#include "cxx.h"
#include "gn/label_ptr.h"

class Err;
class Item;
class Scope;
class Target;
struct Session;

// Returns the Starlark session associated with `item`.
const Session& item_session(const Item& item);

// Returns `target`'s `public_configs()` vector.
const std::vector<LabelConfigPair>& target_public_configs(const Target& target);

struct ParseNodePtr;

// Creates and generates a new target or config in the given scope.
Item* create_item(Scope& scope,
                  ParseNodePtr origin,
                  rust::Str name,
                  rust::Str output_type,
                  Err& err);

// Enforces that `item` cannot be resolved until the item for the label has
// been resolved.
void register_dependency(Item& item,
                         rust::Str package,
                         rust::Str name,
                         rust::Str toolchain_package,
                         rust::Str toolchain_name);

// Returns the resolved item from a LabelItemPair.
// Must only be called if the item is already resolved.
const Item& label_item_pair_item(const LabelItemPair& pair);

// Returns the resolved target from a LabelTargetPair as an Item reference.
// Must only be called if the target is already resolved.
const Item& label_target_pair_item(const LabelTargetPair& pair);

// Returns the resolved config from a LabelConfigPair as an Item reference.
// Must only be called if the config is already resolved.
const Item& label_config_pair_item(const LabelConfigPair& pair);

// Returns the byte capacity of `Item::rust_target_storage_`.
size_t rust_target_storage_size();

#endif  // TOOLS_GN_FFI_TARGET_H_
