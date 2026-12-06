//! Palworld breeding calculator engine.
//!
//! Pure data + logic, zero deps on save-decode code. Consumes plain JSON
//! (loaded via [`crate::gamedata::GameData`]) and produces breeding answers.
//!
//! The child-species rules follow palcalc (`.OtherTools/palcalc`), whose
//! generator was reverse-engineered from the Palworld 1.0.5.102999 binary; the
//! odds and time estimates in `prob.rs` / `effort.rs` are ports of its solver.

pub mod candidate;
pub mod chain;
pub mod data;
pub mod direct;
pub mod effort;
pub mod graph;
pub mod hash;
pub mod model;
pub mod prob;
pub mod solver;
pub mod sources;

pub use candidate::{ChildTraits, GroupKey, PalRef, Passives, SourcePal};
pub use data::{BreedingDB, ParentPair, UNREACHABLE};
pub use direct::{direct_child, direct_parents, direct_partners};
pub use graph::{can_reach, min_steps};
pub use model::{
    BreedingSpec, BreedingStep, Chain, ChainSource, ComboOutcome, ComboType, DirectResult, Gender,
    GenderProb, IvTarget, IvValues, Origin, RANDOM_PASSIVE,
};
pub use solver::{solve, solve_detailed, SolveStats};
pub use sources::{
    normalize_species, CompositeSource, OwnedPalInput, OwnedSource, SelectedPalInput,
    SelectedSource, SourceAdapter, WildSource,
};

#[derive(Debug, thiserror::Error)]
pub enum BreedingError {
    #[error("missing breeding data file in GameData: {0}")]
    MissingData(String),
    #[error("breeding data parse error: {0}")]
    Parse(#[from] serde_json::Error),
}
