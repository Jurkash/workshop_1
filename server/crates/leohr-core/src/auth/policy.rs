//! The eight C# authorization policies (`Shared/Extensions/Authentication/Policies.cs`) as axum extractors.
//!
//! Map the C# attributes onto one extractor per handler, always the first argument:
//!
//! | C# | Rust |
//! |---|---|
//! | `[Authorize]` (no policy) on controller or action | `RequireDefault` |
//! | `[Authorize(Policy = X)]` | `RequireX` |
//! | controller `[Authorize]` + action `[Authorize(Policy = Manage)]` | `Authorized<(policy::Default, policy::Manage)>` |
//! | controller `OnboardingWrite` + action `OnboardingAdmin` | `Authorized<(policy::OnboardingWrite, policy::OnboardingAdmin)>` |
//! | nothing at all | `RequireDefault` (the C# fallback policy) |
//!
//! `[AllowAnonymous]` endpoints take no extractor and must be registered outside the authenticated slice router
//! (only the app's `/api/features` and `/api/health/db` are anonymous).

use std::marker::PhantomData;
use std::ops::Deref;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::{AuthState, CurrentUser, SCOPE_INTEGRATIONS};
use crate::error::AppError;
use crate::state::AppState;

/// One C# policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Signed in with a user id (`sub`). Also the fallback for endpoints without a rule.
    Default,
    /// Machine clients with the `leohr.integrations` scope.
    Integrations,
    /// `LeoHRManage` write.
    Manage,
    /// `LeoHRManage` read.
    ManageRead,
    /// `LeoHRManage` read-write.
    ManageAdmin,
    /// `LeoHROnboarding` read, or at least one onboarding task assigned to the caller.
    OnboardingTasks,
    /// `LeoHROnboarding` write.
    OnboardingWrite,
    /// `LeoHROnboarding` read-write.
    OnboardingAdmin,
}

impl Policy {
    /// Whether `user` satisfies the policy. Only `OnboardingTasks` touches the database.
    pub async fn allows(self, user: &CurrentUser, state: &AppState) -> Result<bool, AppError> {
        Ok(match self {
            Self::Default => user.user_id().is_some(),
            Self::Integrations => user.has_claim("scope", SCOPE_INTEGRATIONS),
            Self::Manage => user.can_write_manage(),
            Self::ManageRead => user.can_read_manage(),
            Self::ManageAdmin => user.can_manage_admin(),
            Self::OnboardingWrite => user.can_write_onboarding(),
            Self::OnboardingAdmin => user.is_onboarding_admin(),
            Self::OnboardingTasks => user.can_read_onboarding() || has_assigned_tasks(user, state).await?,
        })
    }
}

// Assignees without the claim pass too; the service limits them to their own tasks.
async fn has_assigned_tasks(user: &CurrentUser, state: &AppState) -> Result<bool, AppError> {
    let Some(user_id) = user.user_id() else {
        return Ok(false);
    };
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_flow_tasks WHERE assignee_id = $1) AS "exists!""#,
        user_id
    )
    .fetch_one(&state.db)
    .await?;
    Ok(exists)
}

/// A set of policies that must all pass (controller-level and action-level `[Authorize]` combine with AND).
pub trait PolicySet: Send + Sync + 'static {
    /// Appends the policies of the set to `out`.
    fn collect(out: &mut Vec<Policy>);
}

macro_rules! marker {
    ($($name:ident),*) => {$(
        #[doc = concat!("Marker for [`Policy::", stringify!($name), "`].")]
        #[derive(Debug, Clone, Copy)]
        pub struct $name;
        impl PolicySet for $name {
            fn collect(out: &mut Vec<Policy>) {
                out.push(Policy::$name);
            }
        }
    )*};
}
marker!(
    Default,
    Integrations,
    Manage,
    ManageRead,
    ManageAdmin,
    OnboardingTasks,
    OnboardingWrite,
    OnboardingAdmin
);

impl<A: PolicySet, B: PolicySet> PolicySet for (A, B) {
    fn collect(out: &mut Vec<Policy>) {
        A::collect(out);
        B::collect(out);
    }
}

/// Extractor: the caller passed every policy of `P`; derefs to [`CurrentUser`].
#[derive(Debug, Clone)]
pub struct Authorized<P: PolicySet> {
    /// The signed-in caller.
    pub user: CurrentUser,
    _policies: PhantomData<P>,
}

impl<P: PolicySet> Deref for Authorized<P> {
    type Target = CurrentUser;

    fn deref(&self) -> &CurrentUser {
        &self.user
    }
}

impl<P: PolicySet> FromRequestParts<AppState> for Authorized<P> {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let AuthState::Authenticated(user) = super::auth_state(&parts.extensions) else {
            return Err(AppError::Unauthorized);
        };
        let mut policies = Vec::with_capacity(2);
        P::collect(&mut policies);
        for policy in policies {
            if !policy.allows(&user, state).await? {
                return Err(AppError::Forbid);
            }
        }
        Ok(Self {
            user,
            _policies: PhantomData,
        })
    }
}

/// `[Authorize]` / fallback policy.
pub type RequireDefault = Authorized<Default>;
/// `[Authorize(Policy = Integrations)]`.
pub type RequireIntegrations = Authorized<Integrations>;
/// `[Authorize(Policy = Manage)]`.
pub type RequireManage = Authorized<Manage>;
/// `[Authorize(Policy = ManageRead)]`.
pub type RequireManageRead = Authorized<ManageRead>;
/// `[Authorize(Policy = ManageAdmin)]`.
pub type RequireManageAdmin = Authorized<ManageAdmin>;
/// `[Authorize(Policy = OnboardingTasks)]`.
pub type RequireOnboardingTasks = Authorized<OnboardingTasks>;
/// `[Authorize(Policy = OnboardingWrite)]`.
pub type RequireOnboardingWrite = Authorized<OnboardingWrite>;
/// `[Authorize(Policy = OnboardingAdmin)]`.
pub type RequireOnboardingAdmin = Authorized<OnboardingAdmin>;
