use crate::common;

use ps_core::domain::{guild, guild_tail, world};
use ps_core::props;
use ps_core::session::SaveSession;
use ps_core::ue::{PalStruct, Property, StructValue};
use uuid::Uuid;

// world1: two guilds, each with one player (its admin); only the first owns a base.
const SOURCE_GUILD: &str = "54491484-4e6c-7327-70b2-868f350929f6";
const TARGET_GUILD: &str = "004e71b6-4166-2b71-eb6a-539ae931ca34";
const BASE_ID: &str = "4bb24de8-4965-af19-f596-e296089e8ab0";

fn guild_base_ids(session: &SaveSession, guild_id: Uuid) -> Vec<Uuid> {
    let entries = world::group_map(&session.level).unwrap();
    let entry = entries
        .iter()
        .find(|e| props::as_uuid(&e.key) == Some(guild_id))
        .unwrap();
    let guild = guild_tail::as_guild(guild_tail::entry_group_data(entry).unwrap()).unwrap();
    guild.base_ids.iter().map(props::guid_to_uuid).collect()
}

fn guild_admin(session: &SaveSession, guild_id: Uuid) -> Uuid {
    let entries = world::group_map(&session.level).unwrap();
    let entry = entries
        .iter()
        .find(|e| props::as_uuid(&e.key) == Some(guild_id))
        .unwrap();
    guild_tail::guild_admin_uid(
        guild_tail::as_guild(guild_tail::entry_group_data(entry).unwrap()).unwrap(),
    )
}

/// `(group_id_belong_to, build_player_uid)` of every map object in the base.
fn base_structure_owners(session: &SaveSession, base_id: Uuid) -> Vec<(Uuid, Uuid)> {
    let values = world::map_object_values(&session.level).unwrap().unwrap();
    values
        .iter()
        .filter_map(|value| {
            let StructValue::Struct(object) = value else {
                return None;
            };
            let model = props::get(object, &["Model", "RawData"])?;
            let Property::Struct(StructValue::Game(PalStruct::MapModel(model))) = model else {
                return None;
            };
            (props::guid_to_uuid(&model.base_camp_id_belong_to) == base_id).then(|| {
                (
                    props::guid_to_uuid(&model.group_id_belong_to),
                    props::guid_to_uuid(&model.build_player_uid),
                )
            })
        })
        .collect()
}

fn base_camp_guild(session: &SaveSession, base_id: Uuid) -> Uuid {
    let entries = world::base_camp_map(&session.level).unwrap().unwrap();
    let entry = entries
        .iter()
        .find(|e| props::as_uuid(&e.key) == Some(base_id))
        .unwrap();
    guild::base_guild_and_container(entry).unwrap().0
}

#[test]
fn moving_a_base_rebinds_the_base_its_structures_and_both_guild_lists() {
    let mut session = common::load_fixture_session("world1");
    let source: Uuid = SOURCE_GUILD.parse().unwrap();
    let target: Uuid = TARGET_GUILD.parse().unwrap();
    let base_id: Uuid = BASE_ID.parse().unwrap();
    let structures_before = base_structure_owners(&session, base_id).len();
    assert!(
        structures_before > 0,
        "setup: the fixture base has structures"
    );

    let outcome = guild::move_base_to_guild(&mut session, base_id, target, None).expect("move");

    let admin = guild_admin(&session, target);
    assert_eq!(outcome.source_guild_id, source);
    assert_eq!(
        outcome.owner_player_uid, admin,
        "no owner given: the target's admin owns it"
    );
    assert_eq!(outcome.structures_moved, structures_before);
    assert_eq!(base_camp_guild(&session, base_id), target);
    assert!(
        !guild_base_ids(&session, source).contains(&base_id),
        "source guild lets go"
    );
    assert!(
        guild_base_ids(&session, target).contains(&base_id),
        "target guild takes it"
    );
    for (guild_id, builder) in base_structure_owners(&session, base_id) {
        assert_eq!(
            guild_id, target,
            "every structure belongs to the target guild"
        );
        assert!(
            builder.is_nil() || builder == admin,
            "a builder is rebound to the owner"
        );
    }
    assert_eq!(
        base_structure_owners(&session, base_id).len(),
        structures_before,
        "a move neither drops nor duplicates structures"
    );
}

#[test]
fn moving_a_base_to_its_own_guild_or_to_a_non_member_owner_is_refused_untouched() {
    let mut session = common::load_fixture_session("world1");
    let source: Uuid = SOURCE_GUILD.parse().unwrap();
    let target: Uuid = TARGET_GUILD.parse().unwrap();
    let base_id: Uuid = BASE_ID.parse().unwrap();
    let outsider = guild_admin(&session, source);

    assert!(guild::move_base_to_guild(&mut session, base_id, source, None).is_err());
    assert!(guild::move_base_to_guild(&mut session, base_id, target, Some(outsider)).is_err());
    assert!(guild::move_base_to_guild(&mut session, Uuid::new_v4(), target, None).is_err());

    assert_eq!(
        base_camp_guild(&session, base_id),
        source,
        "a refused move writes nothing"
    );
    assert!(guild_base_ids(&session, source).contains(&base_id));
}
