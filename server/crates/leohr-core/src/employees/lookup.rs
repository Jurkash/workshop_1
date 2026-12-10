//! [`EmployeeLookup`] — C# `EmployeeLookup` + `ManagementLineExtensions`, scoped to one request or job run.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tokio::sync::OnceCell;

use super::{ApiEmployee, EmployeeApiClient, EmployeeApiError, EmployeeHistorySnapshot, EmployeeRef};
use crate::auth::CurrentUser;

/// Employee lookups for one unit of work. The full list is fetched at most once per instance — the C# client
/// was request-scoped and memoized its fetch when the cache flag was off.
#[derive(Clone)]
pub struct EmployeeLookup {
    api: Arc<dyn EmployeeApiClient>,
    all: Arc<OnceCell<Arc<[ApiEmployee]>>>,
}

impl EmployeeLookup {
    /// A lookup over `api` (usually `state.employee_api.clone()`).
    pub fn new(api: Arc<dyn EmployeeApiClient>) -> Self {
        Self {
            api,
            all: Arc::new(OnceCell::new()),
        }
    }

    /// The raw list, active and inactive (C# `IEmployeeApiClient.GetAllAsync`).
    pub async fn all(&self) -> Result<Arc<[ApiEmployee]>, EmployeeApiError> {
        self.all.get_or_try_init(|| self.api.get_all()).await.cloned()
    }

    /// One raw employee, active or not; `None` when unknown or the API is unavailable.
    pub async fn api_employee(&self, id: &str) -> Option<ApiEmployee> {
        match self.all().await {
            Ok(all) => all.iter().find(|e| e.id == id).cloned(),
            Err(e) => {
                tracing::warn!(error = %e, employee_id = id, "Employee API lookup failed with no cached data");
                None
            }
        }
    }

    /// Every active employee.
    pub async fn get_all_active(&self) -> Result<Vec<EmployeeRef>, EmployeeApiError> {
        Ok(self
            .all()
            .await?
            .iter()
            .filter(|e| e.active)
            .map(EmployeeRef::from)
            .collect())
    }

    /// An active employee by id; `None` for leavers, unknown ids and an unavailable API.
    pub async fn get_by_id(&self, id: &str) -> Option<EmployeeRef> {
        self.api_employee(id)
            .await
            .filter(|e| e.active)
            .map(|e| EmployeeRef::from(&e))
    }

    /// An active employee by company id — the local part of the work email (case-insensitive).
    pub async fn get_by_company_id(&self, company_id: &str) -> Result<Option<EmployeeRef>, EmployeeApiError> {
        let prefix = format!("{company_id}@").to_lowercase();
        Ok(self
            .all()
            .await?
            .iter()
            .find(|e| e.active && e.email.to_lowercase().starts_with(&prefix))
            .map(EmployeeRef::from))
    }

    /// Active employees among `ids`, in API order.
    pub async fn get_by_ids(&self, ids: &[String]) -> Result<Vec<EmployeeRef>, EmployeeApiError> {
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        Ok(self
            .all()
            .await?
            .iter()
            .filter(|e| e.active && ids.contains(e.id.as_str()))
            .map(EmployeeRef::from)
            .collect())
    }

    /// Full names by id, **including former employees** so names recorded in history still resolve.
    pub async fn get_names_by_ids(&self, ids: &[String]) -> Result<HashMap<String, String>, EmployeeApiError> {
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        Ok(self
            .all()
            .await?
            .iter()
            .filter(|e| ids.contains(e.id.as_str()))
            .map(|e| (e.id.clone(), e.full_name.clone()))
            .collect())
    }

    /// Ids of active employees whose full name contains `term` (case-insensitive); empty for a blank term.
    pub async fn search_ids_by_name(&self, term: &str) -> Result<Vec<String>, EmployeeApiError> {
        let term = term.trim().to_lowercase();
        if term.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .all()
            .await?
            .iter()
            .filter(|e| e.active && e.full_name.to_lowercase().contains(&term))
            .map(|e| e.id.clone())
            .collect())
    }

    /// Active flag of every employee the API returns; an absent id is unknown, not a leaver.
    pub async fn get_active_flags_by_id(&self) -> Result<HashMap<String, bool>, EmployeeApiError> {
        Ok(self.all().await?.iter().map(|e| (e.id.clone(), e.active)).collect())
    }

    /// History snapshots of one employee (never fails).
    pub async fn history(&self, user_id: &str) -> Vec<EmployeeHistorySnapshot> {
        self.api.get_history(user_id).await
    }

    /// C# `IsInManagementLineAsync`: the caller is the employee, their manager or their manager's manager.
    pub async fn is_in_management_line(&self, employee_id: &str, user: &CurrentUser) -> bool {
        let Some(user_id) = user.user_id().filter(|id| !id.is_empty()) else {
            return false;
        };
        if employee_id == user_id {
            return true;
        }
        let Some(manager_id) = self
            .get_by_id(employee_id)
            .await
            .and_then(|e| e.manager_id)
            .filter(|m| !m.is_empty())
        else {
            return false;
        };
        if manager_id == user_id {
            return true;
        }
        self.get_by_id(&manager_id).await.and_then(|m| m.manager_id).as_deref() == Some(user_id)
    }
}
