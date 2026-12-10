//! Resource names and failure messages (C# `EmployeeActivityMessages`).

pub(crate) const PROMOTION: &str = "Promotion";
pub(crate) const ACTIVITY: &str = "Activity";
pub(crate) const EMPLOYEE_ACTIVITY: &str = "Employee activity";
pub(crate) const EMPLOYEE: &str = "Employee";
pub(crate) const EXTERNAL_INTEGRATION: &str = "External integration";
pub(crate) const PLANNED_ACTIVITY: &str = "Planned activity";

pub(crate) const ONLY_ADMINS_CREATE_APPROVED: &str = "Only admins can create approved activities.";
pub(crate) const ACCOMPLISHED_ON_REQUIRED: &str = "AccomplishedOn is required for SelfReported and Approved status.";
pub(crate) const FUTURE_ACCOMPLISHED_DATE: &str = "Date accomplished cannot be in the future.";
pub(crate) const FUTURE_PLANNED_DATE: &str = "Planned date cannot be in the future.";
pub(crate) const SENT_PROMOTION_READ_ONLY: &str = "The activities of a sent promotion can't be changed.";
pub(crate) const APPROVED_NOT_EDITABLE: &str = "An approved activity cannot be edited by non-admin.";
pub(crate) const ALREADY_SELF_REPORTED_OR_APPROVED: &str = "Activity is already SelfReported or Approved.";
pub(crate) const ALREADY_APPROVED: &str = "Activity is already Approved.";
pub(crate) const PLANNED_NOT_APPROVABLE: &str = "A planned activity must be marked as done before it can be approved.";
pub(crate) const CANNOT_DELETE_OTHERS_ACTIVITY: &str = "You cannot delete an activity created by another employee.";
pub(crate) const OVERALL_ACTIVE_SUBMITTED_ONCE: &str =
    "This activity is valid for overall active period and can only be submitted once.";
pub(crate) const ALREADY_COMPLETED_IN_LEVEL: &str = "This activity has already been completed in your current level.";
pub(crate) const INTEGRATION_NOT_IDENTIFIED: &str = "The calling integration could not be identified.";
