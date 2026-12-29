//! The app id every PhotoCraft OS window carries: the main window (`main.rs`), the runtime's
//! windows (`InstallSpec::app_id`) and the extra windows built with [`builder`], so docks show
//! the PhotoCraft icon on them and Wayland compositors' window rules can match them (Hyprland's
//! `class:`, #6697). Without one the app id is empty.

/// Matches the `.desktop` file and hicolor icon name, so Wayland docks pick up the icon.
pub const APP_ID: &str = "com.ahaos.studio.chroma";

/// Immutable startup identity. The desktop selects it before any UI/runtime service is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchIdentity {
    Stable,
    NightlyV1,
}

static IDENTITY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn select_identity(identity: LaunchIdentity) -> Result<(), String> {
    let value = match identity {
        LaunchIdentity::Stable => 1,
        LaunchIdentity::NightlyV1 => 2,
    };
    IDENTITY
        .compare_exchange(0, value, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire)
        .map(|_| ())
        .map_err(|_| "the window launch identity was already selected".into())
}

/// The identity explicitly selected by the native launcher. Harnesses have no launch identity.
pub(crate) fn selected_identity() -> Option<LaunchIdentity> {
    match IDENTITY.load(std::sync::atomic::Ordering::Acquire) {
        1 => Some(LaunchIdentity::Stable),
        2 => Some(LaunchIdentity::NightlyV1),
        _ => None,
    }
}

pub fn identity() -> LaunchIdentity {
    selected_identity().unwrap_or(LaunchIdentity::Stable)
}

pub const fn id_for(identity: LaunchIdentity) -> &'static str {
    match identity {
        LaunchIdentity::Stable => APP_ID,
        LaunchIdentity::NightlyV1 => "com.ahaos.studio.chroma.nightly",
    }
}

// Flatpak exports desktop entries under its fixed application ID, and the compositor
// needs the matching ID for each window. This only changes the display identifier;
// profile selection and stable service eligibility still use LaunchIdentity.
fn id_for_container(identity: LaunchIdentity, flatpak_id: Option<&str>) -> &'static str {
    if identity == LaunchIdentity::NightlyV1 && flatpak_id == Some("ai.storyteller.photocraft.nightly") {
        "ai.storyteller.photocraft.nightly"
    } else {
        id_for(identity)
    }
}

pub fn app_id() -> &'static str {
    id_for_container(identity(), std::env::var("FLATPAK_ID").ok().as_deref())
}

pub const fn name_for(identity: LaunchIdentity) -> &'static str {
    match identity {
        LaunchIdentity::Stable => "Aha Chroma",
        LaunchIdentity::NightlyV1 => "Aha Chroma Nightly",
    }
}

pub const fn stable_services_for(_identity: LaunchIdentity) -> bool {
    // Upstream update/control/agent services are unavailable in both Aha channels.
    false
}

pub fn stable_services_allowed() -> bool {
    stable_services_for(identity())
}

/// A builder for an extra OS window, carrying [`APP_ID`].
pub fn builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default().with_app_id(app_id())
}

#[cfg(test)]
mod tests {
    #[test]
    fn extra_windows_carry_the_app_id() {
        assert_eq!(super::builder().app_id.as_deref(), Some("com.ahaos.studio.chroma"));
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn nightly_flatpak_window_matches_exported_desktop_id() {
        let nightly_flatpak = Some("ai.storyteller.photocraft.nightly");
        assert_eq!(id_for_container(LaunchIdentity::NightlyV1, nightly_flatpak), "ai.storyteller.photocraft.nightly");
        assert_eq!(id_for_container(LaunchIdentity::NightlyV1, None), "com.ahaos.studio.chroma.nightly");
        assert_eq!(id_for_container(LaunchIdentity::NightlyV1, Some(APP_ID)), "com.ahaos.studio.chroma.nightly");
        assert_eq!(id_for_container(LaunchIdentity::Stable, nightly_flatpak), APP_ID);
    }

    #[test]
    fn nightly_identity_is_distinct_and_never_enables_stable_services() {
        assert_eq!(id_for(LaunchIdentity::Stable), APP_ID);
        assert_ne!(id_for(LaunchIdentity::NightlyV1), APP_ID);
        assert!(!stable_services_for(LaunchIdentity::Stable));
        assert!(!stable_services_for(LaunchIdentity::NightlyV1));
    }
}

#[cfg(test)]
#[test]
fn studio_window_and_bundle_ids_match_the_edition() {
    assert_eq!(id_for(LaunchIdentity::Stable), "com.ahaos.studio.chroma");
    assert_eq!(id_for(LaunchIdentity::NightlyV1), "com.ahaos.studio.chroma.nightly");
    assert_eq!(name_for(LaunchIdentity::Stable), "Aha Chroma");
    assert_eq!(name_for(LaunchIdentity::NightlyV1), "Aha Chroma Nightly");
}
