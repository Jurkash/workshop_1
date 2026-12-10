//! "My tasks": who sees which tasks, scope/status/search filters, pages of whole flows, the summary counters,
//! `has-any` and the person-field candidates.

mod common;

use common::scenario::TaskScenario;
use common::*;
use leohr_testkit::{TestApp, TestUser};
use serde_json::{Value, json};

async fn list(app: &TestApp, user: &TestUser, query: &str) -> Value {
    let response = app
        .get(&format!("/api/onboarding/tasks{query}"))
        .user(user)
        .send()
        .await;
    assert_eq!(response.status(), 200, "{query}: {}", response.text());
    response.json_value()
}

fn task_ids(page: &Value) -> Vec<i64> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|f| f["tasks"].as_array().unwrap().iter().map(id_of))
        .collect()
}

fn sorted(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable();
    ids
}

#[tokio::test]
async fn an_assignee_without_the_claim_sees_only_their_own_tasks() {
    let s = TaskScenario::create().await;

    let page = list(&s.app, &s.office_manager_user(), "").await;

    assert_eq!(page["totalCount"], 1);
    let flow = &page["items"][0];
    assert_eq!(flow["flowId"], s.flow["id"]);
    let tasks = flow["tasks"].as_array().unwrap();
    assert_eq!(
        tasks.iter().map(id_of).collect::<Vec<_>>(),
        [s.fields_task, s.plain_task]
    );
    let first = &tasks[0];
    assert_eq!(first["fieldLabels"], json!(["Serial number", "Steps", "Buddy"]));
    assert_eq!(first["assigneeId"], s.office_manager.id.as_str());
    assert!(first["assigneeName"].is_null(), "only writers see names");
    assert_eq!(first["isAssignedToMe"], true);
    assert_eq!(first["isDone"], false);
    assert_eq!(first["isStarted"], false);
    assert_eq!(first["responsibleRoleName"], "Office manager");
    assert_eq!(first["flowFullName"], "New Hire");
    assert!(first["flowPosition"].is_null());
    assert_eq!(first["flowStartDate"], s.flow["startDate"]);
    assert_eq!(first["phase"], "FirstDay");
}

#[tokio::test]
async fn a_writer_sees_the_tasks_of_the_flows_they_own_and_scope_mine_narrows_to_their_own() {
    let s = TaskScenario::create().await;
    let writer = s.responsible_user();

    let all = list(&s.app, &writer, "?scope=All").await;
    let mine = list(&s.app, &writer, "?scope=mine").await;
    let other_writer = list(&s.app, &TestUser::onboarding_writer(s.app.employees.add().id), "").await;

    assert_eq!(
        sorted(task_ids(&all)),
        sorted(vec![s.fields_task, s.plain_task, s.own_task, s.sysadmin_task])
    );
    let fields_task = all["items"][0]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| id_of(t) == s.fields_task)
        .unwrap()
        .clone();
    assert_eq!(fields_task["assigneeName"], s.office_manager.full_name.as_str());
    assert_eq!(fields_task["isAssignedToMe"], false);
    assert_eq!(task_ids(&mine), [s.own_task]);
    assert_eq!(other_writer, json!({ "items": [], "totalCount": 0 }));
}

#[tokio::test]
async fn status_and_search_filter_the_tasks() {
    let s = TaskScenario::create().await;
    let writer = s.responsible_user();
    let done = s
        .app
        .put(&format!("/api/onboarding/tasks/{}/done", s.own_task))
        .user(&writer)
        .send()
        .await;
    assert_eq!(done.status(), 204, "{}", done.text());
    let far_future = plus_days(today(), 3000).format("%Y-%m-%d").to_string();
    let title_term = s.fields_template.title.to_uppercase();
    let name_term = s.office_manager.last_name.to_lowercase();

    let open = list(&s.app, &writer, "").await;
    let done_only = list(&s.app, &writer, "?status=Done").await;
    let all = list(&s.app, &writer, "?status=All").await;
    let overdue_now = list(&s.app, &writer, "?status=Overdue").await;
    let overdue_later = list(&s.app, &writer, &format!("?status=Overdue&today={far_future}")).await;
    let by_title = list(
        &s.app,
        &writer,
        &format!("?searchTerm=%20{}%20", title_term.replace(' ', "%20")),
    )
    .await;
    let by_assignee = list(&s.app, &writer, &format!("?searchTerm={name_term}")).await;
    let by_flow_name = list(&s.app, &writer, "?searchTerm=new%20hire").await;
    let bad_status = s
        .app
        .get("/api/onboarding/tasks?status=Later")
        .user(&writer)
        .send()
        .await;

    assert_eq!(
        sorted(task_ids(&open)),
        sorted(vec![s.fields_task, s.plain_task, s.sysadmin_task])
    );
    assert_eq!(task_ids(&done_only), [s.own_task]);
    assert_eq!(task_ids(&all).len(), 4);
    assert!(task_ids(&overdue_now).is_empty());
    assert_eq!(task_ids(&overdue_later).len(), 3);
    assert_eq!(task_ids(&by_title), [s.fields_task]);
    assert_eq!(task_ids(&by_assignee), [s.fields_task, s.plain_task]);
    assert_eq!(task_ids(&by_flow_name).len(), 3);
    assert_eq!(bad_status.status(), 400);
    assert_eq!(
        bad_status.json_value()["errors"]["Status"][0],
        "The value 'Later' is not valid."
    );
}

#[tokio::test]
async fn a_page_holds_whole_flows_in_start_order() {
    let s = TaskScenario::create().await;
    let writer = s.responsible_user();
    let template = create_template(s.app.db(), &TemplateSpec::for_role(Some("hr_assistant"))).await;
    let type_id = create_type_of(s.app.db(), &[template.id]).await;
    let earlier = create_flow(&s.app, &s.admin, type_id, &s.responsible.id, plus_days(today(), 5)).await;

    let first = list(&s.app, &writer, "?pageNumber=1&pageSize=1").await;
    let second = list(&s.app, &writer, "?PageNumber=2&PageSize=1").await;
    let beyond = list(&s.app, &writer, "?pageNumber=3&pageSize=1").await;

    assert_eq!(first["totalCount"], 2);
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    assert_eq!(first["items"][0]["flowId"], earlier["id"]);
    assert_eq!(second["items"][0]["flowId"], s.flow["id"]);
    assert_eq!(second["items"][0]["tasks"].as_array().unwrap().len(), 4);
    let due: Vec<&str> = second["items"][0]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["dueDate"].as_str().unwrap())
        .collect();
    assert!(due.windows(2).all(|w| w[0] <= w[1]), "tasks by due date: {due:?}");
    assert_eq!(beyond["totalCount"], 2);
    assert_eq!(beyond["items"], json!([]));
}

#[tokio::test]
async fn the_summary_counts_the_list_with_the_clients_today() {
    let s = TaskScenario::create().await;
    let writer = s.responsible_user();
    let first_due = tasks(&s.flow).iter().find(|t| id_of(t) == s.fields_task).unwrap()["dueDate"]
        .as_str()
        .unwrap()
        .to_owned();

    let response = s
        .app
        .get(&format!("/api/onboarding/tasks/summary?today={first_due}"))
        .user(&writer)
        .send()
        .await;
    let mine = s
        .app
        .get(&format!("/api/onboarding/tasks/summary?scope=Mine&today={first_due}"))
        .user(&writer)
        .send()
        .await;

    assert_eq!(response.status(), 200, "{}", response.text());
    assert_eq!(
        response.json_value(),
        json!({
            "taskCount": 4, "flowCount": 1, "mineCount": 1, "overdueCount": 0, "dueTodayCount": 3,
            "allScopeCount": 4, "mineScopeCount": 1,
        })
    );
    assert_eq!(mine.json_value()["taskCount"], 1);
    assert_eq!(mine.json_value()["dueTodayCount"], 1);
    assert_eq!(mine.json_value()["allScopeCount"], 4);
}

#[tokio::test]
async fn has_any_tells_whether_tasks_were_assigned_and_the_task_list_needs_one_or_the_claim() {
    let s = TaskScenario::create().await;
    let stranger = TestUser::employee(s.app.employees.add().id);

    let yes = s
        .app
        .get("/api/onboarding/tasks/has-any")
        .user(&s.office_manager_user())
        .send()
        .await;
    let no = s.app.get("/api/onboarding/tasks/has-any").user(&stranger).send().await;
    let anonymous = s.app.get("/api/onboarding/tasks/has-any").send().await;
    let list_as_stranger = s.app.get("/api/onboarding/tasks").user(&stranger).send().await;
    let summary_as_stranger = s.app.get("/api/onboarding/tasks/summary").user(&stranger).send().await;

    assert_eq!(yes.status(), 200);
    assert_eq!(yes.text(), "true");
    assert_eq!(no.text(), "false");
    assert_eq!(anonymous.status(), 401);
    assert_eq!(list_as_stranger.status(), 403);
    assert_eq!(summary_as_stranger.status(), 403);
}

#[tokio::test]
async fn person_field_candidates_are_for_the_claim_or_an_open_task_with_a_person_field() {
    let s = TaskScenario::create().await;
    let url = format!(
        "/api/onboarding/tasks/person-field-candidates?restrictionKey={}",
        SYSTEM_ADMINISTRATOR.replace(' ', "%20")
    );

    let as_assignee = s.app.get(&url).user(&s.office_manager_user()).send().await;
    let as_writer = s
        .app
        .get("/api/onboarding/tasks/person-field-candidates")
        .user(&s.responsible_user())
        .send()
        .await;
    let without_picker = s.app.get(&url).user(&s.sysadmin_user()).send().await;

    assert_eq!(as_assignee.status(), 200, "{}", as_assignee.text());
    assert_eq!(
        as_assignee.json_value(),
        json!([{ "id": s.sysadmin.id, "fullName": s.sysadmin.full_name }])
    );
    assert_eq!(as_writer.status(), 200);
    assert_eq!(
        as_writer.json_value().as_array().unwrap().len(),
        4,
        "every active person"
    );
    assert_eq!(without_picker.status(), 403);
    assert_eq!(
        error_message(&without_picker),
        "You have no task that needs a person picked."
    );
}
