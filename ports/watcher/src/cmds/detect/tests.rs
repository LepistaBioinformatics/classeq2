use super::*;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn query() -> PathBuf {
    repo_root().join(
        "tests/data/public/019051d9-4c7a-7b2d-9dd1-66ef92236fd7/input/\
         bsub-refseq-sample50percentRemaining-clean-diamond.fasta",
    )
}

fn config(tmp: &TempDir, min_reads: u64) -> DetectConfig {
    let input = tmp.path().join("in");
    std::fs::create_dir_all(&input).unwrap();

    DetectConfig {
        directory: input,
        pattern: "*.fasta".to_string(),
        output: tmp.path().join("out"),
        interval_in_seconds: 1,
        threads: 1,
        match_coverage: MatchCoverage::default(),
        databases: vec![DatabaseConfig {
            name: "bsub".to_string(),
            database: repo_root().join("tests/models/bsub-gyrb-k35.cls"),
            annotations: None,
            targets: vec![TargetConfig {
                name: None,
                taxid: None,
                clade: Some(0),
                rank: None,
                min_reads,
            }],
        }],
    }
}

fn names(list: &[(u64, &str)]) -> HashMap<u64, (String, String)> {
    list.iter()
        .map(|(clade, name)| (*clade, (name.to_string(), String::new())))
        .collect()
}

#[test]
fn pattern_takes_stars_and_question_marks() {
    assert!(matches_pattern("*.fastq.gz", "lane1.fastq.gz"));
    assert!(matches_pattern("run?_*.fq", "run1_L001.fq"));
    assert!(matches_pattern("*", "anything"));
    assert!(matches_pattern("a*b*c", "a-b-b-c"));
    assert!(!matches_pattern("*.fastq.gz", "lane1.fastq"));
    assert!(!matches_pattern("run?_*.fq", "run12_L001.fq"));
    assert!(!matches_pattern("lane", "lane1"));
}

#[test]
fn a_clade_inside_one_of_the_same_name_is_not_outermost() {
    // 0 -> 1 (A) -> 2 (A) -> 3 (B); 0 -> 4 (A)
    let parents = HashMap::from([
        (0, None),
        (1, Some(0)),
        (2, Some(1)),
        (3, Some(2)),
        (4, Some(0)),
    ]);
    let names = names(&[(1, "A"), (2, "A"), (3, "B"), (4, "A")]);

    assert!(is_outermost(1, &names, &parents));
    assert!(!is_outermost(2, &names, &parents));
    assert!(is_outermost(3, &names, &parents));
    assert!(is_outermost(4, &names, &parents));
    assert!(is_outermost(0, &names, &parents));
}

#[test]
fn a_notice_is_raised_once_when_the_target_reaches_its_reads() {
    let target = Target {
        clades: vec![1, 4],
        label: "A".to_string(),
        min_reads: 10,
    };
    let mut state = State::default();

    // 4 + 3 reads: under the number.
    let first = HashMap::from([(0, 9), (1, 4), (4, 3)]);
    let notices = add_counts(
        &mut state,
        "db",
        &[target.clone()],
        "f1",
        &first,
        1,
        100,
        "t1",
    );
    assert!(notices.is_empty());

    // 7 + 5: the two clades of the name together pass it.
    let second = HashMap::from([(0, 5), (1, 5)]);
    let notices = add_counts(
        &mut state,
        "db",
        &[target.clone()],
        "f2",
        &second,
        2,
        200,
        "t2",
    );
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].reads, 12);
    assert_eq!(notices[0].file, "f2");
    assert_eq!(notices[0].files_processed, 2);

    // Told already.
    let notices = add_counts(
        &mut state,
        "db",
        &[target],
        "f3",
        &second,
        3,
        300,
        "t3",
    );
    assert!(notices.is_empty());
    assert_eq!(state.notices.len(), 1);

    let clade = &state.clades["db"][&1];
    assert_eq!((clade.reads, clade.files), (14, 3));
    assert_eq!(clade.first_file, "f1");
    assert_eq!(state.clades["db"][&4].files, 1);
}

#[test]
fn files_are_placed_once_and_the_state_survives_a_restart() {
    let tmp = TempDir::new().unwrap();
    let config = config(&tmp, 1);
    let databases = vec![load(&config.databases[0]).unwrap()];

    std::fs::copy(query(), config.directory.join("a.fasta")).unwrap();
    std::fs::write(config.directory.join("skipped.txt"), "x").unwrap();
    std::fs::write(config.directory.join("broken.fasta"), "no header\n")
        .unwrap();

    let mut state = load_state(&config.output).unwrap();
    for (path, _) in pending_files(&config, &state).unwrap() {
        process_file(&path, &config, &databases, &mut state).unwrap();
    }

    // The pattern leaves `skipped.txt` out; the broken file is recorded
    // with its error and gives no count.
    assert_eq!(state.files.len(), 2);
    let good = state.files.iter().find(|f| f.name == "a.fasta").unwrap();
    let broken = state.files.iter().find(|f| f.name == "broken.fasta").unwrap();
    assert!(good.error.is_none());
    assert!(good.reads > 0 && good.placed["bsub"] > 0);
    assert!(broken.error.is_some());
    assert_eq!(state.notices.len(), 1);
    assert_eq!(state.notices[0].file, "a.fasta");

    let placed = config.output.join("placed/a.fasta.bsub.jsonl");
    let lines = std::fs::read_to_string(placed).unwrap();
    assert_eq!(lines.lines().count() as u64, good.placed["bsub"]);
    assert!(lines.lines().all(|line| line.contains("\"placement\"")));

    // Nothing is left of the work files.
    assert_eq!(
        std::fs::read_dir(config.output.join("work")).unwrap().count(),
        0
    );

    // A restart reads the same state and has nothing to do.
    let restarted = load_state(&config.output).unwrap();
    assert_eq!(restarted, state);
    assert!(pending_files(&config, &restarted).unwrap().is_empty());

    // A new file is the only one taken, and the target is not told again.
    std::fs::copy(query(), config.directory.join("b.fasta")).unwrap();
    let mut state = restarted;
    let pending = pending_files(&config, &state).unwrap();
    assert_eq!(pending.len(), 1);
    process_file(&pending[0].0, &config, &databases, &mut state).unwrap();

    assert_eq!(state.notices.len(), 1);
    assert_eq!(state.clades["bsub"][&0].files, 2);
    assert_eq!(state.clades["bsub"][&0].reads, 2 * good.placed["bsub"]);

    let report =
        std::fs::read_to_string(config.output.join("report.tsv")).unwrap();
    assert!(report.lines().any(|line| line.ends_with("\t1\tyes")));
}

/// BUG-046: a read placed at a leaf carries the clade as an object, not as a
/// number, and was dropped from the records, the counts and the notices.
#[test]
fn reads_placed_at_a_leaf_are_counted() {
    let tmp = TempDir::new().unwrap();
    let config = config(&tmp, 1);
    let database = load(&config.databases[0]).unwrap();

    let out = tmp.path().join("direct");
    place_sequences(
        FileOrStdin::from_file(&query().to_string_lossy()),
        &database.tree,
        &out,
        &None,
        &config.match_coverage.value(),
        &true,
        &OutputFormat::Jsonl,
        &None,
        &Some(EvidenceRule::default()),
        &None,
    )
    .unwrap();

    let expected = std::fs::read_to_string(out.with_extension("jsonl"))
        .unwrap()
        .lines()
        .filter(|line| line.contains("\"placement\""))
        .map(str::to_owned)
        .collect::<Vec<_>>();

    let leaf = expected
        .iter()
        .find_map(|line| {
            let record: serde_json::Value = serde_json::from_str(line).unwrap();
            record["placement"]["clade"]["id"].as_u64()
        })
        .expect("the sample has a read placed at a leaf");

    let placed_path = tmp.path().join("placed.jsonl");
    let (_, counts) = place_on(
        &query(),
        &database,
        &config.match_coverage,
        tmp.path(),
        &placed_path,
    )
    .unwrap();

    assert_eq!(counts[&database.tree.root.id], expected.len() as u64);
    assert!(counts[&leaf] > 0);
    assert_eq!(
        std::fs::read_to_string(placed_path).unwrap().lines().count(),
        expected.len()
    );
}

#[test]
fn a_target_must_exist_in_the_database() {
    let tmp = TempDir::new().unwrap();
    let mut config = config(&tmp, 1);

    config.databases[0].targets[0].clade = Some(9_999_999);
    assert!(load(&config.databases[0]).is_err());

    config.databases[0].targets[0] = TargetConfig {
        name: Some("Not a name".to_string()),
        taxid: None,
        clade: None,
        rank: None,
        min_reads: 1,
    };
    assert!(load(&config.databases[0]).is_err());
}

fn target(name: Option<&str>, taxid: Option<u32>, rank: Option<&str>) -> TargetConfig {
    TargetConfig {
        name: name.map(str::to_string),
        taxid,
        clade: None,
        rank: rank.map(str::to_string),
        min_reads: 1,
    }
}

#[test]
fn a_target_is_given_by_name_taxid_or_clade() {
    let tmp = TempDir::new().unwrap();
    let mut config = config(&tmp, 1);
    config.databases[0].annotations =
        Some(repo_root().join("tests/models/bsub-gyrb-annotations.yaml"));

    let annotated = load(&config.databases[0]).unwrap();
    let (clade, taxid) = annotated.taxids.iter().next().unwrap();
    let (name, rank) = annotated.names[clade].to_owned();

    config.databases[0].targets = vec![
        target(Some(&name.to_uppercase()), None, None),
        target(Some(&name), None, Some(&rank)),
        target(None, Some(*taxid), None),
    ];

    let database = load(&config.databases[0]).unwrap();
    assert!(database.targets.iter().all(|t| t.clades.contains(clade)));
    assert!(database.targets.iter().all(|t| t.label == name));
    assert_eq!(database.targets[2].clades, vec![*clade]);

    // No clade for it, or more than one way of naming it, is an error.
    for wrong in [
        target(Some(&name), None, Some("no such rank")),
        target(None, Some(4_000_000_000), None),
        target(Some(&name), Some(*taxid), None),
        target(None, Some(*taxid), Some(&rank)),
        target(None, None, None),
    ] {
        config.databases[0].targets = vec![wrong];
        assert!(load(&config.databases[0]).is_err());
    }
}

#[test]
fn only_the_outermost_clades_of_a_set_are_kept() {
    // 0 -> 1 -> 2 -> 3; 0 -> 4
    let parents = HashMap::from([
        (0, None),
        (1, Some(0)),
        (2, Some(1)),
        (3, Some(2)),
        (4, Some(0)),
    ]);

    assert_eq!(outermost_of(vec![3, 4, 1, 2], &parents), vec![1, 4]);
    assert_eq!(outermost_of(vec![3], &parents), vec![3]);
    assert!(outermost_of(vec![], &parents).is_empty());
}

#[test]
fn the_configuration_is_read_from_yaml() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("detect.yaml");

    std::fs::write(
        &path,
        "directory: /data/run\npattern: \"*.fastq.gz\"\noutput: /data/out\n\
         matchCoverage: environmental\ndatabases:\n  - name: xan\n    \
         database: /db/xan.cls\n    targets:\n      - name: Xanthomonas \
         citri\n        minReads: 5\n",
    )
    .unwrap();

    let config = read_config(&path).unwrap();
    assert_eq!(config.interval_in_seconds, 10);
    assert_eq!(config.threads, 1);
    assert_eq!(config.match_coverage, MatchCoverage::Environmental);
    assert_eq!(config.databases[0].targets[0].min_reads, 5);

    std::fs::write(&path, "directory: /d\npattern: \"*\"\noutput: /o\ndatabases: []\n")
        .unwrap();
    assert!(read_config(&path).is_err());
}
