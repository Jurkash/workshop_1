//! [`FakeEmployeeApi`] — C# `FakeEmployeeApi`. Invented people only: LeoHR holds personal data, and real names must
//! not end up in tests.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use leohr_core::employees::{ApiEmployee, EmployeeApiClient, EmployeeApiError, EmployeeHistorySnapshot};

/// An in-memory Employee API that starts empty.
#[derive(Debug, Default)]
pub struct FakeEmployeeApi {
    employees: Mutex<Vec<ApiEmployee>>,
}

impl FakeEmployeeApi {
    /// Adds an active employee with an invented name and email; returns it.
    pub fn add(&self) -> ApiEmployee {
        self.add_with(|_| {})
    }

    /// Adds an employee, letting the test set fields (`|e| e.position = Some("HR Manager".into())`).
    pub fn add_with(&self, customize: impl FnOnce(&mut ApiEmployee)) -> ApiEmployee {
        let token = crate::unique_token();
        let suffix = &token[token.len() - 8..];
        let mut employee = ApiEmployee {
            id: format!("test-{token}"),
            full_name: format!("Test Person{suffix}"),
            first_name: "Test".to_owned(),
            last_name: format!("Person{suffix}"),
            email: format!("person{suffix}@example.test"),
            active: true,
            employment: "FullTime".to_owned(),
            ..ApiEmployee::default()
        };
        customize(&mut employee);
        if let Ok(mut all) = self.employees.lock() {
            all.retain(|e| e.id != employee.id);
            all.push(employee.clone());
        }
        employee
    }

    fn update(&self, id: &str, change: impl FnOnce(&mut ApiEmployee)) {
        if let Ok(mut all) = self.employees.lock()
            && let Some(e) = all.iter_mut().find(|e| e.id == id)
        {
            change(e);
        }
    }

    /// Sets the employee's manager id.
    pub fn set_manager(&self, employee_id: &str, manager_id: Option<&str>) {
        self.update(employee_id, |e| e.manager_id = manager_id.map(str::to_owned));
    }

    /// Sets the employee's HR manager id.
    pub fn set_hr_manager(&self, employee_id: &str, hr_manager_id: Option<&str>) {
        self.update(employee_id, |e| e.hr_manager_id = hr_manager_id.map(str::to_owned));
    }

    /// Marks the employee as a leaver.
    pub fn deactivate(&self, id: &str) {
        self.update(id, |e| e.active = false);
    }

    /// Removes the employee from the API altogether.
    pub fn remove(&self, id: &str) {
        if let Ok(mut all) = self.employees.lock() {
            all.retain(|e| e.id != id);
        }
    }
}

#[async_trait]
impl EmployeeApiClient for FakeEmployeeApi {
    async fn get_all(&self) -> Result<Arc<[ApiEmployee]>, EmployeeApiError> {
        Ok(self.employees.lock().map(|all| all.clone()).unwrap_or_default().into())
    }

    async fn refresh_all(&self) -> Result<(), EmployeeApiError> {
        Ok(())
    }

    async fn get_history(&self, _user_id: &str) -> Vec<EmployeeHistorySnapshot> {
        Vec::new()
    }
}
