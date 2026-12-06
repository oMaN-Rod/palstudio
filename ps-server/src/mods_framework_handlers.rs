//! Wire handlers that report, install and remove a target's frameworks.

mod hazard;
mod install;
mod remove;
mod status;
#[cfg(test)]
mod tests;

pub use hazard::{handle_framework_hazard_remove, FrameworkHazardRemoveData};
pub use install::{handle_framework_install, FrameworkInstallData};
pub use remove::{handle_framework_remove, FrameworkRemoveData};
pub use status::{handle_framework_status, library_versions, FrameworkStatusData};
