//! Guild membership repair: prediction and reassignment.

use super::*;

/// One non-player character-map entry's inputs to the guild it should belong to.
struct GuildCandidate {
    position: usize,
    current_guild: uuid::Uuid,
    owner: Option<uuid::Uuid>,
    container: Option<uuid::Uuid>,
}

/// The read half `rebuild_guild_membership` and `count_guild_membership_changes` share:
/// `(position, guild)` for every entry whose guild resolves to something other than what
/// it already carries, plus how many resolved to nothing at all. Positions, not instance
/// ids: the write pass adds and removes nothing, so they stay valid, and two entries
/// sharing an instance id cannot collapse into one prediction.
fn guild_membership_targets(
    session: &mut SaveSession,
) -> Result<(Vec<(usize, uuid::Uuid)>, usize), CoreError> {
    let base_guild_by_container: HashMap<uuid::Uuid, uuid::Uuid> =
        world::base_camp_map(&session.level)?
            .map(|entries| entries.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter_map(base_guild_and_container)
            .map(|(guild_id, container_id)| (container_id, guild_id))
            .collect();

    let candidates: Vec<GuildCandidate> = world::character_map(&session.level)?
        .iter()
        .enumerate()
        .filter(|(_, entry)| !world::entry_is_player(entry))
        .filter_map(|(position, entry)| {
            let character_data = world::entry_character_data(entry)?;
            let save_parameter = world::entry_save_parameter(entry)?;
            Some(GuildCandidate {
                position,
                // A nil guid is "no guild", never guild zero.
                current_guild: props::guid_to_uuid(&character_data.group_id),
                owner: pal::param(save_parameter, "OwnerPlayerUId")
                    .and_then(props::as_uuid)
                    .filter(|uid| *uid != props::EMPTY_UUID),
                container: base_container_membership(save_parameter),
            })
        })
        .collect();

    let mut changes = Vec::new();
    let mut unresolved = 0usize;
    for candidate in candidates {
        // Both sources hand back an unfiltered guid: a guild group keyed by the nil guid
        // maps its members to nil, and a base detached from its guild carries nil in
        // `group_id_belong_to`. Writing either back is orphaning, so a nil is a source
        // that failed, not an answer -- it falls through, and then to `unresolved`.
        let mut resolved = match candidate.owner {
            Some(owner) => find_player_guild_id(session, owner)?,
            None => None,
        }
        .filter(|guild_id| *guild_id != props::EMPTY_UUID);
        if resolved.is_none() {
            resolved = candidate
                .container
                .and_then(|container_id| base_guild_by_container.get(&container_id).copied())
                .filter(|guild_id| *guild_id != props::EMPTY_UUID);
        }
        let Some(guild_id) = resolved else {
            unresolved += 1;
            continue;
        };
        if guild_id != candidate.current_guild {
            changes.push((candidate.position, guild_id));
        }
    }
    Ok((changes, unresolved))
}

/// The read-only pair `rebuild_guild_membership` would produce.
pub fn count_guild_membership_changes(
    session: &mut SaveSession,
) -> Result<(usize, usize), CoreError> {
    let (changes, unresolved) = guild_membership_targets(session)?;
    Ok((changes.len(), unresolved))
}

/// Reassigns every non-player pal to the guild that should own it, derived from its
/// owning player's membership or from the base whose worker container holds it. Returns
/// (reassigned, unresolved).
///
/// A pal that resolves to neither is left exactly as it is rather than orphaned: an
/// ownerless pal is what `delete_unreferenced_data` sweeps away, so guessing wrong here
/// would turn a membership bug into a deletion. No cache is invalidated because none is
/// keyed on a pal's group: `player_guild_map` is built from `GroupSaveDataMap`, which
/// this never touches, and `GuildSummary::pal_count` counts base-container membership.
pub fn rebuild_guild_membership(session: &mut SaveSession) -> Result<(usize, usize), CoreError> {
    let (changes, unresolved) = guild_membership_targets(session)?;
    if changes.is_empty() {
        return Ok((0, unresolved));
    }

    let mut reassigned = 0usize;
    let entries = world::character_map_mut(&mut session.level)?;
    for (position, guild_id) in changes {
        let Some(entry) = entries.get_mut(position) else {
            continue;
        };
        let Some(character_data) = world::entry_character_data_mut(entry) else {
            continue;
        };
        character_data.group_id = props::uuid_to_guid(guild_id);
        reassigned += 1;
    }
    Ok((reassigned, unresolved))
}
