//! `api/onboarding/types`: access, names, counts, duplicates, archive rules and updates.

mod common;

use chrono::Utc;
use common::*;
use leohr_testkit::{TestUser, unique};
use serde_json::{Value, json};

#[tokio::test]
async fn types_need_sign_in_and_onboarding_write() {
    let app = app().await;
    let employee = TestUser::employee(app.employees.add().id);
    let writer = writer(&app);

    assert_eq!(app.get("/api/onboarding/types").send().await.status(), 401);
    for url in [
        "/api/onboarding/types",
        "/api/onboarding/types/library",
        "/api/onboarding/types/1",
    ] {
        assert_eq!(app.get(url).user(&employee).send().await.status(), 403, "{url}");
    }
    assert_eq!(
        app.get("/api/onboarding/types").user(&writer).send().await.status(),
        200
    );
    assert_eq!(
        app.get("/api/onboarding/types/library")
            .user(&writer)
            .send()
            .await
            .status(),
        200
    );
    assert_eq!(
        app.get("/api/onboarding/types/abc").user(&writer).send().await.status(),
        404
    );
}

#[tokio::test]
async fn a_type_counts_its_enabled_active_templates_and_its_flows_on_every_read() {
    let app = app().await;
    let admin = admin(&app);
    let enabled = create_template(&app, &admin).await;
    let disabled = create_template(&app, &admin).await;
    let name = unique("Test type");
    let mut request = type_request(&format!("  {name}  "), &[(disabled, false), (enabled, true)]);
    request["description"] = json!("   ");

    let created = app
        .post("/api/onboarding/types")
        .user(&admin)
        .json(&request)
        .send()
        .await;

    assert_eq!(created.status(), 200, "{}", created.text());
    let created = created.json_value();
    assert_eq!(created["name"], name.as_str());
    assert_eq!(created["description"], Value::Null);
    assert_eq!(created["enabledTemplateCount"], 1);
    assert_eq!(created["flowCount"], 0);
    assert!(created["lastEditedAt"].as_str().is_some_and(|s| s.ends_with('Z')));
    let id = id_of(&created);

    let today = Utc::now().date_naive();
    seed_flow(&app, id, today).await;
    seed_flow(&app, id, today).await;
    assert_eq!(type_summary(&app, &admin, id).await["flowCount"], 2);
    let list = app.get("/api/onboarding/types").user(&admin).send().await.json_value();
    assert!(list["libraryTemplateCount"].as_i64().is_some_and(|n| n >= 2));

    let detail = app
        .get(&format!("/api/onboarding/types/{id}"))
        .user(&admin)
        .send()
        .await
        .json_value();
    assert_eq!(
        detail["templates"],
        json!([{ "templateId": enabled, "isEnabled": true }, { "templateId": disabled, "isEnabled": false }])
    );
    assert_eq!(
        app.get("/api/onboarding/types/2147483647")
            .user(&admin)
            .send()
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn a_second_type_with_the_same_name_is_a_409() {
    let app = app().await;
    let admin = admin(&app);
    let template = create_template(&app, &admin).await;
    let name = unique("Test type");
    let first = app
        .post("/api/onboarding/types")
        .user(&admin)
        .json(&type_request(&name, &[(template, true)]))
        .send()
        .await;
    assert_eq!(first.status(), 200);

    let upper = name.to_uppercase();
    let second = app
        .post("/api/onboarding/types")
        .user(&admin)
        .json(&type_request(&upper, &[(template, true)]))
        .send()
        .await;

    assert_eq!(
        first_error(second.status(), &second.json_value()),
        (
            409,
            format!("Onboarding type with Name '{upper}' already exists."),
            json!("name"),
            json!("DUPLICATE_RESOURCE")
        )
    );
}

#[tokio::test]
async fn a_type_needs_a_valid_name_and_an_enabled_active_template() {
    let app = app().await;
    let admin = admin(&app);
    let template = create_template(&app, &admin).await;
    let post = |body: Value| {
        let app = &app;
        let admin = admin.clone();
        async move { app.post("/api/onboarding/types").user(&admin).json(&body).send().await }
    };

    let invalid = post(json!({ "name": " ", "description": "x".repeat(201) })).await;
    assert_eq!(invalid.status(), 400);
    let errors = &invalid.json_value()["errors"];
    assert_eq!(errors["Name"], json!(["The Name field is required."]));
    assert_eq!(
        errors["Description"],
        json!(["The field Description must be a string or array type with a maximum length of '200'."])
    );
    assert_eq!(errors["Templates"], json!(["The Templates field is required."]));
    let too_long = post(type_request(&"n".repeat(101), &[(template, true)])).await;
    assert_eq!(too_long.status(), 400);
    assert!(too_long.json_value()["errors"]["Name"].is_array());

    for (templates, message) in [
        (
            vec![(template, true), (template, false)],
            "A template can be added to a type only once.",
        ),
        (
            vec![(template, true), (i32::MAX, true)],
            "One or more templates do not exist.",
        ),
        (vec![(template, false)], "A type needs at least one enabled template."),
        (vec![], "A type needs at least one enabled template."),
    ] {
        let response = post(type_request(&unique("Test type"), &templates)).await;
        assert_eq!(
            first_error(response.status(), &response.json_value()),
            (400, message.to_owned(), json!("templates"), Value::Null)
        );
    }
}

#[tokio::test]
async fn duplicating_numbers_copies_from_the_original_and_refuses_archived_types() {
    let app = app().await;
    let admin = admin(&app);
    let template = create_template(&app, &admin).await;
    let source = create_type(&app, &admin, &[template]).await;
    let name = source["name"].as_str().unwrap_or_default().to_owned();
    let duplicate = |id: i32| {
        let app = &app;
        let admin = admin.clone();
        async move {
            app.post(&format!("/api/onboarding/types/{id}/duplicate"))
                .user(&admin)
                .send()
                .await
        }
    };

    let copy = duplicate(id_of(&source)).await.json_value();
    let copy2 = duplicate(id_of(&source)).await.json_value();
    let copy3 = duplicate(id_of(&copy2)).await.json_value();

    assert_eq!(copy["name"], format!("{name} (copy)"));
    assert_eq!(copy2["name"], format!("{name} (copy 2)"));
    assert_eq!(copy3["name"], format!("{name} (copy 3)"));
    assert_eq!(copy["isArchived"], false);
    assert_eq!(copy["enabledTemplateCount"], 1);
    let detail = app
        .get(&format!("/api/onboarding/types/{}", id_of(&copy)))
        .user(&admin)
        .send()
        .await
        .json_value();
    assert_eq!(
        detail["templates"],
        json!([{ "templateId": template, "isEnabled": true }])
    );

    let archive = json!({ "isArchived": true });
    let url = format!("/api/onboarding/types/{}/archived", id_of(&copy));
    assert_eq!(app.put(&url).user(&admin).json(&archive).send().await.status(), 200);
    let refused = duplicate(id_of(&copy)).await;
    assert_eq!(
        first_error(refused.status(), &refused.json_value()),
        (
            400,
            "An archived type can't be duplicated.".to_owned(),
            Value::Null,
            Value::Null
        )
    );
    assert_eq!(duplicate(i32::MAX).await.status(), 404);
}

#[tokio::test]
async fn archive_and_restore_keep_last_edited_and_restoring_needs_an_enabled_active_template() {
    let app = app().await;
    let admin = admin(&app);
    let template = create_template(&app, &admin).await;
    let created = create_type(&app, &admin, &[template]).await;
    let id = id_of(&created);
    let url = format!("/api/onboarding/types/{id}/archived");

    let archived = app
        .put(&url)
        .user(&admin)
        .json(&json!({ "isArchived": true }))
        .send()
        .await
        .json_value();
    assert_eq!(archived["isArchived"], true);
    assert_eq!(archived["lastEditedAt"], created["lastEditedAt"]);

    let status = json!({ "isActive": false });
    let deactivated = app
        .put(&format!("/api/onboarding/templates/{template}/status"))
        .user(&admin)
        .json(&status)
        .send()
        .await;
    assert_eq!(deactivated.status(), 200);
    let refused = app
        .put(&url)
        .user(&admin)
        .json(&json!({ "isArchived": false }))
        .send()
        .await;
    assert_eq!(
        first_error(refused.status(), &refused.json_value()),
        (
            400,
            "A type needs at least one enabled template to be active.".to_owned(),
            json!("isArchived"),
            Value::Null
        )
    );

    let reactivated = app
        .put(&format!("/api/onboarding/templates/{template}/status"))
        .user(&admin)
        .json(&json!({ "isActive": true }))
        .send()
        .await;
    assert_eq!(reactivated.status(), 200);
    let restored = app
        .put(&url)
        .user(&admin)
        .json(&json!({ "isArchived": false }))
        .send()
        .await
        .json_value();
    assert_eq!(restored["isArchived"], false);
    assert_eq!(restored["lastEditedAt"], created["lastEditedAt"]);

    for archived in [true, false] {
        let unknown = app
            .put("/api/onboarding/types/2147483647/archived")
            .user(&admin)
            .json(&json!({ "isArchived": archived }))
            .send()
            .await;
        assert_eq!(unknown.status(), 404);
    }
}

#[tokio::test]
async fn an_update_moves_last_edited_only_when_the_content_changes() {
    let app = app().await;
    let admin = admin(&app);
    let first = create_template(&app, &admin).await;
    let second = create_template(&app, &admin).await;
    let created = create_type(&app, &admin, &[first]).await;
    let id = id_of(&created);
    let url = format!("/api/onboarding/types/{id}");
    let name = created["name"].as_str().unwrap_or_default().to_owned();

    let mut same = type_request(&name, &[(first, true)]);
    same["isArchived"] = json!(true);
    let archived = app.put(&url).user(&admin).json(&same).send().await.json_value();
    assert_eq!(archived["isArchived"], true);
    assert_eq!(archived["lastEditedAt"], created["lastEditedAt"]);

    let renamed = unique("Test type");
    let mut changed = type_request(&renamed, &[(second, true)]);
    changed["description"] = json!("  For developers ");
    let updated = app.put(&url).user(&admin).json(&changed).send().await;
    assert_eq!(updated.status(), 200, "{}", updated.text());
    let updated = updated.json_value();
    assert_eq!(updated["name"], renamed.as_str());
    assert_eq!(updated["description"], "For developers");
    assert_eq!(updated["isArchived"], false);
    assert_ne!(updated["lastEditedAt"], created["lastEditedAt"]);
    let detail = app.get(&url).user(&admin).send().await.json_value();
    assert_eq!(
        detail["templates"],
        json!([{ "templateId": second, "isEnabled": true }])
    );

    let other = create_type(&app, &admin, &[first]).await;
    let taken = app
        .put(&url)
        .user(&admin)
        .json(&type_request(
            other["name"].as_str().unwrap_or_default(),
            &[(first, true)],
        ))
        .send()
        .await;
    assert_eq!(taken.status(), 409);
    let unknown = app
        .put("/api/onboarding/types/2147483647")
        .user(&admin)
        .json(&changed)
        .send()
        .await;
    assert_eq!(unknown.status(), 404);
}
