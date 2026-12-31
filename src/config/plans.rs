use laravel::config::Section;
use serde::{Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanLimit {
    Members,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanLimits {
    pub members: Limit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub name: String,
    pub features: Vec<String>,
    pub limits: PlanLimits,
    #[serde(skip_serializing)]
    pub product_ids: Vec<String>,
}

impl Plan {
    fn new(name: &str, product_ids: Vec<String>, features: &[&str], limits: PlanLimits) -> Self {
        Self {
            name: name.to_owned(),
            features: features.iter().map(|feature| (*feature).to_owned()).collect(),
            limits,
            product_ids,
        }
    }

    pub fn permits(&self, feature: &str) -> bool {
        self.features.iter().any(|candidate| candidate == feature)
    }

    pub fn limit(&self, limit: PlanLimit) -> Limit {
        match limit {
            PlanLimit::Members => self.limits.members.clone(),
        }
    }
}

/// The plan catalog. Product ids come from the environment, and names, features and limits live
/// here.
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
        Self::free_plan()
    }

    pub fn plan_for_product_id(id: &str) -> Option<Plan> {
        let config = laravel::config();
        let plans = config.section::<Plans>();

        plans
            .catalog()
            .into_iter()
            .find(|plan| plan.product_ids.iter().any(|product_id| product_id == id))
    }

    fn catalog(&self) -> [Plan; 3] {
        [
            Self::free_plan(),
            Plan::new(
                "Pro",
                self.product_ids([self.pro_monthly.as_deref(), self.pro_yearly.as_deref()]),
                &["api_keys"],
                PlanLimits {
                    members: Limit::Limited(10),
                },
            ),
            Plan::new(
                "Business",
                self.product_ids([self.business_monthly.as_deref(), self.business_yearly.as_deref()]),
                &["api_keys", "webhooks"],
                PlanLimits {
                    members: Limit::Unlimited,
                },
            ),
        ]
    }

    fn free_plan() -> Plan {
        Plan::new(
            "Free",
            Vec::new(),
            &[],
            PlanLimits {
                members: Limit::Limited(3),
            },
        )
    }

    fn product_ids(&self, values: [Option<&str>; 2]) -> Vec<String> {
        values
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
