//! Shell integration: spawn-time wiring that makes interactive shells
//! emit OSC 133 command marks and OSC 7 cwd reports.
//!
//! The scripts below are crate resources — auditable, versioned with
//! the crate, and never written into user rc files. They are staged
//! into a per-process temp directory and injected through standard
//! shell mechanisms (bash `--rcfile`, zsh `ZDOTDIR`, fish `-C`,
//! PowerShell prompt wrapping), with the user's own startup files
//! running as they would without. Shells without a plan keep working as plain terminals.

use std::path::{Path, PathBuf};

/// How to adjust a shell invocation so it emits integration sequences.
pub struct ShellIntegrationPlan {
    /// Replacement arguments; `None` keeps the resolved default args.
    pub args: Option<Vec<String>>,
    /// Extra environment variables for the spawned shell.
    pub env: Vec<(String, String)>,
}

const BASH_INTEGRATION: &str = r#"# LingXia shell integration for bash.
# Sourced via --rcfile, which a login shell ignores: its startup files run from here.
if [ -n "$LINGXIA_LOGIN_SHELL" ]; then
    unset LINGXIA_LOGIN_SHELL
    [ -f /etc/profile ] && . /etc/profile
    for __lingxia_profile in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
        if [ -f "$__lingxia_profile" ]; then
            . "$__lingxia_profile"
            break
        fi
    done
    unset __lingxia_profile
elif [ -f "$HOME/.bashrc" ]; then
    . "$HOME/.bashrc"
fi
# They may be read under `set -u`.
__lingxia_ran= __lingxia_prompted= __lingxia_last_history= __lingxia_attribute=
# Bash before 4.4 takes seconds to escape a long command.
__lingxia_limit=4000
[ "${BASH_VERSINFO[0]}${BASH_VERSINFO[1]}" -lt 44 ] && __lingxia_limit=1000
# Sets the attribute that says the command of history entry $1.
__lingxia_cmdline() {
    local __command="$1"
    __lingxia_attribute=
    [ ${#__command} -gt "$__lingxia_limit" ] && return
    __command="${__command#*[0-9][* ] }"
    __command="${__command//\%/%25}"
    __command="${__command//;/%3B}"
    __command="${__command//$'\n'/%0A}"
    __lingxia_attribute=";cmdline_url=${__command//[[:cntrl:]]/ }"
}
__lingxia_prompt_command() {
    local __exit_code=$? __history
    __lingxia_attribute=
    __history="$(HISTTIMEFORMAT= history 1)"
    # Bash before 4.4 has no PS0 to say that a command starts. Most leave an entry in the history.
    if [ "${BASH_VERSINFO[0]}${BASH_VERSINFO[1]}" -lt 44 ] &&
        [ "$__history" != "$__lingxia_last_history" ]; then
        __lingxia_ran=1
        __lingxia_cmdline "$__history"
    fi
    if [ -n "$__lingxia_prompted" ] && [ -n "$__lingxia_ran" ]; then
        printf '\e]133;D;%s%s\e\\' "$__exit_code" "$__lingxia_attribute"
    fi
    __lingxia_ran=
    __lingxia_prompted=1
    printf '\e]7;file://localhost%s\e\\' "${PWD//\%/%25}"
    printf '\e]133;A\e\\'
    __lingxia_last_history="$__history"
    # The user's own prompt commands follow, and may show the status.
    return "$__exit_code"
}
# Bash before 4.4 cannot mark where output starts, but it can where each line typed does.
# A shell started from here may inherit the prompts, but never an array.
__lingxia_marks=(1)
__lingxia_writable() {
    local PS1 && local PS2
} 2>/dev/null
__lingxia_mark_prompts() {
    local __exit_code=$?
    # With a mark in only one of them, a command of several lines would start its output too early.
    __lingxia_writable || return "$__exit_code"
    # The empty brackets keep it from a `$` before it.
    local __mark='\[\]${__lingxia_marks:+\[\e]133;B\e\\\]}'
    local __more='\[\]${__lingxia_marks:+\[\e]133;B;k=s\e\\\]}'
    PS1="${PS1-}"
    PS2="${PS2-}"
    PS1="${PS1//"$__mark"/}"
    PS2="${PS2//"$__more"/}"
    if shopt -q promptvars; then
        # A lone backslash at the end shows itself, as two do.
        local __tail="${PS1##*[!\\]}"
        PS1="$PS1${__tail:0:${#__tail} % 2}$__mark"
        __tail="${PS2##*[!\\]}"
        PS2="$PS2${__tail:0:${#__tail} % 2}$__more"
    fi
    return "$__exit_code"
}
__lingxia_same_status() {
    return
}
# The user's prompt commands run in here, as they may set the prompt anew, and as a command of ours
# after them would set off a DEBUG trap, which starts their timers.
__lingxia_prompt() {
    __lingxia_prompt_command
    eval "$__lingxia_hooks"
    __lingxia_mark_prompts
}
if [[ "${PROMPT_COMMAND-}" != *"__lingxia_prompt"* ]]; then
    # What follows `&&` passes the status on, and makes it a failure neither to `set -e` nor to an
    # ERR trap. The empty loop sets off no DEBUG trap.
    if [ "${BASH_VERSINFO[0]}${BASH_VERSINFO[1]}" -lt 44 ]; then
        __lingxia_hooks="${PROMPT_COMMAND:-__lingxia_same_status}"
        PROMPT_COMMAND='__lingxia_prompt && for __lingxia_none in; do :; done'
    else
        PROMPT_COMMAND="__lingxia_prompt_command && :${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
    fi
fi
__lingxia_command_mark() {
    local HISTTIMEFORMAT= __command
    __command="$(history 1)"
    # The shell may keep a command out of its history; then the last entry is an earlier one.
    __lingxia_attribute=
    [ "$__command" = "$__lingxia_last_history" ] || __lingxia_cmdline "$__command"
    printf '\e]133;C%s\e\\' "$__lingxia_attribute"
}
# PS0 (bash >= 4.4) marks command output start; harmless on older bash. Its arithmetic, unlike its
# command substitution, runs in this shell, and the empty substring around it prints nothing.
PS0="${PS0-}"'${__lingxia_prompted:$((__lingxia_ran=1, 0)):0}$(__lingxia_command_mark)'
"#;

const ZSH_INTEGRATION: &str = r#"# LingXia shell integration for zsh.
# The .zshenv of a staging ZDOTDIR. The user's own is restored at once, so that every startup
# file, and the history file, is theirs.
if [[ -n "$LINGXIA_ORIGINAL_ZDOTDIR" ]]; then
    export ZDOTDIR="$LINGXIA_ORIGINAL_ZDOTDIR"
else
    unset ZDOTDIR
fi
unset LINGXIA_ORIGINAL_ZDOTDIR
if [[ -o interactive ]]; then
    __lingxia_precmd() {
        local __exit_code=$?
        if [[ -n "$__lingxia_ran" ]]; then
            printf '\e]133;D;%s\e\\' "$__exit_code"
            unset __lingxia_ran
        fi
        printf '\e]7;file://localhost%s\e\\' "${PWD//\%/%25}"
        printf '\e]133;A\e\\'
    }
    __lingxia_preexec() {
        typeset -g __lingxia_ran=1
        if (( ${#1} > 4000 )); then
            printf '\e]133;C\e\\'
            return
        fi
        local __command="${1//\%/%25}"
        __command="${__command//;/%3B}"
        __command="${__command//$'\n'/%0A}"
        printf '\e]133;C;cmdline_url=%s\e\\' "${__command//[[:cntrl:]]/ }"
    }
    typeset -ga precmd_functions preexec_functions
    precmd_functions+=(__lingxia_precmd)
    preexec_functions+=(__lingxia_preexec)
fi
[[ -f "${ZDOTDIR:-$HOME}/.zshenv" ]] && . "${ZDOTDIR:-$HOME}/.zshenv"
true
"#;

const FISH_INTEGRATION: &str = r#"# LingXia shell integration for fish.
function __lingxia_prompt_mark --on-event fish_prompt
    set -l __exit_code $status
    if set -q __lingxia_ran
        printf '\e]133;D;%s\e\\' "$__exit_code"
        set -e __lingxia_ran
    end
    printf '\e]7;file://localhost%s\e\\' (string replace -a '%' '%25' -- "$PWD")
    printf '\e]133;A\e\\'
end
function __lingxia_output_mark --on-event fish_preexec
    set -g __lingxia_ran 1
    set -l __command (string escape --style=url -- "$argv[1]" | string join '')
    if test (string length -- "$__command") -gt 12000
        printf '\e]133;C\e\\'
    else
        printf '\e]133;C;cmdline_url=%s\e\\' "$__command"
    end
end
"#;

/// PowerShell prompt wrapper emitting OSC 133/7. Builds on the cwd
/// integration already injected for PowerShell shells.
#[cfg(windows)]
const POWERSHELL_INTEGRATION: &str = r#"
$global:__LingXiaOriginalPrompt = $function:prompt
$global:__LingXiaLastCommand = 0
function global:prompt {
    $succeeded = $?
    # $LASTEXITCODE is of the last program, which may have run long before this command.
    $exitCode = if ($succeeded) { 0 } elseif ($global:LASTEXITCODE -is [int] -and $global:LASTEXITCODE -ne 0) { $global:LASTEXITCODE } else { 1 }
    $cwd = $executionContext.SessionState.Path.CurrentFileSystemLocation.Path
    try {
        [Environment]::CurrentDirectory = $cwd
    } catch {}
    $esc = [char]27
    $marks = ''
    $last = Get-History -Count 1
    if ($last -and $last.Id -ne $global:__LingXiaLastCommand) {
        $global:__LingXiaLastCommand = $last.Id
        $marks = "$esc]133;D;$exitCode$esc\"
    }
    $encodedCwd = (($cwd -replace '\\', '/') -split '/' | ForEach-Object { [uri]::EscapeDataString($_) }) -join '/'
    $marks += "$esc]7;file://localhost/$encodedCwd$esc\$esc]133;A$esc\"
    if ($global:__LingXiaOriginalPrompt) {
        # The user's prompt may show whether the command failed.
        if (-not $succeeded) { Write-Error 'failed' -ErrorAction Ignore }
        $marks + (& $global:__LingXiaOriginalPrompt)
    } else {
        $marks + "PS $cwd> "
    }
}
if ($function:PSConsoleHostReadLine) {
    $global:__LingXiaOriginalReadLine = $function:PSConsoleHostReadLine
    function global:PSConsoleHostReadLine {
        $line = & $global:__LingXiaOriginalReadLine
        if ("$line".Trim()) {
            $esc = [char]27
            $command = if ("$line".Length -le 4000) { ";cmdline_url=" + [uri]::EscapeDataString("$line") }
            [Console]::Write("$esc]133;C$command$esc\")
        }
        $line
    }
}
"#;

#[cfg(windows)]
fn is_windows_own(program: &str) -> bool {
    let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return false;
    };
    let file = Path::new(program).with_extension("exe");
    let found = if file.components().count() > 1 {
        Some(file)
    } else {
        // `CreateProcess` looks here before the PATH.
        Some(windows.join("System32").join(&file)).filter(|path| path.is_file())
    };
    found.is_some_and(|path| {
        let lower = |path: &Path| path.to_string_lossy().to_lowercase().replace('/', "\\");
        lower(&path).starts_with(&format!("{}\\", lower(&windows)))
    })
}

fn staging_dir() -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "lingxia-shell-integration-{}-{}",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn stage_script(dir: &Path, name: &str, contents: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    let current = std::fs::read_to_string(&path).ok();
    if current.as_deref() != Some(contents) {
        std::fs::write(&path, contents).ok()?;
    }
    Some(path)
}

/// Compute the integration plan for a resolved shell path, or `None`
/// when the shell is unknown or scripts cannot be staged. `login` says
/// whether it is to be a login shell.
pub fn plan_for(shell_path: &str, login: bool) -> Option<ShellIntegrationPlan> {
    let name = Path::new(shell_path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.to_ascii_lowercase())?;
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    // The `bash.exe` of Windows itself starts Linux, where the scripts' paths mean nothing.
    #[cfg(windows)]
    if name == "bash" && is_windows_own(shell_path) {
        return None;
    }

    match name {
        "bash" => {
            let script = stage_script(
                &staging_dir()?,
                "lingxia-integration.bash",
                BASH_INTEGRATION,
            )?;
            Some(ShellIntegrationPlan {
                args: Some(vec![
                    "--rcfile".to_string(),
                    script.to_string_lossy().into_owned(),
                    "-i".to_string(),
                ]),
                env: login
                    .then(|| ("LINGXIA_LOGIN_SHELL".to_string(), "1".to_string()))
                    .into_iter()
                    .collect(),
            })
        }
        "zsh" => {
            let dir = staging_dir()?.join("zsh");
            std::fs::create_dir_all(&dir).ok()?;
            stage_script(&dir, ".zshenv", ZSH_INTEGRATION)?;
            let original = std::env::var("ZDOTDIR").unwrap_or_default();
            Some(ShellIntegrationPlan {
                args: None,
                env: vec![
                    ("ZDOTDIR".to_string(), dir.to_string_lossy().into_owned()),
                    ("LINGXIA_ORIGINAL_ZDOTDIR".to_string(), original),
                ],
            })
        }
        "fish" => {
            let script = stage_script(
                &staging_dir()?,
                "lingxia-integration.fish",
                FISH_INTEGRATION,
            )?;
            let mut args = vec![
                "-i".to_string(),
                "-C".to_string(),
                format!("source {}", script.to_string_lossy()),
            ];
            if login {
                args.insert(0, "-l".to_string());
            }
            Some(ShellIntegrationPlan {
                args: Some(args),
                env: Vec::new(),
            })
        }
        #[cfg(windows)]
        "pwsh" | "powershell" => Some(ShellIntegrationPlan {
            args: Some(vec![
                "-NoLogo".to_string(),
                "-NoExit".to_string(),
                "-Command".to_string(),
                POWERSHELL_INTEGRATION.to_string(),
            ]),
            env: Vec::new(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_for_bash_stage_script_and_rcfile_args() {
        let plan = plan_for("/bin/bash", false).expect("bash plan");
        let args = plan.args.expect("replacement args");
        assert_eq!(args.first().map(String::as_str), Some("--rcfile"));
        assert_eq!(args.last().map(String::as_str), Some("-i"));
        let script = std::fs::read_to_string(&args[1]).unwrap();
        assert!(script.contains("133;A"));
        assert!(script.contains(".bashrc"), "user rc must still run");
    }

    #[test]
    fn plans_for_zsh_stage_zdotdir_without_touching_args() {
        let plan = plan_for("/usr/bin/zsh", true).expect("zsh plan");
        assert!(plan.args.is_none(), "zsh keeps its default args");
        let zdotdir = plan
            .env
            .iter()
            .find(|(key, _)| key == "ZDOTDIR")
            .map(|(_, value)| value.clone())
            .expect("ZDOTDIR override");
        let script = std::fs::read_to_string(Path::new(&zdotdir).join(".zshenv")).unwrap();
        assert!(script.contains("precmd_functions"));
        assert!(script.contains("LINGXIA_ORIGINAL_ZDOTDIR"));
    }

    #[test]
    fn plans_for_fish_source_staged_script() {
        let plan = plan_for("/opt/homebrew/bin/fish", false).expect("fish plan");
        let args = plan.args.expect("fish args");
        assert_eq!(args[0], "-i");
        assert_eq!(args[1], "-C");
        assert!(args[2].starts_with("source "));
        let script = std::fs::read_to_string(args[2].trim_start_matches("source ")).unwrap();
        assert!(script.contains("fish_preexec"));
    }

    #[test]
    fn unknown_shells_have_no_plan() {
        assert!(plan_for("/bin/sh", true).is_none());
        assert!(plan_for("/usr/bin/python3", false).is_none());
        assert!(plan_for("", false).is_none());
    }
}
