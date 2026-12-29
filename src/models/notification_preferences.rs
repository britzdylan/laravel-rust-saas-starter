use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "notification_preferences")]
pub struct NotificationPreferences {
    #[key]
    #[serde(skip)]
    pub user_id: u64,
    pub marketing: bool,
    pub product_updates: bool,
    pub onboarding: bool,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

impl Default for NotificationPreferences {
    fn default() -> Self {
        Self {
            user_id: 0,
            marketing: false,
            product_updates: true,
            onboarding: true,
            created_at: laravel::now().into(),
            updated_at: laravel::now().into(),
            __connection: Default::default(),
        }
    }
}

impl NotificationPreferences {
    pub async fn for_user(user_id: u64) -> laravel::Result<Option<Self>> {
        Self::query().filter(Self::user_id.eq(user_id)).first().await
    }

    pub async fn save_for(
        user_id: u64,
        marketing: bool,
        product_updates: bool,
        onboarding: bool,
    ) -> laravel::Result<Self> {
        let now = laravel::now();

        db::query!(
            "INSERT INTO notification_preferences (user_id, marketing, product_updates, onboarding, created_at, updated_at) \
             VALUES ({user_id}, {marketing}, {product_updates}, {onboarding}, {now}, {now}) \
             ON CONFLICT (user_id) DO UPDATE SET \
                 marketing = EXCLUDED.marketing, \
                 product_updates = EXCLUDED.product_updates, \
                 onboarding = EXCLUDED.onboarding, \
                 updated_at = {now} \
             RETURNING user_id, marketing, product_updates, onboarding, created_at, updated_at"
        )
        .insert_returning_as::<Self>()
        .await?
        .ok_or_else(|| laravel::Error::msg("notification preferences upsert returned no row"))
    }
}
