//! `api/onboarding/types/library`: the template library the type editor picks from.

mod common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn the_library_lists_every_template_with_its_levels_and_fields() {
    let app = app().await;
    let admin = admin(&app);
    let mut request = template_request();
    request["responsibleRoleKey"] = json!("hr_assistant");
    request["appliesTo"] = json!("Optional");
    request["suggestedFor"] = json!(["Senior", "Junior"]);
    request["fields"] = json!([
        { "fieldType": "Checklist", "label": "Accounts", "checklistItems": [{ "text": "Email" }, { "text": "VPN" }] },
        { "fieldType": "Note", "label": "Notes" },
    ]);
    let id = create_template_from(&app, &admin, &request).await;

    let library = app
        .get("/api/onboarding/types/library")
        .user(&writer(&app))
        .send()
        .await
        .json_value();

    let template = library
        .as_array()
        .and_then(|all| all.iter().find(|t| id_of(t) == id).cloned())
        .unwrap_or_default();
    assert_eq!(template["responsibleRoleName"], "HR Assistant");
    assert_eq!(template["suggestedFor"], json!(["Senior", "Junior"]));
    assert_eq!(
        template["fields"],
        json!([{ "fieldType": "Checklist", "checklistItemCount": 2 }, { "fieldType": "Note", "checklistItemCount": 0 }])
    );
    assert_eq!(template["isActive"], true);
}
