//! `GET /api/employees`, `/search`, `/filter-options`, `/projects`, `/seniorities`: Employee API data, active only
//! (except projects and seniorities), with LeoHR's extensions on search results.

mod common;

use common::{date, hr, start, validation_errors};
use leohr_testkit::TestApp;
use serde_json::{Value, json};

fn ids(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

async fn set_extension(app: &TestApp, employee_id: &str, level_start: &str, pdp_url: Option<&str>) {
    sqlx::query(
        "INSERT INTO employee_extensions (employee_id, level_start_date, pdp_url) VALUES ($1, $2::timestamptz, $3)",
    )
    .bind(employee_id)
    .bind(level_start)
    .bind(pdp_url)
    .execute(app.db())
    .await
    .unwrap();
}

#[tokio::test]
async fn the_active_list_is_every_active_employee_by_name_with_the_start_date_as_level_start() {
    let app = start().await;
    let zed = app.employees.add_with(|e| {
        e.full_name = "zed Last".into();
        e.start_date = Some(date(2020, 1, 15));
        e.birthday = Some(date(1990, 3, 4));
        e.projects = vec!["Apollo".into()];
    });
    let adam = app.employees.add_with(|e| e.full_name = "Adam First".into());
    let bob = app.employees.add_with(|e| e.full_name = "bob Middle".into());
    let gone = app.employees.add_with(|e| e.full_name = "Aaron Gone".into());
    app.employees.deactivate(&gone.id);
    // The plain list ignores the stored extension (C# passes no level start there).
    set_extension(&app, &zed.id, "2024-05-06T07:08:09Z", Some("https://pdp.example.test")).await;

    let response = app.get("/api/employees").user(&hr()).send().await;

    assert_eq!(response.status(), 200, "{}", response.text());
    let body = response.json_value();
    assert_eq!(ids(&body), [adam.id, bob.id, zed.id.clone()]);
    let keys: Vec<&String> = body[2].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "id",
            "firstName",
            "lastName",
            "email",
            "profile",
            "seniority",
            "senioritySubLevel",
            "location",
            "employment",
            "englishLevel",
            "birthday",
            "startDate",
            "careerStart",
            "manager",
            "hrManager",
            "levelStartDate",
            "projects",
            "pdpUrl"
        ]
    );
    assert_eq!(body[2]["birthday"], "1990-03-04");
    assert_eq!(body[2]["startDate"], "2020-01-15");
    assert_eq!(body[2]["levelStartDate"], "2020-01-15T00:00:00");
    assert_eq!(body[2]["projects"], json!(["Apollo"]));
    assert_eq!(body[2]["pdpUrl"], Value::Null);
    assert_eq!(body[2]["employment"], "FullTime");
}

#[tokio::test]
async fn search_filters_by_every_criterion() {
    let app = start().await;
    let senior = app.employees.add_with(|e| {
        e.full_name = "Senior Backend".into();
        e.seniority = Some("Senior".into());
        e.profile = Some("Backend".into());
        e.projects = vec!["Apollo".into(), "Gemini".into()];
        e.hr_manager = Some("Hr One".into());
    });
    let middle = app.employees.add_with(|e| {
        e.full_name = "Middle Frontend".into();
        e.seniority = Some("Middle".into());
        e.profile = Some("Frontend".into());
        e.projects = vec!["Gemini".into()];
        e.hr_manager = Some("Hr Two".into());
    });
    let left = app.employees.add_with(|e| {
        e.full_name = "Senior Leaver".into();
        e.seniority = Some("Senior".into());
    });
    app.employees.deactivate(&left.id);
    let search = |query: &str| {
        let app = &app;
        let uri = format!("/api/employees/search?{query}");
        async move {
            let response = app.get(&uri).user(&hr()).send().await;
            assert_eq!(response.status(), 200, "{uri}: {}", response.text());
            let body = response.json_value();
            (ids(&body["items"]), body["totalCount"].as_i64().unwrap())
        }
    };

    assert_eq!(search("").await, (vec![middle.id.clone(), senior.id.clone()], 2));
    assert_eq!(search("seniorities=Senior").await, (vec![senior.id.clone()], 1));
    assert_eq!(search("seniorities=senior").await, (vec![], 0));
    assert_eq!(
        search("Seniorities=Senior&seniorities=Middle").await,
        (vec![middle.id.clone(), senior.id.clone()], 2)
    );
    assert_eq!(search("profiles=Frontend").await, (vec![middle.id.clone()], 1));
    assert_eq!(search("projects=Apollo").await, (vec![senior.id.clone()], 1));
    assert_eq!(
        search("projects=Gemini&hrManagers=Hr%20One").await,
        (vec![senior.id.clone()], 1)
    );
    assert_eq!(
        search("searchTerm=%20%20bACKend%20").await,
        (vec![senior.id.clone()], 1)
    );
    assert_eq!(search("searchTerm=%20%20").await.1, 2);
}

#[tokio::test]
async fn search_pages_by_name_and_counts_every_match() {
    let app = start().await;
    let names = ["Delta", "alpha", "Charlie", "bravo", "Echo"];
    let added: Vec<String> = names
        .iter()
        .map(|n| app.employees.add_with(|e| e.full_name = (*n).into()).id)
        .collect();
    let [delta, alpha, charlie, bravo, echo] = added.as_slice() else {
        unreachable!()
    };
    let page = |query: &str| {
        let app = &app;
        let uri = format!("/api/employees/search?{query}");
        async move {
            let body = app.get(&uri).user(&hr()).send().await.json_value();
            (ids(&body["items"]), body["totalCount"].as_i64().unwrap())
        }
    };

    assert_eq!(
        page("pageNumber=2&pageSize=2").await,
        (vec![charlie.clone(), delta.clone()], 5)
    );
    assert_eq!(page("pageSize=2").await, (vec![alpha.clone(), bravo.clone()], 5));
    assert_eq!(
        page("pageNumber=0&pageSize=2").await,
        (vec![alpha.clone(), bravo.clone()], 5)
    );
    assert_eq!(page("pageNumber=3&pageSize=2").await, (vec![echo.clone()], 5));
    assert_eq!(page("pageNumber=4&pageSize=2").await, (vec![], 5));
    assert_eq!(page("pageNumber=2").await.0.len(), 5);
    assert_eq!(page("pageNumber=2&pageSize=0").await.0.len(), 5);
}

#[tokio::test]
async fn search_results_carry_the_stored_level_start_and_pdp_link() {
    let app = start().await;
    let stored = app.employees.add_with(|e| e.start_date = Some(date(2019, 2, 3)));
    let plain = app.employees.add_with(|e| e.start_date = Some(date(2021, 4, 5)));
    set_extension(
        &app,
        &stored.id,
        "2024-05-06T07:08:09.123456Z",
        Some("https://pdp.example.test/1"),
    )
    .await;

    let body = app
        .get(&format!("/api/employees/search?searchTerm={}", &stored.last_name))
        .user(&hr())
        .send()
        .await
        .json_value();
    let other = app
        .get(&format!("/api/employees/search?searchTerm={}", &plain.last_name))
        .user(&hr())
        .send()
        .await
        .json_value();

    assert_eq!(body["items"][0]["levelStartDate"], "2024-05-06T07:08:09.123456Z");
    assert_eq!(body["items"][0]["pdpUrl"], "https://pdp.example.test/1");
    assert_eq!(other["items"][0]["levelStartDate"], "2021-04-05T00:00:00");
    assert_eq!(other["items"][0]["pdpUrl"], Value::Null);
}

#[tokio::test]
async fn search_rejects_a_page_that_is_not_a_number() {
    let app = start().await;

    let response = app
        .get("/api/employees/search?pageNumber=two&pageSize=x")
        .user(&hr())
        .send()
        .await;

    assert_eq!(
        validation_errors(&response, "PageNumber"),
        ["The value 'two' is not valid for PageNumber."]
    );
    assert_eq!(
        validation_errors(&response, "PageSize"),
        ["The value 'x' is not valid for PageSize."]
    );
}

#[tokio::test]
async fn filter_options_are_the_distinct_sorted_values_of_active_employees() {
    let app = start().await;
    app.employees.add_with(|e| {
        e.seniority = Some("Senior".into());
        e.profile = Some("backend".into());
        e.projects = vec!["Zeta".into(), "apollo".into()];
        e.hr_manager = Some("Hr One".into());
    });
    app.employees.add_with(|e| {
        e.seniority = Some("Middle".into());
        e.profile = Some("  ".into());
        e.projects = vec!["Zeta".into()];
        e.hr_manager = Some("Hr One".into());
    });
    let gone = app.employees.add_with(|e| e.seniority = Some("Lead".into()));
    app.employees.deactivate(&gone.id);

    let response = app.get("/api/employees/filter-options").user(&hr()).send().await;

    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json_value(),
        json!({
            "seniorities": ["Middle", "Senior"],
            "profiles": ["backend"],
            "projects": ["apollo", "Zeta"],
            "hrManagers": ["Hr One"],
        })
    );
}

#[tokio::test]
async fn projects_are_listed_for_the_requested_people_who_have_any_leavers_included() {
    let app = start().await;
    let with = app
        .employees
        .add_with(|e| e.projects = vec!["Apollo".into(), "Gemini".into()]);
    let without = app.employees.add();
    let gone = app.employees.add_with(|e| e.projects = vec!["Mercury".into()]);
    app.employees.deactivate(&gone.id);
    app.employees.add_with(|e| e.projects = vec!["Not asked".into()]);

    let response = app
        .get(&format!(
            "/api/employees/projects?userIds={}&userIds={}&UserIds={}",
            with.id, without.id, gone.id
        ))
        .user(&hr())
        .send()
        .await;
    let none = app.get("/api/employees/projects").user(&hr()).send().await;

    assert_eq!(
        response.json_value(),
        json!([
            { "userId": with.id, "projects": ["Apollo", "Gemini"] },
            { "userId": gone.id, "projects": ["Mercury"] },
        ])
    );
    assert_eq!(none.json_value(), json!([]));
}

#[tokio::test]
async fn seniorities_are_the_distinct_sub_levels_of_everyone_in_api_order() {
    let app = start().await;
    for sub_level in [
        Some("Senior Strong"),
        Some(" "),
        None,
        Some("Senior Strong"),
        Some("Junior"),
    ] {
        app.employees
            .add_with(|e| e.seniority_sub_level = sub_level.map(str::to_owned));
    }
    let gone = app.employees.add_with(|e| e.seniority_sub_level = Some("Lead".into()));
    app.employees.deactivate(&gone.id);

    let response = app.get("/api/employees/seniorities").user(&hr()).send().await;

    assert_eq!(response.status(), 200);
    assert_eq!(response.json_value(), json!(["Senior Strong", "Junior", "Lead"]));
}
