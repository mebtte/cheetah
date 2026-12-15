use std::process::{Command, Output};

const SENTINEL: &str = "cheetah-test-private-value";

fn cheetah() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cheetah"));
    command
        .env_remove("CHEETAH_BASIC_AUTH")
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

    for (flag, env_var) in [
        ("--host", "CHEETAH_HOST"),
        ("--log-level", "CHEETAH_LOG_LEVEL"),
        ("--proxy-protocol", "CHEETAH_PROXY_PROTOCOL"),
    ] {
        assert!(!help.contains(flag), "help lists {flag}");
        assert!(!help.contains(env_var), "help lists {env_var}");

        // Keep the command from starting a server if the option is reintroduced.
        let output = run(&[flag, "--version"], None);
        assert!(!output.status.success(), "CLI accepts {flag}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains(&format!("unexpected argument '{flag}' found")),
            "{error}"
        );
    }
}

#[test]
fn cli_lists_trusted_proxy_option() {
    let output = run(&["--help"], None);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for item in ["--trusted-proxy", "CHEETAH_TRUSTED_PROXY"] {
        assert!(help.contains(item), "help is missing {item}");
    }
}

#[test]
fn proxy_environment_validates_only_trusted_proxy_entries() {
    // A malformed credential stops the server after Clap accepts valid proxy settings.
    let parsed = "Basic auth requires USER:PASSWORD";
    for (name, value, expected) in [
        ("CHEETAH_PROXY_PROTOCOL", "true", parsed),
        ("CHEETAH_TRUSTED_PROXY", "127.0.0.1,2001:db8::/64", parsed),
        ("CHEETAH_TRUSTED_PROXY", "*", parsed),
        ("CHEETAH_TRUSTED_PROXY", "127.0.0.*,*,2001:db8::/64", parsed),
        (
            "CHEETAH_TRUSTED_PROXY",
            "127.0.0.1,::/0",
            "nonzero prefix length",
        ),
    ] {
        let output = cheetah()
            .env(name, value)
            .env("CHEETAH_BASIC_AUTH", SENTINEL)
            .output()
            .unwrap();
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
