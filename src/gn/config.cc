// Copyright (c) 2013 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/config.h"

#include <utility>

#include "gn/build_settings.h"
#include "gn/err.h"
#include "gn/ffi/bridge.h"
#include "gn/input_file_manager.h"
#include "gn/scheduler.h"
#include "gn/settings.h"

Config::Config(const Settings* settings,
               const Label& label,
               SourceFileSet build_dependency_files,
               bool init_rust)
    : Item(settings, label, std::move(build_dependency_files)) {
  if (init_rust) {
    FfiTarget::new_builtin(settings->build_settings()->starlark_session(),
                           claim_rust_target_storage(),
                           static_cast<uint8_t>(NonTargetOutputType::Config));
  }
}

Config::~Config() = default;

Config* Config::AsConfig() {
  return this;
}

const Config* Config::AsConfig() const {
  return this;
}

bool Config::OnResolved(Err* err) {
  DCHECK(!resolved_);
  resolved_ = true;

  if (!configs_.empty()) {
    // Subconfigs, flatten.
    //
    // Implementation note for the future: Flattening these here means we
    // lose the ability to de-dupe subconfigs. If a subconfig is listed as
    // a separate config or a subconfig that also applies to the target, the
    // subconfig's flags will be duplicated.
    //
    // If we want to be able to de-dupe these, here's one idea. As a config is
    // resolved, inline any sub-sub configs so the configs_ vector is a flat
    // list, much the same way that libs and lib_dirs are pushed through
    // targets. Do the same for Target.configs_ when a target is resolved. This
    // will naturally de-dupe and also prevents recursive config walking to
    // compute every possible flag, although it will expand the configs list on
    // a target nontrivially (depending on build configuration).
    composite_values_ = own_values_;
    for (const auto& pair : configs_)
      composite_values_.AppendValues(pair.ptr->resolved_values());
  }

  if (!rust_target().is_builtin()) {
    execute_rule_impl(*this, settings()->build_settings()->starlark_session(),
                      *err);
    if (err->has_error()) {
      err->AppendSubErr(Err(
          defined_from(),
          "when evaluating config '" + label().GetUserVisibleName(true) + "'"));
      return false;
    }
  }
  return true;
}
