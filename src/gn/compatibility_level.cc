// Copyright 2026 The GN Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/compatibility_level.h"

#include <string>

#include "base/strings/string_number_conversions.h"
#include "gn/value.h"

// static
Result<CompatibilityLevel> CompatibilityLevel::Parse(const Value* value) {
  if (!value) {
    return CompatibilityLevel();
  }

  RETURN_IF_ERROR(value->VerifyTypeIs(Value::INTEGER));
  CompatibilityLevel level(value->int_value());

  if (level.level_ < 0) {
    return Err(*value, "Invalid compatibility_level " +
                           base::Int64ToString(level.level_) +
                           " (must be >= 0).");
  }

  if (level.supports(CompatibilityLevel::kNext)) {
    return Err(*value,
               "Unsupported compatibility_level " +
                   base::Int64ToString(level.level_) + ".",
               "This version of GN only supports compatibility levels up to " +
                   base::Int64ToString(CompatibilityLevel::kCurrent) +
                   ". Please update GN.");
  }

  if (!level.supports(CompatibilityLevel::kMin)) {
    std::string help = "The minimum supported compatibility_level is " +
                       base::Int64ToString(CompatibilityLevel::kMin) +
                       " (currently requested " +
                       base::Int64ToString(level.level_) +
                       ").\nChanges required to upgrade:\n";
    for (int64_t i = level.level_; i < CompatibilityLevel::kMin; ++i) {
      help += "  Level " + base::Int64ToString(i) + " -> " +
              base::Int64ToString(i + 1) + ": " +
              std::string(kCompatibilityLevels[i]) + "\n";
    }
    return Err(*value,
               "compatibility_level " + base::Int64ToString(level.level_) +
                   " is no longer supported.",
               help);
  }

  return level;
}
