//! `~/.lingxia/runner/config.toml`: the product the Runner runs as, and the environment of the
//! provider linked into it. The Runner reads no file; it gets both in its environment.

use crate::cli_config::EnvValue;
use crate::config::AppEnv;
use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::ErrorKind;

const CONFIG: &str = "runner/config.toml";
const PRODUCT_ID_ENV: &str = "LINGXIA_RUNNER_ID";
const PRODUCT_SERVER_ENV: &str = "LINGXIA_RUNNER_SERVER";

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RunnerSettings {
    lingxia_id: Option<EnvValue>,
    /// Without it the server `lingxia account login lingxia` saved applies.
    lingxia_server: Option<EnvValue>,
    /// Passed on as it is.
    #[serde(default)]
    env: BTreeMap<String, String>,
}

impl RunnerSettings {
    pub(super) fn load() -> Result<Self> {
        let path = crate::state_root::lingxia_dir()?.join(CONFIG);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                Self::parse(&text).map_err(|reason| anyhow!("{}: {reason}", path.display()))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(anyhow!("{} cannot be read: {error}", path.display())),
        }
    }

    /// The error names the line and does not quote it: `[env]` may hold a secret.
    fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error: toml::de::Error| {
            let start = error.span().map_or(0, |span| span.start).min(text.len());
            let line = text.as_bytes()[..start]
                .iter()
                .filter(|byte| **byte == b'\n')
                .count()
                + 1;
            format!("line {line}: {}", error.message())
        })
    }

    /// What the Runner is started with. A variable set where `lingxia dev` runs overrides one of
    /// `[env]`.
    pub(super) fn launch_env(
        &self,
        env: AppEnv,
        account_server: Option<String>,
    ) -> Vec<(String, String)> {
        self.launch_env_over(env, account_server, |name| std::env::var(name).ok())
    }

    fn launch_env_over(
        &self,
        env: AppEnv,
        account_server: Option<String>,
        shell: impl Fn(&str) -> Option<String>,
    ) -> Vec<(String, String)> {
        let of = |value: &Option<EnvValue>| {
            let value = value.as_ref()?.for_env(env)?.trim();
            (!value.is_empty()).then(|| value.to_string())
        };
        let vars = self.env.iter().map(|(name, value)| {
            let value = shell(name).unwrap_or_else(|| value.clone());
            (name.clone(), value)
        });
        // Always there, so that a value left in the shell is never taken for this launch's.
        let product = [
            (PRODUCT_ID_ENV, of(&self.lingxia_id)),
            (
                PRODUCT_SERVER_ENV,
                of(&self.lingxia_server).or(account_server),
            ),
        ];
        let product = product.map(|(name, value)| (name.to_string(), value.unwrap_or_default()));
        vars.chain(product).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(text: &str, env: AppEnv, account: Option<&str>) -> BTreeMap<String, String> {
        let settings = RunnerSettings::parse(text).unwrap();
        let shell = |name: &str| (name == "FROM_SHELL").then(|| "shell".to_string());
        let vars = settings.launch_env_over(env, account.map(str::to_string), shell);
        vars.into_iter().collect()
    }

    #[test]
    fn a_product_key_applies_to_every_env_or_names_each() {
        let file = r#"
lingxiaId = "app-id"

[lingxiaServer]
dev = "https://dev.example.com"
"#;
        let dev = launch(file, AppEnv::Dev, Some("https://account.example.com"));
        assert_eq!(dev[PRODUCT_ID_ENV], "app-id");
        assert_eq!(dev[PRODUCT_SERVER_ENV], "https://dev.example.com");
        let prod = launch(file, AppEnv::Prod, Some("https://account.example.com"));
        assert_eq!(prod[PRODUCT_ID_ENV], "app-id");
        assert_eq!(prod[PRODUCT_SERVER_ENV], "https://account.example.com");
        let nothing = launch("", AppEnv::Dev, None);
        assert_eq!(nothing[PRODUCT_ID_ENV], "");
        assert_eq!(nothing[PRODUCT_SERVER_ENV], "");
    }

    #[test]
    fn the_shell_overrides_the_env_of_the_file() {
        let file = "[env]\nFROM_FILE = \"file \"\nFROM_SHELL = \"file\"\n";
        let vars = launch(file, AppEnv::Dev, None);
        assert_eq!(vars["FROM_FILE"], "file ");
        assert_eq!(vars["FROM_SHELL"], "shell");
    }

    #[test]
    fn a_wrong_file_is_refused_by_its_line_without_quoting_it() {
        for (file, says) in [
            (
                "lingxiaId = \"a\"\nother = \"secret\"",
                "line 2: unknown field `other`",
            ),
            ("[env]\nNAME = 1", "line 2: "),
            ("lingxiaId = secret", "line 1: "),
        ] {
            let error = RunnerSettings::parse(file).err().unwrap();
            assert!(error.starts_with(says), "{error}");
            assert!(!error.contains("secret"), "{error}");
        }
    }
}
