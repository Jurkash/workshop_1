//! C# `PromotionAccess`: who may see and change a promotion beyond the endpoint policy.

use leohr_core::auth::CurrentUser;
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::PromotionEntity;
use leohr_core::{AppError, AppResult};

use super::messages;

/// C# `EnsureCanViewAsync`: HR readers, the employee and their management line.
pub async fn ensure_can_view(employee_id: &str, user: &CurrentUser, lookup: &EmployeeLookup) -> AppResult<()> {
    if user.can_read_manage() || lookup.is_in_management_line(employee_id, user).await {
        Ok(())
    } else {
        Err(AppError::forbidden(messages::NOT_YOUR_PROMOTION))
    }
}

/// C# `EnsureCanModify`: HR writers and the employee.
pub fn ensure_can_modify(promotion: &PromotionEntity, user: &CurrentUser) -> AppResult<()> {
    if user.can_write_manage() || user.user_id() == Some(promotion.employee_id.as_str()) {
        Ok(())
    } else {
        Err(AppError::forbidden(messages::NOT_YOUR_PROMOTION))
    }
}
