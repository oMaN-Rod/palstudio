use std::collections::HashSet;

use super::analyzer::{analyze_flags, detect_mod_type, file_paths, ArchiveFlags};
use super::modinfo::{ModInfoJson, WorkshopInfo};
use super::naming::{
    clean_archive_name, detect_folder_name, is_forbidden_name, nexus_ids_from_archive_name,
    PALSCHEMA_FOLDERS,
};
use super::types::{
    ArchiveEntry, Decision, FileRoute, InstallManifest, ModType, Platform, RouteKind, SourceHint,
    TargetKind,
};

/// `detect_mod_type` reports `Workshop` for any archive carrying an `Info.json`,
/// but Workshop routing happens only when `workshop_info` is supplied. A caller
/// that does not parse `Info.json` therefore gets a Workshop mod type with
/// heuristically routed files and no Workshop route, so a caller that branches on
/// `mod_type` must supply `workshop_info` whenever the archive has an `Info.json`.
pub struct AnalyzeInput<'a> {
    pub entries: &'a [ArchiveEntry],
    pub archive_name: &'a str,
    pub target_platform: Platform,
    /// Accepted for the next plan's use; routing does not read it.
    pub target_kind: TargetKind,
    pub modinfo: Option<&'a ModInfoJson>,
    pub workshop_info: Option<&'a WorkshopInfo>,
    pub custom_name: Option<&'a str>,
}

const STEAM_TAGS: &[&str] = &["(steam)", "steam", "win64"];
const XBOX_TAGS: &[&str] = &[
    "(xbox)",
    "xbox",
    "(gdk)",
    "gdk",
    "wingdk",
    "(gamepass)",
    "gamepass",
];
const WRAPPER_SEGMENTS: &[&str] = &[
    "(steam)",
    "steam",
    "(xbox)",
    "xbox",
    "(gdk)",
    "gdk",
    "(gamepass)",
    "gamepass",
    "win64",
    "wingdk",
    "release",
    "build",
    "dist",
];
const WRAPPER_PHRASES: &[&str] = &[
    "mods folder",
    "mod folder",
    "ue4ss mods",
    "palschema mods",
    "mods directory",
];
const MARKER_SEGMENTS: &[&str] = &["mods", "ue4ss", "palschema"];
const PASSTHROUGH_ALLOWED: &[&str] = &[
    "pal/content/paks/~mods/",
    "pal/content/paks/logicmods/",
    "pal/binaries/win64/ue4ss/",
    "pal/binaries/win64/mods/",
    "pal/binaries/win64/nativemods/",
    "pal/binaries/wingdk/ue4ss/",
    "pal/binaries/wingdk/mods/",
    "pal/binaries/wingdk/nativemods/",
];
const DOC_EXTENSIONS: &[&str] = &["md", "url", "png", "jpg", "jpeg", "gif", "pdf"];
const FUNCTIONAL_TXT: &[&str] = &["enabled.txt", "mod.txt", "info.txt"];
const DOC_TXT_STEMS: &[&str] = &[
    "readme",
    "read me",
    "install",
    "changelog",
    "license",
    "licence",
];
const FALLBACK_VERSION: &str = "unversioned";

fn segs(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

fn lower_segs(path: &str) -> Vec<String> {
    segs(path)
        .into_iter()
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

fn ext(leaf: &str) -> String {
    leaf.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_wrapper(seg: &str) -> bool {
    WRAPPER_SEGMENTS.contains(&seg) || WRAPPER_PHRASES.iter().any(|p| seg.contains(p))
}

fn has_numeric_prefix(seg: &str) -> bool {
    seg.len() > 4 && seg.as_bytes()[..3].iter().all(u8::is_ascii_digit) && seg.as_bytes()[3] == b'_'
}

fn is_config_like(stem: &str) -> bool {
    let s = stem.to_ascii_lowercase();
    s.starts_with("config") || s.starts_with("setting")
}

/// The tag sets for the target's own platform and the other one. Returning both
/// avoids identifying a side by comparing slice addresses, which a promoted
/// `const` does not guarantee.
fn platform_sides(platform: Platform) -> (&'static [&'static str], &'static [&'static str]) {
    match platform {
        Platform::WinGdk => (XBOX_TAGS, STEAM_TAGS),
        Platform::Win64 | Platform::Linux | Platform::Mac => (STEAM_TAGS, XBOX_TAGS),
    }
}

fn ue4ss_roots(paths: &[String]) -> Vec<String> {
    let mut roots: Vec<String> = Vec::new();
    for path in paths {
        let s = segs(path);
        let lower = lower_segs(path);
        let idx = lower.iter().enumerate().rposition(|(i, seg)| {
            let is_dir = i + 1 < lower.len();
            (is_dir && (seg == "scripts" || seg == "dlls")) || (!is_dir && seg == "enabled.txt")
        });
        let Some(idx) = idx else { continue };
        if idx == 0 || is_forbidden_name(s[idx - 1]) {
            continue;
        }
        let root = s[idx - 1];
        if !roots.iter().any(|r| r.eq_ignore_ascii_case(root)) {
            roots.push(root.to_string());
        }
    }
    roots.sort();
    roots
}

fn strip_wrappers<'a>(parts: &[&'a str], folder_name: &str) -> Vec<&'a str> {
    let mut start = 0;
    while start + 1 < parts.len() && is_wrapper(&parts[start].to_ascii_lowercase()) {
        start += 1;
    }
    let mut rest: Vec<&str> = parts[start..].to_vec();
    let dirs = rest.len().saturating_sub(1);
    if let Some(i) = (0..dirs)
        .rev()
        .find(|&i| MARKER_SEGMENTS.contains(&rest[i].to_ascii_lowercase().as_str()))
    {
        let mut cut = i + 1;
        if rest[i].eq_ignore_ascii_case("palschema")
            && cut < dirs
            && rest[cut].eq_ignore_ascii_case("mods")
        {
            cut += 1;
        }
        rest = rest[cut..].to_vec();
    }
    if rest.len() > 1 && rest[0].eq_ignore_ascii_case(folder_name) {
        rest = rest[1..].to_vec();
    }
    rest
}

fn game_tree_subpath(parts: &[&str], platform: Platform) -> Option<String> {
    let lower: Vec<String> = parts.iter().map(|s| s.to_ascii_lowercase()).collect();
    let idx = (0..lower.len().saturating_sub(2)).rev().find(|&i| {
        lower[i] == "pal" && (lower[i + 1] == "content" || lower[i + 1] == "binaries")
    })?;
    let mut out: Vec<String> = parts[idx..].iter().map(|s| s.to_string()).collect();
    for seg in out.iter_mut() {
        let l = seg.to_ascii_lowercase();
        match (l.as_str(), platform) {
            ("win64", Platform::WinGdk) => *seg = "WinGDK".to_string(),
            ("wingdk", Platform::Win64 | Platform::Linux | Platform::Mac) => {
                *seg = "Win64".to_string()
            }
            _ => {}
        }
    }
    Some(out.join("/"))
}

/// Documentation and app metadata that must never be deployed.
fn is_doc(rest: &[&str]) -> bool {
    let leaf = rest.last().copied().unwrap_or("");
    let e = ext(leaf);
    if DOC_EXTENSIONS.contains(&e.as_str()) || leaf.eq_ignore_ascii_case("modinfo.json") {
        return true;
    }
    if e != "txt" || FUNCTIONAL_TXT.contains(&leaf.to_ascii_lowercase().as_str()) {
        return false;
    }
    let stem = leaf
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(leaf)
        .to_ascii_lowercase();
    rest.len() == 1 || DOC_TXT_STEMS.iter().any(|d| stem.contains(d))
}

/// A route may only name a location inside its kind's base directory. Anything
/// else — a parent segment, an absolute path, a Windows separator or drive — is
/// refused rather than routed, because the deployer resolves `rel_path` against
/// that base and a parent segment would escape it.
pub(crate) fn is_contained(rel_path: &str) -> bool {
    // Windows strips a trailing dot or space from the final component, so `".. "`
    // and `"...."` resolve to a parent directory even though neither equals `".."`.
    let usable = |s: &str| {
        !s.is_empty()
            && !s.ends_with('.')
            && !s.ends_with(' ')
            && !s.chars().all(|c| c == '.')
            && !s.contains(':')
    };
    !rel_path.is_empty()
        && !rel_path.starts_with('/')
        && !rel_path.contains('\\')
        && rel_path.split('/').all(usable)
}

/// The type of an archive the ladder could not classify. The routes actually
/// emitted are the only evidence left, and an archive that routed nothing has
/// none at all.
fn type_of_routes(routes: &[FileRoute]) -> ModType {
    let Some(first) = routes.first().map(|r| r.kind) else {
        return ModType::Pak;
    };
    if routes.iter().any(|r| r.kind != first) {
        return ModType::Hybrid;
    }
    match first {
        RouteKind::Ue4ss => ModType::Ue4ss,
        RouteKind::PalSchema => ModType::PalSchema,
        RouteKind::LogicMods => ModType::LogicMods,
        RouteKind::Pak => ModType::Pak,
        _ => ModType::Hybrid,
    }
}

fn primary_kind(flags: &ArchiveFlags) -> Option<RouteKind> {
    if flags.has_lua || flags.has_dll {
        Some(RouteKind::Ue4ss)
    } else if flags.has_palschema_json {
        Some(RouteKind::PalSchema)
    } else {
        None
    }
}

/// Route every file in an archive to a location inside its kind's base directory.
///
/// Every `rel_path` in the returned manifest is a contained relative path: no
/// parent segment, no leading separator, no Windows separator or drive letter. A
/// file that cannot be placed that way is reported in `Decision::UnplacedFiles`
/// instead of routed, so a deployer may join a route onto its base directory
/// without re-checking. Archive contents are untrusted; this is the only place
/// that containment is decided.
pub fn build_manifest(input: &AnalyzeInput) -> InstallManifest {
    let all_paths = file_paths(input.entries);

    let (paths, platform_filtered) = {
        let has = |tags: &[&str]| {
            all_paths
                .iter()
                .any(|p| lower_segs(p).iter().any(|s| tags.contains(&s.as_str())))
        };
        if has(STEAM_TAGS) && has(XBOX_TAGS) {
            let (_, other) = platform_sides(input.target_platform);
            let kept: Vec<String> = all_paths
                .iter()
                .filter(|p| !lower_segs(p).iter().any(|s| other.contains(&s.as_str())))
                .cloned()
                .collect();
            (kept, Some(input.target_platform))
        } else {
            (all_paths.clone(), None)
        }
    };

    let flags = analyze_flags(&paths);
    let ladder = detect_mod_type(&flags);
    let cleaned = clean_archive_name(input.archive_name);
    let (nexus_mod_id, nexus_file_id) = nexus_ids_from_archive_name(input.archive_name);

    if let Some(info) = input
        .workshop_info
        .filter(|w| !is_forbidden_name(&w.package_name))
    {
        let package = info.package_name.clone();
        let root_dir: Option<String> = paths.iter().find_map(|p| {
            let s = segs(p);
            (s.len() == 2 && s[1].eq_ignore_ascii_case("info.json")).then(|| s[0].to_string())
        });
        let mut routes = Vec::new();
        let mut unplaced = Vec::new();
        for p in &paths {
            let s = segs(p);
            let rest: Vec<&str> = match &root_dir {
                Some(r) if s.len() > 1 && s[0].eq_ignore_ascii_case(r) => s[1..].to_vec(),
                _ => s,
            };
            let rel_path = format!("{package}/{}", rest.join("/"));
            if !is_contained(&rel_path) {
                unplaced.push(p.clone());
                continue;
            }
            routes.push(FileRoute {
                archive_path: p.clone(),
                rel_path,
                kind: RouteKind::Workshop,
            });
        }
        return InstallManifest {
            folder_name: package.clone(),
            display_name: if info.mod_name.is_empty() {
                package.clone()
            } else {
                info.mod_name.clone()
            },
            mod_type: ModType::Workshop,
            version: if info.version.is_empty() {
                FALLBACK_VERSION.into()
            } else {
                info.version.clone()
            },
            routes,
            decisions: if unplaced.is_empty() {
                Vec::new()
            } else {
                vec![Decision::UnplacedFiles { files: unplaced }]
            },
            platform_filtered,
            source: SourceHint {
                nexus_mod_id,
                nexus_file_id,
                workshop_package: Some(package),
                version: Some(info.version.clone()).filter(|v| !v.is_empty()),
                author: Some(info.author.clone()).filter(|a| !a.is_empty()),
                server_capable: Some(info.install_rules.iter().any(|rule| rule.is_server)),
            },
        };
    }

    let custom_routes: Vec<(String, RouteKind)> = input
        .modinfo
        .map(|m| {
            m.routes
                .iter()
                .filter(|r| !matches!(r.kind, RouteKind::Binaries | RouteKind::Ue4ssCore))
                .map(|r| (r.path.to_ascii_lowercase(), r.kind))
                .collect()
        })
        .unwrap_or_default();

    let folder_name = [
        input.modinfo.and_then(|m| m.name.clone()),
        detect_folder_name(&paths),
        Some(cleaned.clone()),
    ]
    .into_iter()
    .flatten()
    .find(|n| !is_forbidden_name(n))
    .unwrap_or_else(|| "mod".to_string());

    let display_name = input
        .custom_name
        .map(str::to_string)
        .or_else(|| input.modinfo.and_then(|m| m.name.clone()))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| {
            if cleaned.is_empty() {
                folder_name.clone()
            } else {
                cleaned.clone()
            }
        });

    let roots = ue4ss_roots(&paths);
    let archive_has_scripts_dir = paths
        .iter()
        .any(|p| lower_segs(p).iter().rev().skip(1).any(|s| s == "scripts"));
    let pak_stems: HashSet<String> = paths
        .iter()
        .filter(|p| ext(segs(p).last().unwrap_or(&"")) == "pak")
        .filter_map(|p| {
            segs(p)
                .last()
                .and_then(|l| l.rsplit_once('.'))
                .map(|(s, _)| s.to_ascii_lowercase())
        })
        .collect();
    let primary = primary_kind(&flags);

    let mut routes = Vec::new();
    let mut decisions = Vec::new();
    let mut unplaced = Vec::new();

    for path in &paths {
        let parts = segs(path);
        let lower = lower_segs(path);
        let leaf = *parts.last().unwrap_or(&"");
        let leaf_lower = leaf.to_ascii_lowercase();
        let e = ext(leaf);
        let original_dirs = &lower[..lower.len().saturating_sub(1)];

        if let Some(sub) = game_tree_subpath(&parts, input.target_platform) {
            let rest: Vec<&str> = sub.split('/').collect();
            if !is_doc(&rest) {
                // A game-relative path may only reach the directories mods are
                // loaded from, never the engine's own files or the executable.
                let sub_lower = sub.to_ascii_lowercase();
                let allowed = PASSTHROUGH_ALLOWED.iter().any(|p| sub_lower.starts_with(p));
                if allowed && is_contained(&sub) {
                    routes.push(FileRoute {
                        archive_path: path.clone(),
                        rel_path: sub,
                        kind: RouteKind::Passthrough,
                    });
                } else {
                    unplaced.push(path.clone());
                }
            }
            continue;
        }

        let mut rest = strip_wrappers(&parts, &folder_name);
        let wrapper_stripped = rest.len() < parts.len();
        // A bundle folder above a UE4SS root (`Pack/ModA/Scripts/…`) is dropped by
        // re-anchoring on the root; the search stops at the first `scripts`/`dlls`
        // so an internal folder that repeats the mod name is left alone.
        {
            let dirs_lower: Vec<String> = rest[..rest.len().saturating_sub(1)]
                .iter()
                .map(|s| s.to_ascii_lowercase())
                .collect();
            let code_idx = dirs_lower
                .iter()
                .position(|d| d == "scripts" || d == "dlls")
                .unwrap_or(dirs_lower.len());
            if let Some(i) =
                (0..code_idx).find(|&i| roots.iter().any(|r| r.eq_ignore_ascii_case(rest[i])))
            {
                rest = rest[i..].to_vec();
            }
        }
        let rest_dirs: Vec<String> = rest[..rest.len().saturating_sub(1)]
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let first_is_root = rest.len() > 1 && roots.iter().any(|r| r.eq_ignore_ascii_case(rest[0]));
        let in_logicmods = original_dirs.iter().any(|d| d == "logicmods");
        // A segment named `palschema` is proof. A bare `paks`/`resources`/`items`
        // folder is only schema data when the archive actually carries schema
        // json, or a pak mod shipped as `Mod/Paks/x.pak` would route into the
        // PalSchema tree and never load.
        let schema_owned = original_dirs.iter().any(|d| d.contains("palschema"))
            || (flags.has_palschema_json
                && original_dirs
                    .iter()
                    .any(|d| PALSCHEMA_FOLDERS.contains(&d.as_str())));

        let custom = custom_routes
            .iter()
            .find(|(p, _)| *p == path.to_ascii_lowercase())
            .map(|(_, k)| *k);
        let kind = match custom {
            Some(k) => k,
            None => match e.as_str() {
                "pak" | "ucas" | "utoc" => {
                    let stem = leaf
                        .rsplit_once('.')
                        .map(|(s, _)| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if e != "pak" && !pak_stems.contains(&stem) {
                        RouteKind::Companion
                    } else if in_logicmods {
                        RouteKind::LogicMods
                    } else if schema_owned {
                        RouteKind::PalSchema
                    } else {
                        RouteKind::Pak
                    }
                }
                "lua" | "dll" => RouteKind::Ue4ss,
                // `rest_dirs` is always a suffix of `original_dirs`, so a bare
                // schema-folder name here is already covered by `schema_owned`
                // (and its json-evidence gate) with no separate check needed.
                _ if schema_owned => RouteKind::PalSchema,
                _ if rest_dirs.iter().any(|d| d == "scripts" || d == "dlls")
                    || first_is_root
                    || leaf_lower == "enabled.txt" =>
                {
                    RouteKind::Ue4ss
                }
                _ if wrapper_stripped => primary.unwrap_or(RouteKind::Passthrough),
                _ => RouteKind::Passthrough,
            },
        };

        let rel_path = match kind {
            RouteKind::Ue4ss => {
                if first_is_root {
                    rest.join("/")
                } else if rest.len() == 1
                    && e == "lua"
                    && !archive_has_scripts_dir
                    && !is_config_like(leaf.rsplit_once('.').map(|(s, _)| s).unwrap_or(leaf))
                {
                    format!("{folder_name}/Scripts/{leaf}")
                } else {
                    format!("{folder_name}/{}", rest.join("/"))
                }
            }
            RouteKind::PalSchema => {
                // Anchor on the first schema folder: the segment before it is the
                // schema mod's own folder (kept, prefix and all); with none, the
                // archive's folder name is prepended.
                let schema_idx = rest_dirs
                    .iter()
                    .position(|d| PALSCHEMA_FOLDERS.contains(&d.as_str()));
                match schema_idx {
                    Some(i) if i > 0 => rest[i - 1..].join("/"),
                    Some(_) => format!("{folder_name}/{}", rest.join("/")),
                    None if rest.len() > 1
                        && (has_numeric_prefix(rest[0]) || !rest[0].contains('.')) =>
                    {
                        rest.join("/")
                    }
                    None => format!("{folder_name}/{}", rest.join("/")),
                }
            }
            RouteKind::Pak | RouteKind::LogicMods => {
                if e == "pak" && custom.is_none() && !in_logicmods {
                    decisions.push(Decision::PakDestination {
                        file: leaf.to_string(),
                        default: RouteKind::Pak,
                    });
                }
                // A declared route is used as given, even when its target
                // happens to carry a documentation extension.
                if custom.is_none() && is_doc(&rest) {
                    continue;
                }
                leaf.to_string()
            }
            RouteKind::Companion | RouteKind::Binaries | RouteKind::Ue4ssCore => {
                unplaced.push(path.clone());
                continue;
            }
            RouteKind::Passthrough => {
                if !is_doc(&rest) {
                    unplaced.push(path.clone());
                }
                continue;
            }
            RouteKind::NativeDll | RouteKind::Workshop | RouteKind::Framework => {
                format!("{folder_name}/{}", rest.join("/"))
            }
        };
        if !is_contained(&rel_path) {
            unplaced.push(path.clone());
            continue;
        }
        routes.push(FileRoute {
            archive_path: path.clone(),
            rel_path,
            kind,
        });
    }

    if roots.len() > 1 {
        decisions.push(Decision::MultipleUe4ssRoots {
            roots: roots.clone(),
        });
    }
    if !unplaced.is_empty() {
        decisions.push(Decision::UnplacedFiles { files: unplaced });
    }
    if routes.is_empty() && decisions.is_empty() {
        decisions.push(Decision::UnplacedFiles {
            files: paths.clone(),
        });
    }

    InstallManifest {
        folder_name,
        display_name,
        mod_type: ladder.unwrap_or_else(|| type_of_routes(&routes)),
        version: input
            .modinfo
            .and_then(|m| m.version.clone())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| FALLBACK_VERSION.to_string()),
        routes,
        decisions,
        platform_filtered,
        source: SourceHint {
            nexus_mod_id,
            nexus_file_id,
            workshop_package: None,
            version: input.modinfo.and_then(|m| m.version.clone()),
            author: None,
            server_capable: None,
        },
    }
}

#[cfg(test)]
mod tests;
