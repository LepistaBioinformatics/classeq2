use crate::dtos::telemetry_code::TelemetryCode;

use anyhow::Result;
use clap::{ArgAction, Parser};
use classeq_core::{
    domain::dtos::{
        annotation::Annotation,
        evidence_rule::EvidenceRule,
        file_or_stdin::{FileOrStdin, Source},
        output_format::OutputFormat,
    },
    use_cases::place_sequences,
};
use classeq_ports_lib::{load_database, prepare_query, MatchCoverage};
use std::time::Instant;
use std::{path::PathBuf, time::Duration};
use tracing::{info, info_span};
use uuid::Uuid;

#[derive(Parser, Debug)]
pub(crate) struct Arguments {
    /// The queries: a FASTA or FASTQ file, plain or compressed with gzip
    ///
    /// The format is told from the content. A FASTQ or compressed file is
    /// first written as FASTA to a temporary file beside the output. If the
    /// value is "-", FASTA is read from the STDIN.
    #[clap(default_value = "-")]
    pub(super) query: FileOrStdin,

    /// Path to the classeq database
    ///
    /// The file should be in JSON or YAML format.
    #[arg(short, long)]
    pub(super) database_file_path: PathBuf,

    /// Output file path
    ///
    /// The file will be saved in JSON or YAML format.
    #[arg(short, long)]
    pub(super) output_file_path: PathBuf,

    /// Path to the annotations file
    ///
    /// The filepath to the annotations in YAML format.
    #[arg(short, long)]
    pub(super) annotations_file_path: Option<PathBuf>,

    /// Output format
    ///
    /// The format in which the tree will be serialized.
    #[arg(long, default_value = "yaml")]
    pub(super) out_format: OutputFormat,

    /// Maximum number of iterations
    ///
    /// The maximum number of iterations to traverse the tree.
    #[arg(short, long)]
    pub(super) iterations: Option<i32>,

    /// Minimum match coverage: a word or a number from 0 to 1
    ///
    /// The share of the query's k-mers that the database must hold for the
    /// query to be placed. A word names the kind of sample:
    ///
    /// - `isolate`: the threshold calibrated on the reference when the
    ///   database was built (the default before cls 0.15). For samples in
    ///   which almost every sequence is of the group of the reference or of
    ///   a close relative.
    /// - `screening` (0.3): as many sequences of the group as possible, to be
    ///   checked afterwards.
    /// - `community` (0.5): a mixed community.
    /// - `environmental` (0.7): the group is rare in the sample and each
    ///   placement stands as a notice, as in soil.
    ///
    /// A number replaces the calibrated threshold, as the words other than
    /// `isolate` do.
    #[arg(short, long, default_value = "community")]
    pub(super) match_coverage: MatchCoverage,

    /// Remove intersection
    ///
    /// If true, each clade is scored only by the query kmers that none of its
    /// siblings share. Otherwise, by all query kmers indexed under the clade.
    #[arg(short, long, action=ArgAction::SetTrue)]
    pub(super) remove_intersection: Option<bool>,

    /// Turn the evidence rule off
    ///
    /// By default the descent enters a clade only when the query holds k-mers
    /// specific to it (indexed under it, under none of its siblings and under
    /// no clade left behind on the way from the root), and clearly more of
    /// them than any sibling holds. Otherwise the placement stops at the
    /// parent clade. This keeps queries from lineages missing from the
    /// reference out of a sibling's clade, and each record carries a `scores`
    /// field. With this option the descent follows the child with the most
    /// k-mers by any margin, as it did by default before the rule became the
    /// default, and no `scores` field is written.
    #[arg(long, action=ArgAction::SetTrue, conflicts_with = "evidence_rule")]
    pub(super) no_evidence_rule: bool,

    /// Former switch of the evidence rule, which is now the default. Accepted
    /// and ignored.
    #[arg(short, long, action=ArgAction::SetTrue, hide = true)]
    pub(super) evidence_rule: bool,

    /// Minimum evidence (evidence rule)
    ///
    /// The fewest specific k-mers the chosen clade must hold. A higher value
    /// trades resolution for precision: a doubtful step is not taken and the
    /// query stays at the parent clade. For samples that may hold lineages
    /// the reference lacks, 32 to 64 suits reads of 150 bases and 64 to 96
    /// reads of 250 bases. Keep it under a quarter of the query's k-mers,
    /// 2 x (length - k + 1). See section 3.3 of the book.
    #[arg(long, default_value = "2", conflicts_with = "no_evidence_rule")]
    pub(super) min_evidence: u32,

    /// Maximum rival ratio (evidence rule)
    ///
    /// The largest ratio allowed between the specific k-mers of the strongest
    /// sibling and those of the chosen clade.
    #[arg(long, default_value = "0.2", conflicts_with = "no_evidence_rule")]
    pub(super) max_rival_ratio: f64,

    /// Minimum containment ratio (evidence rule, calibrated databases)
    ///
    /// The descent enters the children of a clade only when the share of the
    /// query's k-mers under that clade is at least this ratio of the lowest
    /// share any of the clade's own leaves has with the rest of it. Zero
    /// turns the test off.
    #[arg(long, default_value = "0.25", conflicts_with = "no_evidence_rule")]
    pub(super) min_containment_ratio: f64,

    /// Force overwrite
    ///
    /// If the output file already exists, it will be overwritten.
    #[arg(short, long, default_value = "false")]
    pub(super) force_overwrite: bool,

    /// Generate profiling
    ///
    /// If true, generate a classeq-profile.pb file used to profile the
    /// placement process. The resulting file should ve visualized using the
    /// pprof tool (https://pkg.go.dev/github.com/google/pprof#section-readme).
    #[cfg(feature = "profiling")]
    #[arg(short = 'p', long, default_value = "false")]
    pub(super) with_profiling: bool,
}

pub(crate) fn place_sequences_cmd(
    args: Arguments,
    threads: usize,
) -> Result<()> {
    // ? -----------------------------------------------------------------------
    // ? Configure profiling
    // ? -----------------------------------------------------------------------

    #[cfg(feature = "profiling")]
    let profiling_guard: Option<pprof::ProfilerGuard> = if args.with_profiling {
        Some(
            pprof::ProfilerGuardBuilder::default()
                .frequency(1000)
                .blocklist(&["libc", "libgcc", "pthread", "vdso"])
                .build()
                .unwrap(),
        )
    } else {
        None
    };

    // ? -----------------------------------------------------------------------
    // ? Configure logging
    // ? -----------------------------------------------------------------------

    let span = info_span!(
        "PlacingSequenceCMD",
        run_id = Uuid::new_v4().to_string().replace("-", "")
    );

    let _span_guard = span.enter();

    info!(
        code = TelemetryCode::CLIPLACE0001.to_string(),
        "Start multiple sequences placement from CLI"
    );

    // ? -----------------------------------------------------------------------
    // ? Create a thread pool configured globally
    // ? -----------------------------------------------------------------------

    if let Err(err) = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.to_owned())
        .build_global()
    {
        panic!("Error creating thread pool: {err}");
    };

    let now = Instant::now();

    let per_seq_time = {
        // Kept until the placement ends: it holds the temporary FASTA.
        let prepared = match &args.query.source {
            Source::Arg(path) => {
                let temp_dir = args
                    .output_file_path
                    .parent()
                    .filter(|dir| !dir.as_os_str().is_empty())
                    .unwrap_or(std::path::Path::new("."));

                Some(prepare_query(std::path::Path::new(path), temp_dir)?)
            }
            Source::Stdin => None,
        };

        let query = match &prepared {
            Some(prepared) => {
                FileOrStdin::from_file(&prepared.path().to_string_lossy())
            }
            None => args.query,
        };

        let mut tree = load_database(args.database_file_path)?;

        if let Some(path) = args.annotations_file_path {
            let content: Vec<Annotation> =
                serde_saphyr::from_reader(std::fs::File::open(path)?)?;

            if !content.is_empty() {
                tree.annotations = Some(content);
            }
        }

        match place_sequences(
            query,
            &tree,
            &args.output_file_path,
            &args.iterations,
            &args.match_coverage.value(),
            &args.force_overwrite,
            &args.out_format,
            &args.remove_intersection,
            &(!args.no_evidence_rule).then_some(EvidenceRule {
                min_evidence: args.min_evidence,
                max_rival_ratio: args.max_rival_ratio,
                min_containment_ratio: args.min_containment_ratio,
            }),
            &Some(&span),
        ) {
            Ok(buffer) => buffer,
            Err(err) => panic!("{err}"),
        }
    };

    let elapsed = now.elapsed();

    let average = per_seq_time
        .to_owned()
        .into_iter()
        .map(|i| i.milliseconds_time)
        .sum::<Duration>()
        .checked_div(per_seq_time.len() as u32)
        .unwrap_or_default();

    let max = per_seq_time
        .to_owned()
        .into_iter()
        .map(|i| i.milliseconds_time)
        .max()
        .unwrap_or_default();

    let min = per_seq_time
        .to_owned()
        .into_iter()
        .map(|i| i.milliseconds_time)
        .min()
        .unwrap_or_default();

    info!(
        code = TelemetryCode::CLIPLACE0002.to_string(),
        totalSeconds = elapsed.as_secs_f32(),
        averageSeconds = average.as_secs_f32(),
        maxSeconds = max.as_secs_f32(),
        minSeconds = min.as_secs_f32(),
        "Execution times"
    );

    // ? -----------------------------------------------------------------------
    // ? Run profiling
    // ? -----------------------------------------------------------------------

    #[cfg(feature = "profiling")]
    if let Some(guard) = profiling_guard {
        use pprof::protos::Message;
        use std::{fs::File, io::Write};

        let mut path = (match args.output_file_path.parent() {
            Some(parent) => parent.to_path_buf(),
            None => PathBuf::new(),
        })
        .join("classeq-profile");
        path.set_extension("pb");
        let mut file = File::create(path)?;

        let report = guard.report().build()?;
        let profile = report.pprof()?;
        let mut content = Vec::new();
        profile.encode(&mut content).unwrap();
        file.write_all(&content).unwrap();
    }

    // ? -----------------------------------------------------------------------
    // ? Return a positive response
    // ? -----------------------------------------------------------------------

    Ok(())
}
