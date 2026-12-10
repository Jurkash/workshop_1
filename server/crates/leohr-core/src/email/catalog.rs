//! The templates LeoHR sends (C# `EmailTemplateCatalog`). Text and recipients are HR-editable in
//! `email_templates`; what each template means (category, format, placeholders, allowed roles) is fixed here.

use super::RecipientRole;

crate::string_enum! {
    clr = "LeoHR.Server.Shared.Email.EmailTemplateCategory";
    /// Grouping of templates on the admin page.
    pub enum EmailTemplateCategory { Promotions, EmployeeEvents }
}

/// `promotion` — the promotion announcement.
pub const PROMOTION: &str = "promotion";
/// `promotion_ready` — tells HR a promotion is ready to send.
pub const PROMOTION_READY: &str = "promotion_ready";
/// `knowledge_evaluation_requested`.
pub const KNOWLEDGE_EVALUATION_REQUESTED: &str = "knowledge_evaluation_requested";
/// `employee_event` — generic event from another app.
pub const EMPLOYEE_EVENT: &str = "employee_event";
/// `english_level_changed`.
pub const ENGLISH_LEVEL_CHANGED: &str = "english_level_changed";
/// `english_group_assigned`.
pub const ENGLISH_GROUP_ASSIGNED: &str = "english_group_assigned";

/// A `{token}` a template may contain, with its meaning for HR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmailPlaceholder {
    /// `{firstName}` etc.
    pub token: &'static str,
    /// Human description.
    pub meaning: &'static str,
}

/// The fixed facts about one template (C# `EmailTemplateInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmailTemplateInfo {
    /// Template id (`email_templates.id`).
    pub id: &'static str,
    /// Admin page grouping.
    pub category: EmailTemplateCategory,
    /// Sent as HTML.
    pub is_html: bool,
    /// Tokens the template may use.
    pub placeholders: &'static [EmailPlaceholder],
    /// Roles HR may pick as To/CC.
    pub allowed_recipients: &'static [RecipientRole],
}

const fn p(token: &'static str, meaning: &'static str) -> EmailPlaceholder {
    EmailPlaceholder { token, meaning }
}

use RecipientRole::{
    Employee, EnglishTeacher, HrManager, HrManagersManager, ProjectManager, ProjectManagersManager, PromotionHolder,
};

const EMPLOYEE_ROLES: &[RecipientRole] = &[
    Employee,
    ProjectManager,
    HrManager,
    HrManagersManager,
    ProjectManagersManager,
];
const ENGLISH_ROLES: &[RecipientRole] = &[
    Employee,
    ProjectManager,
    HrManager,
    HrManagersManager,
    ProjectManagersManager,
    EnglishTeacher,
];
const PROMOTION_ROLES: &[RecipientRole] = &[
    Employee,
    ProjectManager,
    HrManager,
    HrManagersManager,
    ProjectManagersManager,
    PromotionHolder,
];

/// Every template, in catalog order (the admin page lists them in this order).
pub const ALL: &[EmailTemplateInfo] = &[
    EmailTemplateInfo {
        id: PROMOTION,
        category: EmailTemplateCategory::Promotions,
        is_html: false,
        placeholders: &[
            p("{firstName}", "the employee's first name"),
            p("{lastName}", "the employee's last name"),
            p("{fromRole}", "the level they're promoted from"),
            p("{toRole}", "the level they're promoted to"),
        ],
        allowed_recipients: PROMOTION_ROLES,
    },
    EmailTemplateInfo {
        id: PROMOTION_READY,
        category: EmailTemplateCategory::Promotions,
        is_html: false,
        placeholders: &[
            p("{firstName}", "the employee's first name"),
            p("{lastName}", "the employee's last name"),
            p("{toRole}", "the level they're promoted to"),
            p("{promotionLink}", "the link to the promotion in LeoHR"),
        ],
        allowed_recipients: PROMOTION_ROLES,
    },
    EmailTemplateInfo {
        id: KNOWLEDGE_EVALUATION_REQUESTED,
        category: EmailTemplateCategory::Promotions,
        is_html: false,
        placeholders: &[
            p("{firstName}", "the employee's first name"),
            p("{lastName}", "the employee's last name"),
            p(
                "{requestedDate}",
                "the requested date, e.g. \"on 12 Nov 2026\" or \"any time after 12 Nov 2026\"",
            ),
            p("{comment}", "the employee's comment"),
            p("{promotionLink}", "the link to the promotion in LeoHR"),
        ],
        allowed_recipients: PROMOTION_ROLES,
    },
    EmailTemplateInfo {
        id: ENGLISH_LEVEL_CHANGED,
        category: EmailTemplateCategory::EmployeeEvents,
        is_html: true,
        placeholders: &[
            p("{employeeName}", "the employee's full name"),
            p("{currentLevel}", "the new English level"),
            p("{previousLevel}", "the previous English level"),
            p("{strengths}", "the list of strengths"),
            p("{improvementAreas}", "the list of areas to improve"),
        ],
        allowed_recipients: ENGLISH_ROLES,
    },
    EmailTemplateInfo {
        id: ENGLISH_GROUP_ASSIGNED,
        category: EmailTemplateCategory::EmployeeEvents,
        is_html: true,
        placeholders: &[
            p("{employeeName}", "the employee's full name"),
            p("{groupName}", "the English group"),
            p("{schedule}", "the class schedule"),
            p("{sessionsPerWeek}", "the number of sessions per week"),
            p("{teacherName}", "the group's teacher"),
        ],
        allowed_recipients: ENGLISH_ROLES,
    },
    EmailTemplateInfo {
        id: EMPLOYEE_EVENT,
        category: EmailTemplateCategory::EmployeeEvents,
        is_html: false,
        placeholders: &[
            p("{employeeName}", "the employee's full name"),
            p("{eventType}", "the type of the event"),
            p("{eventDescription}", "what happened, as the reporting app describes it"),
        ],
        allowed_recipients: EMPLOYEE_ROLES,
    },
];

/// The catalog entry of `template_id`.
pub fn find(template_id: &str) -> Option<&'static EmailTemplateInfo> {
    ALL.iter().find(|t| t.id == template_id)
}
