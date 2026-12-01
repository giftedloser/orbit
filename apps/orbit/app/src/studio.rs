//! Shell Studio: popular open-source shell tools, detected, installable in a
//! visible tab, and switched on for Orbit's shells through one generated
//! file per shell. Your dotfiles are never touched.

use std::path::PathBuf;
use univrs_core::settings::StudioSettings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Prompt,
    Navigate,
    Zsh,
    Commands,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Prompt => "Prompt",
            Group::Navigate => "Find, jump, history",
            Group::Zsh => "zsh",
            Group::Commands => "Better commands",
        }
    }
}

/// How a tool hooks into the shell.
#[derive(Clone, Copy, Debug)]
pub enum Hook {
    /// A prompt engine (pick one).
    Prompt(Snippets),
    /// An init line per shell.
    Init(Snippets),
    /// A zsh plugin sourced from a file (candidate paths).
    ZshPlugin(&'static [&'static str]),
    /// Aliases (zsh/bash/fish).
    Alias(&'static [(&'static str, &'static str)]),
    /// Nothing to load; just a great tool to have.
    None,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Snippets {
    pub zsh: Option<&'static str>,
    pub bash: Option<&'static str>,
    pub fish: Option<&'static str>,
    pub pwsh: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub group: Group,
    /// Executable to look for (empty for zsh plugins).
    pub bin: &'static str,
    pub brew: &'static str,
    pub winget: Option<&'static str>,
    pub hook: Hook,
    pub url: &'static str,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        id: "starship",
        name: "Starship",
        about: "Fast, minimal prompt that shows git, language and cloud context.",
        group: Group::Prompt,
        bin: "starship",
        brew: "starship",
        winget: Some("Starship.Starship"),
        hook: Hook::Prompt(Snippets {
            zsh: Some(r#"eval "$(starship init zsh)""#),
            bash: Some(r#"eval "$(starship init bash)""#),
            fish: Some("starship init fish | source"),
            pwsh: Some("Invoke-Expression (&starship init powershell)"),
        }),
        url: "https://starship.rs",
    },
    Tool {
        id: "oh-my-posh",
        name: "Oh My Posh",
        about: "Prompt engine with hundreds of ready-made themes.",
        group: Group::Prompt,
        bin: "oh-my-posh",
        brew: "jandedobbeleer/oh-my-posh/oh-my-posh",
        winget: Some("JanDeDobbeleer.OhMyPosh"),
        hook: Hook::Prompt(Snippets {
            zsh: Some(r#"eval "$(oh-my-posh init zsh)""#),
            bash: Some(r#"eval "$(oh-my-posh init bash)""#),
            fish: Some("oh-my-posh init fish | source"),
            pwsh: Some("oh-my-posh init pwsh | Invoke-Expression"),
        }),
        url: "https://ohmyposh.dev",
    },
    Tool {
        id: "fzf",
        name: "fzf",
        about:
            "Fuzzy finder: Ctrl-R searches history, Ctrl-T finds files, Alt-C jumps into folders.",
        group: Group::Navigate,
        bin: "fzf",
        brew: "fzf",
        winget: Some("junegunn.fzf"),
        hook: Hook::Init(Snippets {
            zsh: Some("source <(fzf --zsh)"),
            bash: Some(r#"eval "$(fzf --bash)""#),
            fish: Some("fzf --fish | source"),
            pwsh: None,
        }),
        url: "https://github.com/junegunn/fzf",
    },
    Tool {
        id: "zoxide",
        name: "zoxide",
        about: "A smarter cd: `z proj` jumps to the folder you use most.",
        group: Group::Navigate,
        bin: "zoxide",
        brew: "zoxide",
        winget: Some("ajeetdsouza.zoxide"),
        hook: Hook::Init(Snippets {
            zsh: Some(r#"eval "$(zoxide init zsh)""#),
            bash: Some(r#"eval "$(zoxide init bash)""#),
            fish: Some("zoxide init fish | source"),
            pwsh: Some("Invoke-Expression (& { (zoxide init powershell | Out-String) })"),
        }),
        url: "https://github.com/ajeetdsouza/zoxide",
    },
    Tool {
        id: "atuin",
        name: "Atuin",
        about: "Searchable shell history with context: folder, exit code, duration.",
        group: Group::Navigate,
        bin: "atuin",
        brew: "atuin",
        winget: None,
        hook: Hook::Init(Snippets {
            zsh: Some(r#"eval "$(atuin init zsh)""#),
            bash: None,
            fish: Some("atuin init fish | source"),
            pwsh: None,
        }),
        url: "https://atuin.sh",
    },
    Tool {
        id: "zsh-autosuggestions",
        name: "Autosuggestions",
        about: "Suggests the rest of the command from your history as you type. → accepts.",
        group: Group::Zsh,
        bin: "",
        brew: "zsh-autosuggestions",
        winget: None,
        hook: Hook::ZshPlugin(&[
            "/opt/homebrew/share/zsh-autosuggestions/zsh-autosuggestions.zsh",
            "/usr/local/share/zsh-autosuggestions/zsh-autosuggestions.zsh",
            "/usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh",
            "/usr/share/zsh/plugins/zsh-autosuggestions/zsh-autosuggestions.zsh",
        ]),
        url: "https://github.com/zsh-users/zsh-autosuggestions",
    },
    Tool {
        id: "zsh-syntax-highlighting",
        name: "Syntax highlighting",
        about: "Colours commands as you type: green if they exist, red if they don't.",
        group: Group::Zsh,
        bin: "",
        brew: "zsh-syntax-highlighting",
        winget: None,
        hook: Hook::ZshPlugin(&[
            "/opt/homebrew/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh",
            "/usr/local/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh",
            "/usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh",
            "/usr/share/zsh/plugins/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh",
        ]),
        url: "https://github.com/zsh-users/zsh-syntax-highlighting",
    },
    Tool {
        id: "eza",
        name: "eza",
        about: "Modern ls with colours, git status and icons.",
        group: Group::Commands,
        bin: "eza",
        brew: "eza",
        winget: Some("eza-community.eza"),
        hook: Hook::Alias(&[
            ("ls", "eza --group-directories-first"),
            ("ll", "eza -la --git --group-directories-first"),
            ("tree", "eza --tree"),
        ]),
        url: "https://eza.rocks",
    },
    Tool {
        id: "bat",
        name: "bat",
        about: "cat with syntax highlighting and line numbers.",
        group: Group::Commands,
        bin: "bat",
        brew: "bat",
        winget: Some("sharkdp.bat"),
        hook: Hook::Alias(&[("cat", "bat --paging=never --style=plain")]),
        url: "https://github.com/sharkdp/bat",
    },
    Tool {
        id: "ripgrep",
        name: "ripgrep",
        about: "rg: search file contents, fast, respecting .gitignore.",
        group: Group::Commands,
        bin: "rg",
        brew: "ripgrep",
        winget: Some("BurntSushi.ripgrep.MSVC"),
        hook: Hook::None,
        url: "https://github.com/BurntSushi/ripgrep",
    },
    Tool {
        id: "fd",
        name: "fd",
        about: "A simpler, faster find.",
        group: Group::Commands,
        bin: "fd",
        brew: "fd",
        winget: Some("sharkdp.fd"),
        hook: Hook::None,
        url: "https://github.com/sharkdp/fd",
    },
    Tool {
        id: "btop",
        name: "btop",
        about: "Resource monitor: CPU, memory, disks, network, processes.",
        group: Group::Commands,
        bin: "btop",
        brew: "btop",
        winget: Some("aristocratos.btop4win"),
        hook: Hook::None,
        url: "https://github.com/aristocratos/btop",
    },
    Tool {
        id: "lazygit",
        name: "lazygit",
        about: "Git in a fast keyboard UI: stage hunks, rebase, resolve conflicts.",
        group: Group::Commands,
        bin: "lazygit",
        brew: "lazygit",
        winget: Some("JesseDuffield.lazygit"),
        hook: Hook::None,
        url: "https://github.com/jesseduffield/lazygit",
    },
];

/// Find an executable on PATH or in the usual install locations (apps
/// started from Finder don't inherit the shell's PATH).
pub fn find_program(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        for d in [
            ".local/bin",
            ".cargo/bin",
            ".local/share/mise/shims",
            ".nix-profile/bin",
            "AppData/Local/Microsoft/WinGet/Links",
        ] {
            dirs.push(home.join(d));
        }
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    #[cfg(windows)]
    dirs.extend([r"C:\Program Files\Git\cmd", r"C:\Program Files\GitHub CLI"].map(PathBuf::from));
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// Where a tool is installed, if it is.
pub fn detect(tool: &Tool) -> Option<PathBuf> {
    match tool.hook {
        Hook::ZshPlugin(paths) => paths.iter().map(PathBuf::from).find(|p| p.is_file()),
        _ => find_program(tool.bin),
    }
}

pub fn brew_available() -> bool {
    find_program("brew").is_some()
}

/// The command that installs `tool` on this platform, if there is one.
pub fn install_command(tool: &Tool) -> Option<String> {
    if cfg!(windows) {
        tool.winget
            .map(|id| format!("winget install --id {id} -e --accept-source-agreements"))
    } else if brew_available() {
        Some(format!("brew install {}", tool.brew))
    } else {
        None
    }
}

fn enabled(s: &StudioSettings, id: &str) -> bool {
    s.prompt == id || s.enabled.iter().any(|e| e == id)
}

/// What a tool adds to `shell` ("zsh" | "bash" | "fish" | "pwsh").
pub fn lines_for(tool: &Tool, shell: &str) -> Vec<String> {
    let pick = |s: &Snippets| match shell {
        "zsh" => s.zsh,
        "bash" => s.bash,
        "fish" => s.fish,
        _ => s.pwsh,
    };
    match tool.hook {
        Hook::Prompt(s) | Hook::Init(s) => {
            pick(&s).map(|l| vec![l.to_string()]).unwrap_or_default()
        }
        Hook::ZshPlugin(_) if shell == "zsh" => detect(tool)
            .map(|p| vec![format!("source '{}'", p.to_string_lossy())])
            .unwrap_or_default(),
        Hook::Alias(aliases) if shell != "pwsh" => aliases
            .iter()
            .map(|(a, c)| {
                if shell == "fish" {
                    format!("alias {a} '{c}'")
                } else {
                    format!("alias {a}='{c}'")
                }
            })
            .collect(),
        _ => vec![],
    }
}

/// Generate one script per shell for the enabled tools. Each line is
/// guarded so a missing tool never breaks the shell.
pub fn scripts(s: &StudioSettings) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (shell, file) in [
        ("zsh", "studio.zsh"),
        ("bash", "studio.bash"),
        ("fish", "studio.fish"),
        ("pwsh", "studio.ps1"),
    ] {
        let mut body = String::from(if shell == "pwsh" {
            "# Generated by Orbit Shell Studio. Edit in Settings → Studio.\n"
        } else {
            "# Generated by Orbit Shell Studio. Edit in Settings → Studio.\n# Loaded only by Orbit's shells; your dotfiles are untouched.\n"
        });
        // Syntax highlighting must come last in zsh; prompts go first.
        let mut tools: Vec<&Tool> = TOOLS.iter().filter(|t| enabled(s, t.id)).collect();
        tools.sort_by_key(|t| match t.hook {
            Hook::Prompt(_) => 0,
            _ if t.id == "zsh-syntax-highlighting" => 9,
            _ => 5,
        });
        for t in tools {
            let lines = lines_for(t, shell);
            if lines.is_empty() {
                continue;
            }
            let guard = match (shell, t.hook) {
                (_, Hook::ZshPlugin(_)) => None,
                ("fish", _) => Some(format!("if type -q {}", t.bin)),
                ("pwsh", _) => Some(format!(
                    "if (Get-Command {} -ErrorAction SilentlyContinue) {{",
                    t.bin
                )),
                _ => Some(format!("if command -v {} >/dev/null 2>&1; then", t.bin)),
            };
            body.push_str(&format!("\n# {}\n", t.name));
            match guard {
                Some(g) => {
                    body.push_str(&g);
                    body.push('\n');
                    for l in lines {
                        body.push_str("  ");
                        body.push_str(&l);
                        body.push('\n');
                    }
                    body.push_str(match shell {
                        "fish" => "end\n",
                        "pwsh" => "}\n",
                        _ => "fi\n",
                    });
                }
                None => {
                    for l in lines {
                        body.push_str(&l);
                        body.push('\n');
                    }
                }
            }
        }
        out.push((file, body));
    }
    out
}

/// Write the generated scripts next to the shell integration files.
pub fn write(s: &StudioSettings) {
    let Some(dir) = crate::terminal::integration::dir() else {
        return;
    };
    for (file, body) in scripts(s) {
        let path = dir.join(file);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(body.as_str()) {
            let _ = univrs_core::paths::write_private(&path, &body);
        } else {
            let _ = univrs_core::paths::make_private(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_guarded_lines() {
        let s = StudioSettings {
            prompt: "starship".into(),
            enabled: vec!["zoxide".into(), "eza".into()],
        };
        let all = scripts(&s);
        let zsh = &all.iter().find(|(f, _)| *f == "studio.zsh").unwrap().1;
        assert!(zsh.contains("if command -v starship"));
        assert!(zsh.contains(r#"eval "$(zoxide init zsh)""#));
        assert!(zsh.contains("alias ls='eza --group-directories-first'"));
        // Prompt goes first.
        assert!(zsh.find("starship").unwrap() < zsh.find("zoxide").unwrap());
        let fish = &all.iter().find(|(f, _)| *f == "studio.fish").unwrap().1;
        assert!(fish.contains("if type -q zoxide"));
        assert!(fish.contains("alias ls 'eza --group-directories-first'"));
    }

    #[test]
    fn nothing_enabled_is_just_a_header() {
        let all = scripts(&StudioSettings::default());
        assert!(all.iter().all(|(_, b)| !b.contains("if ")));
    }
}
