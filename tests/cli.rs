use std::process::{Command, Output};

const SENTINEL: &str = "cheetah-test-private-value";

fn cheetah() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cheetah"));
    command
        .env_remove("CHEETAH_BASIC_AUTH")
        .env_remove("CHEETAH_PROXY_PROTOCOL")
        .env_remove("CHEETAH_TRUSTED_PROXY");
    command
}

fn run(arguments: &[&str], basic_auth: Option<&str>) -> Output {
    let mut command = cheetah();
    command.args(arguments);
    if let Some(value) = basic_auth {
        command.env("CHEETAH_BASIC_AUTH", value);
    }
    command.output().unwrap()
}

#[test]
fn version_uses_the_cheetah_name() {
    let output = run(&["--version"], None);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        concat!("cheetah ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn cli_rejects_removed_options() {
    let output = run(&["-h"], None);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();

    for (flag, value, env_var) in [
        ("--host", "127.0.0.1", "CHEETAH_HOST"),
        ("--log-level", "debug", "CHEETAH_LOG_LEVEL"),
    ] {
        assert!(!help.contains(flag), "help lists {flag}");
        assert!(!help.contains(env_var), "help lists {env_var}");

        // Keep the command from starting a server if the option is reintroduced.
        let output = run(&[flag, value, "--version"], None);
        assert!(!output.status.success(), "CLI accepts {flag}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains(&format!("unexpected argument '{flag}' found")),
            "{error}"
        );
    }
}

#[test]
fn cli_lists_proxy_options() {
    let output = run(&["--help"], None);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for item in [
        "--trusted-proxy",
        "CHEETAH_TRUSTED_PROXY",
        "--proxy-protocol",
        "CHEETAH_PROXY_PROTOCOL",
    ] {
        assert!(help.contains(item), "help is missing {item}");
    }
}

#[test]
fn proxy_environment_requires_trusted_addresses_only_when_enabled() {
    // A malformed credential stops the server after Clap accepts valid proxy settings.
    let parsed = "Basic auth requires USER:PASSWORD";
    for (enabled, proxies, expected) in [
        ("false", None, parsed),
        ("true", None, "--trusted-proxy"),
        ("true", Some("127.0.0.1,2001:db8::/64"), parsed),
        ("true", Some("*"), parsed),
        ("false", Some("127.0.0.*,*,2001:db8::/64"), parsed),
        ("true", Some("127.0.0.1,::/0"), "nonzero prefix length"),
    ] {
        let mut command = cheetah();
        command
            .env("CHEETAH_PROXY_PROTOCOL", enabled)
            .env("CHEETAH_BASIC_AUTH", SENTINEL);
        if let Some(proxies) = proxies {
            command.env("CHEETAH_TRUSTED_PROXY", proxies);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn basic_auth_help_hides_environment_credentials() {
    let output = run(&["--help"], Some(SENTINEL));
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("--basic-auth <USER:PASSWORD>"));
    assert!(help.contains("CHEETAH_BASIC_AUTH"));
    assert!(!help.contains(SENTINEL));
}

#[test]
fn malformed_basic_auth_from_argument_and_environment_stays_private() {
    for output in [
        run(&["--basic-auth", SENTINEL], None),
        run(&["--basic-auth", &format!("--{SENTINEL}")], None),
        run(&[], Some(SENTINEL)),
    ] {
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("Basic auth requires USER:PASSWORD"));
        assert!(!error.contains(SENTINEL));
    }
}
