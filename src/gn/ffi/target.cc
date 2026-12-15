// Copyright 2026 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/ffi/target.h"

#include <string_view>

#include "gn/build_settings.h"
#include "gn/config.h"
#include "gn/ffi/bridge.h"
#include "gn/functions.h"
#include "gn/item.h"
#include "gn/label.h"
#include "gn/label_ptr.h"
#include "gn/parse_tree.h"
#include "gn/settings.h"
#include "gn/source_dir.h"
#include "gn/target.h"
#include "gn/target_generator.h"

const Session& item_session(const Item& item) {
  return item.settings()->build_settings()->starlark_session();
}

const std::vector<LabelConfigPair>& target_public_configs(
    const Target& target) {
  return target.public_configs().vector();
}

Item* create_item(Scope& scope,
                  ParseNodePtr origin,
                  rust::Str name,
                  rust::Str output_type_rust,
                  Err& err) {
  const FunctionCallNode* call =
      origin.ptr ? origin.ptr->AsFunctionCall() : nullptr;
  std::string_view output_type(output_type_rust);
  if (output_type == "config") {
    return functions::CreateConfig(call, std::string_view(name), &scope, &err,
                                   /*init_rust=*/false);
  }
  // Any targets created by rust should not set init_rust, because they will
  // fill it themselves afterwards.
  return TargetGenerator::GenerateTarget(&scope, call, std::string_view(name),
                                         output_type, &err,
                                         /*init_rust=*/false);
}

void register_dependency(Item& item,
                         rust::Str package,
                         rust::Str name,
                         rust::Str toolchain_package,
                         rust::Str toolchain_name) {
  item.starlark_deps().emplace_back(
      Label(SourceDir(std::string_view(package)), std::string_view(name),
            SourceDir(std::string_view(toolchain_package)),
            std::string_view(toolchain_name)));
}

const Item& label_item_pair_item(const LabelItemPair& pair) {
  DCHECK(pair.ptr);
  return *pair.ptr;
}

const Item& label_target_pair_item(const LabelTargetPair& pair) {
  DCHECK(pair.ptr);
  return *pair.ptr;
}

const Item& label_config_pair_item(const LabelConfigPair& pair) {
  DCHECK(pair.ptr);
  return *pair.ptr;
}

size_t rust_target_storage_size() {
  return Item::kRustTargetSize;
}
