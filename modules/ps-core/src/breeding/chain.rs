//! Flattens a solved route (a tree of `PalRef`) into the flat, wire-ready
//! `Chain` the frontend renders.
//!
//! Steps are listed parents-first. Lineage is tracked by index into `steps`
//! and `sources`, so the UI can tell apart a species that appears both as a
//! bred node and as a starting pal in one chain.
//!
//! Nodes are keyed by *(ref, gender)*, not just by ref: the same candidate
//! needed once as a male and once as a female means two individuals to breed,
//! and that is two steps with different `child_gender`.

use std::collections::HashMap;
use std::sync::Arc;

use super::candidate::PalRef;
use super::data::BreedingDB;
use super::effort;
use super::model::{BreedingSpec, BreedingStep, Chain, ChainSource, Gender};

/// `target_gender` is applied to the final pal: `None` / `Wildcard` /
/// `Unknown` all mean "any gender hatches".
pub(super) fn build_chain(
    db: &BreedingDB,
    final_ref: &Arc<PalRef>,
    spec: &BreedingSpec,
    required: &[String],
) -> Chain {
    let wanted = spec.target_gender.filter(|g| g.is_concrete());
    let mut builder = Builder::default();
    builder.visit(db, final_ref, wanted, required);

    let matched: Vec<String> = required
        .iter()
        .enumerate()
        .filter(|(i, _)| final_ref.passives.desired >> i & 1 == 1)
        .map(|(_, name)| name.clone())
        .collect();

    Chain {
        target: spec.target_pal.clone(),
        generations: final_ref.generation,
        steps: builder.steps,
        final_passives: final_ref.passives.to_wire(required),
        sources: builder.sources,
        gender_feasible: final_ref.effort(wanted).is_some(),
        matched_passives: matched,
        expected_eggs: builder.eggs,
        estimate_seconds: final_ref.effort(wanted).unwrap_or(0.0),
    }
}

#[derive(Default)]
struct Builder {
    steps: Vec<BreedingStep>,
    sources: Vec<ChainSource>,
    /// `(ref address, gender wanted)` → index. One entry per individual.
    step_idx: HashMap<(usize, Option<Gender>), usize>,
    source_idx: HashMap<(usize, Option<Gender>), usize>,
    eggs: u32,
}

/// Exactly one of the two is `Some`: where this node lives in the output.
type Slot = (Option<usize>, Option<usize>);

impl Builder {
    fn visit(
        &mut self,
        db: &BreedingDB,
        ref_pal: &Arc<PalRef>,
        gender: Option<Gender>,
        required: &[String],
    ) -> Slot {
        let id = Arc::as_ptr(ref_pal) as usize;
        if let Some(i) = self.step_idx.get(&(id, gender)) {
            return (Some(*i), None);
        }
        if let Some(i) = self.source_idx.get(&(id, gender)) {
            return (None, Some(*i));
        }

        let Some((p1, p2)) = ref_pal.parents.as_ref() else {
            let index = self.sources.len();
            self.sources.push(source(db, ref_pal, gender, required));
            self.source_idx.insert((id, gender), index);
            return (None, Some(index));
        };

        // Post-order: both parents are in place before the step that consumes them.
        let (a_step, a_source) = self.visit(db, p1, ref_pal.parent_genders[0], required);
        let (b_step, b_source) = self.visit(db, p2, ref_pal.parent_genders[1], required);

        let prob = db.gender_probability_idx(ref_pal.species);
        let p_gender = match gender {
            Some(Gender::Male) => prob.male,
            Some(Gender::Female) => prob.female,
            _ => 1.0,
        };
        // The solver only picks gender assignments the species can produce, so
        // this is really "which gender costs what"; zero just means "unknown".
        let eggs = if p_gender > 0.0 {
            effort::eggs_for_gender(ref_pal.base_breedings, p_gender)
        } else {
            ref_pal.base_breedings
        };
        self.eggs += eggs;

        let index = self.steps.len();
        self.steps.push(BreedingStep {
            parent_a: db.species(p1.species).to_string(),
            parent_b: db.species(p2.species).to_string(),
            child: db.species(ref_pal.species).to_string(),
            inherited_passives: ref_pal.passives.to_wire(required),
            gender_feasible: true,
            parent_a_step: a_step,
            parent_b_step: b_step,
            parent_a_source: a_source,
            parent_b_source: b_source,
            parent_a_gender: ref_pal.parent_genders[0],
            parent_b_gender: ref_pal.parent_genders[1],
            child_gender: gender,
            chance: ref_pal.chance,
            expected_eggs: eggs,
            seconds: effort::self_seconds(eggs, ref_pal.incubation),
        });
        self.step_idx.insert((id, gender), index);
        (Some(index), None)
    }
}

/// A starting pal as the UI shows it: its provenance, the gender the plan
/// needs it to be, and its real passives.
fn source(
    db: &BreedingDB,
    ref_pal: &Arc<PalRef>,
    gender: Option<Gender>,
    required: &[String],
) -> ChainSource {
    let p = &ref_pal.provenance;
    ChainSource {
        source_type: ref_pal.origin.as_str().to_string(),
        pal: db.species(ref_pal.species).to_string(),
        display: db.display_name_idx(ref_pal.species).to_string(),
        // A gender the plan demanded beats the pal's own; otherwise report
        // what we were told ("Unknown" included) rather than guessing.
        gender: gender
            .or(ref_pal.gender.is_concrete().then_some(ref_pal.gender))
            .map_or_else(|| ref_pal.gender.as_value(), |g| g.as_value())
            .to_string(),
        passives: ref_pal.passives.to_wire(required),
        instance_id: p.instance_id.clone(),
        nickname: p.nickname.clone(),
        level: p.level.clone(),
        owner_uid: p.owner_uid.clone(),
        raw_character_id: p.raw_character_id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breeding::sources::{SelectedPalInput, SelectedSource};
    use crate::gamedata::GameData;

    fn load_repo_db() -> BreedingDB {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
        let gd = GameData::load(&dir).expect("game data loads");
        BreedingDB::from_game_data(&gd).expect("breeding db builds")
    }

    fn selected(species: &[&str]) -> SelectedSource {
        SelectedSource::new(
            species
                .iter()
                .map(|s| SelectedPalInput {
                    species: s.to_string(),
                    gender: None,
                    passives: Vec::new(),
                    ivs: None,
                })
                .collect(),
        )
    }

    /// Exactly one of *step/*source is set per parent, step refs point at an
    /// earlier step, and source refs are in bounds. The frontend dendrogram
    /// relies on this to render correct lineage (a tribe can be both bred and a
    /// source in one chain).
    #[test]
    fn chain_steps_have_resolvable_parent_lineage() {
        let db = load_repo_db();
        // Lamball + Chikipi can't make a Vixy directly: it takes Lamball + Chikipi →
        // Ganesha, then Ganesha + Lamball → Vixy. So every route has a bred parent.
        let chains = crate::breeding::solve(
            &db,
            &selected(&["SheepBall", "ChickenPal"]),
            &BreedingSpec {
                target_pal: "CuteFox".to_string(),
                max_generations: 3,
                max_results: 5,
                ..Default::default()
            },
        );
        assert!(!chains.is_empty());
        let mut saw_bred_parent = false;
        for chain in &chains {
            for (i, step) in chain.steps.iter().enumerate() {
                for (step_ref, source_ref) in [
                    (step.parent_a_step, step.parent_a_source),
                    (step.parent_b_step, step.parent_b_source),
                ] {
                    assert_eq!(
                        step_ref.is_some() as u8 + source_ref.is_some() as u8,
                        1,
                        "exactly one lineage ref per parent (step {i})"
                    );
                    if let Some(si) = step_ref {
                        assert!(
                            si < i,
                            "bred parent must be an earlier step (step {i} → {si})"
                        );
                        saw_bred_parent = true;
                    }
                    if let Some(si) = source_ref {
                        assert!(
                            si < chain.sources.len(),
                            "source ref in bounds (step {i} → {si})"
                        );
                    }
                }
            }
            assert_eq!(
                chain.expected_eggs,
                chain.steps.iter().map(|s| s.expected_eggs).sum::<u32>(),
                "the chain total is the sum of its steps"
            );
        }
        assert!(
            saw_bred_parent,
            "a multi-gen chain must contain a bred parent ref"
        );
    }
}
