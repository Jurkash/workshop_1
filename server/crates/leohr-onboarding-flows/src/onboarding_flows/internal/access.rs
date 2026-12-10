//! Who may see and change a task (C# `TaskAccess`).

use leohr_core::auth::CurrentUser;

/// Onboarding admins see every task.
pub(crate) fn sees_all_tasks(user: &CurrentUser) -> bool {
    user.is_onboarding_admin()
}

// Only for a caller with an id and without sees_all_tasks; a writer also sees the tasks of the flows they are responsible for.
fn is_visible_to(assignee_id: Option<&str>, flow_responsible_id: &str, user: &CurrentUser) -> bool {
    let user_id = user.user_id();
    assignee_id == user_id || (user.can_write_onboarding() && Some(flow_responsible_id) == user_id)
}

/// The caller may open the task.
pub(crate) fn can_access(assignee_id: Option<&str>, flow_responsible_id: &str, user: &CurrentUser) -> bool {
    sees_all_tasks(user) || (user.user_id().is_some() && is_visible_to(assignee_id, flow_responsible_id, user))
}

/// An onboarding admin, or the task's assignee.
pub(crate) fn is_admin_or_assignee(assignee_id: Option<&str>, user: &CurrentUser) -> bool {
    user.is_onboarding_admin() || user.user_id().is_some_and(|id| assignee_id == Some(id))
}

/// The caller may fill fields and change the status.
pub(crate) fn can_edit(assignee_id: Option<&str>, user: &CurrentUser) -> bool {
    assignee_id.is_some() && is_admin_or_assignee(assignee_id, user)
}

// Any Onboarding writer may fill an empty assignee; replacing one is reserved to the flow's responsible person and Admins.
pub(crate) fn can_change_assignee(assignee_id: Option<&str>, flow_responsible_id: &str, user: &CurrentUser) -> bool {
    if !user.can_write_onboarding() {
        return false;
    }
    assignee_id.is_none() || user.is_onboarding_admin() || user.user_id().is_some_and(|id| id == flow_responsible_id)
}
