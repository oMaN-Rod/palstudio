use super::*;

#[test]
fn restore_all_heals_a_sick_pal_and_recomputes_its_hp() {
    let (mut session, data) = session_with_owned_pals();
    let sick_id = restore_pal_id(RESTORE_FIRST_PAL);
    {
        let params = pal_parameters_mut(&mut session, sick_id);
        params.insert("WorkerSick", props::bool_property(true));
        params.insert("FullStomach", props::float_property(1.0));
        params.insert("SanityValue", props::float_property(3.0));
    }

    let (restored, _owners) = restore_all(&mut session, &data).expect("restore_all");
    assert_eq!(
        restored, 2,
        "every non-player entry is restored, the player is not"
    );

    let params = pal_parameters(&session, sick_id);
    assert!(
        param(params, "WorkerSick").is_none(),
        "the sickness marker must be gone"
    );
    assert_eq!(
        param(params, "SanityValue").and_then(props::as_f32),
        Some(100.0),
        "sanity must be restored to full"
    );
    assert!(
        param(params, "FullStomach")
            .and_then(props::as_f32)
            .unwrap_or(0.0)
            > 1.0,
        "the pal must be fed back up"
    );
    assert!(
        param(params, "Hp")
            .and_then(props::struct_props)
            .and_then(|inner| param(inner, "Value"))
            .and_then(props::as_i64)
            .unwrap_or(0)
            > 1,
        "Hp must be recomputed off the level and talents, not left at the seeded 1"
    );
}

/// The player entry carries a sickness marker of its own, and must keep it.
#[test]
fn restore_all_leaves_player_entries_alone() {
    let (mut session, data) = session_with_owned_pals();
    restore_all(&mut session, &data).expect("restore_all");

    let params = pal_parameters(&session, restore_pal_id(RESTORE_PLAYER));
    assert!(
        param(params, "PhysicalHealth").is_some(),
        "a player is not a pal and must not be healed by this command"
    );
}

#[test]
fn restore_all_gives_an_ownerless_pal_the_owner_of_the_container_holding_it() {
    let (mut session, data) = session_with_owned_pals();
    let cleared_id = restore_pal_id(RESTORE_SECOND_PAL);
    pal_parameters_mut(&mut session, cleared_id)
        .0
        .shift_remove(&PropertyKey::from("OwnerPlayerUId"));

    let (_restored, owners) = restore_all(&mut session, &data).expect("restore_all");
    assert_eq!(owners, 1, "exactly the pal we orphaned gets an owner back");

    let params = pal_parameters(&session, cleared_id);
    assert_eq!(
        param(params, "OwnerPlayerUId").and_then(props::as_uuid),
        Some(restore_pal_id(RESTORE_PLAYER)),
        "the owner must have been restored from the container that holds it"
    );
}

/// Real saves spell the key `SlotId`; pals this module writes spell it `SlotID`.
/// Reading only one spelling would silently assign no owner to half of them.
#[test]
fn restore_all_resolves_the_container_under_either_spelling_of_the_slot_key() {
    let (mut session, data) = session_with_owned_pals();
    let cleared_id = restore_pal_id(RESTORE_SECOND_PAL);
    {
        let params = pal_parameters_mut(&mut session, cleared_id);
        let slot = params
            .0
            .shift_remove(&PropertyKey::from("SlotID"))
            .expect("the fixture writes SlotID");
        params.insert("SlotId", slot);
        params.0.shift_remove(&PropertyKey::from("OwnerPlayerUId"));
    }

    let (_restored, owners) = restore_all(&mut session, &data).expect("restore_all");
    assert_eq!(owners, 1, "the lowercase spelling must resolve too");
}

#[test]
fn restore_all_leaves_a_pal_in_no_container_ownerless_rather_than_guessing() {
    let (mut session, data) = session_with_owned_pals();
    let cleared_id = restore_pal_id(RESTORE_SECOND_PAL);
    {
        let params = pal_parameters_mut(&mut session, cleared_id);
        params.insert(
            "SlotID",
            slot_property(restore_pal_id("99999999-9999-9999-9999-999999999999"), 0),
        );
        params.0.shift_remove(&PropertyKey::from("OwnerPlayerUId"));
    }

    let (restored, owners) = restore_all(&mut session, &data).expect("restore_all");
    assert_eq!(
        owners, 0,
        "an owner may only come from a container, never a guess"
    );
    assert_eq!(
        restored, 2,
        "it is still healed even though it gains no owner"
    );
    assert!(
        param(pal_parameters(&session, cleared_id), "OwnerPlayerUId").is_none(),
        "no owner may be invented for it"
    );
}

/// A stale `pal_owner_counts` makes `player.pal_count` read low for the rest
/// of the session -- a wrong answer with no error.
#[test]
fn restore_all_drops_the_owner_count_cache_only_when_it_assigned_an_owner() {
    let (mut session, data) = session_with_owned_pals();
    session.caches.pal_owner_counts =
        Some(std::collections::HashMap::from([(uuid::Uuid::nil(), 1)]));
    restore_all(&mut session, &data).expect("restore_all");
    assert!(
        session.caches.pal_owner_counts.is_some(),
        "assigning no owner cannot change any player's pal count"
    );

    pal_parameters_mut(&mut session, restore_pal_id(RESTORE_SECOND_PAL))
        .0
        .shift_remove(&PropertyKey::from("OwnerPlayerUId"));
    restore_all(&mut session, &data).expect("restore_all");
    assert!(
        session.caches.pal_owner_counts.is_none(),
        "an assigned owner raises that player's pal count and must drop the cache"
    );
}

#[test]
fn count_restorable_predicts_restore_all_without_writing_anything() {
    let (mut session, data) = session_with_owned_pals();
    pal_parameters_mut(&mut session, restore_pal_id(RESTORE_SECOND_PAL))
        .0
        .shift_remove(&PropertyKey::from("OwnerPlayerUId"));

    let predicted = count_restorable(&mut session).expect("count_restorable");
    let before = pal_parameters(&session, restore_pal_id(RESTORE_FIRST_PAL)).clone();

    let actual = restore_all(&mut session, &data).expect("restore_all");
    assert_eq!(
        predicted, actual,
        "a dry run that under-reports loses user data"
    );
    assert_ne!(
        &before,
        pal_parameters(&session, restore_pal_id(RESTORE_FIRST_PAL)),
        "the real run must actually write, or the parity above is vacuous"
    );
}

#[test]
fn restore_all_skips_a_player_whose_sav_was_never_loaded_rather_than_failing() {
    let (mut session, data) = session_with_owned_pals();
    let stranger = restore_pal_id("77777777-7777-7777-7777-777777777777");
    session.player_summaries.insert(
        stranger,
        crate::dto::summary::PlayerSummary {
            uid: stranger,
            nickname: "Never opened".to_string(),
            level: None,
            guild_id: None,
            pal_count: 0,
            last_online_time: None,
            loaded: false,
        },
    );
    pal_parameters_mut(&mut session, restore_pal_id(RESTORE_SECOND_PAL))
        .0
        .shift_remove(&PropertyKey::from("OwnerPlayerUId"));

    let (restored, owners) = restore_all(&mut session, &data)
        .expect("one unloaded player must not abort the whole restore");
    assert_eq!((restored, owners), (2, 1));
}
