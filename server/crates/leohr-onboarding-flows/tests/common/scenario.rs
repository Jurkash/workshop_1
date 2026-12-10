//! A flow whose tasks belong to different people, for the task tests.

use leohr_core::employees::ApiEmployee;
use leohr_testkit::{TestApp, TestUser};
use serde_json::Value;
use tokio::sync::MutexGuard;

use super::*;

/// One flow owned by `responsible` (an onboarding writer) with four tasks:
/// * `fields` — office manager's, with a note, a checklist (Unbox, Install) and a person field limited to
///   system administrators;
/// * `plain` — office manager's, no fields, due three days later;
/// * `own` — the responsible person's own (HR Assistant) task;
/// * `sysadmin` — the system administrator's, no fields.
pub struct TaskScenario {
    pub app: TestApp,
    pub admin: TestUser,
    pub responsible: ApiEmployee,
    pub office_manager: ApiEmployee,
    pub sysadmin: ApiEmployee,
    pub flow: Value,
    pub fields_template: SeededTemplate,
    pub fields_task: i64,
    pub plain_task: i64,
    pub own_task: i64,
    pub sysadmin_task: i64,
    _serial: MutexGuard<'static, ()>,
}

impl TaskScenario {
    pub async fn create() -> Self {
        let serial = serial().await;
        let app = start().await;
        let admin = TestUser::onboarding_admin(app.employees.add().id);
        let responsible = add_with_position(&app, RESPONSIBLE_POSITION);
        let office_manager = add_with_position(&app, OFFICE_MANAGER);
        let sysadmin = add_with_position(&app, SYSTEM_ADMINISTRATOR);
        clear_role_defaults(app.db()).await;
        set_role_default(app.db(), "office_manager", Some(&office_manager.id)).await;
        set_role_default(app.db(), "system_administrator", Some(&sysadmin.id)).await;

        let fields_template = create_template(
            app.db(),
            &TemplateSpec {
                fields: vec![
                    FieldSpec::Note("Serial number"),
                    FieldSpec::Checklist("Steps", vec!["Unbox", "Install"]),
                    FieldSpec::Person("Buddy", Some(SYSTEM_ADMINISTRATOR)),
                ],
                ..TemplateSpec::for_role(Some("office_manager"))
            },
        )
        .await;
        let plain = create_template(
            app.db(),
            &TemplateSpec {
                offset: 3,
                ..TemplateSpec::for_role(Some("office_manager"))
            },
        )
        .await;
        let own = create_template(app.db(), &TemplateSpec::for_role(Some("hr_assistant"))).await;
        let sysadmin_template = create_template(app.db(), &TemplateSpec::for_role(Some("system_administrator"))).await;
        let type_id = create_type_of(app.db(), &[fields_template.id, plain.id, own.id, sysadmin_template.id]).await;
        let flow = create_flow(&app, &admin, type_id, &responsible.id, plus_days(today(), 10)).await;
        let task_of = |title: &str| {
            tasks(&flow)
                .iter()
                .find(|t| t["title"] == title)
                .map(id_of)
                .expect("task of the template")
        };

        Self {
            fields_task: task_of(&fields_template.title),
            plain_task: task_of(&plain.title),
            own_task: task_of(&own.title),
            sysadmin_task: task_of(&sysadmin_template.title),
            app,
            admin,
            responsible,
            office_manager,
            sysadmin,
            flow,
            fields_template,
            _serial: serial,
        }
    }

    pub fn office_manager_user(&self) -> TestUser {
        TestUser::employee(self.office_manager.id.clone())
    }

    pub fn responsible_user(&self) -> TestUser {
        TestUser::onboarding_writer(self.responsible.id.clone())
    }

    pub fn sysadmin_user(&self) -> TestUser {
        TestUser::employee(self.sysadmin.id.clone())
    }

    /// The task field id and the checklist item ids of the fields task, in template order.
    pub async fn field_ids(&self) -> (Vec<i64>, Vec<i64>) {
        let task = get_task(&self.app, &self.admin, self.fields_task).await;
        let fields = task["fields"].as_array().expect("fields");
        let ids = fields.iter().map(id_of).collect();
        let items = fields[1]["checklistItems"]
            .as_array()
            .expect("items")
            .iter()
            .map(id_of)
            .collect();
        (ids, items)
    }
}
