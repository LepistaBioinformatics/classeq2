//! Watch mode for target organisms (033-watch-mode-target-detection).
//!
//! A directory is scanned for files of reads whose name matches a pattern.
//! Each new file, once it stopped growing, is placed on every database of
//! the configuration. The reads placed are kept, a cumulative report is
//! written, and a notice is raised when a target clade reaches its number
//! of reads. The state is saved after each file, so a restart neither
//! repeats nor skips one.

#[cfg(test)]
mod tests;

use anyhow::{anyhow, bail, Context, Result};
use clap::Parser;
use classeq_core::{
    domain::dtos::{
        annotation::{Annotation, Tag},
        clade::Clade,
        evidence_rule::EvidenceRule,
        file_or_stdin::FileOrStdin,
        output_format::OutputFormat,
        tree::Tree,
    },
    use_cases::place_sequences,
};
use classeq_ports_lib::{load_database, prepare_query, MatchCoverage};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tracing::{error, info, warn};

#[derive(Parser, Debug)]
pub(crate) struct Arguments {
    /// Path to the configuration file of the watch mode, in YAML
    #[arg(short, long)]
    pub(super) config_file: PathBuf,

    /// Process the files that are in the directory now and stop
    ///
    /// The files are taken as complete: there is no wait for a file to stop
    /// growing.
    #[arg(long)]
    pub(super) once: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DetectConfig {
    /// The directory in which the files of reads arrive.
    pub(crate) directory: PathBuf,

    /// The file names to take: `*` is any run of characters and `?` is one.
    pub(crate) pattern: String,

    /// The directory of the results and of the state.
    pub(crate) output: PathBuf,

    /// Seconds between two scans of the directory.
    #[serde(default = "default_interval")]
    pub(crate) interval_in_seconds: u64,

    #[serde(default = "default_threads")]
    pub(crate) threads: usize,

    /// As `-m` of `cls place`: a word for the kind of sample or a number.
    #[serde(default)]
    pub(crate) match_coverage: MatchCoverage,

    pub(crate) databases: Vec<DatabaseConfig>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DatabaseConfig {
    pub(crate) name: String,
    pub(crate) database: PathBuf,
    pub(crate) annotations: Option<PathBuf>,

    #[serde(default)]
    pub(crate) targets: Vec<TargetConfig>,
}

/// A clade to be told about. It is given by one of: the scientific name of
/// an annotated clade (`name`), its NCBI taxonomy identifier (`taxid`), or
/// the number of a clade in the database (`clade`). `rank` may go with
/// `name`, to tell apart two clades of the same name.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TargetConfig {
    pub(crate) name: Option<String>,
    pub(crate) taxid: Option<u32>,
    pub(crate) clade: Option<u64>,
    pub(crate) rank: Option<String>,

    /// The notice is raised when this many reads were placed at the clade or
    /// under it, over all the files.
    pub(crate) min_reads: u64,
}

fn default_interval() -> u64 {
    10
}

fn default_threads() -> usize {
    1
}

/// A database ready for the watch mode.
pub(crate) struct Database {
    pub(crate) name: String,
    pub(crate) tree: Tree,
    pub(crate) parents: HashMap<u64, Option<u64>>,

    /// Scientific name and rank of the annotated clades.
    pub(crate) names: HashMap<u64, (String, String)>,

    /// Taxonomy identifier of the annotated clades that have one.
    pub(crate) taxids: HashMap<u64, u32>,
    pub(crate) targets: Vec<Target>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Target {
    /// A name may be on several clades, and on clades inside one another:
    /// these are the outermost clades of the name, so no read counts twice.
    pub(crate) clades: Vec<u64>,
    pub(crate) label: String,
    pub(crate) min_reads: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct State {
    pub(crate) files: Vec<FileRecord>,

    /// For each database and clade, the reads placed at the clade or under it.
    pub(crate) clades: BTreeMap<String, BTreeMap<u64, CladeCount>>,
    pub(crate) notices: Vec<Notice>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileRecord {
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) reads: u64,
    pub(crate) placed: BTreeMap<String, u64>,
    pub(crate) seconds: f64,
    pub(crate) finished: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CladeCount {
    pub(crate) reads: u64,
    pub(crate) files: u64,
    pub(crate) first_file: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notice {
    pub(crate) time: String,
    pub(crate) database: String,
    pub(crate) target: String,
    pub(crate) clades: Vec<u64>,
    pub(crate) reads: u64,
    pub(crate) min_reads: u64,
    pub(crate) file: String,
    pub(crate) files_processed: u64,
    pub(crate) reads_processed: u64,
}

/// `*` matches any run of characters and `?` one character.
pub(crate) fn matches_pattern(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[char], name: &[char]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some(('*', rest)) => {
                (0..=name.len()).any(|skip| go(rest, &name[skip..]))
            }
            Some(('?', rest)) => !name.is_empty() && go(rest, &name[1..]),
            Some((c, rest)) => name.first() == Some(c) && go(rest, &name[1..]),
        }
    }

    go(
        &pattern.chars().collect::<Vec<_>>(),
        &name.chars().collect::<Vec<_>>(),
    )
}

fn parent_ids(root: &Clade) -> HashMap<u64, Option<u64>> {
    let mut parents = HashMap::new();
    let mut stack = vec![root];

    while let Some(clade) = stack.pop() {
        parents.entry(clade.id).or_insert(clade.parent);

        if let Some(children) = &clade.children {
            stack.extend(children.iter());
        }
    }

    parents
}

fn clade_tags(
    annotations: &[Annotation],
) -> (HashMap<u64, (String, String)>, HashMap<u64, u32>) {
    let mut names = HashMap::new();
    let mut taxids = HashMap::new();

    for annotation in annotations {
        let clade = annotation.clade as u64;
        let (mut name, mut rank) = (None, String::new());

        for tag in annotation.meta.iter().flatten() {
            match tag {
                Tag::SciName(value) => name = Some(value.to_owned()),
                Tag::Rank(value) => rank = value.to_owned(),
                Tag::Taxid(value) => {
                    taxids.insert(clade, *value);
                }
                _ => {}
            }
        }

        if let Some(name) = name {
            names.insert(clade, (name, rank));
        }
    }

    (names, taxids)
}

/// Of a set of clades, those that are inside no other clade of the set, so
/// that no read is counted twice.
pub(crate) fn outermost_of(
    mut clades: Vec<u64>,
    parents: &HashMap<u64, Option<u64>>,
) -> Vec<u64> {
    let all = clades.to_owned();

    clades.retain(|clade| {
        let mut current = parents.get(clade).copied().flatten();

        while let Some(id) = current {
            if all.contains(&id) {
                return false;
            }

            current = parents.get(&id).copied().flatten();
        }

        true
    });

    clades.sort();
    clades.dedup();
    clades
}

/// True when no clade above this one carries the same name.
pub(crate) fn is_outermost(
    clade: u64,
    names: &HashMap<u64, (String, String)>,
    parents: &HashMap<u64, Option<u64>>,
) -> bool {
    let Some((name, _)) = names.get(&clade) else {
        return true;
    };

    let mut current = parents.get(&clade).copied().flatten();

    while let Some(id) = current {
        if names.get(&id).is_some_and(|(above, _)| above == name) {
            return false;
        }

        current = parents.get(&id).copied().flatten();
    }

    true
}

pub(crate) fn load(config: &DatabaseConfig) -> Result<Database> {
    let mut tree = load_database(config.database.to_owned())
        .with_context(|| format!("database {}", config.name))?;

    if let Some(path) = &config.annotations {
        let content: Vec<Annotation> =
            serde_saphyr::from_reader(File::open(path).with_context(|| {
                format!("annotations of database {}", config.name)
            })?)?;

        if !content.is_empty() {
            tree.annotations = Some(content);
        }
    }

    let parents = parent_ids(&tree.root);
    let (names, taxids) =
        clade_tags(tree.annotations.as_deref().unwrap_or_default());
    let mut targets = Vec::new();

    for target in &config.targets {
        let given = [
            target.name.is_some(),
            target.taxid.is_some(),
            target.clade.is_some(),
        ];

        if given.iter().filter(|given| **given).count() != 1 {
            bail!(
                "database {}: a target takes one of name, taxid or clade",
                config.name
            );
        }

        if target.rank.is_some() && target.name.is_none() {
            bail!("database {}: rank goes with name only", config.name);
        }

        let (matched, asked) = if let Some(clade) = target.clade {
            let known = parents.contains_key(&clade);
            (known.then_some(clade).into_iter().collect(), format!("clade {clade}"))
        } else if let Some(taxid) = target.taxid {
            let matched = taxids
                .iter()
                .filter(|(_, value)| **value == taxid)
                .map(|(clade, _)| *clade)
                .collect::<Vec<u64>>();

            (matched, format!("taxid {taxid}"))
        } else {
            let name = target.name.as_deref().unwrap_or_default();

            let matched = names
                .iter()
                .filter(|(_, (sci_name, rank))| {
                    sci_name.eq_ignore_ascii_case(name)
                        && target
                            .rank
                            .as_ref()
                            .is_none_or(|asked| rank.eq_ignore_ascii_case(asked))
                })
                .map(|(clade, _)| *clade)
                .collect::<Vec<u64>>();

            (matched, format!("name {name:?}"))
        };

        let clades = outermost_of(matched, &parents);

        if clades.is_empty() {
            bail!("database {}: no clade for target {asked}", config.name);
        }

        let label = names
            .get(&clades[0])
            .map(|(name, _)| name.to_owned())
            .unwrap_or(asked);

        targets.push(Target {
            clades,
            label,
            min_reads: target.min_reads,
        });
    }

    Ok(Database {
        name: config.name.to_owned(),
        tree,
        parents,
        names,
        taxids,
        targets,
    })
}

/// Place one file on one database. The placed records are written to
/// `placed_path`; the refused reads are counted and not kept. Gives the
/// number of reads and, for each clade, the reads placed at it or under it.
fn place_on(
    query: &Path,
    database: &Database,
    match_coverage: &MatchCoverage,
    work: &Path,
    placed_path: &Path,
) -> Result<(u64, HashMap<u64, u64>)> {
    let out = work.join("placement");

    place_sequences(
        FileOrStdin::from_file(&query.to_string_lossy()),
        &database.tree,
        &out,
        &None,
        &match_coverage.value(),
        &true,
        &OutputFormat::Jsonl,
        &None,
        &Some(EvidenceRule::default()),
        &None,
    )
    .map_err(|err| anyhow!("{err}"))?;

    let records = out.with_extension("jsonl");
    let mut writer = BufWriter::new(File::create(placed_path)?);
    let mut reads = 0u64;
    let mut counts = HashMap::<u64, u64>::new();

    for line in BufReader::new(File::open(&records)?).lines() {
        let line = line?;
        reads += 1;

        // A refused read has no placement.
        if !line.contains("\"placement\"") {
            continue;
        }

        let record: serde_json::Value = serde_json::from_str(&line)?;

        let Some(clade) = record
            .get("placement")
            .and_then(|placement| placement.get("clade"))
            // A leaf is written as an object, an internal clade as a number.
            .and_then(|clade| clade.get("id").unwrap_or(clade).as_u64())
        else {
            continue;
        };

        writeln!(writer, "{line}")?;

        let mut current = Some(clade);
        while let Some(id) = current {
            *counts.entry(id).or_default() += 1;
            current = database.parents.get(&id).copied().flatten();
        }
    }

    writer.flush()?;

    for extension in ["jsonl", "error"] {
        let _ = std::fs::remove_file(out.with_extension(extension));
    }

    Ok((reads, counts))
}

/// Add the counts of one file to the state and give the notices they raise.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_counts(
    state: &mut State,
    database: &str,
    targets: &[Target],
    file: &str,
    counts: &HashMap<u64, u64>,
    files_processed: u64,
    reads_processed: u64,
    time: &str,
) -> Vec<Notice> {
    let clades = state.clades.entry(database.to_owned()).or_default();

    for (clade, reads) in counts {
        let count = clades.entry(*clade).or_insert_with(|| CladeCount {
            first_file: file.to_owned(),
            ..Default::default()
        });

        count.reads += reads;
        count.files += 1;
    }

    let mut notices = Vec::new();

    for target in targets {
        let reads = target
            .clades
            .iter()
            .filter_map(|clade| clades.get(clade))
            .map(|count| count.reads)
            .sum::<u64>();

        let told = state.notices.iter().any(|notice| {
            notice.database == database && notice.clades == target.clades
        });

        if reads >= target.min_reads && !told {
            notices.push(Notice {
                time: time.to_owned(),
                database: database.to_owned(),
                target: target.label.to_owned(),
                clades: target.clades.to_owned(),
                reads,
                min_reads: target.min_reads,
                file: file.to_owned(),
                files_processed,
                reads_processed,
            });
        }
    }

    state.notices.extend(notices.iter().cloned());
    notices
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, content)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// Write the state and the tables that are read by people: `report.tsv`,
/// `files.tsv` and `notices.jsonl`.
pub(crate) fn save(
    output: &Path,
    state: &State,
    databases: &[Database],
) -> Result<()> {
    let mut report = String::from(
        "database\tclade\tname\trank\ttaxid\treads\tfiles\tfirst_file\ttarget_min_reads\tnotice\n",
    );

    for database in databases {
        let Some(clades) = state.clades.get(&database.name) else {
            continue;
        };

        for (clade, count) in clades {
            let target = database
                .targets
                .iter()
                .find(|target| target.clades.contains(clade));

            // Left out of the table, and kept in the state: the clades
            // without a name, unless they are targets, and the clades inside
            // another clade of the same name.
            let (name, rank) = match (database.names.get(clade), target) {
                (Some((name, rank)), _) => (name.as_str(), rank.as_str()),
                (None, Some(target)) => (target.label.as_str(), ""),
                (None, None) => continue,
            };

            if !is_outermost(*clade, &database.names, &database.parents) {
                continue;
            }

            let told = target.is_some_and(|target| {
                state.notices.iter().any(|notice| {
                    notice.database == database.name
                        && notice.clades == target.clades
                })
            });

            report.push_str(&format!(
                "{}\t{clade}\t{name}\t{rank}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                database.name,
                database
                    .taxids
                    .get(clade)
                    .map_or(String::new(), |taxid| taxid.to_string()),
                count.reads,
                count.files,
                count.first_file,
                target.map_or(String::new(), |t| t.min_reads.to_string()),
                if told { "yes" } else { "" },
            ));
        }
    }

    let mut files = String::from("file\tsize\treads\tseconds\tfinished\terror");
    for database in databases {
        files.push_str(&format!("\tplaced_{}", database.name));
    }
    files.push('\n');

    for file in &state.files {
        files.push_str(&format!(
            "{}\t{}\t{}\t{:.2}\t{}\t{}",
            file.name,
            file.size,
            file.reads,
            file.seconds,
            file.finished,
            file.error.as_deref().unwrap_or_default(),
        ));

        for database in databases {
            files.push_str(&format!(
                "\t{}",
                file.placed.get(&database.name).copied().unwrap_or_default()
            ));
        }

        files.push('\n');
    }

    let notices = state
        .notices
        .iter()
        .map(|notice| serde_json::to_string(notice).map(|line| line + "\n"))
        .collect::<Result<String, _>>()?;

    write_atomic(&output.join("report.tsv"), &report)?;
    write_atomic(&output.join("files.tsv"), &files)?;
    write_atomic(&output.join("notices.jsonl"), &notices)?;

    // The state is written last: a file is taken as processed only when
    // everything about it is on disk.
    write_atomic(
        &output.join("state.json"),
        &serde_json::to_string_pretty(state)?,
    )
}

pub(crate) fn load_state(output: &Path) -> Result<State> {
    let path = output.join("state.json");

    if !path.exists() {
        return Ok(State::default());
    }

    serde_json::from_reader(File::open(&path)?)
        .with_context(|| format!("Could not read the state in {path:?}"))
}

/// Place one file on every database and update the state on disk.
pub(crate) fn process_file(
    path: &Path,
    config: &DetectConfig,
    databases: &[Database],
    state: &mut State,
) -> Result<()> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();

    let started = Instant::now();
    let work = config.output.join("work");
    let placed_dir = config.output.join("placed");
    std::fs::create_dir_all(&work)?;
    std::fs::create_dir_all(&placed_dir)?;

    let mut record = FileRecord {
        name: name.to_owned(),
        size: std::fs::metadata(path)?.len(),
        ..Default::default()
    };

    let mut counts = Vec::new();

    let outcome = (|| -> Result<()> {
        let prepared = prepare_query(path, &work)?;

        for database in databases {
            let placed_path =
                placed_dir.join(format!("{name}.{}.jsonl", database.name));

            let (reads, clades) = place_on(
                prepared.path(),
                database,
                &config.match_coverage,
                &work,
                &placed_path,
            )?;

            let root = clades.get(&database.tree.root.id).copied();
            record.reads = reads;
            record
                .placed
                .insert(database.name.to_owned(), root.unwrap_or_default());

            if clades.is_empty() {
                let _ = std::fs::remove_file(&placed_path);
            }

            counts.push((database, clades));
        }

        Ok(())
    })();

    // A file that cannot be read is recorded with its error, so that it is
    // not tried again at every scan.
    if let Err(err) = &outcome {
        error!("{name}: {err:#}");
        record.error = Some(format!("{err:#}"));
        counts.clear();
    }

    record.seconds = started.elapsed().as_secs_f64();
    record.finished = chrono::Utc::now().to_rfc3339();

    let files_processed = state.files.len() as u64 + 1;
    let reads_processed =
        state.files.iter().map(|file| file.reads).sum::<u64>() + record.reads;

    for (database, clades) in &counts {
        for notice in add_counts(
            state,
            &database.name,
            &database.targets,
            &name,
            clades,
            files_processed,
            reads_processed,
            &record.finished,
        ) {
            warn!(
                database = notice.database,
                target = notice.target,
                reads = notice.reads,
                file = notice.file,
                filesProcessed = notice.files_processed,
                readsProcessed = notice.reads_processed,
                "Target found"
            );
        }
    }

    info!(
        file = name,
        reads = record.reads,
        placed = record.placed.values().sum::<u64>(),
        seconds = record.seconds,
        "File processed"
    );

    state.files.push(record);
    save(&config.output, state, databases)
}

/// The files of the directory that match the pattern and are not in the
/// state yet, by name.
pub(crate) fn pending_files(
    config: &DetectConfig,
    state: &State,
) -> Result<Vec<(PathBuf, u64)>> {
    let mut pending = Vec::new();

    for entry in std::fs::read_dir(&config.directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        let metadata = entry.metadata()?;

        if metadata.is_file()
            && matches_pattern(&config.pattern, &name)
            && !state.files.iter().any(|file| file.name == name)
        {
            pending.push((entry.path(), metadata.len()));
        }
    }

    pending.sort();
    Ok(pending)
}

pub(crate) fn read_config(path: &Path) -> Result<DetectConfig> {
    let config: DetectConfig =
        serde_saphyr::from_str(&std::fs::read_to_string(path)?)
            .with_context(|| format!("configuration {path:?}"))?;

    if config.databases.is_empty() {
        bail!("The configuration lists no database");
    }

    Ok(config)
}

pub(crate) fn start_detect_cmd(args: Arguments) -> Result<()> {
    let config = read_config(&args.config_file)?;

    if let Err(err) = rayon::ThreadPoolBuilder::new()
        .num_threads(config.threads)
        .build_global()
    {
        error!("Error creating thread pool: {err}");
    };

    let databases = config
        .databases
        .iter()
        .map(load)
        .collect::<Result<Vec<Database>>>()?;

    std::fs::create_dir_all(&config.output)?;
    let mut state = load_state(&config.output)?;

    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = stop.clone();
    ctrlc::set_handler(move || handler_stop.store(true, Ordering::SeqCst))?;

    info!(
        directory = config.directory.to_string_lossy().to_string(),
        pattern = config.pattern,
        databases = databases.len(),
        filesAlreadyProcessed = state.files.len(),
        "Watching for files of reads"
    );

    // The size of each pending file at the last scan: a file is read when
    // its size did not change between two scans.
    let mut sizes = HashMap::<PathBuf, u64>::new();

    while !stop.load(Ordering::SeqCst) {
        for (path, size) in pending_files(&config, &state)? {
            if stop.load(Ordering::SeqCst) {
                break;
            }

            if args.once || sizes.get(&path) == Some(&size) {
                sizes.remove(&path);
                process_file(&path, &config, &databases, &mut state)?;
            } else {
                sizes.insert(path, size);
            }
        }

        if args.once {
            break;
        }

        for _ in 0..config.interval_in_seconds.max(1) {
            if stop.load(Ordering::SeqCst) {
                break;
            }

            std::thread::sleep(Duration::from_secs(1));
        }
    }

    info!(files = state.files.len(), "Watch ended");
    Ok(())
}
