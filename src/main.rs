use clap::{Args as ClapArgs, CommandFactory, FromArgMatches, Parser, Subcommand};
use rhizome::capabilities::{from_clap, format_capabilities};
use rhizome::completions::{CompletionShell, generate_completions};
use rhizome::output::{Envelope, ErrorCode, OutputArgs, OutputMode, emit_failure};
use rhizome::ui::{Style, DiagnosticLevel, diagnostic};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const WORKSPACE_ROOT: &str = "/workspace";
const FAILED_CONCLUSIONS: &[&str] = &["failure", "timed_out", "startup_failure", "action_required"];

#[derive(Parser, Debug)]
#[command(
    name = "gh-ops",
    version,
    about = "Fast GitHub CLI companion for multi-repo CI assessment, PR triage, and safe PR shipping."
)]
struct Cli {
    #[command(flatten)]
    output: OutputArgs,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Assess multiple GitHub repos (local /workspace and remote) for failed CI runs, open PRs, and dirty worktrees.
    Assess(AssessArgs),
    /// Parallel open-PR, review-decision, and check-rollup assessment across multiple repos.
    PrAssess(PrAssessArgs),
    /// Parallel local git & remote hygiene audit across /workspace/<owner>/<repo>/<branch>.
    GitAudit(GitAuditArgs),
    /// Parallel fetch & fast-forward pull across /workspace/<owner>/<repo>/<branch> (and optional --clone).
    Sync(SyncArgs),
    /// Bundle PR metadata, failing checks, and review comments in one call.
    PrTriage(PrTriageArgs),
    /// Safely ship a PR: wait for checks (optional) and merge with rebase only.
    PrShip(PrShipArgs),
    /// Check local `gh` CLI and authentication status.
    Doctor,
    /// Generate shell completions.
    Completions { shell: CompletionShell },
    /// Emit machine-readable capability manifest.
    Capabilities,
}

#[derive(ClapArgs, Debug)]
struct AssessArgs {
    /// Explicit owner/repo slugs to assess.
    repos: Vec<String>,

    /// Filter local repos by owner, or list remote repos for this owner (repeatable).
    #[arg(short, long = "owner")]
    owners: Vec<String>,

    /// Glob pattern to filter owner/repo (e.g. 'RogerNavelsaker/grove-*').
    #[arg(short, long = "pattern")]
    patterns: Vec<String>,

    /// Discover repos remotely via `gh repo list` for --owner (or current gh user if --owner is omitted).
    #[arg(long)]
    remote: bool,

    /// Discover repos locally under /workspace/<owner>/<repo>/<branch> (default when no repos/--remote given).
    #[arg(long)]
    local: bool,

    /// Only show repositories with failed CI runs.
    #[arg(short, long)]
    failed_only: bool,

    /// Number of recent CI runs to inspect per repo.
    #[arg(short = 'n', long, default_value_t = 5)]
    limit: usize,

    /// Only inspect CI runs on this branch.
    #[arg(short, long)]
    branch: Option<String>,

    /// Only inspect CI runs on each repo's default branch.
    #[arg(short, long)]
    default_branch: bool,

    /// Also list open pull requests.
    #[arg(long)]
    prs: bool,

    /// Also check local worktrees for uncommitted changes.
    #[arg(long)]
    git: bool,

    /// Enable --prs and --git.
    #[arg(long)]
    all: bool,

    /// Fetch tail of failed job logs for failed runs.
    #[arg(short, long)]
    logs: bool,

    /// Max failed log lines to show per run.
    #[arg(long, default_value_t = 20)]
    log_lines: usize,

    /// Parallel worker threads.
    #[arg(short, long, default_value_t = 12)]
    jobs: usize,


    /// Disable ANSI colors.
    #[arg(long)]
    no_color: bool,
}

#[derive(ClapArgs, Debug)]
struct PrAssessArgs {
    /// Explicit owner/repo slugs to assess.
    repos: Vec<String>,
    /// Filter local repos by owner, or list remote repos for this owner (repeatable).
    #[arg(short, long = "owner")]
    owners: Vec<String>,
    /// Glob pattern to filter owner/repo.
    #[arg(short, long = "pattern")]
    patterns: Vec<String>,
    /// Discover repos remotely via `gh repo list`.
    #[arg(long)]
    remote: bool,
    /// Only show repos that have open PRs.
    #[arg(long)]
    open_only: bool,
    /// Parallel worker threads.
    #[arg(short, long, default_value_t = 12)]
    jobs: usize,
    /// Disable ANSI colors.
    #[arg(long)]
    no_color: bool,
}

#[derive(ClapArgs, Debug)]
struct GitAuditArgs {
    /// Filter local repos by owner (repeatable).
    #[arg(short, long = "owner")]
    owners: Vec<String>,
    /// Glob pattern to filter owner/repo.
    #[arg(short, long = "pattern")]
    patterns: Vec<String>,
    /// Only show repos with issues (dirty, ahead/behind, or upstream mismatch).
    #[arg(long)]
    issues_only: bool,
    /// Parallel worker threads.
    #[arg(short, long, default_value_t = 12)]
    jobs: usize,
    /// Disable ANSI colors.
    #[arg(long)]
    no_color: bool,
}

#[derive(ClapArgs, Debug)]
struct SyncArgs {
    /// Filter repos by owner (repeatable; required for --clone if not authenticated).
    #[arg(short, long = "owner")]
    owners: Vec<String>,
    /// Glob pattern to filter owner/repo.
    #[arg(short, long = "pattern")]
    patterns: Vec<String>,
    /// Also clone missing remote repos into /workspace/<owner>/<repo>/<default-branch>.
    #[arg(long)]
    clone: bool,
    /// Show what would be synced/cloned without modifying anything.
    #[arg(long)]
    dry_run: bool,
    /// Parallel worker threads.
    #[arg(short, long, default_value_t = 12)]
    jobs: usize,
    /// Disable ANSI colors.
    #[arg(long)]
    no_color: bool,
}

#[derive(ClapArgs, Debug)]
struct PrTriageArgs {
    /// Repository slug (owner/repo).
    repo: String,
    /// Pull request number.
    pr: u64,
}

#[derive(ClapArgs, Debug)]
struct PrShipArgs {
    /// Repository slug (owner/repo).
    repo: String,
    /// Pull request number.
    pr: u64,
    /// Merge strategy: rebase only (defaults to rebase).
    #[arg(long, default_value = "rebase")]
    strategy: String,
    /// Wait for checks to finish before merging.
    #[arg(long)]
    watch: bool,
    /// Delete branch after merge.
    #[arg(long)]
    delete_branch: bool,
}

fn emit_ok<T: Serialize>(output: &OutputArgs, data: T) {
    if !output.quiet {
        println!("{}", Envelope::success(data).serialize(output.resolve()).unwrap());
    }
}

fn fail_msg(msg: &str, output: &OutputArgs) -> ExitCode {
    let mode = output.resolve();
    if mode != OutputMode::Table {
        let _ = emit_failure(mode, ErrorCode::CommandFailed, msg, output.quiet);
    } else if !output.quiet {
        eprintln!("{}", diagnostic(DiagnosticLevel::Error, msg, Style::for_stderr()));
    }
    ExitCode::from(1)
}

fn build_thread_pool(jobs: usize, output: &OutputArgs) -> Result<rayon::ThreadPool, ExitCode> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.max(1))
        .build()
        .map_err(|e| fail_msg(&format!("failed to create thread pool: {e}"), output))
}

fn is_valid_repo_slug(repo: &str) -> bool {
    if repo.contains('?') || repo.contains('#') || repo.contains("..") {
        return false;
    }
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    !owner.is_empty() && !name.is_empty() && !name.contains('/')
}

#[derive(Debug, Clone, Default)]
struct RepoTarget {
    slug: String,
    local_paths: Vec<PathBuf>,
    default_branch: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct WorkflowRun {
    database_id: Option<u64>,
    name: Option<String>,
    workflow_name: Option<String>,
    head_branch: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    created_at: Option<String>,
    url: Option<String>,
    event: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    log_tail: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    number: u64,
    title: String,
    head_ref_name: String,
    is_draft: bool,
    url: String,
}

#[derive(Debug, Serialize)]
struct RepoAssessment {
    repo: String,
    local_paths: Vec<String>,
    runs: Vec<WorkflowRun>,
    failed_runs: Vec<WorkflowRun>,
    prs: Vec<PullRequest>,
    local_dirty: Vec<String>,
    errors: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhRepoItem {
    name_with_owner: Option<String>,
    default_branch_ref: Option<BranchRef>,
}

#[derive(Debug, Deserialize)]
struct BranchRef {
    name: Option<String>,
}

fn run_cmd(program: &str, args: &[&str], cwd: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

fn parse_github_slug(remote_url: &str) -> Option<String> {
    let url = remote_url.trim().trim_end_matches(".git");
    let idx = url.find("github.com")?;
    let rest = &url[idx + "github.com".len()..];
    let rest = rest.trim_start_matches([':', '/']);
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner.is_empty() || repo.is_empty() {
        None
    } else {
        Some(format!("{owner}/{repo}"))
    }
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=p.len() {
        for j in 1..=t.len() {
            dp[i][j] = match p[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && c == t[j - 1],
            };
        }
    }
    dp[p.len()][t.len()]
}

fn matches_patterns(slug: &str, patterns: &[String]) -> bool {
    patterns.is_empty() || patterns.iter().any(|p| glob_match(p, slug))
}

fn collect_worktrees(dir: &Path, out: &mut Vec<PathBuf>) {
    if dir.join(".git").exists() {
        out.push(dir.to_path_buf());
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            collect_worktrees(&path, out);
        }
    }
}

fn discover_local_repos(owners: &[String], patterns: &[String]) -> BTreeMap<String, RepoTarget> {
    discover_local_repos_in(Path::new(WORKSPACE_ROOT), owners, patterns)
}

fn discover_local_repos_in(root: &Path, owners: &[String], patterns: &[String]) -> BTreeMap<String, RepoTarget> {
    let mut repos: BTreeMap<String, RepoTarget> = BTreeMap::new();
    let Ok(owner_entries) = fs::read_dir(root) else {
        return repos;
    };

    for owner_entry in owner_entries.flatten() {
        let owner_path = owner_entry.path();
        let owner_name = owner_entry.file_name().to_string_lossy().into_owned();
        if !owner_path.is_dir() || owner_name.starts_with('.') {
            continue;
        }
        if !owners.is_empty() && !owners.iter().any(|o| o == &owner_name) {
            continue;
        }
        let Ok(repo_entries) = fs::read_dir(&owner_path) else {
            continue;
        };
        for repo_entry in repo_entries.flatten() {
            let repo_path = repo_entry.path();
            let repo_name = repo_entry.file_name().to_string_lossy().into_owned();
            if !repo_path.is_dir() || repo_name.starts_with('.') {
                continue;
            }

            let mut candidates = Vec::new();
            collect_worktrees(&repo_path, &mut candidates);

            for cand in candidates {
                if !cand.join(".git").exists() {
                    continue;
                }
                let slug = run_cmd("git", &["remote", "get-url", "origin"], Some(&cand))
                    .ok()
                    .and_then(|u| parse_github_slug(&u))
                    .unwrap_or_else(|| format!("{owner_name}/{repo_name}"));

                if !matches_patterns(&slug, patterns) {
                    continue;
                }
                let target = repos.entry(slug.clone()).or_insert_with(|| RepoTarget {
                    slug,
                    local_paths: Vec::new(),
                    default_branch: None,
                });
                if !target.local_paths.contains(&cand) {
                    target.local_paths.push(cand);
                }
            }
        }
    }
    repos
}

fn discover_remote_repos(owners: &[String], patterns: &[String], output: &OutputArgs) -> BTreeMap<String, RepoTarget> {
    let mut repos: BTreeMap<String, RepoTarget> = BTreeMap::new();
    let warn_stderr = output.resolve() == OutputMode::Table && !output.quiet;
    for owner in owners {
        let out = match run_cmd(
            "gh",
            &[
                "repo",
                "list",
                owner,
                "--limit",
                "200",
                "--no-archived",
                "--json",
                "nameWithOwner,defaultBranchRef",
            ],
            None,
        ) {
            Ok(o) => o,
            Err(e) => {
                if warn_stderr {
                    eprintln!(
                        "{}",
                        diagnostic(
                            DiagnosticLevel::Warning,
                            &format!("failed to list remote repos for {owner}: {e}"),
                            Style::for_stderr()
                        )
                    );
                }
                continue;
            }
        };
        let items: Vec<GhRepoItem> = match serde_json::from_str(&out) {
            Ok(v) => v,
            Err(e) => {
                if warn_stderr {
                    eprintln!(
                        "{}",
                        diagnostic(
                            DiagnosticLevel::Warning,
                            &format!("failed to parse remote repos for {owner}: {e}"),
                            Style::for_stderr()
                        )
                    );
                }
                continue;
            }
        };
        if items.len() >= 200 && warn_stderr {
            eprintln!(
                "{}",
                diagnostic(
                    DiagnosticLevel::Warning,
                    &format!("remote repo list for {owner} reached --limit 200; results may be truncated"),
                    Style::for_stderr()
                )
            );
        }
        for item in items {
            let Some(slug) = item.name_with_owner else {
                continue;
            };
            if !matches_patterns(&slug, patterns) {
                continue;
            }
            let default_branch = item.default_branch_ref.and_then(|b| b.name);
            repos.insert(
                slug.clone(),
                RepoTarget {
                    slug,
                    local_paths: Vec::new(),
                    default_branch,
                },
            );
        }
    }
    repos
}

fn get_failed_log_tail(slug: &str, run_id: u64, tail_lines: usize) -> String {
    let id_str = run_id.to_string();
    match run_cmd("gh", &["run", "view", &id_str, "-R", slug, "--log-failed"], None) {
        Ok(out) => {
            let lines: Vec<&str> = out.lines().filter(|l| !l.trim().is_empty()).collect();
            let err_lines: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|l| {
                    let lower = l.to_lowercase();
                    l.contains("##[error]") || lower.contains("error:") || lower.contains("fatal:")
                })
                .collect();
            let selected = if !err_lines.is_empty() {
                err_lines
            } else {
                lines
            };
            if selected.len() > tail_lines {
                let mut res = vec!["..."];
                res.extend_from_slice(&selected[selected.len() - tail_lines..]);
                res.join("\n")
            } else {
                selected.join("\n")
            }
        }
        Err(e) => format!("(failed to fetch logs: {e})"),
    }
}

fn assess_repo(target: &RepoTarget, args: &AssessArgs) -> RepoAssessment {
    let check_prs = args.prs || args.all;
    let check_git = args.git || args.all;

    let mut result = RepoAssessment {
        repo: target.slug.clone(),
        local_paths: target
            .local_paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        runs: Vec::new(),
        failed_runs: Vec::new(),
        prs: Vec::new(),
        local_dirty: Vec::new(),
        errors: Vec::new(),
    };

    let mut target_branch = args.branch.clone();
    if args.default_branch && target_branch.is_none() {
        if let Some(ref db) = target.default_branch {
            target_branch = Some(db.clone());
        } else if let Ok(out) = run_cmd(
            "gh",
            &[
                "repo",
                "view",
                &target.slug,
                "--json",
                "defaultBranchRef",
                "-q",
                ".defaultBranchRef.name",
            ],
            None,
        ) {
            let trimmed = out.trim();
            if !trimmed.is_empty() {
                target_branch = Some(trimmed.to_string());
            }
        }
    }

    let limit_str = args.limit.to_string();
    let mut run_args = vec![
        "run",
        "list",
        "-R",
        &target.slug,
        "--limit",
        &limit_str,
        "--json",
        "databaseId,name,workflowName,headBranch,status,conclusion,createdAt,url,event",
    ];
    if let Some(ref br) = target_branch {
        run_args.push("--branch");
        run_args.push(br);
    }

    match run_cmd("gh", &run_args, None) {
        Ok(out) => match serde_json::from_str::<Vec<WorkflowRun>>(&out) {
            Ok(runs) => {
                let mut failed: Vec<WorkflowRun> = runs
                    .iter()
                    .filter(|r| {
                        r.conclusion
                            .as_deref()
                            .map(|c| FAILED_CONCLUSIONS.contains(&c.to_lowercase().as_str()))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect();

                if args.logs {
                    for r in failed.iter_mut().take(3) {
                        if let Some(id) = r.database_id {
                            r.log_tail = Some(get_failed_log_tail(&target.slug, id, args.log_lines));
                        }
                    }
                }
                result.runs = runs;
                result.failed_runs = failed;
            }
            Err(e) => result.errors.push(format!("runs json: {e}")),
        },
        Err(e) => result.errors.push(format!("runs: {e}")),
    }

    if check_prs {
        match run_cmd(
            "gh",
            &[
                "pr",
                "list",
                "-R",
                &target.slug,
                "--state",
                "open",
                "--limit",
                "20",
                "--json",
                "number,title,headRefName,isDraft,url",
            ],
            None,
        ) {
            Ok(out) => match serde_json::from_str::<Vec<PullRequest>>(&out) {
                Ok(prs) => result.prs = prs,
                Err(e) => result.errors.push(format!("prs json: {e}")),
            },
            Err(e) => result.errors.push(format!("prs: {e}")),
        }
    }

    if check_git {
        for path in &target.local_paths {
            if let Ok(out) = run_cmd("git", &["status", "--porcelain"], Some(path))
                && !out.trim().is_empty() {
                result.local_dirty.push(path.to_string_lossy().into_owned());
            }
        }
    }

    result
}

struct Colors(Style);

impl Colors {
    fn new(no_color: bool) -> Self {
        Self(if no_color || env::var_os("NO_COLOR").is_some() { Style::new(false, true) } else { Style::for_stdout() })
    }
    fn red(&self, s: &str) -> String { self.0.err(s) }
    fn green(&self, s: &str) -> String { self.0.ok(s) }
    fn yellow(&self, s: &str) -> String { self.0.warn(s) }
    fn cyan(&self, s: &str) -> String { self.0.info(s) }
    fn dim(&self, s: &str) -> String { self.0.dim(s) }
    fn bold(&self, s: &str) -> String { self.0.heading(s) }
}

fn print_report(results: &[RepoAssessment], failed_only: bool, c: &Colors) {
    let total = results.len();
    let repos_with_failures = results.iter().filter(|r| !r.failed_runs.is_empty()).count();
    let repos_with_errors = results.iter().filter(|r| !r.errors.is_empty()).count();

    for r in results {
        if failed_only && r.failed_runs.is_empty() {
            continue;
        }

        let badge = if !r.failed_runs.is_empty() {
            c.red("FAIL")
        } else if !r.errors.is_empty() {
            c.yellow("ERR ")
        } else if !r.runs.is_empty() {
            c.green("OK  ")
        } else {
            c.dim("NONE")
        };

        let mut extras = Vec::new();
        if !r.failed_runs.is_empty() {
            extras.push(c.red(&format!("{} failed", r.failed_runs.len())));
        } else if !r.runs.is_empty() {
            extras.push(c.green(&format!("{} runs ok", r.runs.len())));
        }
        if !r.prs.is_empty() {
            extras.push(c.cyan(&format!("{} open PRs", r.prs.len())));
        }
        if !r.local_dirty.is_empty() {
            extras.push(c.yellow(&format!("{} dirty local", r.local_dirty.len())));
        }
        if !r.errors.is_empty() {
            extras.push(c.yellow("error"));
        }

        let summary = if extras.is_empty() {
            c.dim("no recent runs")
        } else {
            extras.join(", ")
        };
        println!("[{badge}] {}  ({summary})", c.bold(&r.repo));

        for run in &r.failed_runs {
            let wf = run
                .workflow_name
                .as_deref()
                .or(run.name.as_deref())
                .unwrap_or("workflow");
            let br = run.head_branch.as_deref().unwrap_or("?");
            let concl = run.conclusion.as_deref().unwrap_or("failure");
            let created = run.created_at.as_deref().unwrap_or("").get(..10).unwrap_or("");
            let url = run.url.as_deref().unwrap_or("");
            println!(
                "       {} {wf} [{br}] ({concl}, {created}) {}",
                c.red("✗"),
                c.dim(url)
            );
            if let Some(ref tail) = run.log_tail {
                for line in tail.lines() {
                    println!("         {}", c.dim(line));
                }
            }
        }

        for pr in &r.prs {
            let draft = if pr.is_draft { " [draft]" } else { "" };
            println!(
                "       {} #{} {}{} ({})",
                c.cyan("PR"),
                pr.number,
                pr.title,
                draft,
                pr.head_ref_name
            );
        }

        for path in &r.local_dirty {
            println!("       {} {path}", c.yellow("dirty"));
        }

        for err in &r.errors {
            println!("       {} {err}", c.yellow("!"));
        }
    }

    println!();
    println!(
        "Assessed {total} repos: {} with failed CI, {} with errors.",
        c.red(&repos_with_failures.to_string()),
        c.yellow(&repos_with_errors.to_string())
    );
}

fn cmd_assess(args: AssessArgs, output: &OutputArgs) -> ExitCode {
    let mut targets: BTreeMap<String, RepoTarget> = BTreeMap::new();

    for slug in &args.repos {
        targets.insert(
            slug.clone(),
            RepoTarget {
                slug: slug.clone(),
                local_paths: Vec::new(),
                default_branch: None,
            },
        );
    }

    let use_local = args.local || (args.repos.is_empty() && !args.remote);
    if use_local {
        for (slug, t) in discover_local_repos(&args.owners, &args.patterns) {
            targets
                .entry(slug)
                .and_modify(|existing| existing.local_paths.extend(t.local_paths.clone()))
                .or_insert(t);
        }
    }

    if args.remote {
        let owners = if args.owners.is_empty() {
            match run_cmd("gh", &["api", "user", "-q", ".login"], None) {
                Ok(u) if !u.trim().is_empty() => vec![u.trim().to_string()],
                _ => {
                    return fail_msg("--remote requires --owner or an authenticated `gh` user", output);
                }
            }
        } else {
            args.owners.clone()
        };

        for (slug, t) in discover_remote_repos(&owners, &args.patterns, output) {
            targets
                .entry(slug)
                .and_modify(|existing| existing.default_branch = t.default_branch.clone())
                .or_insert(t);
        }
    }

    if targets.is_empty() {
        return fail_msg("No repositories matched.", output);
    }

    let pool = match build_thread_pool(args.jobs, output) {
        Ok(p) => p,
        Err(code) => return code,
    };

    let target_list: Vec<RepoTarget> = targets.into_values().collect();
    let results: Vec<RepoAssessment> = pool.install(|| {
        target_list
            .par_iter()
            .map(|t| assess_repo(t, &args))
            .collect()
    });

    if output.resolve() != OutputMode::Table {
        let out_results: Vec<&RepoAssessment> = if args.failed_only {
            results.iter().filter(|r| !r.failed_runs.is_empty()).collect()
        } else {
            results.iter().collect()
        };
        emit_ok(output, &out_results);
    } else {
        print_report(&results, args.failed_only, &Colors::new(args.no_color));
    }

    if results.iter().any(|r| !r.failed_runs.is_empty()) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_pr_triage(args: PrTriageArgs, output: &OutputArgs) -> ExitCode {
    if !is_valid_repo_slug(&args.repo) {
        return fail_msg(&format!("invalid repository slug '{}' (expected owner/repo)", args.repo), output);
    }
    let pr_str = args.pr.to_string();
    let pr_json = run_cmd(
        "gh",
        &[
            "pr",
            "view",
            &pr_str,
            "-R",
            &args.repo,
            "--json",
            "number,title,state,isDraft,mergeable,reviewDecision,headRefName,baseRefName,url,statusCheckRollup",
        ],
        None,
    );
    let comments_json = run_cmd(
        "gh",
        &["api", &format!("repos/{}/pulls/{}/comments", args.repo, args.pr)],
        None,
    );

    match (pr_json, comments_json) {
        (Ok(pr_raw), Ok(comments_raw)) => {
            let pr_val: serde_json::Value = serde_json::from_str(&pr_raw).unwrap_or(serde_json::Value::Null);
            let comments_val: serde_json::Value = serde_json::from_str(&comments_raw).unwrap_or(serde_json::Value::Array(vec![]));
            if output.resolve() != OutputMode::Table {
                let bundle = serde_json::json!({
                    "pr": pr_val,
                    "review_comments": comments_val,
                });
                emit_ok(output, &bundle);
            } else {
                println!(
                    "PR #{} [{}]: {}",
                    pr_val["number"],
                    pr_val["state"].as_str().unwrap_or("?"),
                    pr_val["title"].as_str().unwrap_or("")
                );
                println!("URL: {}", pr_val["url"].as_str().unwrap_or(""));
                println!("Mergeable: {} | Review: {}", pr_val["mergeable"].as_str().unwrap_or("?"), pr_val["reviewDecision"].as_str().unwrap_or("NONE"));
                if let Some(arr) = comments_val.as_array() {
                    println!("Review comments: {}", arr.len());
                    for c in arr.iter().take(10) {
                        println!(
                            "  - {}:{} {}",
                            c["path"].as_str().unwrap_or("?"),
                            c["line"],
                            c["body"].as_str().unwrap_or("").lines().next().unwrap_or("")
                        );
                    }
                }
            }
            ExitCode::SUCCESS
        }
        (Err(e), _) | (_, Err(e)) => fail_msg(&e, output),
    }
}

fn cmd_pr_ship(args: PrShipArgs, output: &OutputArgs) -> ExitCode {
    let pr_str = args.pr.to_string();
    if args.strategy != "rebase" {
        return fail_msg(
            &format!("unsupported merge strategy '{}' (only 'rebase' is allowed)", args.strategy),
            output,
        );
    }

    let head_oid = match run_cmd(
        "gh",
        &["pr", "view", &pr_str, "-R", &args.repo, "--json", "headRefOid", "-q", ".headRefOid"],
        None,
    ) {
        Ok(oid) => {
            let trimmed = oid.trim().to_string();
            if trimmed.is_empty() {
                return fail_msg("failed to resolve headRefOid for PR", output);
            }
            trimmed
        }
        Err(e) => {
            return fail_msg(&format!("error fetching PR headRefOid: {e}"), output);
        }
    };

    if args.watch && let Err(e) = run_cmd("gh", &["pr", "checks", &pr_str, "-R", &args.repo, "--watch"], None) {
        return fail_msg(&format!("error waiting for checks: {e}"), output);
    }

    let mut merge_args = vec![
        "pr",
        "merge",
        &pr_str,
        "-R",
        &args.repo,
        "--rebase",
        "--match-head-commit",
        &head_oid,
    ];
    if args.delete_branch {
        merge_args.push("--delete-branch");
    }
    match run_cmd("gh", &merge_args, None) {
        Ok(out) => {
            let mode = output.resolve();
            if mode != OutputMode::Table {
                emit_ok(
                    output,
                    serde_json::json!({
                        "repo": args.repo,
                        "pr": args.pr,
                        "strategy": "rebase",
                        "headRefOid": head_oid,
                        "merged": true,
                        "output": out.trim(),
                    }),
                );
            } else if !output.quiet && !out.trim().is_empty() {
                println!("{}", out.trim());
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail_msg(&format!("error merging PR: {e}"), output),
    }
}

fn cmd_pr_assess(args: PrAssessArgs, output: &OutputArgs) -> ExitCode {
    let mut targets: BTreeMap<String, RepoTarget> = BTreeMap::new();
    for slug in &args.repos {
        targets.insert(slug.clone(), RepoTarget { slug: slug.clone(), ..Default::default() });
    }
    if args.repos.is_empty() && !args.remote {
        for (slug, t) in discover_local_repos(&args.owners, &args.patterns) {
            targets.insert(slug, t);
        }
    }
    if args.remote {
        let owners = if args.owners.is_empty() {
            match run_cmd("gh", &["api", "user", "-q", ".login"], None) {
                Ok(u) if !u.trim().is_empty() => vec![u.trim().to_string()],
                _ => {
                    return fail_msg("--remote requires --owner or an authenticated `gh` user", output);
                }
            }
        } else {
            args.owners.clone()
        };
        for (slug, t) in discover_remote_repos(&owners, &args.patterns, output) {
            targets.entry(slug).or_insert(t);
        }
    }
    if targets.is_empty() {
        return fail_msg("No repositories matched.", output);
    }

    let pool = match build_thread_pool(args.jobs, output) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let list: Vec<RepoTarget> = targets.into_values().collect();
    let results: Vec<serde_json::Value> = pool.install(|| {
        list.par_iter()
            .map(|t| {
                let out = run_cmd(
                    "gh",
                    &[
                        "pr", "list", "-R", &t.slug, "--state", "open", "--limit", "20", "--json",
                        "number,title,headRefName,isDraft,mergeable,reviewDecision,statusCheckRollup,url",
                    ],
                    None,
                );
                match out {
                    Ok(raw) => {
                        let prs: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::json!([]));
                        serde_json::json!({ "repo": t.slug, "prs": prs, "error": null })
                    }
                    Err(e) => serde_json::json!({ "repo": t.slug, "prs": [], "error": e }),
                }
            })
            .collect()
    });

    if output.resolve() != OutputMode::Table {
        let filtered: Vec<&serde_json::Value> = if args.open_only {
            results.iter().filter(|r| !r["prs"].as_array().map(|a| a.is_empty()).unwrap_or(true)).collect()
        } else {
            results.iter().collect()
        };
        emit_ok(output, &filtered);
    } else {
        let c = Colors::new(args.no_color);
        for r in &results {
            let prs = r["prs"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
            if args.open_only && prs.is_empty() {
                continue;
            }
            let repo = r["repo"].as_str().unwrap_or("");
            if let Some(err) = r["error"].as_str() {
                println!("[{}] {}  ({})", c.yellow("ERR "), c.bold(repo), err);
                continue;
            }
            if prs.is_empty() {
                println!("[{}] {}", c.dim("NONE"), c.bold(repo));
                continue;
            }
            println!("[{}] {}  ({} open)", c.cyan("PRS "), c.bold(repo), prs.len());
            for pr in prs {
                let num = pr["number"].as_u64().unwrap_or(0);
                let title = pr["title"].as_str().unwrap_or("");
                let mergeable = pr["mergeable"].as_str().unwrap_or("?");
                let review = pr["reviewDecision"].as_str().unwrap_or("NONE");
                let draft = if pr["isDraft"].as_bool().unwrap_or(false) { " [draft]" } else { "" };
                println!("       #{} {}{} [mergeable={}, review={}]", num, title, draft, mergeable, review);
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_git_audit(args: GitAuditArgs, output: &OutputArgs) -> ExitCode {
    let targets = discover_local_repos(&args.owners, &args.patterns);
    if targets.is_empty() {
        return fail_msg("No local repositories matched.", output);
    }

    let pool = match build_thread_pool(args.jobs, output) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let list: Vec<RepoTarget> = targets.into_values().collect();
    let results: Vec<serde_json::Value> = pool.install(|| {
        list.par_iter()
            .map(|t| {
                let mut worktrees = Vec::new();
                for path in &t.local_paths {
                    let (dirty, status_error) = match run_cmd("git", &["status", "--porcelain"], Some(path)) {
                        Ok(o) => (!o.trim().is_empty(), None),
                        Err(e) => (false, Some(e)),
                    };
                    let ahead_behind = run_cmd("git", &["rev-list", "--left-right", "--count", "HEAD...@{u}"], Some(path))
                        .ok()
                        .map(|o| o.trim().to_string());
                    let upstream_url = run_cmd("git", &["remote", "get-url", "upstream"], Some(path)).ok().map(|s| s.trim().to_string());
                    let origin_url = run_cmd("git", &["remote", "get-url", "origin"], Some(path)).ok().map(|s| s.trim().to_string());
                    let upstream_mismatch = match (&origin_url, &upstream_url) {
                        (Some(o), Some(u)) => parse_github_slug(o) != parse_github_slug(u),
                        _ => false,
                    };
                    worktrees.push(serde_json::json!({
                        "path": path.to_string_lossy(),
                        "dirty": dirty,
                        "status_error": status_error,
                        "ahead_behind": ahead_behind,
                        "upstream_mismatch": upstream_mismatch,
                    }));
                }
                let has_issue = worktrees.iter().any(|w| {
                    w["dirty"].as_bool().unwrap_or(false)
                        || w["status_error"].as_str().is_some()
                        || w["upstream_mismatch"].as_bool().unwrap_or(false)
                        || w["ahead_behind"].as_str().map(|s| s != "0\t0").unwrap_or(false)
                });
                serde_json::json!({ "repo": t.slug, "has_issue": has_issue, "worktrees": worktrees })
            })
            .collect()
    });

    if output.resolve() != OutputMode::Table {
        let filtered: Vec<&serde_json::Value> = if args.issues_only {
            results.iter().filter(|r| r["has_issue"].as_bool().unwrap_or(false)).collect()
        } else {
            results.iter().collect()
        };
        emit_ok(output, &filtered);
    } else {
        let c = Colors::new(args.no_color);
        for r in &results {
            let has_issue = r["has_issue"].as_bool().unwrap_or(false);
            if args.issues_only && !has_issue {
                continue;
            }
            let repo = r["repo"].as_str().unwrap_or("");
            let badge = if has_issue { c.yellow("WARN") } else { c.green("OK  ") };
            println!("[{badge}] {}", c.bold(repo));
            if let Some(wts) = r["worktrees"].as_array() {
                for w in wts {
                    let mut flags = Vec::new();
                    if w["dirty"].as_bool().unwrap_or(false) { flags.push("dirty"); }
                    if w["upstream_mismatch"].as_bool().unwrap_or(false) { flags.push("upstream-mismatch"); }
                    if let Some(ab) = w["ahead_behind"].as_str() && ab != "0\t0" {
                        flags.push("ahead/behind");
                    }
                    if !flags.is_empty() {
                        println!("       {} [{}]", w["path"].as_str().unwrap_or(""), flags.join(", "));
                    }
                }
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_sync(args: SyncArgs, output: &OutputArgs) -> ExitCode {
    let mut targets = discover_local_repos(&args.owners, &args.patterns);
    let mut missing_remote: Vec<RepoTarget> = Vec::new();

    if args.clone {
        let owners = if args.owners.is_empty() {
            match run_cmd("gh", &["api", "user", "-q", ".login"], None) {
                Ok(u) if !u.trim().is_empty() => vec![u.trim().to_string()],
                _ => {
                    return fail_msg("--clone requires --owner or an authenticated `gh` user", output);
                }
            }
        } else {
            args.owners.clone()
        };
        for (slug, t) in discover_remote_repos(&owners, &args.patterns, output) {
            if !targets.contains_key(&slug) {
                missing_remote.push(t);
            } else if let Some(existing) = targets.get_mut(&slug) {
                existing.default_branch = t.default_branch;
            }
        }
    }

    if targets.is_empty() && missing_remote.is_empty() {
        return fail_msg("No repositories matched.", output);
    }

    let pool = match build_thread_pool(args.jobs, output) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let local_list: Vec<RepoTarget> = targets.into_values().collect();

    let mut results: Vec<serde_json::Value> = pool.install(|| {
        local_list
            .par_iter()
            .map(|t| {
                let mut wt_results = Vec::new();
                for path in &t.local_paths {
                    match run_cmd("git", &["status", "--porcelain"], Some(path)) {
                        Ok(o) if !o.trim().is_empty() => {
                            wt_results.push(serde_json::json!({ "path": path.to_string_lossy(), "status": "skipped-dirty" }));
                            continue;
                        }
                        Err(e) => {
                            wt_results.push(serde_json::json!({ "path": path.to_string_lossy(), "status": "status-error", "detail": e }));
                            continue;
                        }
                        Ok(_) => {}
                    }
                    if args.dry_run {
                        wt_results.push(serde_json::json!({ "path": path.to_string_lossy(), "status": "would-sync" }));
                        continue;
                    }
                    match run_cmd("git", &["pull", "--ff-only"], Some(path)) {
                        Ok(out) => {
                            let msg = out.lines().next().unwrap_or("ok").trim().to_string();
                            wt_results.push(serde_json::json!({ "path": path.to_string_lossy(), "status": "synced", "detail": msg }));
                        }
                        Err(e) => {
                            wt_results.push(serde_json::json!({ "path": path.to_string_lossy(), "status": "conflict-or-error", "detail": e }));
                        }
                    }
                }
                serde_json::json!({ "repo": t.slug, "worktrees": wt_results })
            })
            .collect()
    });

    if !missing_remote.is_empty() {
        let clone_results: Vec<serde_json::Value> = pool.install(|| {
            missing_remote
                .par_iter()
                .map(|t| {
                    let branch = t.default_branch.as_deref().unwrap_or("main");
                    let dest = Path::new(WORKSPACE_ROOT).join(&t.slug).join(branch);
                    if args.dry_run {
                        return serde_json::json!({
                            "repo": t.slug,
                            "worktrees": [{ "path": dest.to_string_lossy(), "status": "would-clone" }]
                        });
                    }
                    if let Some(parent) = dest.parent() {
                        if let Err(e) = fs::create_dir_all(parent) {
                            return serde_json::json!({
                                "repo": t.slug,
                                "worktrees": [{ "path": dest.to_string_lossy(), "status": "clone-error", "detail": e.to_string() }]
                            });
                        }
                    }
                    let url = format!("https://github.com/{}.git", t.slug);
                    let dest_str = dest.to_string_lossy().into_owned();
                    match run_cmd("git", &["clone", &url, &dest_str], None) {
                        Ok(_) => serde_json::json!({
                            "repo": t.slug,
                            "worktrees": [{ "path": dest_str, "status": "cloned" }]
                        }),
                        Err(e) => serde_json::json!({
                            "repo": t.slug,
                            "worktrees": [{ "path": dest_str, "status": "clone-error", "detail": e }]
                        }),
                    }
                })
                .collect()
        });
        results.extend(clone_results);
    }

    let has_errors = results.iter().any(|r| {
        r["worktrees"].as_array().map(|wts| {
            wts.iter().any(|w| matches!(w["status"].as_str(), Some("conflict-or-error" | "clone-error" | "status-error")))
        }).unwrap_or(false)
    });

    if output.resolve() != OutputMode::Table {
        if has_errors {
            let _ = emit_failure(
                output.resolve(),
                ErrorCode::CommandFailed,
                "one or more repositories failed to sync",
                output.quiet,
            );
        } else {
            emit_ok(output, &results);
        }
    } else {
        let c = Colors::new(args.no_color);
        for r in &results {
            let repo = r["repo"].as_str().unwrap_or("");
            println!("{}", c.bold(repo));
            if let Some(wts) = r["worktrees"].as_array() {
                for w in wts {
                    let st = w["status"].as_str().unwrap_or("?");
                    let p = w["path"].as_str().unwrap_or("");
                    let badge = match st {
                        "synced" | "cloned" => c.green(st),
                        "skipped-dirty" | "would-sync" | "would-clone" => c.yellow(st),
                        _ => c.red(st),
                    };
                    println!("  [{badge}] {p}");
                }
            }
        }
    }

    if has_errors { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn cmd_doctor(output: &OutputArgs) -> ExitCode {
    let gh_version = run_cmd("gh", &["--version"], None);
    let gh_auth = run_cmd("gh", &["auth", "status"], None);

    let gh_ok = gh_version.is_ok();
    let auth_ok = gh_auth.is_ok();
    let ok = gh_ok && auth_ok;

    let mode = output.resolve();
    if mode != OutputMode::Table {
        let data = serde_json::json!({
            "gh": {
                "ok": gh_ok,
                "version": gh_version.as_ref().ok().map(|s| s.lines().next().unwrap_or("").trim().to_string()),
                "error": gh_version.as_ref().err().cloned(),
            },
            "auth": {
                "ok": auth_ok,
                "error": gh_auth.as_ref().err().cloned(),
            },
        });
        if ok {
            emit_ok(output, data);
        } else {
            let msg = if !gh_ok {
                "gh CLI not available"
            } else {
                "gh auth status failed"
            };
            let _ = emit_failure(mode, ErrorCode::CommandFailed, msg, output.quiet);
        }
    } else if !output.quiet {
        match &gh_version {
            Ok(v) => println!("gh: {}", v.lines().next().unwrap_or("").trim()),
            Err(e) => eprintln!("gh: error: {e}"),
        }
        match &gh_auth {
            Ok(_) => println!("gh auth: ok"),
            Err(e) => eprintln!("gh auth: error: {e}"),
        }
    }

    if ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

fn main() -> ExitCode {
    let cmd = Cli::command()
        .mut_arg("format", |a| a.global(true))
        .mut_arg("robot", |a| a.global(true))
        .mut_arg("quiet", |a| a.global(true));
    let matches = match cmd.try_get_matches() {
        Ok(m) => m,
        Err(e) => {
            use clap::error::ErrorKind;
            if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                let _ = e.print();
                return ExitCode::SUCCESS;
            }
            let args: Vec<String> = env::args().collect();
            let wants_json = args.iter().any(|a| a == "--robot" || a == "--json")
                || args.windows(2).any(|w| w[0] == "--format" && w[1] != "table")
                || args.iter().any(|a| a.starts_with("--format=") && a != "--format=table");
            let quiet = args.iter().any(|a| a == "--quiet" || a == "-q");
            if wants_json {
                let _ = emit_failure(OutputMode::Json, ErrorCode::CommandFailed, &e.to_string(), quiet);
            } else if !quiet {
                let _ = e.print();
            }
            return ExitCode::from(2);
        }
    };
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(2);
        }
    };
    match cli.command {
        Commands::Assess(args) => cmd_assess(args, &cli.output),
        Commands::PrAssess(args) => cmd_pr_assess(args, &cli.output),
        Commands::GitAudit(args) => cmd_git_audit(args, &cli.output),
        Commands::Sync(args) => cmd_sync(args, &cli.output),
        Commands::PrTriage(args) => cmd_pr_triage(args, &cli.output),
        Commands::PrShip(args) => cmd_pr_ship(args, &cli.output),
        Commands::Doctor => cmd_doctor(&cli.output),
        Commands::Completions { shell } => {
            generate_completions(&mut Cli::command(), shell, &mut std::io::stdout());
            ExitCode::SUCCESS
        }
        Commands::Capabilities => {
            let manifest = from_clap("gh-ops", &Cli::command());
            println!("{}", format_capabilities(&manifest, cli.output.resolve()).unwrap());
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_local_repos_finds_slash_branch_worktrees() {
        let tmp = env::temp_dir().join(format!("gh-ops-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let wt = tmp.join("owner").join("repo").join("feat").join("x");
        fs::create_dir_all(wt.join(".git")).unwrap();
        // Dot-dirs should be skipped.
        let hidden = tmp.join("owner").join("repo").join(".hidden").join("y");
        fs::create_dir_all(hidden.join(".git")).unwrap();

        let repos = discover_local_repos_in(&tmp, &[], &[]);
        let target = repos.get("owner/repo").expect("owner/repo discovered");
        assert_eq!(target.local_paths, vec![wt]);
        let _ = fs::remove_dir_all(&tmp);
    }
}
