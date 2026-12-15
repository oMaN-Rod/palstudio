//! WebKitGTK graphics defaults for Linux, chosen per machine instead of blanket.
//!
//! PalStudio used to set `WEBKIT_DISABLE_DMABUF_RENDERER=1` everywhere. That avoids the
//! blank-white window some drivers/VMs show, but it moves WebKit onto its slower
//! non-DMABUF path, which is what makes the WebGL map (MapLibre + three.js) crawl. Tauri's
//! own Linux graphics guide recommends the narrower fixes used here: DMABUF off only where
//! it breaks (no GPU render node, i.e. VMs/software GL, or NVIDIA on X11), and
//! `__NV_DISABLE_EXPLICIT_SYNC=1` for NVIDIA on Wayland, which keeps the fast path.
//!
//! A variable the user already set always wins. `PALSTUDIO_SAFE_GRAPHICS=1` restores the
//! old always-off behaviour for anyone whose window goes blank.

/// What the machine looks like, read once at startup (see [`GfxProbe::detect`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GfxProbe {
    pub wayland: bool,
    pub nvidia: bool,
    pub has_render_node: bool,
    pub safe_graphics: bool,
    pub user_set_dmabuf: bool,
    pub user_set_explicit_sync: bool,
}

impl GfxProbe {
    #[cfg(target_os = "linux")]
    pub fn detect() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let wayland = var("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
        let has_render_node = std::fs::read_dir("/dev/dri")
            .map(|dir| {
                dir.flatten()
                    .any(|e| e.file_name().to_string_lossy().starts_with("renderD"))
            })
            .unwrap_or(false);
        GfxProbe {
            wayland,
            nvidia: std::path::Path::new("/proc/driver/nvidia/version").exists(),
            has_render_node,
            safe_graphics: std::env::var("PALSTUDIO_SAFE_GRAPHICS").is_ok_and(|v| v == "1"),
            user_set_dmabuf: var("WEBKIT_DISABLE_DMABUF_RENDERER").is_some(),
            user_set_explicit_sync: var("__NV_DISABLE_EXPLICIT_SYNC").is_some(),
        }
    }
}

/// The environment variables to set, in order. Empty when the defaults are already right.
pub fn plan(probe: GfxProbe) -> Vec<(&'static str, &'static str)> {
    let mut vars = Vec::new();
    if !probe.user_set_dmabuf {
        let dmabuf_breaks =
            probe.safe_graphics || !probe.has_render_node || (probe.nvidia && !probe.wayland);
        if dmabuf_breaks {
            vars.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"));
        }
    }
    if probe.nvidia && probe.wayland && !probe.user_set_explicit_sync {
        vars.push(("__NV_DISABLE_EXPLICIT_SYNC", "1"));
    }
    vars
}

#[cfg(test)]
mod tests {
    use super::{plan, GfxProbe};

    const GPU: GfxProbe = GfxProbe {
        wayland: false,
        nvidia: false,
        has_render_node: true,
        safe_graphics: false,
        user_set_dmabuf: false,
        user_set_explicit_sync: false,
    };

    #[test]
    fn a_working_gpu_keeps_webkits_fast_dmabuf_path() {
        assert!(plan(GPU).is_empty());
        assert!(plan(GfxProbe {
            wayland: true,
            ..GPU
        })
        .is_empty());
    }

    #[test]
    fn nvidia_on_wayland_keeps_dmabuf_and_disables_explicit_sync() {
        let vars = plan(GfxProbe {
            wayland: true,
            nvidia: true,
            ..GPU
        });
        assert_eq!(vars, vec![("__NV_DISABLE_EXPLICIT_SYNC", "1")]);
    }

    #[test]
    fn nvidia_on_x11_and_gpu_less_vms_turn_dmabuf_off() {
        let off = vec![("WEBKIT_DISABLE_DMABUF_RENDERER", "1")];
        assert_eq!(
            plan(GfxProbe {
                nvidia: true,
                ..GPU
            }),
            off
        );
        assert_eq!(
            plan(GfxProbe {
                has_render_node: false,
                ..GPU
            }),
            off
        );
    }

    #[test]
    fn safe_graphics_restores_the_old_always_off_default() {
        let vars = plan(GfxProbe {
            safe_graphics: true,
            ..GPU
        });
        assert_eq!(vars, vec![("WEBKIT_DISABLE_DMABUF_RENDERER", "1")]);
    }

    #[test]
    fn a_users_own_choice_is_never_overwritten() {
        let probe = GfxProbe {
            wayland: true,
            nvidia: true,
            has_render_node: false,
            user_set_dmabuf: true,
            user_set_explicit_sync: true,
            ..GPU
        };
        assert!(plan(probe).is_empty());
    }
}
