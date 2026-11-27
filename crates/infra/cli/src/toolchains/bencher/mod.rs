use std::fmt::Display;

use clap::ValueEnum;
use infra_utils::commands::Command;
use infra_utils::github::GitHub;

// Three modes:
// 1. dry-run: runs benchmarks locally, without authenticating or uploading anything to bencher.
// 2. PR benchmark (see `PrUpload`): uploads to a bencher branch of the PR, and compares against a baseline
//    with inline thresholds (percentage), as each mode describes.
// 3. normal (neither): uploads results to the main branch on the bencher dashboard.

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum BencherProject {
    // https://bencher.dev/console/projects/slang-dashboard-cargo-cmp/
    #[value(name = "slang-dashboard-cargo-cmp")]
    CargoCmp,
    // https://bencher.dev/console/projects/slang-dashboard-cargo-slang-v2/
    #[value(name = "slang-dashboard-cargo-slang-v2")]
    CargoSlangV2,
    // https://bencher.dev/console/projects/slang-dashboard-cargo-slang/
    #[value(name = "slang-dashboard-cargo-slang")]
    CargoSlang,
    // https://bencher.dev/console/projects/slang-dashboard-npm/
    #[value(name = "slang-dashboard-npm")]
    Npm,
}

impl Display for BencherProject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_possible_value().unwrap().get_name().fmt(f)
    }
}

/// Represents a performance threshold for a Bencher benchmark comparison, used in PR benchmarking mode.
#[derive(Clone)]
pub(crate) struct BencherThreshold {
    pub measure: String,
    pub upper_boundary: String,
    pub max_sample_size: Option<String>,
}

impl BencherThreshold {
    pub fn new(measure: &str, upper_boundary: &str) -> Self {
        Self {
            measure: measure.to_string(),
            upper_boundary: upper_boundary.to_string(),
            max_sample_size: None,
        }
    }
    pub fn with_max_sample_size(mut self, max_sample_size: &str) -> Self {
        self.max_sample_size = Some(max_sample_size.to_string());
        self
    }
}

/// How a PR benchmark run is uploaded to bencher, and what it is compared against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrUpload {
    /// Opt-in extra benchmarks, run on the PR's (merge) commit and compared against `main`'s report of the
    /// newest `main` commit that the measured commit contains, or `main`'s latest one if it has none: best
    /// effort, so the thresholds given for it should never alert. Uploaded to a branch of their own, `<PR branch>@extras`, so they
    /// never touch the base and head arms' branch.
    Extras,
    /// The first arm of a base-vs-head comparison, run on the PR's base commit (in the same job as `Head`).
    /// It resets the PR's bencher branch and records the base's numbers as its only report. No thresholds,
    /// and nothing is posted to the PR.
    Base,
    /// The second arm, run on the PR's (merge) commit right after `Base`. It is compared against the
    /// previous report on the PR's bencher branch, which is `Base`'s, and posted to the PR under its own
    /// GitHub check, `Bencher Report (<ci_id>)`.
    Head { ci_id: &'static str },
}

pub(crate) fn run_bench(
    dry_run: bool,
    pr_upload: Option<PrUpload>,
    project: BencherProject,
    adapter: &str,
    thresholds: &[BencherThreshold],
    // Extra environment variables to set on the benchmark command. These
    // propagate through `bencher run` to the spawned `cargo bench` process.
    bench_env: &[(&str, &str)],
    test_runner: &str,
) {
    let testbed = if GitHub::is_running_in_ci() {
        "ci"
    } else {
        "dev"
    };

    let mut command = Command::new("bencher")
        .arg("run")
        .property("--project", project.to_string())
        .property("--adapter", adapter)
        .property("--testbed", testbed);

    for (key, value) in bench_env {
        command = command.env(*key, *value);
    }

    if dry_run {
        // A dry run neither authenticates nor saves any data, so no API key is needed.
        command = command.flag("--dry-run");
    } else {
        let api_key = std::env::var("BENCHER_API_KEY").unwrap_or_else(|_| {
            panic!("BENCHER_API_KEY is not set. Either perform a '--dry-run', or set it to the project's Bencher API key: https://bencher.dev/console/projects/{project}/keys");
        });

        command = command.secret("BENCHER_API_KEY", api_key);
    }

    if let Some(pr_upload) = pr_upload {
        let head_ref = std::env::var("GITHUB_HEAD_REF")
            .expect("GITHUB_HEAD_REF must be set for --pr-benchmark (are you running in a PR?)");

        command = match pr_upload {
            PrUpload::Extras => {
                command = command
                    .property("--branch", extras_branch(&head_ref))
                    .property("--start-point", "main")
                    .property("--start-point-max-versions", "1")
                    .flag("--start-point-reset")
                    .property("--hash", current_commit());

                // Best effort: bencher silently falls back to `main`'s latest report when it has none
                // for this commit.
                if let Some(fork_point) = fork_point_from_main() {
                    println!(
                        "::notice::Comparing against main's report of {fork_point}, or main's latest report if it has none."
                    );
                    command.property("--start-point-hash", fork_point)
                } else {
                    println!("Comparing against main's latest report.");
                    command
                }
            }
            PrUpload::Base => {
                // Without a start point, the reset empties the branch, so this report is its only one.
                command
                    .property("--branch", &head_ref)
                    .flag("--start-point-reset")
                    .property("--hash", current_commit())
            }
            PrUpload::Head { .. } => command
                .property("--branch", &head_ref)
                .property("--hash", current_commit()),
        };

        if !matches!(pr_upload, PrUpload::Base) {
            for BencherThreshold {
                measure,
                upper_boundary,
                max_sample_size,
            } in thresholds
            {
                // Every threshold takes all four options, so an unset one is passed as "_",
                // which bencher ignores.
                fn optional_threshold(arg: Option<&str>) -> &str {
                    arg.unwrap_or("_")
                }

                command = command
                    .property("--threshold-measure", measure)
                    .property("--threshold-test", "percentage")
                    .property("--threshold-upper-boundary", upper_boundary)
                    .property(
                        "--threshold-max-sample-size",
                        optional_threshold(max_sample_size.as_deref()),
                    );
            }

            // `--ci-id` requires `--github-actions`, which a dry run doesn't pass.
            if !dry_run {
                let github_token = std::env::var("GITHUB_TOKEN")
                    .expect("GITHUB_TOKEN must be set for --pr-benchmark");
                command = command.property("--github-actions", &github_token);

                if let PrUpload::Head { ci_id } = pr_upload {
                    command = command.property("--ci-id", ci_id);
                }
            }
        }
    }

    // Has to be the last argument:
    command.arg(test_runner).run();

    println!(
        "

Bencher Run is complete...
Test Results: [https://bencher.dev/console/projects/{project}/reports]
"
    );
}

/// The bencher branch that a PR's opt-in extra benchmarks are uploaded to (see [`PrUpload::Extras`]).
///
/// Bencher looks a `--branch` up by slug when it parses as one, and this name's slug is `<head_ref>-extras`.
/// So a PR from a git branch literally named `<head_ref>-extras` would share this bencher branch with the
/// extras of the PR from `<head_ref>`. It is unlikely, and the same already holds for e.g. `feature/x` and
/// `feature-x`, so it is accepted.
fn extras_branch(head_ref: &str) -> String {
    format!("{head_ref}@extras")
}

/// Returns the newest `origin/main` commit that the checked out commit contains, if git knows `origin/main`.
fn fork_point_from_main() -> Option<String> {
    Command::new("git")
        .args(["merge-base", "HEAD", "origin/main"])
        .evaluate()
        .ok()
        .map(|hash| hash.trim().to_owned())
}

/// The commit checked out in the repository, which is the one being measured.
fn current_commit() -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .evaluate()
        .expect("Failed to read the hash of HEAD")
        .trim()
        .to_owned()
}

/// Archives the bencher branches of a PR: the PR's own branch, and its extra benchmarks' one. Either
/// may not exist, depending on the project and on what the PR ran.
pub(crate) fn archive_branch(project: BencherProject, branch: &str) {
    for branch in [branch.to_owned(), extras_branch(branch)] {
        bencher_archive_command("archive", project, &branch);
    }
}

pub(crate) fn unarchive_branch(project: BencherProject, branch: &str) {
    for branch in [branch.to_owned(), extras_branch(branch)] {
        bencher_archive_command("unarchive", project, &branch);
    }
}

fn bencher_archive_command(action: &str, project: BencherProject, branch: &str) {
    let api_key = std::env::var("BENCHER_API_KEY").unwrap_or_else(|_| {
        panic!("BENCHER_API_KEY is not set. Set it to the project's Bencher API key: https://bencher.dev/console/projects/{project}/keys");
    });

    let result = Command::new("bencher")
        .arg(action)
        .property("--project", project.to_string())
        .property("--branch", branch)
        .secret("BENCHER_API_KEY", api_key)
        .evaluate();

    match result {
        Ok(output) => println!("{output}"),
        // Most likely, the PR never created this branch, but it could be anything (e.g. an expired key).
        Err(error) => {
            println!("::warning::Could not {action} '{branch}' in '{project}': {error:?}");
        }
    }
}
