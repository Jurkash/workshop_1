//! Every route of the crate against its C# policies: anonymous → 401, a caller without the policy → 403 (both with
//! an empty body, before any binding), a caller with it gets past authorization.

mod common;

use axum::http::Method;
use common::{manage_reader, manage_writer, start};
use leohr_testkit::{TestApp, TestUser};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Needs {
    ManageRead,
    Manage,
    Integrations,
}

const ROUTES: &[(&str, &str, Needs)] = &[
    ("GET", "/api/employees", Needs::ManageRead),
    ("GET", "/api/employees/search", Needs::ManageRead),
    ("GET", "/api/employees/filter-options", Needs::ManageRead),
    ("GET", "/api/employees/some-id", Needs::ManageRead),
    ("GET", "/api/employees/some-id/history", Needs::ManageRead),
    ("GET", "/api/employees/projects", Needs::ManageRead),
    ("GET", "/api/employees/seniorities", Needs::ManageRead),
    ("PUT", "/api/employees/some-id/pdp-url", Needs::Manage),
    ("POST", "/api/integrations/events", Needs::Integrations),
    ("GET", "/api/email-templates?category=Promotions", Needs::Manage),
    ("GET", "/api/email-templates/promotion", Needs::Manage),
    ("PUT", "/api/email-templates/promotion", Needs::Manage),
    ("GET", "/api/settings/employee-history", Needs::Manage),
    ("PUT", "/api/settings/employee-history", Needs::Manage),
    ("GET", "/api/settings/promotion-default-holder", Needs::Manage),
    ("PUT", "/api/settings/promotion-default-holder", Needs::Manage),
];

async fn status(app: &TestApp, method: &str, uri: &str, user: Option<&TestUser>) -> (u16, bool) {
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let mut request = app.request(method.clone(), uri);
    if let Some(user) = user {
        request = request.user(user);
    }
    // A malformed body proves the policy answers before binding.
    if method != Method::GET {
        request = request.raw_body("application/json", "{ not json");
    }
    let response = request.send().await;
    (response.status(), response.body.is_empty())
}

#[tokio::test]
async fn anonymous_callers_get_401_everywhere() {
    let app = start().await;
    for (method, uri, _) in ROUTES {
        assert_eq!(status(&app, method, uri, None).await, (401, true), "{method} {uri}");
    }
}

#[tokio::test]
async fn an_employee_without_hr_claims_gets_403_everywhere() {
    let app = start().await;
    let employee = TestUser::employee("plain-employee");
    for (method, uri, _) in ROUTES {
        assert_eq!(
            status(&app, method, uri, Some(&employee)).await,
            (403, true),
            "{method} {uri}"
        );
    }
}

#[tokio::test]
async fn each_policy_admits_exactly_its_callers() {
    let app = start().await;
    let reader = manage_reader("reader");
    let writer = manage_writer("writer");
    let admin = TestUser::hr_admin("admin");
    let machine = TestUser::integration_client("english-app");
    let onboarding = TestUser::onboarding_admin("onboarding-admin");

    for (method, uri, needs) in ROUTES {
        let allowed: Vec<(&TestUser, bool)> = vec![
            (&reader, *needs == Needs::ManageRead),
            (&writer, *needs != Needs::Integrations),
            (&admin, *needs != Needs::Integrations),
            (&machine, *needs == Needs::Integrations),
            (&onboarding, false),
        ];
        for (user, expected) in allowed {
            let (code, _) = status(&app, method, uri, Some(user)).await;
            assert_eq!(
                !matches!(code, 401 | 403),
                expected,
                "{method} {uri} as {}: {code}",
                user.id
            );
        }
    }
}
