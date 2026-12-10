//! `api/onboarding/templates`: unique titles, updates of fields and items, status, delete and the option lists.

mod common;

use common::*;
use leohr_testkit::unique;
use serde_json::{Value, json};

#[tokio::test]
async fn a_title_is_unique_per_phase_among_active_templates_only() {
    let app = app().await;
    let admin = admin(&app);
    let request = template_request();
    let title = request["title"].as_str().unwrap_or_default().to_owned();
    let first = create_template_from(&app, &admin, &request).await;

    let mut same = request.clone();
    same["title"] = json!(format!(" {} ", title.to_uppercase()));
    let duplicate = app
        .post("/api/onboarding/templates")
        .user(&admin)
        .json(&same)
        .send()
        .await;
    assert_eq!(
        first_error(duplicate.status(), &duplicate.json_value()),
        (
            409,
            format!(
                "Onboarding task template with Title '{}' already exists.",
                title.to_uppercase()
            ),
            json!("title"),
            json!("DUPLICATE_RESOURCE")
        )
    );
    let mut other_phase = request.clone();
    other_phase["phase"] = json!("FirstWeek");
    create_template_from(&app, &admin, &other_phase).await;

    let status_url = format!("/api/onboarding/templates/{first}/status");
    let inactive = app
        .put(&status_url)
        .user(&admin)
        .json(&json!({ "isActive": false }))
        .send()
        .await
        .json_value();
    assert_eq!(inactive["isActive"], false);
    let renamed = app
        .put(&format!("/api/onboarding/templates/{first}"))
        .user(&admin)
        .json(&request)
        .send()
        .await;
    assert_eq!(renamed.status(), 200, "an inactive template keeps its title");
    create_template_from(&app, &admin, &request).await;

    let reactivated = app
        .put(&status_url)
        .user(&admin)
        .json(&json!({ "isActive": true }))
        .send()
        .await;
    assert_eq!(
        first_error(reactivated.status(), &reactivated.json_value()),
        (
            400,
            format!(
                "Another active template in this phase is already called '{title}'. Rename it before reactivating."
            ),
            json!("title"),
            Value::Null
        )
    );
}

#[tokio::test]
async fn an_update_keeps_reorders_and_removes_fields_and_items() {
    let app = app().await;
    let admin = admin(&app);
    let mut request = template_request();
    request["fields"] = json!([
        { "fieldType": "Checklist", "label": "Accounts", "checklistItems": [{ "text": "Email" }, { "text": "VPN" }] },
        { "fieldType": "Note", "label": "Notes" },
    ]);
    let created = app
        .post("/api/onboarding/templates")
        .user(&admin)
        .json(&request)
        .send()
        .await
        .json_value();
    let id = id_of(&created);
    let checklist = id_of(&created["fields"][0]);
    let vpn = id_of(&created["fields"][0]["checklistItems"][1]);
    let other = app
        .post("/api/onboarding/templates")
        .user(&admin)
        .json(&request_with_title(&request))
        .send()
        .await
        .json_value();

    request["fields"] = json!([
        { "fieldType": "EmployeePicker", "label": "Buddy" },
        { "id": checklist, "fieldType": "Checklist", "label": "Access", "checklistItems": [{ "id": vpn, "text": "VPN!" }, { "text": "Slack" }] },
    ]);
    let url = format!("/api/onboarding/templates/{id}");
    let updated = app.put(&url).user(&admin).json(&request).send().await;

    assert_eq!(updated.status(), 200, "{}", updated.text());
    let updated = updated.json_value();
    assert_eq!(updated["fields"][0]["label"], "Buddy");
    assert_eq!(id_of(&updated["fields"][1]), checklist);
    assert_eq!(updated["fields"][1]["label"], "Access");
    assert_eq!(id_of(&updated["fields"][1]["checklistItems"][0]), vpn);
    assert_eq!(updated["fields"][1]["checklistItems"][0]["text"], "VPN!");
    assert_eq!(updated["fields"][1]["checklistItems"][1]["text"], "Slack");
    assert_eq!(updated["fields"].as_array().map(Vec::len), Some(2));
    assert_ne!(updated["updatedAt"], created["updatedAt"]);

    let foreign_field = id_of(&other["fields"][1]);
    request["fields"] = json!([{ "id": foreign_field, "fieldType": "Note", "label": "x" }]);
    let refused = app.put(&url).user(&admin).json(&request).send().await;
    assert_eq!(
        first_error(refused.status(), &refused.json_value()).1,
        format!("Field {foreign_field} does not belong to this template.")
    );
    let foreign_item = id_of(&other["fields"][0]["checklistItems"][0]);
    request["fields"] = json!([{ "id": checklist, "fieldType": "Checklist", "label": "x", "checklistItems": [{ "id": foreign_item, "text": "a" }] }]);
    let refused = app.put(&url).user(&admin).json(&request).send().await;
    assert_eq!(
        first_error(refused.status(), &refused.json_value()).1,
        format!("Checklist item {foreign_item} does not belong to this field.")
    );

    request["fields"] = Value::Null;
    assert_eq!(
        app.put("/api/onboarding/templates/2147483647")
            .user(&admin)
            .json(&request)
            .send()
            .await
            .status(),
        404
    );
    request["milestoneId"] = json!(i32::MAX);
    let checked_first = app
        .put("/api/onboarding/templates/2147483647")
        .user(&admin)
        .json(&request)
        .send()
        .await;
    assert_eq!(
        checked_first.status(),
        400,
        "the milestone is checked before the template is looked up"
    );
}

fn request_with_title(request: &Value) -> Value {
    let mut copy = request.clone();
    copy["title"] = json!(unique("Test task"));
    copy
}

#[tokio::test]
async fn deactivating_or_deleting_a_template_archives_the_types_it_would_leave_empty() {
    let app = app().await;
    let admin = admin(&app);
    let only = create_template(&app, &admin).await;
    let backup = create_template(&app, &admin).await;
    let emptied = create_type(&app, &admin, &[only]).await;
    let kept = create_type(&app, &admin, &[only, backup]).await;
    let impact_url = format!("/api/onboarding/templates/{only}/archive-impact");

    let impact = app.get(&impact_url).user(&admin).send().await.json_value();
    assert_eq!(impact, json!([{ "id": id_of(&emptied), "name": emptied["name"] }]));

    let before = app
        .get(&format!("/api/onboarding/templates/{only}"))
        .user(&admin)
        .send()
        .await
        .json_value();
    let unchanged = app
        .put(&format!("/api/onboarding/templates/{only}/status"))
        .user(&admin)
        .json(&json!({ "isActive": true }))
        .send()
        .await
        .json_value();
    assert_eq!(
        unchanged["updatedAt"], before["updatedAt"],
        "a status that doesn't change isn't an edit"
    );

    let deactivated = app
        .put(&format!("/api/onboarding/templates/{only}/status"))
        .user(&admin)
        .json(&json!({ "isActive": false }))
        .send()
        .await
        .json_value();
    assert_eq!(deactivated["isActive"], false);
    let emptied_now = type_summary(&app, &admin, id_of(&emptied)).await;
    assert_eq!(emptied_now["isArchived"], true);
    assert_eq!(emptied_now["lastEditedAt"], emptied["lastEditedAt"]);
    assert_eq!(type_summary(&app, &admin, id_of(&kept)).await["isArchived"], false);
    assert_eq!(
        type_summary(&app, &admin, id_of(&kept)).await["enabledTemplateCount"],
        1
    );

    let deleted_type = create_type(&app, &admin, &[backup]).await;
    let deleted = app
        .delete(&format!("/api/onboarding/templates/{backup}"))
        .user(&admin)
        .send()
        .await;
    assert_eq!(deleted.status(), 204);
    assert_eq!(
        type_summary(&app, &admin, id_of(&deleted_type)).await["isArchived"],
        true
    );
    assert_eq!(type_summary(&app, &admin, id_of(&kept)).await["isArchived"], true);
    assert_eq!(
        app.get(&format!("/api/onboarding/templates/{backup}"))
            .user(&admin)
            .send()
            .await
            .status(),
        404
    );
    assert_eq!(
        app.delete(&format!("/api/onboarding/templates/{backup}"))
            .user(&admin)
            .send()
            .await
            .status(),
        404
    );
    let status = json!({ "isActive": true });
    let unknown_status = app
        .put(&format!("/api/onboarding/templates/{backup}/status"))
        .user(&admin)
        .json(&status)
        .send()
        .await;
    assert_eq!(unknown_status.status(), 404);
    assert_eq!(
        app.get(&format!("/api/onboarding/templates/{backup}/archive-impact"))
            .user(&admin)
            .send()
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn milestones_come_in_order_and_person_restrictions_list_active_positions() {
    let app = app().await;
    let admin = admin(&app);
    app.employees.add_with(|e| e.position = Some(" Designer ".to_owned()));
    app.employees.add_with(|e| e.position = Some("designer".to_owned()));
    let leaver = app.employees.add_with(|e| e.position = Some("Ghost".to_owned()));
    app.employees.deactivate(&leaver.id);

    let milestones = app
        .get("/api/onboarding/templates/milestones")
        .user(&admin)
        .send()
        .await
        .json_value();
    let restrictions = app
        .get("/api/onboarding/templates/person-restrictions")
        .user(&admin)
        .send()
        .await
        .json_value();

    assert_eq!(milestones[0], json!({ "id": 1, "name": "Preboarding" }));
    assert_eq!(milestones.as_array().map(Vec::len), Some(7));
    assert_eq!(restrictions, json!([{ "key": "Designer", "name": "Designer" }]));
}
