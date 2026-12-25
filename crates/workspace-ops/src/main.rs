//! `moto-workspace-operator`: manual, non-root workspace-owner CLI.

use std::ffi::OsString;
use std::process::ExitCode;

use moto_dev_center_core::operations::{
    OperationOutcome, OperatorOutcome, OperatorPlan, PreviewOutcome,
};
use moto_dev_center_workspace_ops::{
    CreateRequest, OperatorRequest, create_workspace, preview_workspace,
};

const USAGE: &str = "\
usage:
  moto-workspace-operator preview --project-path PATH --worktree-root PATH --base-branch BRANCH --new-branch BRANCH [--protected-branch BRANCH]... [--json]
  moto-workspace-operator create --project-path PATH --worktree-root PATH --base-branch BRANCH --new-branch BRANCH --expected-fingerprint HEX --confirm [--protected-branch BRANCH]... [--json]
  moto-workspace-operator --version
  moto-workspace-operator --help

The CLI must run directly as the non-root workspace owner. Preview is read-only.
Create requires the exact preview fingerprint and --confirm, revalidates
immediately before a fixed non-force `git worktree add`, and never launches
Workmux, tmux, containers, dependencies, Pi, or agents. Cleanup is read-only and
is not executable through this CLI. Dedicated executor automation is deferred.";

#[derive(Debug, PartialEq, Eq)]
enum CommandKind {
    Preview,
    Create,
}

#[derive(Debug)]
struct ParsedArgs {
    kind: CommandKind,
    request: OperatorRequest,
    expected_fingerprint: Option<String>,
    confirmed: bool,
    json: bool,
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run_cli(args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_cli(args: Vec<OsString>) -> Result<u8, String> {
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "arguments must be valid UTF-8".to_owned())
        })
        .collect::<Result<_, _>>()?;
    if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h") {
        println!("{USAGE}");
        return Ok(0);
    }
    if args.len() == 1 && args[0] == "--version" {
        println!(
            "moto-dev-center {} (moto-workspace-operator)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(0);
    }
    let parsed = parse_args(&args)?;
    match parsed.kind {
        CommandKind::Preview => {
            let outcome = preview_workspace(&parsed.request);
            let ok = outcome.blockers.is_empty() && outcome.plan.is_some();
            if parsed.json {
                print_json(&outcome)?;
            } else {
                print_preview(&outcome);
            }
            Ok(if ok { 0 } else { 2 })
        }
        CommandKind::Create => {
            let outcome = create_workspace(&CreateRequest {
                request: parsed.request,
                expected_fingerprint: parsed.expected_fingerprint,
                confirmed: parsed.confirmed,
            });
            let code = match outcome.outcome {
                OperationOutcome::Succeeded => 0,
                OperationOutcome::Rejected => 2,
                OperationOutcome::Failed => 1,
                OperationOutcome::PartialFailure => 3,
            };
            if parsed.json {
                print_json(&outcome)?;
            } else {
                print_outcome(&outcome);
            }
            Ok(code)
        }
    }
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let Some(first) = args.first() else {
        return Err("missing command".to_owned());
    };
    let kind = match first.as_str() {
        "preview" => CommandKind::Preview,
        "create" => CommandKind::Create,
        other => return Err(format!("unknown command '{other}'")),
    };
    let mut project_path: Option<String> = None;
    let mut worktree_root: Option<String> = None;
    let mut base_branch: Option<String> = None;
    let mut new_branch: Option<String> = None;
    let mut extra_protected_branches = Vec::new();
    let mut expected_fingerprint: Option<String> = None;
    let mut confirmed = false;
    let mut json = false;

    let mut index = 1;
    while index < args.len() {
        let flag = args[index].as_str();
        let mut take_value = |name: &str| -> Result<String, String> {
            index += 1;
            args.get(index)
                .cloned()
                .ok_or_else(|| format!("{name} requires a value"))
        };
        match flag {
            "--project-path" => set_once(&mut project_path, "--project-path", take_value(flag)?)?,
            "--worktree-root" => {
                set_once(&mut worktree_root, "--worktree-root", take_value(flag)?)?
            }
            "--base-branch" => set_once(&mut base_branch, "--base-branch", take_value(flag)?)?,
            "--new-branch" => set_once(&mut new_branch, "--new-branch", take_value(flag)?)?,
            "--protected-branch" => extra_protected_branches.push(take_value(flag)?),
            "--expected-fingerprint" => {
                if kind != CommandKind::Create {
                    return Err("--expected-fingerprint is only valid with create".to_owned());
                }
                set_once(
                    &mut expected_fingerprint,
                    "--expected-fingerprint",
                    take_value(flag)?,
                )?;
            }
            "--confirm" => {
                if kind != CommandKind::Create {
                    return Err("--confirm is only valid with create".to_owned());
                }
                if confirmed {
                    return Err("--confirm was supplied more than once".to_owned());
                }
                confirmed = true;
            }
            "--json" => {
                if json {
                    return Err("--json was supplied more than once".to_owned());
                }
                json = true;
            }
            "--" | "-" => return Err("positional arguments and '--' are not supported".to_owned()),
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            other => return Err(format!("unexpected positional argument '{other}'")),
        }
        index += 1;
    }

    let project_path = project_path.ok_or_else(|| "missing --project-path".to_owned())?;
    let worktree_root = worktree_root.ok_or_else(|| "missing --worktree-root".to_owned())?;
    let base_branch = base_branch.ok_or_else(|| "missing --base-branch".to_owned())?;
    let new_branch = new_branch.ok_or_else(|| "missing --new-branch".to_owned())?;
    Ok(ParsedArgs {
        kind,
        request: OperatorRequest {
            project_path,
            worktree_root,
            base_branch,
            new_branch,
            extra_protected_branches,
        },
        expected_fingerprint,
        confirmed,
        json,
    })
}

fn set_once(slot: &mut Option<String>, name: &str, value: String) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{name} was supplied more than once"));
    }
    if value.is_empty() {
        return Err(format!("{name} requires a non-empty value"));
    }
    if value.starts_with("--") {
        return Err(format!("{name} requires a value"));
    }
    *slot = Some(value);
    Ok(())
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("failed to serialize structured outcome: {error}"))?;
    println!("{text}");
    Ok(())
}

fn print_plan(plan: &OperatorPlan) {
    println!("action: create_workspace");
    println!("project_path: {}", plan.project_path);
    println!("worktree_root: {}", plan.worktree_root);
    println!("worktree_path: {}", plan.worktree_path);
    println!("base_branch: {}", plan.base_branch);
    println!("base_commit: {}", plan.base_commit);
    println!("new_branch: {}", plan.new_branch);
    println!("protected_branches: {}", plan.protected_branches.join(", "));
    println!("fingerprint: {}", plan.fingerprint);
}

fn print_blockers(blockers: &[moto_dev_center_core::operations::Blocker]) {
    for blocker in blockers {
        println!("blocker: {}", blocker.code.as_str());
        println!("  {}", blocker.message);
    }
}

fn print_preview(outcome: &PreviewOutcome) {
    if let Some(plan) = &outcome.plan {
        print_plan(plan);
        println!();
        println!(
            "Read-only preview complete. To create manually, run `create` with the exact fingerprint above and --confirm; creation revalidates immediately before fixed non-force Git worktree add."
        );
    } else {
        println!("outcome: rejected");
    }
    if !outcome.blockers.is_empty() {
        print_blockers(&outcome.blockers);
    }
}

fn print_outcome(outcome: &OperatorOutcome) {
    println!("action: create_workspace");
    println!("outcome: {}", outcome.outcome.as_str());
    if let Some(plan) = &outcome.plan {
        print_plan(plan);
    }
    println!("message: {}", outcome.message);
    if let Some(guidance) = &outcome.recovery_guidance {
        println!("recovery_guidance: {guidance}");
    }
    if !outcome.blockers.is_empty() {
        print_blockers(&outcome.blockers);
    }
}
