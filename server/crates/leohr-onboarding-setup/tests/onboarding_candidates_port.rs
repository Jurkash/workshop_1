//! The `OnboardingCandidates` port this crate gives the flows crate (C# `OnboardingCandidatesService`).

mod common;

use leohr_core::ports::OnboardingCandidates;
use leohr_onboarding_setup::ports::OnboardingCandidatesService;
use serde_json::{Value, json};

fn ids<T: serde::Serialize>(candidates: &[T]) -> Vec<String> {
    candidates
        .iter()
        .filter_map(|c| serde_json::to_value(c).ok())
        .filter_map(|c| c["id"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test]
async fn candidates_are_active_people_by_position_role_or_restriction() {
    let app = common::app().await;
    let named = |first: &str, position: &str| {
        let (first, position) = (first.to_owned(), position.to_owned());
        app.employees.add_with(move |e| {
            e.first_name = first;
            e.position = Some(position);
        })
    };
    let assistant = named("Bea", " hr assistant ");
    let other_assistant = named("Al", "HR Assistant");
    let leaver = named("Cy", "HR Assistant");
    app.employees.deactivate(&leaver.id);
    let office = named("Di", "Office manager");
    let designer = named("Ed", "Designer");
    let lookup = app.state.employee_lookup();
    let mut db = app.db().acquire().await.expect("a connection");
    let port = OnboardingCandidatesService;

    // "HR Assistant" is the seeded allowed responsible position.
    let responsible = port
        .responsible_candidates(&mut db, &lookup)
        .await
        .expect("responsible candidates");
    assert_eq!(ids(&responsible), [other_assistant.id.clone(), assistant.id.clone()]);
    let first = serde_json::to_value(&responsible[1]).unwrap_or_default();
    assert_eq!(
        first,
        json!({ "id": assistant.id, "fullName": format!("Bea {}", assistant.last_name), "position": "hr assistant" })
    );

    let anyone = port
        .assignee_candidates(&mut db, &lookup, None)
        .await
        .expect("assignees");
    assert_eq!(anyone.len(), 4);
    assert!(!ids(&anyone).contains(&leaver.id));
    let office_managers = port
        .assignee_candidates(&mut db, &lookup, Some("office_manager"))
        .await
        .expect("role");
    assert_eq!(ids(&office_managers), vec![office.id]);
    let unknown_role = port
        .assignee_candidates(&mut db, &lookup, Some("ceo"))
        .await
        .expect("unknown role");
    assert!(unknown_role.is_empty());

    let unrestricted = port
        .person_field_candidates(&mut db, &lookup, Some("  "))
        .await
        .expect("person field");
    assert_eq!(unrestricted.len(), 4);
    let designers = port
        .person_field_candidates(&mut db, &lookup, Some("DESIGNER"))
        .await
        .expect("restricted");
    assert_eq!(ids(&designers), vec![designer.id.clone()]);
    assert_eq!(
        serde_json::to_value(&designers).unwrap_or(Value::Null)[0]["fullName"],
        format!("Ed {}", designer.last_name)
    );
}
