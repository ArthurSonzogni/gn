// Copyright 2026 The GN Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "gn/compatibility_level.h"

#include <array>
#include <cstdlib>
#include <string>
#include <string_view>

#include "base/strings/string_number_conversions.h"
#include "gn/value.h"

namespace {

// Descriptions of breaking changes between adjacent compatibility levels.
// kLevelDescriptions[kVersion] describes the changes required to achieve said
// compatibility level.
constexpr auto kLevelDescriptions = []() consteval {
  // Default-initialized string_views are empty so missing entries fail the
  // compile-time check below.
  std::array<std::string_view, CompatibilityLevel::kCurrent + 1> levels;
  levels[CompatibilityLevel::kInitial] = "Initial";
  levels[CompatibilityLevel::kCheckGeneratedPublicHeaders] =
      "Generated public headers must be produced by dependencies (and by "
      "public_deps when check_includes_strict is enabled). "
      "See https://gn.g-issues.chromium.org/issues/556959580";

  for (const auto& level : levels) {
    if (level.empty()) {
      // Calling a non-constexpr function in a consteval context triggers a
      // compile-time error.
      std::abort();
    }
  }
  return levels;
}();

}  // namespace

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

  if (level.level_ > CompatibilityLevel::kCurrent) {
    return Err(*value,
               "Unsupported compatibility_level " +
                   base::Int64ToString(level.level_) + ".",
               "This version of GN only supports compatibility levels up to " +
                   base::Int64ToString(CompatibilityLevel::kCurrent) +
                   ". Please update GN.");
  }

  if (level < CompatibilityLevel::kMin) {
    std::string help = "The minimum supported compatibility_level is " +
                       base::Int64ToString(CompatibilityLevel::kMin) +
                       " (currently requested " +
                       base::Int64ToString(level.level_) +
                       ").\nChanges required to upgrade:\n";
    for (int64_t i = level.level_ + 1; i <= CompatibilityLevel::kMin; ++i) {
      help += "  Level " + base::Int64ToString(i - 1) + " -> " +
              base::Int64ToString(i) + ": " +
              std::string(kLevelDescriptions[i]) + "\n";
    }
    return Err(*value,
               "compatibility_level " + base::Int64ToString(level.level_) +
                   " is no longer supported.",
               help);
  }

  return level;
}
