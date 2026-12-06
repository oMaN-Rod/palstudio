use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;
use std::path::PathBuf;

use crate::dto::summary::{GuildSummary, PlayerSummary};
use crate::error::CoreError;
use crate::progress::ProgressSink;
use crate::props;
use uuid::Uuid;

#[derive(Debug)]
pub enum SaveKind {
    Steam {
        level_path: std::path::PathBuf,
    },
    GamePass {
        container_id: String,
    },
    InMemory,
}

/// A player's `.sav`/`_dps.sav` payload, either as on-disk paths (Steam/local
/// loads) or as in-memory bytes (GamePass container reads, web zip uploads).
#[derive(Debug, Clone)]
pub enum PlayerFileData {
    Paths {
        sav: Option<PathBuf>,
        dps: Option<PathBuf>,
    },
    Bytes {
        sav: Option<Vec<u8>>,
        dps: Option<Vec<u8>>,
    },
}

impl PlayerFileData {
    pub fn sav_bytes(&self) -> Result<Option<Vec<u8>>, CoreError> {
        match self {
            PlayerFileData::Paths {
                sav: Some(path), ..
            } => Ok(Some(std::fs::read(path)?)),
            PlayerFileData::Bytes {
                sav: Some(bytes), ..
            } => Ok(Some(bytes.clone())),
            _ => Ok(None),
        }
    }

    pub fn dps_bytes(&self) -> Result<Option<Vec<u8>>, CoreError> {
        match self {
            PlayerFileData::Paths {
                dps: Some(path), ..
            } => Ok(Some(std::fs::read(path)?)),
            PlayerFileData::Bytes {
                dps: Some(bytes), ..
            } => Ok(Some(bytes.clone())),
            _ => Ok(None),
        }
    }
}

pub type PlayerSaveBytes = (Vec<u8>, Option<Vec<u8>>);

pub struct LoadedPlayer {
    pub uid: Uuid,
    pub sav: crate::ue::Save,
    pub dps: Option<crate::ue::Save>,
}

impl LoadedPlayer {
    /// Primes both files' write schemas at the parse, so no edit path can forget to.
    pub fn new(uid: Uuid, mut sav: crate::ue::Save, dps: Option<crate::ue::Save>) -> Self {
        crate::domain::player::ensure_player_sav_schemas(&mut sav);
        let dps = dps.map(|mut dps| {
            crate::domain::pal::ensure_slot_pal_schemas(&mut dps);
            dps
        });
        Self { uid, sav, dps }
    }
}

/// Lazily built lookup caches over `SaveSession::level`, populated on first
/// use by `domain::world`.
///
/// Every mutation that inserts or removes a character-map/container-map entry
/// MUST call `SaveSession::invalidate_performance_caches`. Nothing enforces
/// this, and a stale index silently resolves the wrong pal.
///
/// `HashMap` is safe here: each is resolved one key at a time, never iterated
/// for wire output, so their iteration order cannot leak.
#[derive(Default)]
pub struct WorldCaches {
    /// InstanceId → `CharacterSaveParameterMap` position.
    pub character_index: Option<HashMap<Uuid, usize>>,
    /// key.ID → `ItemContainerSaveData` position.
    pub item_container_index: Option<HashMap<Uuid, usize>>,
    /// key.ID → `CharacterContainerSaveData` position.
    pub character_container_index: Option<HashMap<Uuid, usize>>,
    /// `RawData.id.local_id_in_created_world` → `DynamicItemSaveData` position.
    pub dynamic_item_index: Option<HashMap<Uuid, usize>>,
    /// player uid → number of pals that player owns.
    pub pal_owner_counts: Option<HashMap<Uuid, i64>>,
    /// player uid → guild id.
    pub player_guild_map: Option<HashMap<Uuid, Uuid>>,
}

/// A loaded world save: `Level.sav` plus the indexes and summaries that serve
/// on-demand detail loads without re-parsing the whole tree.
pub struct SaveSession {
    pub kind: SaveKind,
    pub world_name: String,
    pub level: crate::ue::Save,
    /// The save's on-disk path (Steam) or GamePass save id; stable on the wire.
    pub save_id: String,
    pub save_type_label: &'static str,
    /// `level_sav_bytes.len() + 33`. The 33-byte offset is part of the
    /// `loaded_save_files.size` wire contract the frontend expects.
    pub size: u64,
    pub level_meta: Option<crate::ue::Save>,
    pub world_option: Option<crate::ue::Save>,
    /// Gates every write. A user who never opens the editor must not have
    /// WorldOption.sav rewritten: re-compressing yields an identical GVAS payload but
    /// not necessarily identical bytes.
    pub world_option_dirty: bool,
    pub player_file_refs: BTreeMap<Uuid, PlayerFileData>,
    pub player_sav_cache: HashMap<Uuid, crate::ue::Save>,
    pub player_summaries: BTreeMap<Uuid, PlayerSummary>,
    pub guild_summaries: BTreeMap<Uuid, GuildSummary>,
    /// GVAS-file order (`CharacterSaveParameterMap` for players, `GroupSaveDataMap`
    /// for guilds), NOT the `BTreeMap`'s sorted order, which is what the wire wants.
    pub player_summary_order: Vec<Uuid>,
    pub guild_summary_order: Vec<Uuid>,
    /// InstanceId → CharacterSaveParameterMap position.
    pub character_index: HashMap<Uuid, usize>,
    /// key.ID → ItemContainerSaveData position.
    pub item_container_index: HashMap<Uuid, usize>,
    /// key.ID → CharacterContainerSaveData position.
    pub character_container_index: HashMap<Uuid, usize>,
    /// key → GroupSaveDataMap position.
    pub group_index: HashMap<Uuid, usize>,
    /// key → GuildExtraSaveDataMap position.
    pub guild_extra_index: HashMap<Uuid, usize>,
    /// GPS (Global Pal Storage) state; its mutators live in `domain::gps`.
    pub gps: crate::domain::gps::GpsState,
    /// `BTreeMap`, not `HashMap`: this map IS iterated (`player_sav_bytes`), and a
    /// nondeterministic order here would surface as nondeterministic save-out.
    pub loaded_players: BTreeMap<Uuid, LoadedPlayer>,
    /// Guild ids whose full `GuildDto` detail has been lazily loaded.
    pub loaded_guilds: HashSet<Uuid>,
    pub caches: WorldCaches,
    /// Overview DPS scans for players not in `loaded_players`, keyed by the
    /// uid whose file reference they were read from.
    pub(crate) dps_scans: HashMap<Uuid, crate::domain::overview::DpsScan>,
}

/// `SaveReader`'s default `error_to_raw(false)` is deliberate: on an editor path
/// an unparseable property must be a hard error, not silently degraded to raw
/// bytes that would be written back as-is.
pub(crate) fn parse_palworld_save(bytes: &[u8]) -> Result<crate::ue::Save, CoreError> {
    crate::ue::SaveReader::new()
        .game::<crate::ue::Palworld>()
        .types(crate::ue::games::palworld::palworld_types())
        .read(Cursor::new(bytes))
        .map_err(|parse_error| CoreError::Parse(parse_error.to_string()))
}

pub(crate) fn world_name_property(properties: &crate::ue::Properties) -> Option<String> {
    props::get(properties, &["SaveData", "WorldName"])
        .and_then(props::as_str)
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string())
}

pub(crate) fn world_name_from_meta_properties(properties: &crate::ue::Properties) -> String {
    world_name_property(properties).unwrap_or_else(|| "Unknown".to_string())
}

/// Takes the whole `Save`, not its properties: a save whose world was never named
/// recorded no `WorldName` schema, so this write has to create the property.
pub(crate) fn set_world_name_property(
    save: &mut crate::ue::Save,
    new_name: &str,
) -> Result<(), CoreError> {
    let save_data = props::get_mut(&mut save.root.properties, &["SaveData"])
        .and_then(props::struct_props_mut)
        .ok_or_else(|| CoreError::Parse("LevelMeta SaveData missing".into()))?;
    save_data.insert("WorldName", props::str_property(new_name));
    props::ensure_schema(
        save,
        "SaveData.WorldName".to_string(),
        crate::ue::PropertyTagPartial {
            id: None,
            data: crate::ue::PropertyTagDataPartial::Other(crate::ue::PropertyType::StrProperty),
        },
    );
    Ok(())
}

/// `nested_field` names a struct field within the key (`CharacterSaveParameterMap`'s
/// key struct carries both `PlayerUId` and `InstanceId`); `None` when the key is a
/// bare `Guid` (`GroupSaveDataMap`, `GuildExtraSaveDataMap`).
fn map_entry_key_uuid(entry: &crate::ue::MapEntry, nested_field: Option<&str>) -> Option<Uuid> {
    match nested_field {
        None => props::as_uuid(&entry.key),
        Some(field) => props::get_in(&entry.key, &[field]).and_then(props::as_uuid),
    }
}

/// Entries whose key can't resolve to a `Uuid` are skipped, so one malformed entry
/// never fails the whole load.
fn build_position_index(
    entries: &[crate::ue::MapEntry],
    nested_field: Option<&str>,
) -> HashMap<Uuid, usize> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(position, entry)| {
            map_entry_key_uuid(entry, nested_field).map(|key| (key, position))
        })
        .collect()
}

impl SaveSession {
    /// Only `kind` and `level` are set. `load` builds on this too, so a new field
    /// needs a default in exactly one place.
    pub fn new_for_tests(kind: SaveKind, level: crate::ue::Save) -> Self {
        SaveSession {
            kind,
            world_name: String::new(),
            level,
            save_id: String::new(),
            save_type_label: "steam",
            size: 0,
            level_meta: None,
            world_option: None,
            world_option_dirty: false,
            player_file_refs: BTreeMap::new(),
            player_sav_cache: HashMap::new(),
            player_summaries: BTreeMap::new(),
            guild_summaries: BTreeMap::new(),
            player_summary_order: Vec::new(),
            guild_summary_order: Vec::new(),
            character_index: HashMap::new(),
            item_container_index: HashMap::new(),
            character_container_index: HashMap::new(),
            group_index: HashMap::new(),
            guild_extra_index: HashMap::new(),
            gps: crate::domain::gps::GpsState::default(),
            loaded_players: BTreeMap::new(),
            loaded_guilds: HashSet::new(),
            caches: WorldCaches::default(),
            dps_scans: HashMap::new(),
        }
    }

    /// Mandatory after any character-map or container-map mutation; see `WorldCaches`.
    pub fn invalidate_performance_caches(&mut self) {
        self.caches = WorldCaches::default();
    }

    /// `emit_top_level_progress` gates ONLY the leading `"Loading Level.sav..."`
    /// frame; the transfer path emits its own label first and passes `false` to
    /// avoid a duplicate. Every later frame is emitted regardless.
    #[allow(clippy::too_many_arguments)]
    pub fn load(
        kind: SaveKind,
        save_id: String,
        save_type_label: &'static str,
        level_sav_bytes: &[u8],
        level_meta_bytes: Option<&[u8]>,
        world_option_bytes: Option<&[u8]>,
        player_file_refs: BTreeMap<Uuid, PlayerFileData>,
        gps_file_path: Option<PathBuf>,
        emit_top_level_progress: bool,
        progress: &ProgressSink,
    ) -> Result<Self, CoreError> {
        if emit_top_level_progress {
            progress("Loading Level.sav...");
        }
        let mut level = parse_palworld_save(level_sav_bytes)?;
        // Priming at the parse, not at each mutation site, keeps a later edit from
        // depending on which properties this particular file happened to carry.
        crate::domain::pal::ensure_pal_property_schemas(&mut level);
        crate::domain::containers::ensure_container_schemas(&mut level);

        let (world_name, level_meta) = match level_meta_bytes {
            Some(meta_bytes) => {
                progress("Loading level meta...");
                let meta = parse_palworld_save(meta_bytes)?;
                let name = world_name_from_meta_properties(&meta.root.properties);
                (name, Some(meta))
            }
            None => {
                progress("No LevelMeta.sav found, skipped.");
                ("No LevelMeta.sav found".to_string(), None)
            }
        };

        // Level.sav is the world, WorldOption is config: a broken WorldOption degrades
        // to absent + warn rather than failing the load.
        let world_option = world_option_bytes.and_then(|bytes| {
            match parse_palworld_save(bytes) {
                Ok(mut save) => {
                    crate::domain::world_option::ensure_world_option_schemas(&mut save);
                    Some(save)
                }
                Err(error) => {
                    tracing::warn!("WorldOption.sav failed to parse, ignoring: {error}");
                    None
                }
            }
        });

        let size = level_sav_bytes.len() as u64 + 33;

        let mut session = SaveSession::new_for_tests(kind, level);
        session.world_name = world_name;
        session.save_id = save_id;
        session.save_type_label = save_type_label;
        session.size = size;
        session.level_meta = level_meta;
        session.world_option = world_option;
        session.world_option_dirty = false;
        session.player_file_refs = player_file_refs;
        session.gps.file_path = gps_file_path;

        session.character_index =
            build_position_index(session.character_map()?, Some("InstanceId"));
        session.item_container_index =
            build_position_index(session.item_container_map()?, Some("ID"));
        session.character_container_index =
            build_position_index(session.character_container_map()?, Some("ID"));
        session.group_index = build_position_index(session.group_map()?, None);
        session.guild_extra_index =
            build_position_index(session.guild_extra_map().unwrap_or(&[]), None);

        crate::domain::summaries::extract_summaries(&mut session, progress)?;

        Ok(session)
    }

    /// `loaded_players` is deliberately NOT cleared: it holds the parsed player GVAS
    /// that the save-out path iterates, and dropping it would discard pending edits.
    pub fn rebuild_player_caches(&mut self) -> Result<(), CoreError> {
        self.invalidate_performance_caches();
        self.loaded_guilds.clear();
        self.character_index = build_position_index(self.character_map()?, Some("InstanceId"));
        self.item_container_index = build_position_index(self.item_container_map()?, Some("ID"));
        self.character_container_index =
            build_position_index(self.character_container_map()?, Some("ID"));
        self.group_index = build_position_index(self.group_map()?, None);
        self.guild_extra_index = build_position_index(self.guild_extra_map().unwrap_or(&[]), None);
        crate::domain::summaries::extract_summaries(self, &crate::progress::null_progress())
    }

    /// Force-loads `player_uid`'s GVAS. Needed for players resolved purely as a
    /// transfer DESTINATION, since `domain::player::build_player_dto` returns
    /// `Ok(None)` for any player the frontend has not opened yet. Silent no-op when
    /// already loaded or when there is no file reference.
    pub fn ensure_player_loaded(&mut self, player_uid: Uuid) -> Result<(), CoreError> {
        crate::transfer::ensure_player_gvas_loaded(self, player_uid)
    }

    pub fn world_properties(&self) -> Result<&crate::ue::Properties, CoreError> {
        props::get(&self.level.root.properties, &["worldSaveData"])
            .and_then(props::struct_properties)
            .ok_or_else(|| CoreError::Parse("worldSaveData missing from Level.sav".to_string()))
    }

    fn required_map(&self, name: &str) -> Result<&[crate::ue::MapEntry], CoreError> {
        props::get(self.world_properties()?, &[name])
            .and_then(props::map_entries)
            .map(Vec::as_slice)
            .ok_or_else(|| CoreError::Parse(format!("{name} missing from worldSaveData")))
    }

    fn optional_map(&self, name: &str) -> Option<&[crate::ue::MapEntry]> {
        props::get(self.world_properties().ok()?, &[name])
            .and_then(props::map_entries)
            .map(Vec::as_slice)
    }

    /// `CharacterSaveParameterMap` holds every player AND pal. Absent only in a
    /// malformed save.
    pub fn character_map(&self) -> Result<&[crate::ue::MapEntry], CoreError> {
        self.required_map("CharacterSaveParameterMap")
    }

    pub fn item_container_map(&self) -> Result<&[crate::ue::MapEntry], CoreError> {
        self.required_map("ItemContainerSaveData")
    }

    pub fn character_container_map(&self) -> Result<&[crate::ue::MapEntry], CoreError> {
        self.required_map("CharacterContainerSaveData")
    }

    pub fn group_map(&self) -> Result<&[crate::ue::MapEntry], CoreError> {
        self.required_map("GroupSaveDataMap")
    }

    /// `BaseCampSaveData` — absent in saves that never had a base built.
    pub fn base_camp_map(&self) -> Option<&[crate::ue::MapEntry]> {
        self.optional_map("BaseCampSaveData")
    }

    /// `GuildExtraSaveDataMap` — same optionality as `base_camp_map`.
    pub fn guild_extra_map(&self) -> Option<&[crate::ue::MapEntry]> {
        self.optional_map("GuildExtraSaveDataMap")
    }

    pub fn level_sav_bytes(&self) -> Result<Vec<u8>, CoreError> {
        crate::savio::write_sav_bytes(&self.level)
    }

    pub fn level_meta_sav_bytes(&self) -> Result<Option<Vec<u8>>, CoreError> {
        match &self.level_meta {
            Some(meta) => Ok(Some(crate::savio::write_sav_bytes(meta)?)),
            None => Ok(None),
        }
    }

    /// Only the players opened so far, not every player in the save.
    pub fn player_sav_bytes(&self) -> Result<BTreeMap<Uuid, PlayerSaveBytes>, CoreError> {
        let mut player_files = BTreeMap::new();
        for (player_id, loaded) in &self.loaded_players {
            let sav_bytes = crate::savio::write_sav_bytes(&loaded.sav)?;
            let dps_bytes = match &loaded.dps {
                Some(dps_save) => Some(crate::savio::write_sav_bytes(dps_save)?),
                None => None,
            };
            player_files.insert(*player_id, (sav_bytes, dps_bytes));
        }
        Ok(player_files)
    }

    /// Uncompressed-GVAS sibling of `level_sav_bytes`, for callers that own compression.
    pub fn level_gvas_bytes(&self) -> Result<Vec<u8>, CoreError> {
        crate::savio::write_gvas_bytes(&self.level)
    }

    pub fn level_meta_gvas_bytes(&self) -> Result<Option<Vec<u8>>, CoreError> {
        match &self.level_meta {
            Some(meta) => Ok(Some(crate::savio::write_gvas_bytes(meta)?)),
            None => Ok(None),
        }
    }

    pub fn world_option_gvas_bytes(&self) -> Result<Option<Vec<u8>>, CoreError> {
        match &self.world_option {
            Some(save) => Ok(Some(crate::savio::write_gvas_bytes(save)?)),
            None => Ok(None),
        }
    }

    pub fn player_gvas_bytes(&self) -> Result<BTreeMap<Uuid, PlayerSaveBytes>, CoreError> {
        let mut player_files = BTreeMap::new();
        for (player_id, loaded) in &self.loaded_players {
            let sav_bytes = crate::savio::write_gvas_bytes(&loaded.sav)?;
            let dps_bytes = match &loaded.dps {
                Some(dps_save) => Some(crate::savio::write_gvas_bytes(dps_save)?),
                None => None,
            };
            player_files.insert(*player_id, (sav_bytes, dps_bytes));
        }
        Ok(player_files)
    }

    pub fn set_world_name(&mut self, new_name: &str) -> Result<(), CoreError> {
        let Some(meta) = self.level_meta.as_mut() else {
            return Err(CoreError::Other(
                "No LevelMeta GvasFile has been loaded.".to_string(),
            ));
        };
        set_world_name_property(meta, new_name)?;
        self.world_name = new_name.to_string();
        Ok(())
    }

    pub fn world_option_dto(&self) -> crate::dto::world_option::WorldOptionDto {
        use crate::domain::world_option;
        match &self.world_option {
            Some(save) => crate::dto::world_option::WorldOptionDto {
                present: true,
                version: world_option::read_version(save),
                settings: world_option::read_settings(save)
                    .into_iter()
                    .map(|entry| crate::dto::world_option::WorldOptionEntryDto {
                        key: entry.key,
                        kind: entry.kind.wire_tag().to_string(),
                        value: entry.value,
                    })
                    .collect(),
            },
            None => crate::dto::world_option::WorldOptionDto {
                present: false,
                version: 0,
                settings: Vec::new(),
            },
        }
    }

    pub fn apply_world_option_patch(
        &mut self,
        patch: &[crate::domain::world_option::WorldOptionPatch],
    ) -> Result<(), CoreError> {
        let save = self
            .world_option
            .as_mut()
            .ok_or_else(|| CoreError::Other("No WorldOption.sav loaded".to_string()))?;
        if crate::domain::world_option::apply_patch(save, patch)? {
            self.world_option_dirty = true;
        }
        Ok(())
    }

    pub fn swap_player_gvas_uids(&mut self, first: uuid::Uuid, second: uuid::Uuid) {
        fn set_player_uid(sav: &mut crate::ue::Save, new_uid: uuid::Uuid) {
            let Ok(save_data) = crate::domain::player::save_data_props_mut(sav) else {
                return;
            };
            save_data.insert("PlayerUId", props::guid_property(new_uid));
            if let Some(individual_id) =
                props::get_mut(save_data, &["IndividualId"]).and_then(props::struct_props_mut)
            {
                individual_id.insert("PlayerUId", props::guid_property(new_uid));
            }
        }
        if let Some(loaded) = self.loaded_players.get_mut(&first) {
            set_player_uid(&mut loaded.sav, second);
        }
        if let Some(loaded) = self.loaded_players.get_mut(&second) {
            set_player_uid(&mut loaded.sav, first);
        }
    }

    /// Runs only when BOTH uids have a loaded GVAS and a file reference. A player's
    /// `_dps.sav` holds pals their `.sav` alone does not account for, so it travels with
    /// the `.sav` rather than staying behind with the uid.
    pub fn swap_player_file_refs(&mut self, first: uuid::Uuid, second: uuid::Uuid) {
        if let (Some(first_loaded), Some(second_loaded)) = (
            self.loaded_players.remove(&first),
            self.loaded_players.remove(&second),
        ) {
            self.loaded_players.insert(
                first,
                LoadedPlayer {
                    uid: first,
                    sav: second_loaded.sav,
                    dps: second_loaded.dps,
                },
            );
            self.loaded_players.insert(
                second,
                LoadedPlayer {
                    uid: second,
                    sav: first_loaded.sav,
                    dps: first_loaded.dps,
                },
            );
        }

        if let (Some(first_ref), Some(second_ref)) = (
            self.player_file_refs.remove(&first),
            self.player_file_refs.remove(&second),
        ) {
            self.player_file_refs.insert(first, second_ref);
            self.player_file_refs.insert(second, first_ref);
        }
        self.dps_scans.remove(&first);
        self.dps_scans.remove(&second);
    }
}

/// Where a standalone `TransferTarget` was loaded from, so the auto-save step can
/// write back without re-deriving paths. `save_dir` is `level_sav`'s parent, the
/// directory backed up before writing.
pub struct TransferSaveInfo {
    pub level_sav: std::path::PathBuf,
    pub level_meta: Option<std::path::PathBuf>,
    pub players_dir: std::path::PathBuf,
    pub save_dir: std::path::PathBuf,
}

/// A standalone Steam save loaded as the transfer TARGET, as opposed to the main
/// `Session::save`, which can also serve as a target.
pub struct TransferTarget {
    pub session: SaveSession,
    pub save_info: TransferSaveInfo,
}

/// Per-WS-connection state, so multiple tabs cannot clobber each other.
#[derive(Default)]
pub struct Session {
    pub save: Option<SaveSession>,
    pub source: Option<SaveSession>,
    /// Standalone transfer-target save. When absent, `transfer_player` falls
    /// back to `save` as the target.
    pub transfer_target: Option<TransferTarget>,
    pub gamepass_saves: HashMap<String, crate::dto::gamepass::GamepassSaveData>,
    pub selected_gamepass_save: Option<crate::dto::gamepass::GamepassSaveData>,
    pub live_subscribed: bool,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn save_mut(&mut self) -> Result<&mut SaveSession, CoreError> {
        self.save.as_mut().ok_or(CoreError::SaveNotLoaded)
    }
}

#[cfg(test)]
mod tests {
    use super::Session;
    use crate::error::CoreError;

    #[test]
    fn save_mut_without_loaded_save_is_save_not_loaded() {
        let mut session = Session::new();
        assert!(matches!(session.save_mut(), Err(CoreError::SaveNotLoaded)));
    }
}

#[cfg(test)]
mod load_tests;
