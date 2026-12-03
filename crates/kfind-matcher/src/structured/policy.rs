use std::error::Error;
use std::fmt::{self, Display, Formatter};

use kfind_morph::CoarsePos;
use kfind_query::{BoundaryPolicy, NormalizationMode, QueryPlan};

/// Recovery and precision options after validating the search mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchFeatures {
    fuzzy: bool,
    precise: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchPolicyError {
    RequiresSmart,
    RequiresMorphology,
    RecoveryRequiresNormalization,
    FeatureUnavailable(&'static str),
}

impl Display for SearchPolicyError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::RequiresSmart => {
                formatter.write_str("fuzzy and precise search require Smart mode")
            }
            Self::RequiresMorphology => {
                formatter.write_str("fuzzy and precise search require a morphological query atom")
            }
            Self::RecoveryRequiresNormalization => {
                formatter.write_str("fuzzy search requires Unicode normalization")
            }
            Self::FeatureUnavailable(feature) => {
                write!(formatter, "{feature} search is unavailable in this build")
            }
        }
    }
}

impl Error for SearchPolicyError {}

/// Whether the query plan uses component data in profiles that supply it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentRequirement {
    Unused,
    Optional,
    Required,
}

impl SearchFeatures {
    pub fn validate(
        boundary: BoundaryPolicy,
        normalization: NormalizationMode,
        fuzzy: bool,
        precise: bool,
    ) -> Result<Self, SearchPolicyError> {
        if (fuzzy || precise) && boundary != BoundaryPolicy::Smart {
            return Err(SearchPolicyError::RequiresSmart);
        }
        if fuzzy && normalization == NormalizationMode::None {
            return Err(SearchPolicyError::RecoveryRequiresNormalization);
        }
        if precise && !cfg!(all(feature = "contextual-evidence", feature = "robust")) {
            return Err(SearchPolicyError::FeatureUnavailable("precise"));
        }
        if fuzzy && !cfg!(feature = "robust") {
            return Err(SearchPolicyError::FeatureUnavailable("fuzzy"));
        }
        Ok(Self { fuzzy, precise })
    }

    #[must_use]
    pub const fn fuzzy(self) -> bool {
        self.fuzzy
    }

    #[must_use]
    pub const fn precise(self) -> bool {
        self.precise
    }

    #[must_use]
    pub const fn is_advanced(self) -> bool {
        self.fuzzy || self.precise
    }

    pub fn validate_plan(self, plan: &QueryPlan) -> Result<(), SearchPolicyError> {
        if self.is_advanced()
            && !plan.atoms.iter().any(|atom| {
                atom.analyses
                    .iter()
                    .any(|analysis| analysis.coarse_pos != CoarsePos::Literal)
            })
        {
            return Err(SearchPolicyError::RequiresMorphology);
        }
        Ok(())
    }

    #[must_use]
    pub fn component_requirement(self, plan: &QueryPlan) -> ComponentRequirement {
        if plan.requires_component_resource() {
            ComponentRequirement::Required
        } else if self.is_advanced() || plan.has_optional_component_programs() {
            ComponentRequirement::Optional
        } else {
            ComponentRequirement::Unused
        }
    }
}
