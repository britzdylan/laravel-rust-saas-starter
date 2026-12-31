//! The plan catalog: the plans, their features, their limits and the Creem product ids that map to
//! them.

use laravel::config::Section;
use serde::{Serialize, Serializer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Limit {
    Limited(u64),
    Unlimited,
}

impl Serialize for Limit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Limited(max) => serializer.serialize_u64(*max),
            Self::Unlimited => serializer.serialize_str("unlimited"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanLimit {
    Members,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlanLimits {
    pub members: Limit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub name: &'static str,
    pub features: Vec<&'static str>,
    #[serde(skip)]
    pub product_ids: Vec<String>,
    pub limits: PlanLimits,
}

impl Plan {
    pub fn permits(&self, feature: &str) -> bool {
        self.features.contains(&feature)
    }

    pub fn limit(&self, limit: PlanLimit) -> Limit {
        match limit {
            PlanLimit::Members => self.limits.members.clone(),
        }
    }
}

#[derive(Debug, Clone, Section)]
pub struct Plans {
    #[env("CREEM_PRODUCT_ID_PRO_MONTHLY")]
    pub pro_monthly: Option<String>,
    #[env("CREEM_PRODUCT_ID_PRO_YEARLY")]
    pub pro_yearly: Option<String>,
    #[env("CREEM_PRODUCT_ID_BUSINESS_MONTHLY")]
    pub business_monthly: Option<String>,
    #[env("CREEM_PRODUCT_ID_BUSINESS_YEARLY")]
    pub business_yearly: Option<String>,
}

impl Plans {
    pub fn default_plan() -> Plan {
        Plan {
            name: "Free",
            features: Vec::new(),
            product_ids: Vec::new(),
            limits: PlanLimits {
                members: Limit::Limited(3),
            },
        }
    }

    pub fn plan_for_product_id(&self, product_id: &str) -> Option<Plan> {
        self.catalog()
            .into_iter()
            .find(|plan| plan.product_ids.iter().any(|id| id == product_id))
    }

    fn catalog(&self) -> [Plan; 3] {
        [Self::default_plan(), self.pro_plan(), self.business_plan()]
    }

    fn pro_plan(&self) -> Plan {
        Plan {
            name: "Pro",
            features: vec!["api_keys"],
            product_ids: product_ids([&self.pro_monthly, &self.pro_yearly]),
            limits: PlanLimits {
                members: Limit::Limited(10),
            },
        }
    }

    fn business_plan(&self) -> Plan {
        Plan {
            name: "Business",
            features: vec!["api_keys", "webhooks"],
            product_ids: product_ids([&self.business_monthly, &self.business_yearly]),
            limits: PlanLimits {
                members: Limit::Unlimited,
            },
        }
    }
}

fn product_ids(ids: [&Option<String>; 2]) -> Vec<String> {
    ids.into_iter()
        .filter_map(|id| id.as_deref())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}
