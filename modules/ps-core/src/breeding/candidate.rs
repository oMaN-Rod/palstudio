//! One candidate the solver can breed from: a starting pal, or a child with its
//! lineage. Everything that makes two candidates *interchangeable* (species,
//! gender, which requested passives it carries, how many extra slots it fills,
//! which IVs it can pass on) lives in [`GroupKey`]; everything that makes one
//! *preferable* (how long it takes to get) lives in its effort figures.

use std::sync::Arc;

use super::data::BreedingDB;
use super::effort;
use super::model::{Gender, Origin, Provenance, RANDOM_PASSIVE};

/// What a candidate holds in its four passive slots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Passives {
    /// Bit i set: carries requested passive i.
    pub desired: u8,
    /// Non-requested skills we can name (starting pals only), sorted + deduped.
    junk_named: Vec<String>,
    /// Non-requested slots the game fills at random (bred pals only).
    random: u8,
}

impl Passives {
    /// From a starting pal's real skill list. `required` is the request's order,
    /// which is what the `desired` bits index into.
    pub fn from_skills(skills: impl IntoIterator<Item = String>, required: &[String]) -> Self {
        let mut desired = 0u8;
        let mut junk: Vec<String> = Vec::new();
        for skill in skills {
            match required.iter().position(|r| r == &skill) {
                Some(i) => desired |= 1 << i,
                None => {
                    if !junk.contains(&skill) {
                        junk.push(skill);
                    }
                }
            }
        }
        junk.sort();
        Self {
            desired,
            junk_named: junk,
            random: 0,
        }
    }

    /// A bred child: the requested passives it inherited plus `random` unknown slots.
    pub fn inherited(desired: u8, random: u8) -> Self {
        Self {
            desired,
            junk_named: Vec::new(),
            random,
        }
    }

    /// How many slots hold a skill nobody asked for.
    pub fn junk_count(&self) -> u8 {
        self.junk_named.len() as u8 + self.random
    }

    /// Wire form: requested skills by name, then one `RANDOM_PASSIVE` per
    /// unknown slot.
    pub fn to_wire(&self, required: &[String]) -> Vec<String> {
        let mut out: Vec<String> = required
            .iter()
            .enumerate()
            .filter(|(i, _)| self.desired >> i & 1 == 1)
            .map(|(_, name)| name.clone())
            .collect();
        out.extend(self.junk_named.iter().cloned());
        out.extend(std::iter::repeat_n(
            RANDOM_PASSIVE.to_string(),
            self.random as usize,
        ));
        out
    }

    /// Distinct passives the two parents offer between them. The game combines
    /// and dedupes both lists before rolling, so how they are split between the
    /// parents doesn't matter — but two owned pals sharing an unwanted skill
    /// shrink the pool and so raise the odds for the wanted ones.
    pub fn union_count(a: &Passives, b: &Passives) -> usize {
        let desired = (a.desired | b.desired).count_ones() as usize;
        let (mut i, mut j, mut shared) = (0, 0, 0);
        while i < a.junk_named.len() && j < b.junk_named.len() {
            match a.junk_named[i].cmp(&b.junk_named[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                    shared += 1;
                }
            }
        }
        desired
            + (a.junk_named.len() + b.junk_named.len() - shared)
            + a.random as usize
            + b.random as usize
    }
}

/// Candidates with the same key are interchangeable as parents, so the solver
/// only keeps the cheapest of them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupKey {
    pub species: u16,
    pub gender: Gender,
    pub desired: u8,
    pub junk: u8,
    pub ivs: u8,
}

/// A starting pal, as its source adapter describes it.
pub struct SourcePal {
    pub species: u16,
    pub gender: Gender,
    pub passives: Passives,
    /// Requested IV stats this pal can pass on at or above the threshold.
    pub ivs: u8,
    pub origin: Origin,
    pub provenance: Provenance,
}

/// What a breeding step produces, before it is priced.
pub struct ChildTraits {
    pub species: u16,
    pub passives: Passives,
    /// Requested IV stats the child may have inherited at or above the threshold.
    pub ivs: u8,
    /// Per-egg odds of these passives and IVs. Gender is not included.
    pub chance: f64,
}

/// Effort, in seconds, to have this candidate in hand under each gender demand.
/// `None` = it can't be that gender.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effort {
    pub any: f64,
    pub male: Option<f64>,
    pub female: Option<f64>,
}

impl Effort {
    /// `demand` is the gender the plan needs this pal to be.
    pub fn under(self, demand: Option<Gender>) -> Option<f64> {
        match demand {
            Some(Gender::Male) => self.male,
            Some(Gender::Female) => self.female,
            _ => Some(self.any),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PalRef {
    pub species: u16,
    pub gender: Gender,
    pub passives: Passives,
    /// Requested IV stats this pal can pass on at or above the threshold.
    pub ivs: u8,
    /// Breeding steps along the longest path from a source to this candidate.
    pub generation: u32,
    /// Caught pals somewhere in this candidate's ancestry, for `max_wild_pals`.
    pub wild_count: u8,
    pub parents: Option<(Arc<PalRef>, Arc<PalRef>)>,
    /// The gender each parent must have for this pairing. `None` means the
    /// parent's own gender stands.
    pub parent_genders: [Option<Gender>; 2],
    pub origin: Origin,
    pub provenance: Provenance,
    /// Per-egg odds of this candidate's passives and IVs. Gender is not included.
    pub chance: f64,
    /// Eggs this candidate's own step averages before gender is accounted for.
    pub base_breedings: u32,
    /// Seconds this candidate's egg sits in an incubator.
    pub incubation: f64,
    /// Creation order. The solver's traversal is deterministic, so this is a
    /// stable tie-break when two routes cost the same.
    pub seq: u32,
    effort: Effort,
}

impl PalRef {
    /// A pal that needs no breeding: one the player owns, picked by hand, or
    /// would catch. Its only cost is capture time, and a specific gender costs
    /// `1 / p` captures.
    pub fn source(db: &BreedingDB, pal: SourcePal, seq: u32) -> Arc<Self> {
        let SourcePal {
            species,
            gender,
            passives,
            ivs,
            origin,
            provenance,
        } = pal;
        let prob = db.gender_probability_idx(species);
        let flexible = !gender.is_concrete();
        // Owned and hand-picked pals are already in hand; a wild one costs a catch.
        let base = if origin == Origin::Wild {
            db.catch_seconds(species)
        } else {
            0.0
        };
        let cost = |p: f64| (p > 0.0).then(|| base / p);
        let effort = Effort {
            any: base,
            male: if flexible || gender == Gender::Male {
                cost(prob.male)
            } else {
                None
            },
            female: if flexible || gender == Gender::Female {
                cost(prob.female)
            } else {
                None
            },
        };
        Arc::new(Self {
            species,
            gender,
            passives,
            ivs,
            generation: 0,
            wild_count: u8::from(origin == Origin::Wild),
            parents: None,
            parent_genders: [None, None],
            origin,
            provenance,
            // Any egg (or catch) of this pal is the pal we mean.
            chance: 1.0,
            base_breedings: 1,
            incubation: db.incubation_seconds(species),
            seq,
            effort,
        })
    }

    /// A bred child. `parent_effort` is what it took to get both parents; the
    /// child's own step is `1 / chance` eggs plus one incubation.
    pub fn bred(
        db: &BreedingDB,
        traits: ChildTraits,
        parent_effort: f64,
        parents: (Arc<PalRef>, Arc<PalRef>),
        parent_genders: [Option<Gender>; 2],
        generation: u32,
        seq: u32,
    ) -> Arc<Self> {
        let ChildTraits {
            species,
            passives,
            ivs,
            chance,
        } = traits;
        let prob = db.gender_probability_idx(species);
        let incubation = db.incubation_seconds(species);
        let base_breedings = (1.0 / chance).ceil().min(u32::MAX as f64) as u32;
        let cost = |p: f64| {
            (p > 0.0).then(|| {
                parent_effort
                    + effort::self_seconds(effort::eggs_for_gender(base_breedings, p), incubation)
            })
        };
        Arc::new(Self {
            species,
            gender: Gender::Wildcard,
            passives,
            ivs,
            generation,
            wild_count: parents.0.wild_count.saturating_add(parents.1.wild_count),
            parents: Some(parents),
            parent_genders,
            origin: Origin::Bred,
            provenance: Provenance::default(),
            chance,
            base_breedings,
            incubation,
            seq,
            effort: Effort {
                any: parent_effort + effort::self_seconds(base_breedings, incubation),
                male: cost(prob.male),
                female: cost(prob.female),
            },
        })
    }

    pub fn is_bred(&self) -> bool {
        self.parents.is_some()
    }

    /// Seconds to have this candidate in hand as `demand`'s gender, or `None`
    /// when it can't be that gender.
    pub fn effort(&self, demand: Option<Gender>) -> Option<f64> {
        self.effort.under(demand)
    }

    /// Seconds to have this candidate with no gender asked for. This is what
    /// makes one candidate in a group preferable to the next.
    pub fn base_effort(&self) -> f64 {
        self.effort.any
    }

    pub fn group_key(&self) -> GroupKey {
        GroupKey {
            species: self.species,
            gender: self.gender,
            desired: self.passives.desired,
            junk: self.passives.junk_count(),
            ivs: self.ivs,
        }
    }
}
