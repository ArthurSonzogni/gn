// Copyright (c) 2013 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#ifndef TOOLS_GN_ITEM_H_
#define TOOLS_GN_ITEM_H_

#include <cstddef>
#include <set>
#include <string>
#include <vector>

#include "base/logging.h"
#include "gn/label.h"
#include "gn/label_ptr.h"
#include "gn/source_file.h"
#include "gn/visibility.h"

class Config;
class ConfigValues;
class ParseNode;
class Pool;
class Settings;
class SourceFile;
class Target;
class Toolchain;
struct FfiTarget;

// A named item (target, config, etc.) that participates in the dependency
// graph.
class Item {
 public:
  virtual ~Item();

  Item(const Item&) = delete;
  Item(Item&&) = delete;
  Item& operator=(const Item&) = delete;
  Item& operator=(Item&&) = delete;

  const Settings* settings() const { return settings_; }

  // This is guaranteed to never change after construction so this can be
  // accessed from any thread with no locking once the item is constructed.
  const Label& label() const { return label_; }

  const ParseNode* defined_from() const { return defined_from_; }
  void set_defined_from(const ParseNode* df) { defined_from_ = df; }

  bool testonly() const { return testonly_; }
  void set_testonly(bool value) { testonly_ = value; }

  Visibility& visibility() { return visibility_; }
  const Visibility& visibility() const { return visibility_; }

  // Manual RTTI.
  virtual Config* AsConfig();
  virtual const Config* AsConfig() const;
  virtual Pool* AsPool();
  virtual const Pool* AsPool() const;
  virtual Target* AsTarget();
  virtual const Target* AsTarget() const;
  virtual Toolchain* AsToolchain();
  virtual const Toolchain* AsToolchain() const;

  // Returns this item's own ConfigValues if it has any, or nullptr otherwise.
  virtual const ConfigValues* GetOwnConfigValues() const;

  // Returns this item's configs vector if it has any, or nullptr otherwise.
  virtual const std::vector<LabelConfigPair>* GetConfigs() const;

  // Returns a name like "target" or "config" for the type of item this is, to
  // be used in logging and error messages.
  std::string GetItemTypeName() const;

  // Returns the set of build files that may affect this item, please refer to
  // Scope for how this is determined.
  const SourceFileSet& build_dependency_files() const {
    return build_dependency_files_;
  }

  SourceFileSet& build_dependency_files() { return build_dependency_files_; }

  // Dependencies only known to starlark.
  // Ensures all of an item's starlark dependencies are resolved before itself,
  // and must preserve both the exact traversal order of `Attr::dependencies()`
  // and duplicate entries (never sorted or deduplicated), since
  // `create_ctx_fields()` consumes it positionally.
  const LabelItemVector& starlark_deps() const { return starlark_deps_; }
  LabelItemVector& starlark_deps() { return starlark_deps_; }

  static constexpr size_t kRustTargetSize = 56;

  const FfiTarget& rust_target() const;
  // Claims the uninitialized `rust_target_storage_` for one-time in-place
  // construction by the caller. Must be called at most once, and the caller
  // must immediately initialize the returned storage before `~Item()` runs.
  FfiTarget* claim_rust_target_storage();

  // Called when this item is resolved, meaning it and all of its dependents
  // have no unresolved deps. Returns true on success. Sets the error and
  // returns false on failure.
  // Can be called from any thread, so must not mutate dependencies.
  virtual bool OnResolved(Err* err);

 protected:
  Item(const Settings* settings,
       const Label& label,
       SourceFileSet build_dependency_files = {});

 private:
  const Settings* settings_;
  Label label_;
  SourceFileSet build_dependency_files_;
  const ParseNode* defined_from_;

  bool testonly_ = false;
  Visibility visibility_;
  LabelItemVector starlark_deps_;

  // Stored on `Item` rather than `Target` because in starlark, a config /
  // toolchain is just a target with some custom providers that returns an empty
  // DefaultInfo. Use c-style array instead of std::array so it doesn't
  // zero-init. Pointer alignment should be sufficient. We validate that the
  // size and alignment is sufficient in rust.
  alignas(alignof(void*)) std::byte rust_target_storage_[kRustTargetSize];
#if DCHECK_IS_ON()
  bool rust_target_initialized_ = false;
#endif
};

#endif  // TOOLS_GN_ITEM_H_
