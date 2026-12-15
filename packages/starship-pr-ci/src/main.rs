// Async prompt backend: reads a cache and spawns a detached refresh, never blocking
// on the network.

use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Write, read_to_string, stdin};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use atomicwrites::{AllowOverwrite, AtomicFile};
use clap::{Parser, Subcommand, ValueEnum};
use nanoserde::{DeJson, DeJsonState, DeJsonTok, SerJson};

const TTL: Duration = Duration::from_secs(15);
const AWAITING_PUSH_TTL: Duration = Duration::from_secs(2);
const PUSH_GRACE: Duration = Duration::from_secs(30);
const PRUNE_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const PR_ICON: &str = "\u{f407}";
const QUEUED_PR_ICON: &str = "\u{f4db}";
const UNRESOLVED_ICON: &str = "\u{f41f}";
const CONFLICT_ICON: &str = "\u{f421}";

const CHECKS_JQ: &str = r#"
(. // []) | map({
  name: (.name // .context),
  url: (.detailsUrl // .targetUrl),
  kind: {(.__typename): .}
})
"#;

const PR_DETAILS_QUERY: &str = r#"
query($owner:String!,$name:String!,$number:Int!){
  repository(owner:$owner,name:$name){
    pullRequest(number:$number){
      mergeQueueEntry { position estimatedTimeToMerge mergeQueue { url } }
      reviewThreads(first:100){ nodes { isResolved } }
    }
  }
}
"#;

const GRAPHQL_QUERY: &str = r#"
query($owner:String!,$name:String!,$oid:GitObjectID!){
  repository(owner:$owner,name:$name){
    object(oid:$oid){ ... on Commit {
      statusCheckRollup { contexts(first:100){ nodes {
        __typename
        ... on CheckRun { name status conclusion detailsUrl }
        ... on StatusContext { context state targetUrl }
      } } }
    } }
  }
}
"#;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Option<PromptCommand>,
}

#[derive(Subcommand)]
enum PromptCommand {
    Read,
    Detail,
    Link,
    Queue,
    IsPr,
    IsQueued,
    HasConflicts,
    Conflicts,
    HasUnresolved,
    Unresolved,
    Invalidate,
    Is {
        #[arg(value_enum)]
        state: State,
    },
    #[command(name = "__refresh", hide = true)]
    Refresh {
        repo_root: PathBuf,
        head_sha: String,
        cache_file: PathBuf,
    },
}

#[derive(Default, DeJson, SerJson)]
struct Status {
    state: State,
    detail: String,
    detail_url: String,
    pr_url: String,
    conflicting: bool,
    unresolved: usize,
    merge_queue: Option<MergeQueueEntry>,
    awaiting_push: bool,
}

#[derive(DeJson, SerJson)]
struct MergeQueueEntry {
    position: u64,
    #[nserde(rename = "estimatedTimeToMerge")]
    estimated_time_to_merge: Option<u64>,
    #[nserde(rename = "mergeQueue")]
    queue: Option<MergeQueue>,
}

#[derive(DeJson, SerJson)]
struct MergeQueue {
    url: String,
}

#[derive(DeJson, SerJson)]
struct Cache {
    head_sha: String,
    status: Status,
}

impl Status {
    fn pr_label(&self) -> String {
        let icon = if self.merge_queue.is_some() {
            QUEUED_PR_ICON
        } else {
            PR_ICON
        };
        let number = self.pr_url.rsplit('/').next().unwrap_or("");
        format!("{icon} #{number}")
    }

    fn ttl(&self) -> Duration {
        if self.awaiting_push {
            AWAITING_PUSH_TTL
        } else {
            TTL
        }
    }
}

impl MergeQueueEntry {
    fn label(&self) -> String {
        let mut label = format!("q{}", self.position);
        if let Some(seconds) = self.estimated_time_to_merge {
            if seconds < 60 {
                label.push_str(" ~<1m");
            } else {
                label.push_str(&format!(" ~{}m", seconds.div_ceil(60)));
            }
        }
        label
    }
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn cache_dir() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache"));
    base.join("starship-pr-ci").join("v6")
}

fn cache_path(repo_root: &str, branch: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    repo_root.hash(&mut hasher);
    branch.hash(&mut hasher);
    cache_dir().join(format!("{:016x}", hasher.finish()))
}

fn pushed_branches(pre_push_input: &str) -> impl Iterator<Item = &str> {
    pre_push_input
        .lines()
        .filter_map(|line| line.split_whitespace().next()?.strip_prefix("refs/heads/"))
}

fn invalidate() {
    let Some(repo_root) = git(&["rev-parse", "--show-toplevel"]) else {
        return;
    };
    let input = read_to_string(stdin()).unwrap_or_default();
    for branch in pushed_branches(&input) {
        let _ = fs::remove_file(cache_path(&repo_root, branch));
    }
}

fn parse_reflog_entry(entry: &str) -> Option<(&str, u64)> {
    let (sha, selector) = entry.split_once(' ')?;
    let timestamp = selector.rsplit_once("@{")?.1.strip_suffix('}')?;
    Some((sha, timestamp.parse().ok()?))
}

fn recent_push() -> Option<String> {
    let entry = git(&["reflog", "-1", "--date=unix", "--format=%H %gd", "@{push}"])?;
    let (sha, pushed_at) = parse_reflog_entry(&entry)?;
    let age = SystemTime::now()
        .duration_since(UNIX_EPOCH + Duration::from_secs(pushed_at))
        .ok()?;
    (age < PUSH_GRACE).then(|| sha.to_string())
}

fn age(path: &Path) -> Option<Duration> {
    let mtime = fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(mtime).ok()
}

fn parse_remote(url: &str) -> (String, String) {
    let authority = url.split_once("://").map_or(url, |(_, rest)| rest);
    let remote = authority
        .split_once('@')
        .map_or(authority, |(_, rest)| rest);
    let (host, path) = remote.split_once(['/', ':']).unwrap_or((remote, ""));
    let slug = path.strip_suffix(".git").unwrap_or(path);
    (host.to_string(), slug.to_string())
}

fn remote_url() -> Option<String> {
    let branch = git(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let remote = git(&["config", &format!("branch.{branch}.remote")])
        .unwrap_or_else(|| "origin".to_string());
    git(&["remote", "get-url", &remote])
}

#[derive(Default, PartialEq, Eq, PartialOrd, Ord, Clone, DeJson, SerJson, ValueEnum)]
#[cfg_attr(test, derive(Debug))]
enum State {
    #[default]
    #[nserde(rename = "none")]
    None,
    #[nserde(rename = "success")]
    Success,
    #[nserde(rename = "pending")]
    Pending,
    #[nserde(rename = "failure")]
    Failure,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Success => "success",
            Self::Pending => "pending",
            Self::Failure => "failure",
        }
    }
}

#[derive(DeJson)]
struct Check {
    name: String,
    url: Option<String>,
    kind: CheckKind,
}

#[derive(DeJson)]
enum CheckKind {
    CheckRun {
        status: String,
        conclusion: Option<String>,
    },
    StatusContext {
        state: String,
    },
}

impl CheckKind {
    fn state(&self) -> State {
        match self {
            CheckKind::CheckRun { status, .. } if status != "COMPLETED" => State::Pending,
            CheckKind::CheckRun { conclusion, .. } => match conclusion.as_deref() {
                Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => State::Success,
                _ => State::Failure,
            },
            CheckKind::StatusContext { state } => match state.as_str() {
                "SUCCESS" => State::Success,
                "PENDING" => State::Pending,
                _ => State::Failure,
            },
        }
    }
}

fn verdict(checks: &[Check]) -> Status {
    let Some(winning) = checks.iter().map(|check| check.kind.state()).max() else {
        return Status::default();
    };
    let members: Vec<&Check> = checks
        .iter()
        .filter(|c| c.kind.state() == winning)
        .collect();
    let (detail, detail_url) = match members.as_slice() {
        [check] => (check.name.clone(), check.url.clone().unwrap_or_default()),
        checks => (checks.len().to_string(), String::new()),
    };
    Status {
        state: winning,
        detail,
        detail_url,
        ..Status::default()
    }
}

#[derive(DeJson)]
struct ReviewThreads {
    nodes: Vec<ReviewThread>,
}

#[derive(DeJson)]
struct ReviewThread {
    #[nserde(rename = "isResolved")]
    is_resolved: bool,
}

#[derive(DeJson)]
struct PrDetails {
    #[nserde(rename = "reviewThreads")]
    review_threads: ReviewThreads,
    #[nserde(rename = "mergeQueueEntry")]
    merge_queue: Option<MergeQueueEntry>,
}

#[derive(DeJson)]
struct PullRequest {
    state: String,
    mergeable: String,
    #[nserde(rename = "statusCheckRollup")]
    status_check_rollup: Option<Vec<Check>>,
    url: String,
    number: u64,
    #[nserde(rename = "headRefOid")]
    head_ref_oid: String,
}

fn decode_json<T: DeJson>(bytes: &[u8]) -> Result<T> {
    let mut input = std::str::from_utf8(bytes)?.chars();
    let mut state = DeJsonState::default();
    state.next(&mut input);
    state.next_tok(&mut input)?;
    let value = T::de_json(&mut state, &mut input)?;
    ensure!(state.tok == DeJsonTok::Eof, "trailing data in JSON");
    Ok(value)
}

fn gh<T: DeJson>(host: &str, args: &[&str]) -> Option<T> {
    let out = Command::new("gh")
        .args(args)
        .env("GH_HOST", host)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    decode_json(&out.stdout)
        .inspect_err(|error| eprintln!("starship-pr-ci: invalid GitHub response: {error}"))
        .ok()
}

fn graphql<T: DeJson>(
    host: &str,
    slug: &str,
    query: &str,
    selector: &str,
    variable: &str,
    value: &str,
) -> Option<T> {
    let (owner, name) = slug.split_once('/')?;
    gh(
        host,
        &[
            "api",
            "graphql",
            "-F",
            &format!("owner={owner}"),
            "-F",
            &format!("name={name}"),
            "-F",
            &format!("{variable}={value}"),
            "-f",
            &format!("query={query}"),
            "--jq",
            selector,
        ],
    )
}

fn query_pr(host: &str, slug: &str) -> Option<Status> {
    let pr: PullRequest = gh(
        host,
        &[
            "pr",
            "view",
            "--json",
            "state,mergeable,statusCheckRollup,url,number,headRefOid",
            "--jq",
            &format!(".statusCheckRollup |= ({CHECKS_JQ})"),
        ],
    )?;
    if pr.state != "OPEN" {
        return None;
    }
    let mut status = match recent_push() {
        Some(pushed) if pushed != pr.head_ref_oid => Status {
            state: State::Pending,
            detail: pushed.chars().take(7).collect(),
            awaiting_push: true,
            ..Status::default()
        },
        _ => verdict(pr.status_check_rollup.as_deref().unwrap_or_default()),
    };
    if status.state == State::Pending && !status.detail_url.is_empty() {
        status.detail_url.push_str(&format!("?pr={}", pr.number));
    }
    status.pr_url = pr.url;
    status.conflicting = pr.mergeable == "CONFLICTING";
    if let Some(details) = graphql::<PrDetails>(
        host,
        slug,
        PR_DETAILS_QUERY,
        ".data.repository.pullRequest",
        "number",
        &pr.number.to_string(),
    ) {
        status.unresolved = details
            .review_threads
            .nodes
            .iter()
            .filter(|t| !t.is_resolved)
            .count();
        status.merge_queue = details.merge_queue;
    }
    Some(status)
}

fn query_head(host: &str, slug: &str) -> Option<Status> {
    let sha = git(&["rev-parse", "--quiet", "--verify", "HEAD"])?;
    let checks: Vec<Check> = graphql(
        host,
        slug,
        GRAPHQL_QUERY,
        &format!(".data.repository.object.statusCheckRollup.contexts.nodes | {CHECKS_JQ}"),
        "oid",
        &sha,
    )?;
    Some(verdict(&checks))
}

fn gh_authed(host: &str) -> bool {
    Command::new("gh")
        .args(["auth", "status", "--hostname", host])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn query_ci() -> Option<Status> {
    let url = remote_url()?;
    let (host, slug) = parse_remote(&url);
    if host.is_empty() || !gh_authed(&host) {
        return None;
    }
    query_pr(&host, &slug).or_else(|| query_head(&host, &slug))
}

fn refresh(repo_root: &Path, head_sha: &str, cache_file: &Path) -> Result<()> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(cache_file.with_extension("lock"))
        .context("cannot open cache lock")?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(fs::TryLockError::Error(error)) => {
            return Err(error).context("cannot lock cache");
        }
    }
    env::set_current_dir(repo_root).context("cannot enter repository")?;
    let cache = Cache {
        head_sha: head_sha.to_string(),
        status: query_ci().unwrap_or_default(),
    };
    AtomicFile::new(cache_file, AllowOverwrite)
        .write(|file| file.write_all(cache.serialize_json().as_bytes()))
        .context("cannot write cache")?;
    prune();
    Ok(())
}

fn prune() {
    let dir = cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|extension| extension != "lock") && p.is_file() {
                if let Some(a) = age(&p) {
                    if a > PRUNE_AGE {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }
}

fn spawn_refresh(repo_root: &str, head_sha: &str, cache_file: &Path) {
    let exe = match env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let _ = Command::new("setsid")
        .arg("-f")
        .arg(exe)
        .arg("__refresh")
        .arg(repo_root)
        .arg(head_sha)
        .arg(cache_file)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn resolve() -> Status {
    let info = match git(&[
        "rev-parse",
        "--show-toplevel",
        "HEAD",
        "--abbrev-ref",
        "HEAD",
    ]) {
        Some(i) => i,
        None => return Status::default(),
    };
    let mut lines = info.lines();
    let (repo_root, head_sha, branch) = match (lines.next(), lines.next(), lines.next()) {
        (Some(r), Some(s), Some(b)) => (r, s, b),
        _ => return Status::default(),
    };

    let cache_file = cache_path(repo_root, branch);

    let cached = fs::read(&cache_file).ok().and_then(|bytes| {
        decode_json::<Cache>(&bytes)
            .inspect_err(|error| eprintln!("starship-pr-ci: invalid cache: {error}"))
            .ok()
    });
    let stale = cached.as_ref().is_none_or(|cache| {
        cache.head_sha != head_sha || age(&cache_file).is_none_or(|age| age >= cache.status.ttl())
    });
    if stale {
        let _ = fs::create_dir_all(cache_dir());
        spawn_refresh(repo_root, head_sha, &cache_file);
    }

    cached.map(|cache| cache.status).unwrap_or_default()
}

fn osc8(url: &str, text: &str) {
    if url.is_empty() {
        print!("{text}");
    } else {
        print!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\");
    }
}

fn main() -> Result<()> {
    match Cli::parse().command.unwrap_or(PromptCommand::Read) {
        PromptCommand::Refresh {
            repo_root,
            head_sha,
            cache_file,
        } => {
            refresh(&repo_root, &head_sha, &cache_file)?;
        }
        PromptCommand::Invalidate => invalidate(),
        PromptCommand::Read => print!("{}", resolve().state.label()),
        PromptCommand::Detail => {
            let st = resolve();
            osc8(&st.detail_url, &st.detail);
        }
        PromptCommand::Link => {
            let st = resolve();
            if !st.pr_url.is_empty() {
                osc8(&st.pr_url, &st.pr_label());
            }
        }
        PromptCommand::Queue => {
            let st = resolve();
            if !st.pr_url.is_empty()
                && let Some(entry) = st.merge_queue
            {
                let url = entry.queue.as_ref().map_or("", |queue| queue.url.as_str());
                osc8(url, &entry.label());
            }
        }
        PromptCommand::IsPr => {
            if resolve().pr_url.is_empty() {
                std::process::exit(1);
            }
        }
        PromptCommand::IsQueued => {
            let st = resolve();
            if st.pr_url.is_empty() || st.merge_queue.is_none() {
                std::process::exit(1);
            }
        }
        PromptCommand::HasConflicts => {
            if !resolve().conflicting {
                std::process::exit(1);
            }
        }
        PromptCommand::Conflicts => {
            let st = resolve();
            if st.conflicting {
                osc8(&st.pr_url, CONFLICT_ICON);
            }
        }
        PromptCommand::HasUnresolved => {
            if resolve().unresolved == 0 {
                std::process::exit(1);
            }
        }
        PromptCommand::Unresolved => {
            let st = resolve();
            if st.unresolved > 0 {
                let url = if st.pr_url.is_empty() {
                    String::new()
                } else {
                    format!("{}/files", st.pr_url)
                };
                osc8(&url, &format!("{UNRESOLVED_ICON} {}", st.unresolved));
            }
        }
        PromptCommand::Is { state } => {
            if resolve().state != state {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_rejects_trailing_documents() {
        let cache = Cache {
            head_sha: "head".into(),
            status: Status::default(),
        }
        .serialize_json();
        assert!(decode_json::<Cache>(format!("{cache} \n").as_bytes()).is_ok());
        assert!(decode_json::<Cache>(format!("{cache} {{}}").as_bytes()).is_err());
    }

    #[test]
    fn pushed_branches_skip_deletions_and_tags() {
        let input = "refs/heads/feature/a 1111 refs/heads/feature/a 0000\n\
                     (delete) 0000 refs/heads/gone 2222\n\
                     refs/tags/v1 3333 refs/tags/v1 0000\n";
        assert_eq!(pushed_branches(input).collect::<Vec<_>>(), ["feature/a"]);
    }

    #[test]
    fn reflog_entry_yields_sha_and_unix_time() {
        assert_eq!(
            parse_reflog_entry("abc123 refs/remotes/origin/feature/a@{1797356997}"),
            Some(("abc123", 1797356997))
        );
        assert_eq!(parse_reflog_entry("abc123 origin/a@{now}"), None);
    }

    #[test]
    fn remote_transports_resolve_to_same_repository() {
        for remote in [
            "git@github.com:owner/repo.git",
            "ssh://git@github.com/owner/repo.git",
            "https://github.com/owner/repo.git",
            "https://github.com/owner/repo",
        ] {
            assert_eq!(
                parse_remote(remote),
                ("github.com".into(), "owner/repo".into())
            );
        }
    }

    #[test]
    fn pr_icon_reflects_queue_membership() {
        let mut status = Status {
            pr_url: "https://github.com/owner/repo/pull/42".into(),
            ..Status::default()
        };
        assert_eq!(status.pr_label(), "\u{f407} #42");
        status.merge_queue = Some(MergeQueueEntry {
            position: 1,
            estimated_time_to_merge: None,
            queue: None,
        });
        assert_eq!(status.pr_label(), "\u{f4db} #42");
    }

    #[test]
    fn queue_label_formats_position_and_optional_estimate() {
        for (seconds, expected) in [
            (None, "q2"),
            (Some(0), "q2 ~<1m"),
            (Some(59), "q2 ~<1m"),
            (Some(60), "q2 ~1m"),
            (Some(61), "q2 ~2m"),
            (Some(180), "q2 ~3m"),
        ] {
            let entry = MergeQueueEntry {
                position: 2,
                estimated_time_to_merge: seconds,
                queue: None,
            };
            assert_eq!(entry.label(), expected);
        }
    }

    #[test]
    fn check_runs_classify_completion_and_conclusion() {
        for (status, conclusion, expected) in [
            ("QUEUED", None, State::Pending),
            ("IN_PROGRESS", Some("SUCCESS"), State::Pending),
            ("COMPLETED", Some("SUCCESS"), State::Success),
            ("COMPLETED", Some("NEUTRAL"), State::Success),
            ("COMPLETED", Some("SKIPPED"), State::Success),
            ("COMPLETED", Some("FAILURE"), State::Failure),
            ("COMPLETED", Some("CANCELLED"), State::Failure),
            ("COMPLETED", Some("TIMED_OUT"), State::Failure),
            ("COMPLETED", None, State::Failure),
        ] {
            let kind = CheckKind::CheckRun {
                status: status.into(),
                conclusion: conclusion.map(String::from),
            };
            assert_eq!(kind.state(), expected);
        }
    }

    #[test]
    fn status_contexts_classify_errors_as_failures() {
        for (state, expected) in [
            ("SUCCESS", State::Success),
            ("PENDING", State::Pending),
            ("FAILURE", State::Failure),
            ("ERROR", State::Failure),
        ] {
            let kind = CheckKind::StatusContext {
                state: state.into(),
            };
            assert_eq!(kind.state(), expected);
        }
    }

    #[test]
    fn verdict_uses_highest_priority_and_links_only_unique_winner() {
        let mut checks: Vec<_> = [
            ("pass", "SUCCESS", None),
            ("wait", "PENDING", None),
            ("fail", "FAILURE", Some("https://example.com/fail")),
        ]
        .into_iter()
        .map(|(name, state, url)| Check {
            name: name.into(),
            url: url.map(String::from),
            kind: CheckKind::StatusContext {
                state: state.into(),
            },
        })
        .collect();
        let status = verdict(&checks);
        assert_eq!(status.state, State::Failure);
        assert_eq!(status.detail, "fail");
        assert_eq!(status.detail_url, "https://example.com/fail");
        checks.push(Check {
            name: "error".into(),
            url: None,
            kind: CheckKind::StatusContext {
                state: "ERROR".into(),
            },
        });
        let status = verdict(&checks);
        assert_eq!(status.detail, "2");
        assert!(status.detail_url.is_empty());
        assert_eq!(verdict(&checks[..2]).state, State::Pending);
        assert_eq!(verdict(&checks[..1]).state, State::Success);
        assert_eq!(verdict(&[]).state, State::None);
    }
}
