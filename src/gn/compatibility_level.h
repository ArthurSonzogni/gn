// Copyright 2026 The GN Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#ifndef TOOLS_GN_COMPATIBILITY_LEVEL_H_
#define TOOLS_GN_COMPATIBILITY_LEVEL_H_

#include <stdint.h>

#include <compare>

#include "gn/err.h"

class Value;

// Represents a GN backwards-compatibility level configured via `.gn`.
//
// Process for making backwards-incompatible changes:
// - File a tracking bug at https://gn.g-issues.chromium.org/issues/new for
//   deprecating the old compatibility level, and use bugjuggler to assign it
//   to yourself after the deprecation window has passed (usually at least 1
//   month after deprecation is announced on @gn-dev, longer for large changes).
// - Add a new constant (e.g. `kNewLevel = kCurrent + 1`) in
//   `CompatibilityLevel` and update `kCurrent = kNewLevel`.
// - Gate the backwards-incompatible behavior on
//   `build_settings->SupportsCompatibilityLevel(CompatibilityLevel::kNewLevel)`,
//   keeping the previous behavior for older levels.
// - Populate `levels[kNewLevel]` in `kLevelDescriptions` in
//   `compatibility_level.cc` describing the changes from the previous level
//   (including the tracking bug URL).
//
// Process for removing old compatibility levels / flags (after announcing
// deprecation on @gn-dev and waiting through the deprecation window):
// - Check the tracking bug for any requests to extend the deprecation deadline.
// - Update `kMin` to the new minimum supported level (keeping indices in
//   `kLevelDescriptions` aligned with compatibility level values).
// - Replace `build_settings->SupportsCompatibilityLevel(kRemovedFlag)` with
//   `true` and simplify code paths.
class CompatibilityLevel {
 public:
  // See kLevelDescriptions in compatibility_level.cc for a description of each
  // level.
  static constexpr int64_t kInitial = 0;
  static constexpr int64_t kCheckGeneratedPublicHeaders = 1;

  static constexpr int64_t kMin = kInitial;
  static constexpr int64_t kCurrent = kCheckGeneratedPublicHeaders;

  constexpr CompatibilityLevel() = default;
  constexpr CompatibilityLevel(int64_t level) : level_(level) {}

  // Extracts and validates `compatibility_level` against `[kMin, kCurrent]`.
  // nullptr parses as kCurrent.
  static Result<CompatibilityLevel> Parse(const Value* value);

  constexpr auto operator<=>(CompatibilityLevel other) const {
    return level_ <=> other.level_;
  }

 private:
  // By defaulting to kCurrent, we ensure that any project that does not
  // explicitly specify `compatibility_level` is pinned to the latest.
  int64_t level_ = kCurrent;
};

#endif  // TOOLS_GN_COMPATIBILITY_LEVEL_H_
