use super::*;
use crate::dispatcher::HandlerCtx;
use crate::test_support::TestContext;
use serde_json::json;
use std::fs;

/// Builds a tiny data/json tree exercising every merge rule.
fn write_fixture_tree(json_dir: &std::path::Path) {
    fs::create_dir_all(json_dir.join("l10n/en")).unwrap();
    fs::write(
        json_dir.join("active_skills.json"),
        r#"{"Fireball": {"power": 30}, "NoL10n": {"power": 1}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/active_skills.json"),
        r#"{"Fireball": {"localized_name": "Ignis Blast", "description": "burns"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("elements.json"),
        r#"{"Fire": {"badge_icon": "f.png"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/elements.json"),
        r#"{"Fire": {"localized_name": "Feuer"}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("items.json"), r#"{"Sword": {"tier": 2}}"#).unwrap();
    fs::write(
        json_dir.join("l10n/en/items.json"),
        r#"{"Sword": {"localized_name": "Schwert", "description": "stabby"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("missions.json"),
        r#"{"M1": {"quest_type": "EPalQuestType::Sub", "rewards": {"gold": 5}}, "M2": {}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("l10n/en/missions.json"), r#"{}"#).unwrap();
    fs::write(
        json_dir.join("buildings.json"),
        r#"{"Bench": {"category": "work"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/buildings.json"),
        r#"{"Bench": {"localized_name": "Werkbank", "description": "craft"}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("exp.json"), r#"{"1": {"TotalEXP": 0}}"#).unwrap();
    fs::write(json_dir.join("l10n/en/ui.json"), r#"{"health": "Health"}"#).unwrap();
    fs::write(
        json_dir.join("pals.json"),
        r#"{"PinkCat": {"code_name": "PinkCat"}, "Mystery": {"code_name": "Mystery"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/pals.json"),
        r#"{"PinkCat": {"localized_name": "Cattiva", "description": "cheeky"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("lab_research.json"),
        r#"{"R1": {"cost": 100}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("l10n/en/lab_research.json"), r#"{}"#).unwrap();
    // Distinct content per file, so a handler that reads the wrong file
    // (or emits the wrong response type) is caught.
    fs::write(
        json_dir.join("passive_skills.json"),
        r#"{"Vampiric": {"power": 5}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/passive_skills.json"),
        r#"{"Vampiric": {"localized_name": "Vampirism", "description": "drains"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("technologies.json"),
        r#"{"Bow": {"tier": 1}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/technologies.json"),
        r#"{"Bow": {"localized_name": "Bogen", "description": "shoots"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/work_suitability.json"),
        r#"{"Kindling": "Kindling Work"}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("friendship.json"),
        r#"{"1": {"NextFriendshipPoint": 100}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("fast_travel_points.json"),
        r#"{"FT1": {"x": 1}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/fast_travel_points.json"),
        r#"{"FT1": {"localized_name": "Beach"}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("effigies.json"), r#"{"Eff1": {"x": 2}}"#).unwrap();
    fs::write(
        json_dir.join("relics.json"),
        r#"{"Rel1": {"x": 3, "relic_type": "jump_power"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("map_object_footprints.json"),
        r#"{"PalBoxV2": {"sx": 500, "sy": 400, "sz": 390, "ox": -150, "oy": 0, "oz": 200, "typeA": "Other"}}"#,
    )
    .unwrap();
    // Marker layers. Some real artifacts are top-level arrays rather than
    // objects, so the fixtures keep both shapes.
    fs::write(
        json_dir.join("towers.json"),
        r#"{"Tower1": {"class": "BP_PalBossTower_C", "x": 7}}"#,
    )
    .unwrap();
    fs::write(json_dir.join("notes.json"), r#"{"Day0": {"x": 8}}"#).unwrap();
    fs::write(
        json_dir.join("eggs_spawners.json"),
        r#"[{"class": "spawner", "x": 9}]"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("chests.json"),
        r#"[{"class": "chest", "x": 10}]"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("camps.json"),
        r#"[{"class": "camp", "x": 11}]"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/towers.json"),
        r#"{"Tower1": {"localized_name": "Rayne Syndicate Tower"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/relics.json"),
        r#"{"jump_power": {"localized_name": "Jump Power"}}"#,
    )
    .unwrap();
    fs::write(
        json_dir.join("l10n/en/camps.json"),
        r#"{"0": {"localized_name": "First Camp"}}"#,
    )
    .unwrap();
}

macro_rules! run_handler {
    ($test:ident, $handler:ident) => {{
        let mut ctx = HandlerCtx {
            session: &mut $test.session,
            app: &$test.app,
            emitter: &$test.emitter,
            blueprints: &mut $test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        };
        $handler(&mut ctx).await.unwrap();
        $test.next_frame_json()
    }};
}

#[tokio::test]
async fn active_skills_merge_with_l10n_fallback() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_active_skills);
    assert_eq!(frame["type"], "get_active_skills");
    assert_eq!(
        frame["data"]["Fireball"],
        json!({"id": "Fireball", "localized_name": "Ignis Blast",
               "description": "burns", "details": {"power": 30}})
    );
    assert_eq!(
        frame["data"]["NoL10n"],
        json!({"id": "NoL10n", "localized_name": "NoL10n",
               "description": "", "details": {"power": 1}})
    );
}

#[tokio::test]
async fn elements_take_only_localized_name_from_l10n() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_elements);
    assert_eq!(frame["type"], "get_elements");
    assert_eq!(
        frame["data"]["Fire"],
        json!({"localized_name": "Feuer", "badge_icon": "f.png"})
    );
}

#[tokio::test]
async fn passive_skills_merge_with_l10n() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_passive_skills);
    assert_eq!(frame["type"], "get_passive_skills");
    assert_eq!(
        frame["data"]["Vampiric"],
        json!({"id": "Vampiric", "localized_name": "Vampirism",
               "description": "drains", "details": {"power": 5}})
    );
}

#[tokio::test]
async fn technologies_merge_with_l10n() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_technologies);
    assert_eq!(frame["type"], "get_technologies");
    assert_eq!(
        frame["data"]["Bow"],
        json!({"id": "Bow", "localized_name": "Bogen",
               "description": "shoots", "details": {"tier": 1}})
    );
}

#[tokio::test]
async fn items_wrap_details_and_info() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_items);
    assert_eq!(frame["type"], "get_items");
    assert_eq!(
        frame["data"]["Sword"],
        json!({"id": "Sword", "details": {"tier": 2},
               "info": {"localized_name": "Schwert", "description": "stabby"}})
    );
}

#[tokio::test]
async fn missions_default_quest_type_and_rewards() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_missions);
    assert_eq!(frame["type"], "get_missions");
    assert_eq!(
        frame["data"]["M1"],
        json!({"id": "M1", "localized_name": "M1", "description": "",
               "quest_type": "Sub", "rewards": {"gold": 5}})
    );
    assert_eq!(
        frame["data"]["M2"],
        json!({"id": "M2", "localized_name": "M2", "description": "",
               "quest_type": "Main", "rewards": {}})
    );
}

/// `run_handler!`'s counterpart for the handlers that take a request
/// payload; yields the `Result` so the error paths stay assertable.
macro_rules! run_handler_with_data {
    ($test:ident, $handler:ident, $data:expr) => {{
        let mut ctx = HandlerCtx {
            session: &mut $test.session,
            app: &$test.app,
            emitter: &$test.emitter,
            blueprints: &mut $test.blueprints,
            is_loopback: false,
            write_allowed: true,
            mod_verification_subscribed: None,
            attachment: None,
        };
        $handler($data, &mut ctx).await
    }};
}

const FIXTURE_BASE_ID: &str = "11111111-1111-1111-1111-111111111111";
const FIXTURE_OTHER_BASE_ID: &str = "22222222-2222-2222-2222-222222222222";
const FIXTURE_INSTANCE_ID: &str = "33333333-3333-3333-3333-333333333333";
const FIXTURE_BUILDER_ID: &str = "44444444-4444-4444-4444-444444444444";

/// A world holding exactly one `MapObjectSaveData` element, a `PalBoxV2`
/// belonging to `FIXTURE_BASE_ID`.
fn level_with_one_structure() -> ps_core::ue::Save {
    use ps_core::ue::games::palworld::{
        PalMapModel, PalMapObjectHp, PalStageInstanceId, PalTransform,
    };
    use ps_core::ue::{
        Double, FGuid, Header, PackageVersion, Properties, Property, PropertySchemas, Quat,
        Root, Save, StructValue, ValueVec, Vector,
    };

    fn guid(text: &str) -> FGuid {
        serde_json::from_value(Value::String(text.to_string())).unwrap()
    }

    let model = PalMapModel {
        instance_id: guid(FIXTURE_INSTANCE_ID),
        concrete_model_instance_id: FGuid::nil(),
        base_camp_id_belong_to: guid(FIXTURE_BASE_ID),
        group_id_belong_to: FGuid::nil(),
        hp: PalMapObjectHp {
            current: 40,
            max: 100,
        },
        initial_transform_cache: PalTransform {
            rotation: Quat {
                x: Double(0.0),
                y: Double(0.0),
                z: Double(0.0),
                w: Double(1.0),
            },
            translation: Vector {
                x: Double(10.0),
                y: Double(20.0),
                z: Double(30.0),
            },
            scale: Vector {
                x: Double(2.0),
                y: Double(3.0),
                z: Double(4.0),
            },
        },
        repair_work_id: FGuid::nil(),
        owner_spawner_level_object_instance_id: FGuid::nil(),
        owner_instance_id: FGuid::nil(),
        build_player_uid: guid(FIXTURE_BUILDER_ID),
        interact_restrict_type: 0,
        deterioration_damage: 0.0,
        stage_instance_id_belong_to: PalStageInstanceId {
            id: FGuid::nil(),
            valid: 0,
        },
        unknown_bytes: vec![],
    };

    let mut model_props = Properties::default();
    model_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(ps_core::ue::PalStruct::MapModel(
            Box::new(model),
        ))),
    );
    let mut object_props = Properties::default();
    object_props.insert("MapObjectId", Property::Name("PalBoxV2".to_string()));
    object_props.insert("Model", Property::Struct(StructValue::Struct(model_props)));

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "MapObjectSaveData",
        Property::Array(ValueVec::Struct(vec![StructValue::Struct(object_props)])),
    );
    let mut root_properties = Properties::default();
    root_properties.insert(
        "worldSaveData",
        Property::Struct(StructValue::Struct(world_save_data)),
    );

    Save {
        header: Header {
            magic: 0,
            save_game_version: 0,
            package_version: PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: PropertySchemas::default(),
        root: Root {
            save_game_type: String::new(),
            properties: root_properties,
        },
        extra: Vec::new(),
    }
}

fn test_with_one_structure(test: &mut TestContext) {
    test.session.save = Some(ps_core::session::SaveSession::new_for_tests(
        ps_core::session::SaveKind::InMemory,
        level_with_one_structure(),
    ));
}

#[tokio::test]
async fn map_object_footprints_pass_through_unchanged() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_map_object_footprints);
    assert_eq!(frame["type"], "get_map_object_footprints");
    assert_eq!(frame["data"]["PalBoxV2"]["sx"], 500);
    assert_eq!(frame["data"]["PalBoxV2"]["typeA"], "Other");
}

#[tokio::test]
async fn base_structures_emit_the_requested_base_and_its_structures() {
    let mut test = TestContext::new(write_fixture_tree).await;
    test_with_one_structure(&mut test);

    run_handler_with_data!(
        test,
        handle_get_base_structures,
        json!({"base_id": FIXTURE_BASE_ID})
    )
    .unwrap();

    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_base_structures");
    assert_eq!(frame["data"]["base_id"], FIXTURE_BASE_ID);
    assert_eq!(
        frame["data"]["structures"],
        json!([{
            "instance_id": FIXTURE_INSTANCE_ID,
            "map_object_id": "PalBoxV2",
            "x": 10.0,
            "y": 20.0,
            "z": 30.0,
            "yaw": 0.0,
            "scale_x": 2.0,
            "scale_y": 3.0,
            "scale_z": 4.0,
            "hp_current": 40,
            "hp_max": 100,
            "build_player_uid": FIXTURE_BUILDER_ID,
        }])
    );
}

#[tokio::test]
async fn base_structures_are_empty_for_a_base_with_nothing_placed() {
    let mut test = TestContext::new(write_fixture_tree).await;
    test_with_one_structure(&mut test);

    run_handler_with_data!(
        test,
        handle_get_base_structures,
        json!({"base_id": FIXTURE_OTHER_BASE_ID})
    )
    .unwrap();

    let frame = test.next_frame_json();
    assert_eq!(frame["data"]["base_id"], FIXTURE_OTHER_BASE_ID);
    assert_eq!(frame["data"]["structures"], json!([]));
}

#[tokio::test]
async fn base_structures_without_a_base_id_is_an_error_not_an_empty_list() {
    let mut test = TestContext::new(write_fixture_tree).await;
    test_with_one_structure(&mut test);

    run_handler_with_data!(test, handle_get_base_structures, json!({})).unwrap();

    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_base_structures");
    assert!(
        frame["data"]["error"].is_string(),
        "absent base_id must surface an error"
    );
    assert!(
        frame["data"].get("structures").is_none(),
        "absent base_id must not emit a structures list"
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn base_structures_without_a_loaded_save_answer_with_an_error_field() {
    let mut test = TestContext::new(write_fixture_tree).await;

    run_handler_with_data!(
        test,
        handle_get_base_structures,
        json!({"base_id": FIXTURE_BASE_ID})
    )
    .unwrap();

    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_base_structures");
    assert_eq!(frame["data"]["base_id"], FIXTURE_BASE_ID);
    assert_eq!(frame["data"]["error"], "No save file loaded");
}

#[tokio::test]
async fn buildings_flatten_details() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_buildings);
    assert_eq!(frame["type"], "get_buildings");
    assert_eq!(
        frame["data"]["Bench"],
        json!({"localized_name": "Werkbank", "description": "craft", "category": "work"})
    );
}

#[tokio::test]
async fn raw_forwarders_send_files_verbatim() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_exp_data);
    assert_eq!(frame["type"], "get_exp_data");
    assert_eq!(frame["data"], json!({"1": {"TotalEXP": 0}}));

    // Missing file → empty object.
    let frame = run_handler!(test, handle_get_dungeons);
    assert_eq!(frame["type"], "get_dungeons");
    assert_eq!(frame["data"], json!({}));
}

#[tokio::test]
async fn get_bosses_returns_the_raw_file() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_bosses);
    assert_eq!(frame["type"], "get_bosses");
    assert!(
        frame["data"].is_object(),
        "bosses payload must be an object"
    );
}

#[tokio::test]
async fn get_relics_returns_the_raw_file() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_relics);
    assert_eq!(frame["type"], "get_relics");
    assert_eq!(
        frame["data"]["Rel1"],
        json!({"x": 3, "relic_type": "jump_power"})
    );
}

#[tokio::test]
async fn remaining_raw_forwarders_send_correct_file_and_type() {
    // These three share raw_file()'s plumbing; pin each one's GameData key
    // and response type so a mix-up (e.g. friendship_data reading
    // fast_travel_points.json) is caught.
    let mut test = TestContext::new(write_fixture_tree).await;

    let frame = run_handler!(test, handle_get_work_suitability);
    assert_eq!(frame["type"], "get_work_suitability");
    assert_eq!(frame["data"], json!({"Kindling": "Kindling Work"}));

    let frame = run_handler!(test, handle_get_friendship_data);
    assert_eq!(frame["type"], "get_friendship_data");
    assert_eq!(frame["data"], json!({"1": {"NextFriendshipPoint": 100}}));

    let frame = run_handler!(test, handle_get_effigies);
    assert_eq!(frame["type"], "get_effigies");
    assert_eq!(frame["data"], json!({"Eff1": {"x": 2}}));
}

#[tokio::test]
async fn fast_travel_points_merge_with_l10n_and_keep_class() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_fast_travel_points);
    assert_eq!(frame["type"], "get_fast_travel_points");
    assert_eq!(
        frame["data"]["FT1"],
        json!({"x": 1, "localized_name": "Beach"})
    );
}

#[tokio::test]
async fn ui_common_response_is_typed_get_active_skills() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_ui_common);
    assert_eq!(frame["type"], "get_active_skills");
    assert_eq!(frame["data"], json!({"health": "Health"}));
}

#[tokio::test]
async fn version_reports_cargo_package_version() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_version);
    assert_eq!(frame["type"], "get_version");
    assert_eq!(frame["data"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn pals_append_localization_into_base_entries() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_pals);
    assert_eq!(frame["type"], "get_pals");
    assert_eq!(
        frame["data"]["PinkCat"],
        json!({"code_name": "PinkCat", "localized_name": "Cattiva", "description": "cheeky"})
    );
    assert_eq!(
        frame["data"]["Mystery"],
        json!({"code_name": "Mystery", "localized_name": "Mystery",
               "description": "No description available"})
    );
}

#[tokio::test]
async fn map_layer_serves_one_layer_keyed_by_its_id() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["notes"]})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert_eq!(
        frame["data"]["layers"],
        json!({"notes": {"Day0": {"x": 8}}})
    );
    test.assert_no_more_frames();
}

async fn set_language(test: &TestContext, language: &str) {
    ps_db::settings::update_settings(
        &*test.app.driver,
        &ps_db::settings::SettingsUpdate {
            language: language.to_string(),
            clone_prefix: "©️".into(),
            new_pal_prefix: "🆕".into(),
            debug_mode: false,
            cheat_mode: false,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn map_layer_folds_localized_name_from_the_l10n_table() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["towers"]})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(
        frame["data"]["layers"]["towers"]["Tower1"],
        json!({"class": "BP_PalBossTower_C", "x": 7,
               "localized_name": "Rayne Syndicate Tower"})
    );
}

#[tokio::test]
async fn map_layer_without_an_l10n_table_is_served_unchanged() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["effigies"]}))
        .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(
        frame["data"]["layers"]["effigies"],
        json!({"Eff1": {"x": 2}})
    );
}

#[tokio::test]
async fn map_layer_does_not_name_entries_the_l10n_table_does_not_cover() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["relics"]})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(
        frame["data"]["layers"]["relics"]["Rel1"],
        json!({"x": 3, "relic_type": "jump_power"})
    );
}

#[tokio::test]
async fn map_layer_passes_array_shaped_artifacts_through_untouched() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(
        test,
        handle_get_map_layer,
        json!({"layers": ["camps", "eggs_spawners"]})
    )
    .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(
        frame["data"]["layers"]["camps"],
        json!([{"class": "camp", "x": 11}])
    );
    assert_eq!(
        frame["data"]["layers"]["eggs_spawners"],
        json!([{"class": "spawner", "x": 9}])
    );
}

#[tokio::test]
async fn map_layer_in_a_language_without_l10n_serves_the_raw_artifact() {
    let mut test = TestContext::new(write_fixture_tree).await;
    set_language(&test, "de").await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["towers"]})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(
        frame["data"]["layers"]["towers"]["Tower1"],
        json!({"class": "BP_PalBossTower_C", "x": 7})
    );
}

#[tokio::test]
async fn map_layer_batches_every_requested_layer_into_one_response() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(
        test,
        handle_get_map_layer,
        json!({"layers": ["notes", "chests", "camps"]})
    )
    .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert_eq!(frame["data"]["layers"]["notes"], json!({"Day0": {"x": 8}}));
    assert_eq!(
        frame["data"]["layers"]["chests"],
        json!([{"class": "chest", "x": 10}])
    );
    assert_eq!(
        frame["data"]["layers"]["camps"],
        json!([{"class": "camp", "x": 11}])
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn map_layer_serves_the_later_artifacts() {
    let mut test = TestContext::new(|json_dir| {
        std::fs::write(
            json_dir.join("ancient_ruins.json"),
            r#"{"GUID1": {"class": "shrine", "x": 3}}"#,
        )
        .unwrap();
        std::fs::write(
            json_dir.join("kinship_peach.json"),
            r#"[{"name": "peach", "x": 5}]"#,
        )
        .unwrap();
        std::fs::write(
            json_dir.join("skill_fruits.json"),
            r#"[{"name": "fruit", "x": 7}]"#,
        )
        .unwrap();
    })
    .await;
    run_handler_with_data!(
        test,
        handle_get_map_layer,
        json!({"layers": ["ancient_ruins", "kinship_peach", "skill_fruits"]})
    )
    .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert!(
        frame["data"].get("error").is_none(),
        "these ids must be allowlisted, got: {}",
        frame["data"]
    );
    assert_eq!(
        frame["data"]["layers"]["ancient_ruins"],
        json!({"GUID1": {"class": "shrine", "x": 3}})
    );
    assert_eq!(
        frame["data"]["layers"]["kinship_peach"],
        json!([{"name": "peach", "x": 5}])
    );
    assert_eq!(
        frame["data"]["layers"]["skill_fruits"],
        json!([{"name": "fruit", "x": 7}])
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn map_layer_rejects_an_id_outside_the_allowlist() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(
        test,
        handle_get_map_layer,
        json!({"layers": ["towers", "../pals"]})
    )
    .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert!(
        frame["data"]["error"]
            .as_str()
            .is_some_and(|error| error.contains("../pals")),
        "the error must name the offending layer id, got: {}",
        frame["data"]
    );
    assert!(
        frame["data"].get("layers").is_none(),
        "a rejected request must not emit a partial layer map"
    );
    test.assert_no_more_frames();
}

#[tokio::test]
async fn map_layer_with_no_layers_requested_is_an_error() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": []})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert!(
        frame["data"]["error"].is_string(),
        "an empty request must surface an error"
    );
    assert!(frame["data"].get("layers").is_none());
    test.assert_no_more_frames();
}

#[tokio::test]
async fn map_layer_with_a_malformed_payload_is_an_error() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({})).unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["type"], "get_map_layer");
    assert!(frame["data"]["error"].is_string());
    test.assert_no_more_frames();
}

/// An allowlisted layer whose file is absent keeps `raw_file`'s empty-object
/// answer: the key is still present, so the client resolves.
#[tokio::test]
async fn map_layer_answers_an_absent_artifact_with_an_empty_object() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(test, handle_get_map_layer, json!({"layers": ["dungeons"]}))
        .unwrap();
    let frame = test.next_frame_json();
    assert_eq!(frame["data"]["layers"]["dungeons"], json!({}));
}

#[tokio::test]
async fn map_layer_and_get_fast_travel_points_agree_on_shape() {
    let mut test = TestContext::new(write_fixture_tree).await;
    run_handler_with_data!(
        test,
        handle_get_map_layer,
        json!({"layers": ["fast_travel_points"]})
    )
    .unwrap();
    let batched = test.next_frame_json();
    assert_eq!(
        batched["data"]["layers"]["fast_travel_points"]["FT1"],
        json!({"x": 1, "localized_name": "Beach"})
    );

    let bespoke = run_handler!(test, handle_get_fast_travel_points);
    assert_eq!(
        batched["data"]["layers"]["fast_travel_points"],
        bespoke["data"]
    );
}

#[tokio::test]
async fn lab_research_fallback_description_is_null() {
    let mut test = TestContext::new(write_fixture_tree).await;
    let frame = run_handler!(test, handle_get_lab_research);
    assert_eq!(frame["type"], "get_lab_research");
    assert_eq!(
        frame["data"]["R1"],
        json!({"id": "R1", "localized_name": "R1", "description": null,
               "details": {"cost": 100}})
    );
}
