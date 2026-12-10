//! Port of `LeoHR.Server.IntegrationTests/EmailWhitelistSettingTests.cs`: tests record email instead of sending it,
//! so the whitelist is checked on the bound settings.

use std::path::PathBuf;

use leohr_core::config::{Configuration, Settings};

#[test]
fn the_whitelist_is_on_in_an_environment_that_does_not_configure_it() {
    assert!(leohr_testkit::test_settings(&[]).email.whitelist_enabled);
}

// Reads the committed appsettings files only: loading another environment fully would pick up the developer's
// secrets.{Environment}.json.
#[test]
fn only_production_turns_the_whitelist_off() {
    let content_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (environment, expected) in [("Test", true), ("Development", true), ("Production", false)] {
        let mut config = Configuration::default();
        config.add_json_file(&content_root.join("appsettings.json")).unwrap();
        config
            .add_json_file(&content_root.join(format!("appsettings.{environment}.json")))
            .unwrap();
        for (key, value) in [
            ("ConnectionStrings:LeoHr", "Host=unused"),
            ("IdentityServer:Authority", "https://x.invalid"),
        ] {
            config.set(key, value);
        }

        let settings = Settings::from_configuration(&config, environment).unwrap();

        assert_eq!(settings.email.whitelist_enabled, expected, "{environment}");
    }
}
