//! Relic write-back: flag maps, possess counters, and reconciliation.

use std::collections::BTreeMap;

use super::*;
use crate::domain::relic;
use crate::gamedata::GameData;

/// The relic type every effigy grants. Pre-1.0, effigies were the *only* relic, so
/// 1.0 kept the legacy flat fields as CapturePower-only mirrors and put the other
/// relic types exclusively in the by-type structures.
const CAPTURE_POWER_RELIC: &str = "EPalRelicType::CapturePower";

/// The `Flags` map to write for one relic type, and how the `true` set changed.
///
/// The map keeps `keys` in CALLER order (first-seen), exactly as `apply_unlock_flags`
/// writes the flat map -- order is deliberate, so a caller that sorted `keys` would change
/// save bytes. Both the delta AND the map dedupe a repeated guid: `RelicBonusExpTableIndex`
/// counts `Flags` ENTRIES, so a duplicate would inflate it by one per repeat.
fn relic_flag_write(
    keys: &[String],
    previously_true: &std::collections::BTreeSet<String>,
) -> (Vec<crate::ue::MapEntry>, FlagDelta) {
    let now_true: std::collections::BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    let delta = FlagDelta {
        added: now_true
            .iter()
            .filter(|key| !previously_true.contains(**key))
            .count(),
        removed: previously_true
            .iter()
            .filter(|key| !now_true.contains(key.as_str()))
            .count(),
    };
    let mut seen = std::collections::BTreeSet::new();
    let flags = keys
        .iter()
        .filter(|key| seen.insert(key.as_str()))
        .map(|key| crate::ue::MapEntry {
            key: props::name_property(key),
            value: props::bool_property(true),
        })
        .collect();
    (flags, delta)
}

fn entry_true_flags(entry: &Properties) -> std::collections::BTreeSet<String> {
    entry
        .0
        .get(&PropertyKey::from("Flags"))
        .and_then(props::map_entries)
        .map(|entries| {
            entries
                .iter()
                .filter(|flag| props::as_bool(&flag.value).unwrap_or(false))
                .filter_map(|flag| props::as_str(&flag.key).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the player's collected relics back, for ALL 12 Palworld 1.0 relic types, and
/// keeps every counter the game reads in agreement with them.
///
/// Each type's unspent-relic count moves by THAT TYPE'S OWN net delta (`added - removed`),
/// floored at 0. Un-collecting matters because the worldmap UI splices a relic out of the
/// set on a single click: were only additions counted, an off/on toggle cycle would leave
/// the flags identical but ratchet the counter up every time. The floor is not cosmetic:
/// a relic already spent on a rank cannot be un-spent, so a real save holds fewer unspent
/// relics of a type than it has flags for it. An unchanged resave has
/// `added == removed == 0` for every type and leaves every counter alone.
///
/// # The CapturePower special case is REAL, not a leftover
///
/// Pre-1.0, the Lifmunk Effigy was the only relic, so 1.0 kept the two legacy flat fields
/// as CapturePower-ONLY mirrors and put all 12 types in the by-type structures:
///   RelicObtainForInstanceFlag == the CapturePower by-type flag set   (NOT all types)
///   RelicPossessNum            == RelicPossessNumMap[CapturePower]    (NOT the total)
///   RelicBonusExpTableIndex    == total true flags across ALL by-type entries
/// `bCaptureCompletionRelicFixupDone` is already `true` in every real 1.0 save, so the
/// game's one-time migration has run and will never re-derive these for us.
///
/// CapturePower's flags and delta therefore come from `effigies`/`delta` -- the list
/// `apply_unlock_flags` just wrote into the flat map -- and NOT from
/// `collected_relics["capture_power"]`, whose disagreement would desync the two.
///
/// # Nothing is invented
///
/// Every write is conditional on the property already existing, so a pre-1.0 save comes
/// through untouched. Two consequences invisible from the code:
///   - `RelicObtainForInstanceFlagByType` is SPARSE: the game appends a type's entry
///     lazily, on first collection. A missing entry is normal, and collecting a type's
///     first relic must CREATE one -- but only when there is a guid to write. `.Type` and
///     `.Flags` are learned from an existing element whenever the array is present, which
///     is a property of the GAME's writer, so the append is preceded by a defensive
///     `ensure_schema` guarding the array-present-but-empty shape uesave would reject.
///   - `RelicPossessNum` is the one property we may create, and only when the delta is
///     positive -- so an unchanged resave of a pre-1.0 save stays a strict no-op.
///
/// There is deliberately no `delta.is_zero()` early return: a save whose structures are
/// already out of sync must get repaired on resave, even when the edit changed no flags.
pub(crate) fn apply_relic_counters(
    player_sav: &mut crate::ue::Save,
    effigies: &[String],
    delta: FlagDelta,
    collected_relics: Option<&BTreeMap<String, Vec<String>>>,
) {
    // Relics given back on removal, netted against those granted by new collections.
    let net = delta.added as i64 - delta.removed as i64;
    let record_data_key = PropertyKey::from("RecordData");
    let relic_key = PropertyKey::from("RelicPossessNum");
    let by_type_key = PropertyKey::from("RelicObtainForInstanceFlagByType");
    let possess_map_key = PropertyKey::from("RelicPossessNumMap");
    let exp_index_key = PropertyKey::from("RelicBonusExpTableIndex");
    let type_key = PropertyKey::from("Type");

    // Every type to write, in `RELIC_TYPE_MAP` order so an appended entry lands
    // deterministically. CapturePower is always present and always driven by `effigies`.
    let targets: Vec<(&'static str, &[String])> = relic::RELIC_TYPE_MAP
        .iter()
        .filter_map(|(enum_name, key)| {
            if *enum_name == CAPTURE_POWER_RELIC {
                return Some((*enum_name, effigies));
            }
            let guids = collected_relics?.get(*key)?;
            Some((*enum_name, guids.as_slice()))
        })
        .collect();

    let relic_already_present = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .map(|record_data| record_data.0.contains_key(&relic_key))
        .unwrap_or(false);

    // A save predating the field carries no `RelicPossessNum`. Creating it needs an
    // `ensure_schema` first: uesave refuses to serialize a property with no schema.
    if !relic_already_present && net > 0 {
        if let Some(prefix) = props::schema_prefix_ending_with(player_sav, "RecordData") {
            props::ensure_schema(
                player_sav,
                format!("{prefix}RecordData.RelicPossessNum"),
                crate::ue::PropertyTagPartial {
                    id: None,
                    data: crate::ue::PropertyTagDataPartial::Other(
                        crate::ue::PropertyType::IntProperty,
                    ),
                },
            );
        }
    }

    // `RelicObtainForInstanceFlagByType`'s element fields (`.Type`, `.Flags`) are normally
    // learned from an existing element at read time, which is why the append below has never
    // needed its own `ensure_schema`. That is the GAME's writer's behaviour, not something
    // to rely on: an array present with zero entries would hit uesave's missing-schema error.
    let by_type_already_present = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .map(|record_data| record_data.0.contains_key(&by_type_key))
        .unwrap_or(false);
    if by_type_already_present {
        if let Some(prefix) = props::schema_prefix_ending_with(player_sav, "RecordData") {
            props::ensure_schema(
                player_sav,
                format!("{prefix}RecordData.RelicObtainForInstanceFlagByType.Type"),
                crate::ue::PropertyTagPartial {
                    id: None,
                    data: crate::ue::PropertyTagDataPartial::Enum(
                        "EPalRelicType".to_string(),
                        None,
                    ),
                },
            );
            props::ensure_schema(
                player_sav,
                format!("{prefix}RecordData.RelicObtainForInstanceFlagByType.Flags"),
                crate::ue::PropertyTagPartial {
                    id: None,
                    data: crate::ue::PropertyTagDataPartial::Map {
                        key_type: Box::new(crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::NameProperty,
                        )),
                        value_type: Box::new(crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::BoolProperty,
                        )),
                    },
                },
            );
        }
    }

    let Ok(save_data) = save_data_props_mut(player_sav) else {
        return;
    };
    let Some(record_data) = save_data
        .0
        .get_mut(&record_data_key)
        .and_then(props::struct_props_mut)
    else {
        return;
    };

    // Unspent effigy relics: moves by the net of collections and un-collections, floored at
    // 0 -- a spent relic cannot be un-spent. Writing a 0 into a save that never had the
    // property would be inventing a field.
    let possess = if relic_already_present || net > 0 {
        let current = record_data
            .0
            .get(&relic_key)
            .and_then(props::as_i32)
            .unwrap_or(0);
        let possess = (current as i64 + net).clamp(0, i32::MAX as i64) as i32;
        record_data.insert("RelicPossessNum", props::int_property(possess));
        Some(possess)
    } else {
        None
    };

    // Write each type's by-type `Flags`, collecting its own net delta. CapturePower's
    // delta is the caller's -- taken from the flat map that must keep mirroring it --
    // so it is deliberately not re-derived from the by-type entry here.
    let mut nets: BTreeMap<&'static str, i64> = BTreeMap::new();
    if let Some(by_type) = record_data
        .0
        .get_mut(&by_type_key)
        .and_then(props::struct_values_mut)
    {
        for (relic_type, keys) in &targets {
            let existing = by_type.iter_mut().find_map(|value| match value {
                StructValue::Struct(entry)
                    if entry.0.get(&type_key).and_then(relic_type_name) == Some(relic_type) =>
                {
                    Some(entry)
                }
                _ => None,
            });

            match existing {
                Some(entry) => {
                    let (flags, entry_delta) = relic_flag_write(keys, &entry_true_flags(entry));
                    entry.insert("Flags", Property::Map(flags));
                    nets.insert(
                        relic_type,
                        entry_delta.added as i64 - entry_delta.removed as i64,
                    );
                }
                // No entry: the array is sparse, so this type has never been collected. An
                // empty guid list must leave it that way, not append an entry the game never wrote.
                None if !keys.is_empty() => {
                    let (flags, entry_delta) =
                        relic_flag_write(keys, &std::collections::BTreeSet::new());
                    let mut entry = Properties::default();
                    entry.insert("Type", props::enum_property(relic_type));
                    entry.insert("Flags", Property::Map(flags));
                    by_type.push(StructValue::Struct(entry));
                    nets.insert(relic_type, entry_delta.added as i64);
                }
                None => {}
            }
        }
    }

    if let Some(entries) = record_data
        .0
        .get_mut(&possess_map_key)
        .and_then(props::map_entries_mut)
    {
        // RelicPossessNumMap[CapturePower] mirrors the scalar. `possess` is `None` only when
        // the legacy scalar is absent *and* nothing was newly collected -- there is no value
        // to mirror then, and writing the `0` default would zero a real map entry.
        if let Some(possess) = possess {
            match entries
                .iter_mut()
                .find(|entry| relic_type_name(&entry.key) == Some(CAPTURE_POWER_RELIC))
            {
                Some(entry) => entry.value = props::int_property(possess),
                // The map's declared key type is EnumProperty, so a fresh key must be one
                // too -- a NameProperty here would not read back as a relic type.
                None => entries.push(crate::ue::MapEntry {
                    key: props::enum_property(CAPTURE_POWER_RELIC),
                    value: props::int_property(possess),
                }),
            }
        }

        // Every other type moves by its own net delta, floored at 0. A type with no key yet
        // gains one only when it ends up holding relics: a 0 would be a key the game never
        // wrote. (`ensure_relic_possess_map_keys` separately creates 0-keys for ranked stats.)
        for (relic_type, net) in nets {
            if relic_type == CAPTURE_POWER_RELIC {
                continue;
            }
            let existing = entries
                .iter_mut()
                .find(|entry| relic_type_name(&entry.key) == Some(relic_type));
            match existing {
                Some(entry) => {
                    let current = props::as_i32(&entry.value).unwrap_or(0);
                    let updated = (current as i64 + net).clamp(0, i32::MAX as i64) as i32;
                    entry.value = props::int_property(updated);
                }
                None => {
                    let updated = net.clamp(0, i32::MAX as i64) as i32;
                    if updated > 0 {
                        entries.push(crate::ue::MapEntry {
                            key: props::enum_property(relic_type),
                            value: props::int_property(updated),
                        });
                    }
                }
            }
        }
    }

    // RelicBonusExpTableIndex counts every by-type flag, not just CapturePower.
    if record_data.0.contains_key(&exp_index_key) {
        let total: i32 = record_data
            .0
            .get(&by_type_key)
            .and_then(props::struct_values)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| match value {
                        StructValue::Struct(entry) => entry.0.get(&PropertyKey::from("Flags")),
                        _ => None,
                    })
                    .filter_map(props::map_entries)
                    .flatten()
                    .filter(|entry| props::as_bool(&entry.value).unwrap_or(false))
                    .count() as i32
            })
            .unwrap_or(0);
        record_data.insert("RelicBonusExpTableIndex", props::int_property(total));
    }
}

/// Sets the player's per-type unspent relic counts directly, from the Effigies
/// editor's absolute values, and re-syncs the CapturePower mirror fields.
///
/// This is the "spend at the Statue of Power" write: the flags say what was
/// ever COLLECTED, this map says what is still HELD, and only a direct edit can
/// move it downward. It runs AFTER `apply_relic_counters`, which nudges the
/// same counters by collection deltas, and reconciles against `pre_counts` --
/// the map as it stood BEFORE those nudges -- so the two writers never fight:
///   - a type whose DTO count equals its pre-edit value is an UNEDITED echo of
///     what the frontend loaded (the common round-trip). Whatever the flag
///     deltas just did to it stands -- exactly the pre-Effigies behavior a
///     flags-only client still relies on;
///   - a type whose DTO count DIFFERS from its pre-edit value is an explicit
///     Effigies edit and lands absolutely, flag deltas notwithstanding.
///
/// A client cannot "edit" a type back to its pre-edit value through this path
/// in the same save that also toggles that type's flags -- the echo rule
/// swallows it. Editing counts and toggling that type's map flags in one save
/// is not a workflow the UI offers.
///
/// Mirrors `apply_relic_counters`' format contract:
///   - `RelicPossessNum` mirrors `RelicPossessNumMap[CapturePower]`, NOT the
///     total across types (the legacy scalar is a CapturePower-only mirror).
///     It is re-mirrored only when CapturePower was explicitly edited;
///     otherwise the flag-delta write above owns it.
///   - Every write is conditional on the map already existing, EXCEPT when some
///     type ends up holding relics -- then the map is created, schema first,
///     matching `apply_unlock_flags`' precedent for a lazily-created property.
///     A pre-1.0 save edited to all-zero counts therefore stays untouched.
///   - A type the DTO names gains a key even at 0: 0-keys are a real game
///     state (the fixture saves carry them), so every provided key is written.
///     Types the DTO does NOT name are left alone.
///   - Each count clamps to `[0, cumulative_max]` from `data/json/relic_data.json`,
///     the illegal-value guard: the game has no UI for an over-max count.
///   - Unknown keys in `counts` (a forged or future-typed payload) are dropped,
///     and entries the save carries for types NOT in `counts` are left alone --
///     an unknown-to-us type the game wrote must survive the round-trip.
pub(crate) fn apply_relic_possess_counts(
    player_sav: &mut crate::ue::Save,
    game_data: &GameData,
    counts: &BTreeMap<String, i64>,
    pre_counts: &BTreeMap<String, i64>,
) {
    let record_data_key = PropertyKey::from("RecordData");
    let possess_map_key = PropertyKey::from("RelicPossessNumMap");
    let relic_key = PropertyKey::from("RelicPossessNum");

    // Resolve to enum names and clamp up front, dropping unknown types and
    // unedited echoes of the pre-edit map (see the doc comment's reconcile rule).
    let clamped: Vec<(&'static str, i64)> = counts
        .iter()
        .filter_map(|(bare_key, count)| {
            let (enum_name, key) = relic::RELIC_TYPE_MAP
                .iter()
                .find(|(_, key)| key == bare_key)?;
            let cap = relic::cumulative_max(game_data, key).unwrap_or(i64::MAX);
            let count = (*count).clamp(0, cap);
            if pre_counts.get(bare_key) == Some(&count) {
                return None;
            }
            Some((*enum_name, count))
        })
        .collect();
    if clamped.is_empty() {
        return;
    }

    let map_already_present = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .map(|record_data| record_data.0.contains_key(&possess_map_key))
        .unwrap_or(false);
    if !map_already_present {
        // A count above zero is what legitimizes creating the map at all; an
        // all-zero edit of a save that never carried one must not conjure it.
        // A save with no `RecordData` struct at all is left untouched, as every
        // other relic writer here does.
        let any_positive = clamped.iter().any(|(_, count)| *count > 0);
        let has_record_data = save_data_props(player_sav)
            .ok()
            .and_then(|save_data| save_data.0.get(&record_data_key))
            .and_then(props::struct_props)
            .is_some();
        if !any_positive || !has_record_data {
            return;
        }
        if let Some(prefix) = props::schema_prefix_ending_with(player_sav, "RecordData") {
            props::ensure_schema(
                player_sav,
                format!("{prefix}RecordData.RelicPossessNumMap"),
                crate::ue::PropertyTagPartial {
                    id: None,
                    data: crate::ue::PropertyTagDataPartial::Map {
                        key_type: Box::new(crate::ue::PropertyTagDataPartial::Enum(
                            "EPalRelicType".to_string(),
                            None,
                        )),
                        value_type: Box::new(crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::IntProperty,
                        )),
                    },
                },
            );
        }
    }

    // The legacy scalar mirrors CapturePower only -- see `apply_relic_counters`
    // for why it is not the total. Re-mirrored only on an explicit edit, which
    // is the only case `capture_power_count` is set; created only at a positive
    // count, matching the counters' `relic_already_present || net > 0` rule.
    // Both the scalar check and its schema primer run BEFORE the mutable
    // borrow of the property tree below.
    let capture_power_count = clamped
        .iter()
        .find(|(relic_type, _)| *relic_type == CAPTURE_POWER_RELIC)
        .map(|(_, count)| *count);
    let scalar_present = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .map(|record_data| record_data.0.contains_key(&relic_key))
        .unwrap_or(false);
    if let Some(count) = capture_power_count {
        if !scalar_present && count > 0 {
            if let Some(prefix) = props::schema_prefix_ending_with(player_sav, "RecordData") {
                props::ensure_schema(
                    player_sav,
                    format!("{prefix}RecordData.RelicPossessNum"),
                    crate::ue::PropertyTagPartial {
                        id: None,
                        data: crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::IntProperty,
                        ),
                    },
                );
            }
        }
    }

    let Ok(save_data) = save_data_props_mut(player_sav) else {
        return;
    };
    let Some(record_data) = save_data
        .0
        .get_mut(&record_data_key)
        .and_then(props::struct_props_mut)
    else {
        return;
    };

    // Create the map on first positive write, the way the game's own writer
    // would have; every later edit finds it present.
    if !record_data.0.contains_key(&possess_map_key) {
        record_data.insert("RelicPossessNumMap", Property::Map(Vec::new()));
    }
    let Some(entries) = record_data
        .0
        .get_mut(&possess_map_key)
        .and_then(props::map_entries_mut)
    else {
        return;
    };

    for (relic_type, count) in clamped {
        match entries
            .iter_mut()
            .find(|entry| relic_type_name(&entry.key) == Some(relic_type))
        {
            Some(entry) => {
                entry.value = props::int_property(count.clamp(0, i32::MAX as i64) as i32)
            }
            // A type the DTO names gains a key even at 0: a 0-key is a real
            // game state (the fixture saves carry them -- "bought the statue
            // listing, nothing held"), so the key is written either way.
            None => entries.push(crate::ue::MapEntry {
                // The map's declared key type is EnumProperty; a NameProperty
                // here would not read back as a relic type.
                key: props::enum_property(relic_type),
                value: props::int_property(count.clamp(0, i32::MAX as i64) as i32),
            }),
        }
    }

    // The legacy scalar mirrors CapturePower only -- see `apply_relic_counters`
    // for why it is not the total. Re-mirrored only on an explicit edit, which
    // is the only case `capture_power_count` is set; created only at a positive
    // count, matching the counters' `relic_already_present || net > 0` rule.
    if let Some(count) = capture_power_count {
        if scalar_present || count > 0 {
            record_data.insert(
                "RelicPossessNum",
                props::int_property(count.clamp(0, i32::MAX as i64) as i32),
            );
        }
    }
}

/// The `EPalRelicType::*` backing `stat_key`, or `None` for a stat no relic backs.
/// Resolved through the Japanese `StatusName` rather than by name: `capture_power`'s
/// stat is `capture_rate`.
fn relic_type_for_stat(stat_key: &str) -> Option<&'static str> {
    let (relic_key, _) = relic::RELIC_TYPE_TO_STATUS_NAME
        .iter()
        .find(|(_, japanese_name)| {
            STATUS_NAME_MAP
                .iter()
                .any(|(japanese, english)| japanese == japanese_name && *english == stat_key)
        })?;
    relic::RELIC_TYPE_MAP
        .iter()
        .find(|(_, key)| key == relic_key)
        .map(|(enum_name, _)| *enum_name)
}

/// Creates a `RelicPossessNumMap` key, at `0`, for every relic-backed stat granted a rank.
/// The Statue of Power lists a relic stat only when this map has its key: the rank in
/// `GotStatusPointList` is otherwise stored and never shown. Confirmed in game.
///
/// The value is *unspent relics held*, not the rank, so `0` grants visibility without
/// granting relics. Existing counts are left alone; `apply_relic_counters` owns every
/// collected type. Rank `0` creates nothing, and the map must already exist, so a pre-1.0
/// save never gains one.
pub(crate) fn ensure_relic_possess_map_keys(
    player_sav: &mut crate::ue::Save,
    points: &OrderedMap<String, i64>,
) {
    let Ok(save_data) = save_data_props_mut(player_sav) else {
        return;
    };
    let Some(record_data) = save_data
        .0
        .get_mut(&PropertyKey::from("RecordData"))
        .and_then(props::struct_props_mut)
    else {
        return;
    };
    let Some(entries) = record_data
        .0
        .get_mut(&PropertyKey::from("RelicPossessNumMap"))
        .and_then(props::map_entries_mut)
    else {
        return;
    };

    for (stat_key, rank) in points.iter() {
        if *rank <= 0 {
            continue;
        }
        let Some(relic_type) = relic_type_for_stat(stat_key) else {
            continue;
        };
        if entries
            .iter()
            .any(|entry| relic_type_name(&entry.key) == Some(relic_type))
        {
            continue;
        }
        // The map's declared key type is EnumProperty; a NameProperty would not read back as a relic type.
        entries.push(crate::ue::MapEntry {
            key: props::enum_property(relic_type),
            value: props::int_property(0),
        });
    }
}
